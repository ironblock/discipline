//! The request shape, as data.
//!
//! Every fork, meditation and canonical turn is a request to an inference server,
//! and in prior work the shape of that request was assembled at each call
//! site. The consequences were paid one at a time: a sampler setting the
//! client believed it had sent, a field stripped by a retry that nobody
//! recorded, a concurrency setting that silently changed the meaning of every
//! throughput number in a report.
//!
//! So the shape is one value. It is built once, it is compared against what
//! the server says it used, and it is carried into the record beside the
//! answer it produced.
//!
//! Nothing here guesses what server is on the other end. Where the server
//! reports its own settings, and where it reports cache reuse, are DECLARED
//! per substrate ([`Dialect`]) rather than sniffed -- a client that guesses a
//! field name and finds nothing has no way to tell "the server ignored me"
//! from "I looked in the wrong place", and those are the two answers the whole
//! module exists to keep apart.

use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

use crate::formats::record::json::Decimal;

use super::vocabulary;

vocabulary! {
    /// Who a message is from.
    Role {
        /// The regimen's standing instruction.
        System => "system",
        /// The turn, the interview ask, the tool result rendered back.
        User => "user",
        /// What the substrate said last time.
        Assistant => "assistant",
        /// A tool call's result, sent back to the model: `OpenAI`'s shape,
        /// answering the call its `tool_call_id` names (#29 Q9).
        Tool => "tool",
    }
}

/// A call the model made, as an assistant message carries it back to the
/// server: `OpenAI`'s `tool_calls` entry (#29 Q9), its id, its function's
/// name and the arguments text exactly as they streamed. Where that text is
/// no JSON object, a request carries what can be read of it
/// ([`super::arguments`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCall {
    /// The call's id, as the server streamed it.
    pub id: String,
    /// The function's name.
    pub name: String,
    /// The arguments text, assembled from the streamed fragments, byte for
    /// byte and never parsed here.
    pub arguments: String,
}

/// One message of a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// Who it is from.
    pub role: Role,
    /// What it says.
    pub content: String,
    /// What the model reasoned before `content`, when it streamed any: an
    /// assistant message only. Re-sent BYTE-IDENTICAL, because the server's
    /// template renders it back into the prompt -- measured on e7051ef
    /// (#117, Q10): re-sent, 400 of 420 prompt tokens stayed warm; dropped,
    /// the prompt diverged at the previous assistant turn.
    pub reasoning: Option<String>,
    /// The calls an assistant message made, in the order streamed: empty on
    /// every other message. An assistant message with calls and no text goes
    /// out with `content: null`, as I0's capture of the shape has it.
    pub tool_calls: Vec<ToolCall>,
    /// The call a [`Role::Tool`] message answers; `None` on every other.
    pub tool_call_id: Option<String>,
    /// The images the operator attached to this message, in the order they
    /// were attached: empty on every other message (#372, ruled at
    /// 5989411005). Only [`attach`] adds one, and only after the bytes are
    /// checked against the file the log names, so an image here is always
    /// the bytes its reference describes.
    /// Notes the harness attaches to this user message (#609, run 3): the
    /// fork delivery, recall, background notices and the self-capture
    /// reminder, each sent as a text part BEFORE the operator's words, which
    /// come last -- Qwen Code's order (`client.ts`, `requestToSend =
    /// [...systemReminders, ...requestToSend]`). Empty on every other
    /// message, which goes out as it always did.
    pub notes: Vec<String>,
    pub images: Vec<Image>,
    /// The signature a hosted model signed `reasoning` with (#555): sent
    /// back with it, verbatim; `None` from a server that signs nothing.
    pub reasoning_signature: Option<String>,
    /// Thinking the provider redacted, each block's opaque data, in order
    /// (#555): sent back as it came.
    pub redacted: Vec<String>,
    /// Whether a [`Role::Tool`] result reports a failed call (#555): what a
    /// hosted API's `is_error` says.
    pub tool_error: bool,
    /// Whether the operator sent it while a turn ran (log v53): it is that
    /// turn's, and begins none of its own ([`Message::begins_turn`]). The
    /// session's own mark: no request carries it.
    pub steered: bool,
}

/// One image a message carries, as the wire sends it: its media type and
/// its bytes in standard base64, padded (RFC 4648 section 4). Built only by
/// [`attach`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Image {
    media_type: String,
    base64: String,
    /// Its width and height in pixels, read from its header when it is
    /// attached; `None` for an encoding whose header is not read.
    pixels: Option<(u32, u32)>,
}

/// The pixels a vision token covers on a side: the registered vision lines
/// (Qwen3.8) cut 16-pixel patches and merge them 2x2, one token a 32x32
/// patch. Measured: a 4096x4096 image cost 16,461 prompt tokens and a
/// 1024x1024 one 1,101 on the Flash-Next line, each the patches and the
/// same 77 tokens of text (`substrates/measurements/2026-10-12-ada48-vision/`).
pub const IMAGE_PATCH_SIDE: u32 = 32;

/// The fewest tokens an image costs: the floor's preprocessor raises a
/// smaller image to 1,048,576 pixels, 1,024 tokens
/// (`substrates/measurements/2026-10-04-qwen38-27b-tabbyapi-vision/`).
pub const IMAGE_MIN_TOKENS: u64 = 1_024;

/// What an image whose size is not read is taken to cost: the largest the
/// Flash-Next line takes, 4096x4096 (16,777,216 pixels, its
/// `longest_edge`), in patches.
pub const IMAGE_UNSIZED_TOKENS: u64 = 16_384;

/// The longest side, in pixels, of an image the harness sends: one larger is
/// scaled down to it as it is attached ([`attach`]), whatever its source --
/// a `read`, the operator's attachment. No substrate's entry says how large
/// an image its server takes, so one bound holds for every substrate, well
/// under the smallest measured: Inkling 2 Mini on vLLM refused the live
/// run's 2400x2950 screenshot, 4,440 embedding tokens, past its encoder
/// cache of 2,704 -- one token a 40x40 patch -- and took the same screenshot
/// at 1301x1600 for 1,321 (2026-12-15). At 1,600 a square costs it 1,601,
/// and the vision lines' 32x32 patches 2,500.
pub const IMAGE_LONGEST_SIDE: u32 = 1_600;

impl Image {
    /// An image as a carried trunk kept it (#948): its media type, bytes
    /// and pixels as [`messages_json`] wrote them. Only a carry builds one
    /// this way; the bytes were checked when they were first attached.
    pub(crate) fn carried(media_type: String, base64: String, pixels: Option<(u32, u32)>) -> Self {
        Self {
            media_type,
            base64,
            pixels,
        }
    }

    /// What tells it from another image while this program runs.
    #[must_use]
    pub fn id(&self) -> u64 {
        use std::hash::{DefaultHasher, Hash as _, Hasher as _};
        let mut hasher = DefaultHasher::new();
        self.hash(&mut hasher);
        hasher.finish()
    }

    /// The `data:` URI the wire carries it as:
    /// `data:<media_type>;base64,<bytes>`.
    #[must_use]
    pub fn data_uri(&self) -> String {
        format!("data:{};base64,{}", self.media_type, self.base64)
    }

    /// Its media type.
    #[must_use]
    pub fn media_type(&self) -> &str {
        &self.media_type
    }

    /// Its bytes, in standard base64, padded.
    #[must_use]
    pub fn base64(&self) -> &str {
        &self.base64
    }

    /// Its bytes: the ones that were attached, or that these were scaled down to.
    #[must_use]
    pub fn bytes(&self) -> Vec<u8> {
        crate::drive::serve::unbase64(&self.base64)
    }

    /// Its width and height in pixels, when its header was read.
    #[must_use]
    pub fn pixels(&self) -> Option<(u32, u32)> {
        self.pixels
    }

    /// The prompt tokens it is estimated to cost: its pixels in 32x32
    /// patches, never fewer than [`IMAGE_MIN_TOKENS`] -- never its encoded
    /// bytes, which say nothing of what a vision model sees. Unsized,
    /// [`IMAGE_UNSIZED_TOKENS`]. The served usage after the request corrects
    /// it, as it corrects every estimate (#588).
    #[must_use]
    pub fn estimated_tokens(&self) -> u64 {
        self.pixels.map_or(IMAGE_UNSIZED_TOKENS, |(width, height)| {
            let side = |pixels: u32| u64::from(pixels.div_ceil(IMAGE_PATCH_SIDE));
            (side(width) * side(height)).max(IMAGE_MIN_TOKENS)
        })
    }
}

/// An image's width and height from its header: PNG's `IHDR`, a JPEG's
/// start-of-frame, a GIF's screen descriptor. `None` for anything else, or
/// a header too short to read.
fn dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let be16 = |at: usize| -> Option<u32> {
        Some(u32::from(u16::from_be_bytes(
            bytes.get(at..at + 2)?.try_into().ok()?,
        )))
    };
    let be32 = |at: usize| -> Option<u32> {
        Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
    };
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.get(12..16) == Some(b"IHDR") {
        return Some((be32(16)?, be32(20)?));
    }
    if bytes.starts_with(b"GIF8") {
        let le16 = |at: usize| -> Option<u32> {
            Some(u32::from(u16::from_le_bytes(
                bytes.get(at..at + 2)?.try_into().ok()?,
            )))
        };
        return Some((le16(6)?, le16(8)?));
    }
    if bytes.starts_with(&[0xFF, 0xD8]) {
        // Each marker segment in turn, to the first start-of-frame (SOF0
        // to SOF15, but not DHT, JPG or DAC).
        let mut at = 2;
        while at + 4 <= bytes.len() {
            if bytes[at] != 0xFF {
                return None;
            }
            let marker = bytes[at + 1];
            if (0xC0..=0xCF).contains(&marker) && ![0xC4, 0xC8, 0xCC].contains(&marker) {
                return Some((be16(at + 7)?, be16(at + 5)?));
            }
            at += 2 + usize::try_from(be16(at + 2)?).ok()?;
        }
    }
    None
}

/// Why [`attach`] refused bytes: they are not the file the log names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mismatch {
    /// The bytes hash to `got`, and the file names `want`.
    Digest {
        /// The logged sha256.
        want: String,
        /// The sha256 of the bytes given.
        got: String,
    },
    /// The bytes are `got` long, and the file says `want`.
    Length {
        /// The logged byte count.
        want: u64,
        /// The byte count given.
        got: u64,
    },
}

impl fmt::Display for Mismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Digest { want, got } => {
                write!(f, "the bytes hash to {got}, not the logged {want}")
            }
            Self::Length { want, got } => {
                write!(f, "the bytes are {got} long, not the logged {want}")
            }
        }
    }
}

impl std::error::Error for Mismatch {}

/// `message` with `bytes` attached as one more image, after checking that
/// they are the bytes `file` names: its sha256 and its byte count (#372, the
/// contract with track one). The image's media type is `file`'s; one larger
/// than [`IMAGE_LONGEST_SIDE`] is attached scaled down ([`fitted`]), and
/// `file` still names the bytes as they came.
///
/// One way in, for the loop that attaches the operator's PNG and for the
/// projection that rebuilds the message from the log's reference, so the
/// two cannot attach differently.
///
/// # Errors
///
/// [`Mismatch`] when the bytes hash to another digest, or are another
/// length, than `file` says; then nothing is attached.
pub(crate) fn attach(
    message: Message,
    file: &crate::formats::log::RecordedFile,
    bytes: &[u8],
) -> Result<Message, Mismatch> {
    let got = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if got != file.bytes {
        return Err(Mismatch::Length {
            want: file.bytes,
            got,
        });
    }
    let got = crate::digest::sha256_hex(bytes);
    if got != file.sha256 {
        return Err(Mismatch::Digest {
            want: file.sha256.clone(),
            got,
        });
    }
    let image = match fitted(&file.media_type, bytes) {
        Some((media_type, bytes, pixels)) => Image {
            media_type,
            base64: crate::drive::serve::base64(&bytes),
            pixels: Some(pixels),
        },
        None => Image {
            media_type: file.media_type.clone(),
            base64: crate::drive::serve::base64(bytes),
            pixels: dimensions(bytes),
        },
    };
    let mut message = message;
    message.images.push(image);
    Ok(message)
}

/// `bytes`, an image of `media_type`, scaled down to [`IMAGE_LONGEST_SIDE`]
/// on its longest side, its aspect kept: its media type, its bytes and its
/// pixels as it is sent, a JPEG encoded again as a JPEG and anything else as
/// a PNG. `None` when it is no larger, or cannot be decoded, and is sent as
/// it came.
fn fitted(media_type: &str, bytes: &[u8]) -> Option<(String, Vec<u8>, (u32, u32))> {
    if dimensions(bytes).is_some_and(|(width, height)| width.max(height) <= IMAGE_LONGEST_SIDE) {
        return None;
    }
    let picture = image::load_from_memory(bytes).ok()?;
    let longest = picture.width().max(picture.height());
    if longest <= IMAGE_LONGEST_SIDE {
        return None;
    }
    // Each side in proportion, rounded, and never none.
    let scaled = |side: u32| {
        let side = (u64::from(side) * u64::from(IMAGE_LONGEST_SIDE) + u64::from(longest) / 2)
            / u64::from(longest);
        u32::try_from(side).unwrap_or(IMAGE_LONGEST_SIDE).max(1)
    };
    let picture = picture.thumbnail_exact(scaled(picture.width()), scaled(picture.height()));
    let (format, sent) = if media_type == "image/jpeg" {
        (image::ImageFormat::Jpeg, "image/jpeg")
    } else {
        (image::ImageFormat::Png, "image/png")
    };
    let mut encoded = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut encoded, format).ok()?;
    Some((
        sent.to_owned(),
        encoded.into_inner(),
        (picture.width(), picture.height()),
    ))
}

impl Message {
    /// A message from `role` saying `content`, with no reasoning.
    #[must_use]
    pub fn new(role: Role, content: impl Into<String>) -> Self {
        Self {
            role,
            content: content.into(),
            reasoning: None,
            tool_calls: Vec::new(),
            tool_call_id: None,
            notes: Vec::new(),
            images: Vec::new(),
            reasoning_signature: None,
            redacted: Vec::new(),
            tool_error: false,
            steered: false,
        }
    }

    /// Whether a turn begins at this message: a user message, unless the
    /// operator sent it while a turn ran.
    #[must_use]
    pub fn begins_turn(&self) -> bool {
        self.role == Role::User && !self.steered
    }

    /// A tool call's result, answering the call `id`.
    #[must_use]
    pub fn tool_result(id: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            tool_call_id: Some(id.into()),
            ..Self::new(Role::Tool, content)
        }
    }
}

vocabulary! {
    /// A sampler setting this client can pin and check.
    ///
    /// Closed on purpose. A setting outside this list is a setting the echo
    /// cannot verify, and a pin nobody verifies is the instrument that was
    /// fabricated for 94 of 94 replays in prior work: the arm's settings were
    /// asserted in every report and confirmed in none.
    SamplerSetting {
        /// Softmax temperature.
        Temperature => "temperature",
        /// Nucleus mass.
        TopP => "top_p",
        /// Top-k truncation.
        TopK => "top_k",
        /// Minimum relative probability.
        MinP => "min_p",
        /// Repetition penalty.
        RepeatPenalty => "repeat_penalty",
        /// The seed, which is what makes a replay a replay.
        Seed => "seed",
    }
}

/// A pinned value for a sampler setting.
///
/// A decimal keeps the digits that were written. `0.6` sent as an `f64` and
/// echoed back through another `f64` compares equal often enough to look
/// fine and unequal often enough to be a mystery; the regime's identity is
/// the text, so the text is what travels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pin {
    /// An exact decimal, as written.
    Decimal(Decimal),
    /// A whole number.
    Integer(i64),
}

impl fmt::Display for Pin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Decimal(value) => f.write_str(value.as_str()),
            Self::Integer(value) => write!(f, "{value}"),
        }
    }
}

/// The sampler settings a request pins.
///
/// Empty is a legal card and means "whatever the server defaults to" -- which
/// is a regime nobody can reproduce, so it is a thing you have to write down
/// deliberately rather than a thing you get by forgetting.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SamplerCard {
    pinned: BTreeMap<SamplerSetting, Pin>,
}

impl SamplerCard {
    /// A card pinning nothing.
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// This card with `setting` pinned to `pin`.
    #[must_use]
    pub fn with(mut self, setting: SamplerSetting, pin: Pin) -> Self {
        self.pinned.insert(setting, pin);
        self
    }

    /// This card with `setting` pinned to the decimal `text` spells.
    ///
    /// Returns `None` for a spelling the record's value space cannot read
    /// back, which is the only spelling check that matters: a number that
    /// cannot be written into a record cannot be part of a regime.
    #[must_use]
    pub fn with_decimal(self, setting: SamplerSetting, text: &str) -> Option<Self> {
        Some(self.with(setting, Pin::Decimal(Decimal::new(text)?)))
    }

    /// What `setting` is pinned to, if it is pinned.
    #[must_use]
    pub fn get(&self, setting: SamplerSetting) -> Option<&Pin> {
        self.pinned.get(&setting)
    }

    /// Every pinned setting, in a fixed order.
    pub fn iter(&self) -> impl Iterator<Item = (SamplerSetting, &Pin)> {
        self.pinned.iter().map(|(setting, pin)| (*setting, pin))
    }

    /// How many settings are pinned.
    #[must_use]
    pub fn len(&self) -> usize {
        self.pinned.len()
    }

    /// Whether nothing is pinned.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.pinned.is_empty()
    }

    /// This card without `setting`.
    ///
    /// What a 4xx strip-and-retry does. It is spelled as a method that
    /// returns a new card rather than a mutation, because the card that was
    /// sent first still happened and the record names both.
    #[must_use]
    pub fn without(&self, setting: SamplerSetting) -> Self {
        let mut pinned = self.pinned.clone();
        pinned.remove(&setting);
        Self { pinned }
    }
}

/// What a request is allowed to cost.
///
/// A cap is not a failure mode: a generation that hits `max_output_tokens` is
/// a [`super::Outcome::Capped`], never a wrong answer or a malformed one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limits {
    /// How long ONE attempt may take.
    ///
    /// Separate from [`Limits::call`] because a single deadline for the whole
    /// call makes `timeout` an unretryable reason by construction: the only
    /// moment an attempt could time out would be the moment the call's budget
    /// ran out, so the retry could never be made and the reason could never
    /// fire. A test written against that shape goes green while proving
    /// nothing, which is how this was found.
    pub attempt: Duration,
    /// How long the whole call may take, retries included. An attempt is
    /// given whichever of the two runs out first.
    pub call: Duration,
    /// How many tokens the answer may run to.
    pub max_output_tokens: u32,
    /// How many retries may be attempted. Zero means the first attempt is the
    /// only attempt.
    pub retries: u8,
    /// The server's context window, in tokens, when it is known (#588): the
    /// engine's report, else the registry's declaration. With one, each
    /// request's `max_output_tokens` is clamped to the room the prompt leaves
    /// ([`crate::drive::session`]); with none, nothing is clamped.
    pub context_window: Option<u64>,
    /// The longest silence a streamed call sits through (#569): connect,
    /// write and every read are each given this much, re-armed by whatever
    /// arrives, and none of them past [`Limits::call`]. `None` leaves
    /// [`Limits::call`] the only bound. Pi and `OpenCode` 2 both bound a
    /// stream this way -- 300 s between chunks, and no total.
    pub idle: Option<Duration>,
}

/// How the server was configured to serve.
///
/// Declared, never assumed. A throughput figure whose record cannot say
/// whether the server was serving one stream or four is a number without its
/// question, and in prior work a concurrency setting changed under a series
/// of measurements that were then compared as if they were comparable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Serving {
    /// How many streams the server was configured for.
    pub concurrency: Concurrency,
    /// The dialect the server speaks, which is what says where to read its
    /// own report of itself.
    pub dialect: Dialect,
}

/// How many streams the server serves at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Concurrency {
    /// The operator declared it.
    Declared(u32),
    /// Nobody declared it. A legal state, and one a reader has to be able to
    /// see: "undeclared" and "one" are different facts, and a default of one
    /// would turn the first into the second.
    Undeclared,
}

/// Where a server reports what it actually did.
///
/// A path, not a guess. Each field is a dotted path into the response object;
/// an empty path means the top level. `Dialect` is data because the servers
/// this client is pointed at (the local llama.cpp family, vLLM, `SGLang`, the
/// Apple-side servers) put these in different places, and a client that
/// pattern-matched on a server banner would be asserting a mapping nobody
/// checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dialect {
    /// A name for this dialect, carried into the journal so a later reader
    /// knows which mapping was in force.
    pub name: String,
    /// Where the server reports the sampler settings it used. `None` means
    /// this dialect does not report them at all -- which is a fact about the
    /// server, and makes every pin under it [`super::Verified::Unreported`].
    ///
    /// No shipped dialect declares a site, as of #159: neither chat
    /// endpoint's reply carries one. A dialect declares a site only from a
    /// captured reply that contains it, cited by digest -- a plain-completion
    /// dialect included, whose reply the data seat observed carrying
    /// `generation_settings` but did not capture (#167).
    pub sampler_echo: Option<String>,
    /// Where the server reports how many prompt tokens it read.
    pub prompt_tokens: Option<String>,
    /// Where the server reports how many of them it reused from its cache.
    pub cached_tokens: Option<String>,
    /// Where the server reports why it stopped.
    pub finish_reason: Option<String>,
    /// The fields in which the server puts the reasoning it did, separately
    /// from the answer: of the `message` of a whole reply, and of the `delta`
    /// of each streamed piece. The first that says anything is read
    /// ([`Self::reasoning_in`]). Empty where nobody declared one.
    ///
    /// DECLARED like every other path here, and it earns the declaration
    /// twice over. A client that guessed and found nothing cannot tell "the
    /// model did not think" from "I looked in the wrong place" -- and #94's
    /// negative control turns exactly that distinction into a verdict on
    /// whether template kwargs are reaching the template. Guessing the path
    /// would make the control pass by construction on any server whose field
    /// this client cannot find.
    pub reasoning: &'static [&'static str],
    /// Where the server reports what it measured of the request: llama.cpp's
    /// `timings` object (#117 R3, D1), read with its own keys and digits.
    pub timings: Option<String>,
}

/// The field that most servers of this surface put reasoning in. An earlier
/// answer's goes back in it to every registered server: vLLM takes it there,
/// and sends its own in [`REASONING`] (#510).
pub const REASONING_CONTENT: &str = "reasoning_content";

/// vLLM's.
const REASONING: &str = "reasoning";

impl Dialect {
    /// The OpenAI-compatible surface as a server that nobody registered
    /// serves it: which of the two fields it puts reasoning in is not known,
    /// so both are looked in. One that sends both says the same in each.
    ///
    /// **Unverified against a live server.** These paths are read from the
    /// published shape of the surface, not measured; the data seat owns
    /// confirming them against the servers it runs. Until it does, a drive
    /// under this dialect that reports `Unreported` for every setting is
    /// telling you about this constant as much as about the server, and the
    /// journal names the dialect so the two can be told apart.
    #[must_use]
    pub fn openai_compatible() -> Self {
        Self {
            name: "openai-compatible".to_owned(),
            sampler_echo: None,
            prompt_tokens: Some("usage.prompt_tokens".to_owned()),
            cached_tokens: Some("usage.prompt_tokens_details.cached_tokens".to_owned()),
            finish_reason: Some("choices.0.finish_reason".to_owned()),
            reasoning: &[REASONING_CONTENT, REASONING],
            // Not a key the published surface sends.
            timings: None,
        }
    }

    /// The llama.cpp server's OpenAI-compatible chat endpoint.
    ///
    /// **Read from a live server's reply:** R3.0's C5 (`d9d2e92e…`, the
    /// `DoD` 1 instance's `e7051ef`, `diet/client/fixtures/`) carries each path
    /// declared here, and no echo site (#159). The tests that read C5 are
    /// `client::wire`'s.
    #[must_use]
    pub fn llama_cpp() -> Self {
        Self {
            name: "llama.cpp".to_owned(),
            // No echo site (#159): the chat endpoint's reply carries no
            // `generation_settings` -- R3.0's C5, `d9d2e92e…`. `/completion`
            // sends one; this dialect is the chat endpoint. No request flag
            // that might add an echo to the chat reply has been tried.
            sampler_echo: None,
            prompt_tokens: Some("usage.prompt_tokens".to_owned()),
            // The key the server sends (#156): `cache_n`, the prompt tokens
            // reused from the slot, in every capture and in the Q10 rows.
            cached_tokens: Some("timings.cache_n".to_owned()),
            finish_reason: Some("choices.0.finish_reason".to_owned()),
            reasoning: &[REASONING_CONTENT],
            // C5 carries it, as the stream's last chunk does.
            timings: Some("timings".to_owned()),
        }
    }

    /// `TabbyAPI`'s OpenAI-compatible chat endpoint (#496).
    ///
    /// **Read from `TabbyAPI`'s source at `be74bf0`, not from a capture:** its
    /// replies put the reasoning in `reasoning_content`, a llama-server-shaped
    /// `timings` with `cache_n` (and `draft_n` when a draft ran), and
    /// `usage` -- the paths [`Self::llama_cpp`] declares, under its own name
    /// so a record says which server answered.
    #[must_use]
    pub fn tabbyapi() -> Self {
        Self {
            name: "tabbyapi".to_owned(),
            ..Self::llama_cpp()
        }
    }

    /// vLLM's OpenAI-compatible chat endpoint.
    ///
    /// **Read from a live server's replies:** vLLM `0.35.0rc1.dev278+ga43558787`
    /// on 2026-12-10, streamed and not. It puts the reasoning in `reasoning`,
    /// where the llama.cpp family says `reasoning_content`, and sends no
    /// `timings`. Its `usage` carries `prompt_tokens_details.cached_tokens`
    /// only when the server was started with `--enable-prompt-tokens-details`;
    /// that server was not, so the path is vLLM's own name for the field and
    /// no reply read here carried it.
    #[must_use]
    pub fn vllm() -> Self {
        Self {
            name: "vllm".to_owned(),
            sampler_echo: None,
            prompt_tokens: Some("usage.prompt_tokens".to_owned()),
            cached_tokens: Some("usage.prompt_tokens_details.cached_tokens".to_owned()),
            finish_reason: Some("choices.0.finish_reason".to_owned()),
            reasoning: &[REASONING],
            timings: None,
        }
    }

    /// `SGLang`'s OpenAI-compatible chat endpoint (#510).
    ///
    /// **Read from `SGLang`'s source at `5169df70f`, not from a reply:** the
    /// reasoning in `reasoning_content`, whole (`ChatMessage`,
    /// `python/sglang/srt/entrypoints/openai/protocol.py`) and streamed
    /// (`StreamDelta`, `sse_utils.py` beside it), no `timings`, and
    /// `usage`'s `prompt_tokens_details.cached_tokens` only from a server
    /// started with `--enable-cache-report`.
    #[must_use]
    pub fn sglang() -> Self {
        Self {
            name: "sglang".to_owned(),
            reasoning: &[REASONING_CONTENT],
            ..Self::openai_compatible()
        }
    }

    /// The reasoning in `message`, a whole reply's or a streamed piece's
    /// `delta`, and which of `fields` holds it: the first that says anything,
    /// else one that is there and says nothing.
    #[must_use]
    pub fn reasoning_in<'a>(
        fields: &[&'static str],
        message: &'a serde_json::Value,
    ) -> Option<(&'static str, &'a str)> {
        let mut held = fields
            .iter()
            .filter_map(|field| Some((*field, message.get(field)?.as_str()?)))
            .peekable();
        let first = held.peek().copied();
        held.find(|(_, said)| !said.is_empty()).or(first)
    }

    /// The dialect a registry entry names by `dialect`: `llama.cpp`,
    /// `tabbyapi`, `vllm`, `sglang`, `openai-compatible` or
    /// `anthropic-messages`. `None` for any other name.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        [
            Self::llama_cpp(),
            Self::tabbyapi(),
            Self::vllm(),
            Self::sglang(),
            Self::openai_compatible(),
            Self::anthropic_messages(),
        ]
        .into_iter()
        .find(|dialect| dialect.name == name)
    }

    /// Anthropic's Messages API (#555). Its stream is read by
    /// [`super::anthropic`], not through these paths, so it declares none:
    /// the name is what the journal and `session.start` carry.
    #[must_use]
    pub fn anthropic_messages() -> Self {
        Self {
            name: super::anthropic::DIALECT.to_owned(),
            sampler_echo: None,
            prompt_tokens: None,
            cached_tokens: None,
            finish_reason: None,
            reasoning: &[],
            timings: None,
        }
    }
}

#[cfg(test)]
impl Dialect {
    /// A dialect that DOES declare an echo site, for the tests of the echo
    /// mechanism itself. No captured llama.cpp chat reply carries one
    /// (#159), so these tests run against composed replies that do, under a
    /// name that says so.
    pub(crate) fn echoing() -> Self {
        Self {
            name: "echoing (composed, for tests)".to_owned(),
            sampler_echo: Some("generation_settings".to_owned()),
            ..Self::llama_cpp()
        }
    }
}

/// One tool a request declares, as the head carries it.
///
/// A NAME AND A SCHEMA, in the order the harness declares them, because the
/// ORDER IS PART OF THE HEAD. #79's second-implementor specimen is MCP
/// definitions emitted in object-key order: reopening the client reorders
/// them, the rendered head moves, and every session's prefix is cold for a
/// reason nothing in the record could name. A `Vec` rather than a map is what
/// makes that expressible at all -- a map would sort the problem away and
/// hide the mutation the record exists to attribute.
///
/// The schema is the record's own value space, and not a string of JSON, for
/// the reason [`RequestShape::template_kwargs`] is: what reaches the wire has
/// to be spellable in the archive of the request that carried it, and
/// `wire::head` renders it through the record's renderer so a decimal goes
/// out as the digits that were written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolDefinition {
    /// What the tool calls itself. What a `tool_moved` delta names.
    pub name: String,
    /// What the model is told the tool does, when the tool says (#557):
    /// on the wire as the function's `description`, so the head covers it.
    pub description: Option<String>,
    /// The parameters it declares.
    pub schema: crate::formats::record::json::Value,
}

/// One request to an inference server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestShape {
    /// The model, as the serving stack names it.
    pub model: String,
    /// How many of `messages` a hosted API's cache already holds, written by
    /// the request this one extends (#555 step 4d): a fork's, the trunk's or
    /// the pre-warm's prefix it was cut from. Its tail breakpoint marks that
    /// prefix's last block, so the fork reads the entry and writes nothing.
    /// `None` marks the final user turn, as every other request does.
    pub cache_prefix: Option<usize>,
    /// The tools this request declares, in the order it declares them.
    ///
    /// Empty is the ordinary case here and renders no key at all: a request
    /// carrying `"tools":[]` when it exposes no tool surface is a request
    /// this program changed for no reason, which is the rule
    /// `template_kwargs` already follows one field down.
    ///
    /// **Unverified against a live tool-using server.** `wire::head` renders
    /// these in the OpenAI-compatible shape read from the published surface,
    /// not measured -- the same disclosure [`Dialect::openai_compatible`]
    /// carries, and for the same reason: this crate's own reference drive
    /// declares no tools, so nothing here has been round-tripped through a
    /// server that reads them.
    pub tools: Vec<ToolDefinition>,
    /// The conversation, in order.
    pub messages: Vec<Message>,
    /// What the sampler is pinned to.
    pub sampler: SamplerCard,
    /// What the request may cost.
    pub limits: Limits,
    /// A grammar the answer must satisfy, when the regimen constrains it.
    pub grammar: Option<String>,
    /// Arguments handed to the server's CHAT TEMPLATE, not to its sampler.
    ///
    /// A THIRD PLACE THE REASONING STATE IS SET, and #94 exists because it
    /// was not distinguishable from the other two. The chat template takes
    /// kwargs per request (`enable_thinking`, and on some templates the
    /// effort level); the engine takes startup flags that apply to every
    /// request; the harness decides which of the two, if either, it actually
    /// forwards. A sampler pin lands in the request body's top level and is
    /// echoed back where a dialect declares [`Dialect::sampler_echo`] (no
    /// shipped one does, #159); these land inside `chat_template_kwargs` and
    /// are echoed by nothing at all -- which is why their delivery is proved
    /// by a negative control rather than by an echo.
    ///
    /// The record's own value space, and not a type of this module's: a
    /// kwarg that reaches the wire has to be spellable in the archive of the
    /// request that carried it, and `wire::body` renders it through the
    /// record's renderer so a decimal goes out as the digits that were
    /// written. Empty is the ordinary case and renders no key at all: a
    /// request that carries `chat_template_kwargs: {}` when it has nothing
    /// to say to the template is a request this program changed for no
    /// reason, and every drive in this crate makes one.
    pub template_kwargs: BTreeMap<String, crate::formats::record::json::Value>,
}

/// The template variable that holds how much the model is asked to think.
pub const EFFORT: &str = "reasoning_effort";

impl RequestShape {
    /// The level of effort that the request asks for: none leaves it to the
    /// server.
    #[must_use]
    pub fn effort(&self) -> Option<&str> {
        match self.template_kwargs.get(EFFORT) {
            Some(crate::formats::record::json::Value::String(level)) => Some(level),
            _ => None,
        }
    }

    /// The same request at `level`.
    pub fn at_effort(&mut self, level: Option<&str>) {
        match level {
            Some(level) => {
                let level = crate::formats::record::json::Value::String(level.to_owned());
                self.template_kwargs.insert(EFFORT.to_owned(), level);
            }
            None => {
                self.template_kwargs.remove(EFFORT);
            }
        }
    }
}

// `RequestShape::prefix()` USED TO BE HERE, and #79 removed it. It rendered
// its own second spelling of the frozen head -- role, newline, content,
// newline -- which was a weaker answer to "what is the prefix" than the bytes
// that actually go out. `wire::head` is the answer now: the head IS the
// opening of the body, proved by
// `client::head::tests::the_head_is_the_bytes_the_body_starts_with`, and it
// is what is hashed into `request.head_sha256`. Two renderings of one head is
// the drift the hand-rendered sampler pins already exist to avoid one level
// down.

/// `messages` as JSON (#948): every field of every message, so
/// [`messages_of_json`] gives back exactly these messages. What a carried
/// trunk is kept as, beside the meditation that refilled it.
#[must_use]
pub fn messages_json(messages: &[Message]) -> String {
    let value: Vec<serde_json::Value> = messages
        .iter()
        .map(|message| {
            let mut kept = serde_json::json!({
                "role": message.role.tag(),
                "content": message.content,
                "reasoning": message.reasoning,
                "tool_calls": message
                    .tool_calls
                    .iter()
                    .map(|call| serde_json::json!({"id": call.id, "name": call.name, "arguments": call.arguments}))
                    .collect::<Vec<_>>(),
                "tool_call_id": message.tool_call_id,
                "notes": message.notes,
                "images": message
                    .images
                    .iter()
                    .map(|image| serde_json::json!({
                        "media_type": image.media_type,
                        "base64": image.base64,
                        "pixels": image.pixels.map(|(w, h)| [w, h]),
                    }))
                    .collect::<Vec<_>>(),
                "reasoning_signature": message.reasoning_signature,
                "redacted": message.redacted,
                "tool_error": message.tool_error,
            });
            // Only where it holds, so messages kept before it was written
            // keep their bytes and their digest.
            if message.steered {
                kept["steered"] = serde_json::Value::Bool(true);
            }
            kept
        })
        .collect();
    serde_json::Value::Array(value).to_string()
}

/// The messages [`messages_json`] wrote.
///
/// # Errors
///
/// When `text` is not that JSON: a message's field missing, of the wrong
/// kind, or a role this module does not name.
pub fn messages_of_json(text: &str) -> Result<Vec<Message>, String> {
    let read: serde_json::Value =
        serde_json::from_str(text).map_err(|why| format!("not JSON: {why}"))?;
    let messages = read.as_array().ok_or("not a list of messages")?;
    messages
        .iter()
        .enumerate()
        .map(|(at, value)| {
            let wrong = |what: &str| format!("message {at}: {what}");
            let text_of = |key: &str| {
                value[key]
                    .as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| wrong(&format!("`{key}` is not text")))
            };
            let maybe = |key: &str| match &value[key] {
                serde_json::Value::Null => Ok(None),
                serde_json::Value::String(text) => Ok(Some(text.clone())),
                _ => Err(wrong(&format!("`{key}` is neither text nor null"))),
            };
            let texts = |key: &str| {
                value[key]
                    .as_array()
                    .ok_or_else(|| wrong(&format!("`{key}` is not a list")))?
                    .iter()
                    .map(|item| {
                        item.as_str()
                            .map(str::to_owned)
                            .ok_or_else(|| wrong(&format!("`{key}` holds a non-text")))
                    })
                    .collect::<Result<Vec<_>, _>>()
            };
            let tag = text_of("role")?;
            let role = *Role::ALL
                .iter()
                .find(|role| role.tag() == tag)
                .ok_or_else(|| wrong("an unknown role"))?;
            let tool_calls = value["tool_calls"]
                .as_array()
                .ok_or_else(|| wrong("`tool_calls` is not a list"))?
                .iter()
                .map(|call| {
                    let part = |key: &str| {
                        call[key]
                            .as_str()
                            .map(str::to_owned)
                            .ok_or_else(|| wrong(&format!("a call's `{key}` is not text")))
                    };
                    Ok(ToolCall {
                        id: part("id")?,
                        name: part("name")?,
                        arguments: part("arguments")?,
                    })
                })
                .collect::<Result<Vec<_>, String>>()?;
            let images = value["images"]
                .as_array()
                .ok_or_else(|| wrong("`images` is not a list"))?
                .iter()
                .map(|image| image_of(image).map_err(|why| wrong(&why)))
                .collect::<Result<Vec<_>, String>>()?;
            Ok(Message {
                role,
                content: text_of("content")?,
                reasoning: maybe("reasoning")?,
                tool_calls,
                tool_call_id: maybe("tool_call_id")?,
                notes: texts("notes")?,
                images,
                reasoning_signature: maybe("reasoning_signature")?,
                redacted: texts("redacted")?,
                tool_error: value["tool_error"]
                    .as_bool()
                    .ok_or_else(|| wrong("`tool_error` is not true or false"))?,
                steered: match &value["steered"] {
                    serde_json::Value::Null => false,
                    held => held
                        .as_bool()
                        .ok_or_else(|| wrong("`steered` is not true or false"))?,
                },
            })
        })
        .collect()
}

/// An image as [`messages_json`] wrote it.
fn image_of(image: &serde_json::Value) -> Result<Image, String> {
    let part = |key: &str| {
        image[key]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| format!("an image's `{key}` is not text"))
    };
    let side = |n: &serde_json::Value| n.as_u64().and_then(|n| u32::try_from(n).ok());
    let pixels = match &image["pixels"] {
        serde_json::Value::Null => None,
        serde_json::Value::Array(sides) if sides.len() == 2 => Some((
            side(&sides[0]).ok_or("an image's width is not a count")?,
            side(&sides[1]).ok_or("an image's height is not a count")?,
        )),
        _ => return Err("an image's `pixels` is neither null nor two counts".to_owned()),
    };
    Ok(Image::carried(part("media_type")?, part("base64")?, pixels))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{Limits, Message, Pin, RequestShape, Role, SamplerCard, SamplerSetting};

    /// An image of `bytes`, attached as the log would name it.
    /// #948: a carried trunk is every field of every message, written and
    /// read back exactly: roles, text, reasoning and its signature, calls,
    /// a tool result's id and error, notes, redacted blocks and an image.
    #[test]
    fn a_trunk_written_as_json_reads_back_exactly() {
        let png = [
            0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, b'I', b'H', b'D', b'R', 0,
            0, 0, 2, 0, 0, 0, 3, 8, 2, 0, 0, 0,
        ];
        let mut assistant = Message::new(Role::Assistant, "");
        assistant.reasoning = Some("thinking \"aloud\"\n".to_owned());
        assistant.reasoning_signature = Some("sig".to_owned());
        assistant.redacted = vec!["opaque".to_owned()];
        assistant.tool_calls = vec![super::ToolCall {
            id: "c1".to_owned(),
            name: "bash".to_owned(),
            arguments: r#"{"command": "ls"}"#.to_owned(),
        }];
        let mut tool = Message::new(Role::Tool, "error: no such file");
        tool.tool_call_id = Some("c1".to_owned());
        tool.tool_error = true;
        let mut user = Message::new(Role::User, "ask, with ünïcode");
        user.notes = vec!["a note".to_owned(), "another".to_owned()];
        user.images = vec![attached("image/png", &png)];
        let mut trunk = vec![
            Message::new(Role::System, "you are the trunk"),
            user,
            assistant,
            tool,
        ];
        // The mark of a message sent while a turn ran is written only where
        // it holds, so a trunk kept before it keeps its bytes.
        let before = super::messages_json(&trunk);
        assert!(!before.contains("steered"), "{before}");
        let mut steered = Message::new(Role::User, "use pnpm");
        steered.steered = true;
        trunk.push(steered);
        let read = super::messages_of_json(&super::messages_json(&trunk)).expect("it reads");
        assert_eq!(read, trunk);
        assert!(super::messages_of_json(r#"[{"role":"oracle"}]"#).is_err());
        assert!(super::messages_of_json("{}").is_err());
    }

    fn attached(media_type: &str, bytes: &[u8]) -> super::Image {
        let file = crate::formats::log::RecordedFile {
            path: "files/x".to_owned(),
            sha256: crate::digest::sha256_hex(bytes),
            media_type: media_type.to_owned(),
            bytes: bytes.len() as u64,
        };
        super::attach(Message::new(Role::Tool, ""), &file, bytes)
            .expect("its own bytes")
            .images
            .remove(0)
    }

    /// A PNG's signature and header for `width` by `height`.
    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.extend_from_slice(&13_u32.to_be_bytes());
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&width.to_be_bytes());
        png.extend_from_slice(&height.to_be_bytes());
        png.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        png
    }

    /// An image is estimated by its pixels, one token a 32x32 patch, never
    /// by its encoding: the Flash-Next line's measured 4096x4096 and
    /// 1024x1024 (16,461 and 1,101 prompt tokens, 77 of them text), the
    /// live run's 2400x2950 screenshot, padded to 3.4 MB; at least 1,024, the
    /// floor's minimum; an unsized one at the most a vision line takes.
    #[test]
    fn an_image_is_estimated_by_its_pixels_not_its_bytes() {
        let mut shot = png(2_400, 2_950);
        shot.resize(3_400_000, 0);
        for (bytes, pixels, tokens) in [
            (png(4_096, 4_096), Some((4_096, 4_096)), 16_461 - 77),
            (png(1_024, 1_024), Some((1_024, 1_024)), 1_101 - 77),
            (shot, Some((2_400, 2_950)), 75 * 93),
            (png(100, 100), Some((100, 100)), super::IMAGE_MIN_TOKENS),
            (
                b"\x89PNG\r\n\x1a\nno header".to_vec(),
                None,
                super::IMAGE_UNSIZED_TOKENS,
            ),
        ] {
            let image = attached("image/png", &bytes);
            assert_eq!(image.pixels(), pixels);
            assert_eq!(image.estimated_tokens(), tokens, "{pixels:?}");
        }
    }

    /// An image of `width` by `height` pixels, encoded as `format`.
    fn encoded(width: u32, height: u32, format: image::ImageFormat) -> Vec<u8> {
        let picture = image::RgbImage::from_fn(width, height, |x, y| {
            image::Rgb([
                u8::try_from(x % 256).expect("under 256"),
                u8::try_from(y % 256).expect("under 256"),
                128,
            ])
        });
        let mut bytes = std::io::Cursor::new(Vec::new());
        picture.write_to(&mut bytes, format).expect("encoded");
        bytes.into_inner()
    }

    /// The live run's screenshot was 2400x2950 pixels, past what the
    /// model's vision encoder takes. An image larger than
    /// [`super::IMAGE_LONGEST_SIDE`] on its longest side is sent scaled
    /// down to it, its aspect kept, a JPEG as a JPEG and anything else as a
    /// PNG; one that fits, or that cannot be decoded, is sent as it came.
    #[test]
    fn an_image_past_the_longest_side_is_sent_scaled_down() {
        for (format, media_type, (width, height), fitted) in [
            (
                image::ImageFormat::Png,
                "image/png",
                (100, 2_950),
                (54, 1_600),
            ),
            (
                image::ImageFormat::Jpeg,
                "image/jpeg",
                (3_200, 160),
                (1_600, 80),
            ),
            (
                image::ImageFormat::Gif,
                "image/gif",
                (2_400, 29),
                (1_600, 19),
            ),
        ] {
            let bytes = encoded(width, height, format);
            let image = attached(media_type, &bytes);
            assert_eq!(image.pixels(), Some(fitted), "{media_type}");
            let sent = if format == image::ImageFormat::Jpeg {
                "image/jpeg"
            } else {
                "image/png"
            };
            assert_eq!(image.media_type(), sent);
            let (_, again, pixels) = super::fitted(media_type, &bytes).expect("scaled down");
            let read = image::load_from_memory(&again).expect("it decodes");
            assert_eq!((read.width(), read.height()), pixels);
            assert_eq!(image.base64(), crate::drive::serve::base64(&again));
        }
        let fits = encoded(1_000, 800, image::ImageFormat::Png);
        let image = attached("image/png", &fits);
        assert_eq!(
            (image.pixels(), image.base64()),
            (
                Some((1_000, 800)),
                crate::drive::serve::base64(&fits).as_str()
            )
        );
        let header = png(2_400, 2_950);
        let image = attached("image/png", &header);
        assert_eq!(
            (image.pixels(), image.base64()),
            (
                Some((2_400, 2_950)),
                crate::drive::serve::base64(&header).as_str()
            )
        );
    }

    /// A JPEG's size from its start-of-frame, past the segments before it;
    /// a GIF's from its screen descriptor.
    #[test]
    fn a_jpeg_and_a_gif_are_sized_from_their_headers() {
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10];
        jpeg.extend_from_slice(&[0; 14]);
        jpeg.extend_from_slice(&[0xFF, 0xC0, 0x00, 0x11, 0x08]);
        jpeg.extend_from_slice(&1_080_u16.to_be_bytes());
        jpeg.extend_from_slice(&1_920_u16.to_be_bytes());
        jpeg.extend_from_slice(&[3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
        assert_eq!(attached("image/jpeg", &jpeg).pixels(), Some((1_920, 1_080)));
        let mut gif = b"GIF89a".to_vec();
        gif.extend_from_slice(&640_u16.to_le_bytes());
        gif.extend_from_slice(&480_u16.to_le_bytes());
        assert_eq!(attached("image/gif", &gif).pixels(), Some((640, 480)));
    }

    #[test]
    fn the_shapes_vocabularies_are_the_words_the_wire_carries() {
        assert_eq!(
            Role::ALL.iter().map(|role| role.tag()).collect::<Vec<_>>(),
            ["system", "user", "assistant", "tool"]
        );
        assert_eq!(
            SamplerSetting::ALL
                .iter()
                .map(|setting| setting.tag())
                .collect::<Vec<_>>(),
            [
                "temperature",
                "top_p",
                "top_k",
                "min_p",
                "repeat_penalty",
                "seed",
            ]
        );
    }

    #[test]
    fn a_spelling_the_record_cannot_read_back_is_not_a_pin() {
        assert!(
            SamplerCard::empty()
                .with_decimal(SamplerSetting::Temperature, "7e-1")
                .is_none(),
            "an exponent has no spelling in a record, so it cannot be part of a regime"
        );
        assert!(
            SamplerCard::empty()
                .with_decimal(SamplerSetting::Temperature, "01.5")
                .is_none(),
            "one spelling per value"
        );
        assert!(
            SamplerCard::empty()
                .with_decimal(SamplerSetting::Temperature, "0.6")
                .is_some()
        );
    }

    #[test]
    fn stripping_a_pin_leaves_the_card_that_was_already_sent_alone() {
        let sent = SamplerCard::empty()
            .with_decimal(SamplerSetting::Temperature, "0.6")
            .expect("a decimal")
            .with(SamplerSetting::TopK, Pin::Integer(40));
        let retried = sent.without(SamplerSetting::TopK);

        assert_eq!(retried.len(), 1);
        assert!(retried.get(SamplerSetting::TopK).is_none());
        assert_eq!(
            sent.len(),
            2,
            "the request that was already sent still happened"
        );
    }

    /// The meditation's claim, now asked of the bytes that actually go out.
    ///
    /// This test used to call `RequestShape::prefix()`, a second rendering of
    /// the head that nothing sent. #79 removed it and pointed the same
    /// question at [`crate::client::wire::head`], which is hashed into the
    /// record -- so what is asserted byte-identical between two turns is what
    /// the server's cache is actually keyed on.
    #[test]
    fn the_head_is_every_message_but_the_last_and_does_not_move_when_the_last_does() {
        use crate::client::wire;

        let base = RequestShape {
            model: "a-model".to_owned(),
            cache_prefix: None,
            tools: Vec::new(),
            messages: vec![
                Message::new(Role::System, "the regimen"),
                Message::new(Role::User, "turn one"),
            ],
            sampler: SamplerCard::empty(),
            limits: Limits {
                attempt: Duration::from_secs(1),
                call: Duration::from_secs(1),
                max_output_tokens: 16,
                retries: 0,
                context_window: None,
                idle: None,
            },
            grammar: None,
            template_kwargs: std::collections::BTreeMap::new(),
        };
        let next_turn = RequestShape {
            messages: vec![
                Message::new(Role::System, "the regimen"),
                Message::new(Role::User, "turn two, which is longer"),
            ],
            ..base.clone()
        };

        assert_eq!(
            wire::head(&base),
            wire::head(&next_turn),
            "the prefill the two share is byte-identical, which is the whole seam claim"
        );
        assert!(wire::head(&base).contains("the regimen"));
        assert!(
            !wire::head(&base).contains("turn one"),
            "the turn itself is not part of the head it is appended to"
        );
    }

    // -----------------------------------------------------------------------
    // attach (#372, the loop half)
    // -----------------------------------------------------------------------

    fn recorded(bytes: &[u8]) -> crate::formats::log::RecordedFile {
        let sha256 = crate::digest::sha256_hex(bytes);
        crate::formats::log::RecordedFile {
            path: format!("files/{sha256}"),
            sha256,
            media_type: "image/png".to_owned(),
            bytes: bytes.len() as u64,
        }
    }

    #[test]
    fn attach_adds_one_image_per_call_in_order_and_leaves_the_words_alone() {
        let first = b"\x89PNG\r\n\x1a\nfirst";
        let second = b"\x89PNG\r\n\x1a\nsecond";
        let message = super::attach(Message::new(Role::User, "look"), &recorded(first), first)
            .and_then(|message| super::attach(message, &recorded(second), second))
            .expect("the bytes are the files'");
        assert_eq!(message.content, "look");
        assert_eq!(
            message
                .images
                .iter()
                .map(super::Image::data_uri)
                .collect::<Vec<_>>(),
            [
                "data:image/png;base64,iVBORw0KGgpmaXJzdA==",
                "data:image/png;base64,iVBORw0KGgpzZWNvbmQ=",
            ]
        );
        assert!(Message::new(Role::User, "look").images.is_empty());
    }

    #[test]
    fn attach_refuses_bytes_that_hash_to_another_digest_and_says_both() {
        let logged = b"\x89PNG\r\n\x1a\nlogged";
        let sent = b"\x89PNG\r\n\x1a\nswap!!";
        assert_eq!(logged.len(), sent.len(), "only the digest differs");
        let refused = super::attach(Message::new(Role::User, "look"), &recorded(logged), sent)
            .expect_err("other bytes are refused");
        let want = crate::digest::sha256_hex(logged);
        let got = crate::digest::sha256_hex(sent);
        assert_eq!(
            refused,
            super::Mismatch::Digest {
                want: want.clone(),
                got: got.clone()
            }
        );
        assert_eq!(
            refused.to_string(),
            format!("the bytes hash to {got}, not the logged {want}")
        );
    }

    #[test]
    fn attach_refuses_bytes_of_another_length_and_says_both() {
        let bytes = b"\x89PNG\r\n\x1a\n";
        let mut file = recorded(bytes);
        file.bytes = 9;
        let refused = super::attach(Message::new(Role::User, "look"), &file, bytes)
            .expect_err("a length other than the logged one is refused");
        assert_eq!(refused, super::Mismatch::Length { want: 9, got: 8 });
        assert_eq!(
            refused.to_string(),
            "the bytes are 8 long, not the logged 9"
        );
    }
}
