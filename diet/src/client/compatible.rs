//! A chat-completions server nobody registered: what its requests carry,
//! learned from its own refusals, and those refusals as sentences.
//!
//! A registered substrate's entry says how its server is spoken to. The
//! operator's own server has no such entry ([`crate::drive::own_server`]),
//! and the servers that call themselves OpenAI-compatible differ in the
//! optional fields they take. Each field this crate sends beyond the model,
//! the messages and the tools, and what was found of it at its source:
//!
//! * **`return_progress`** is llama.cpp's own. vLLM ignores a field it does
//!   not know (`vllm/entrypoints/openai/engine/protocol.py`,
//!   `extra="allow"`), and a server that refuses one answers 400 or 422. It
//!   is never sent.
//! * **`stream_options`** is how a server is asked for the token counts of a
//!   streamed answer. Pi (`packages/ai/src/api/openai-completions.ts:834` at
//!   `42a3497d`) and `OpenCode` 2 (`packages/llm/src/protocols/openai-chat.ts:360`
//!   at `055d95bb`) both send it, and Pi has a switch for a provider that
//!   refuses it. It is sent until this server refuses it.
//! * **The output cap** is `max_tokens`, which "some OpenAI-compatible
//!   providers only accept" (Pi, the same file, line 844). `OpenAI`'s own
//!   newer models take only `max_completion_tokens`. The first is sent. A
//!   server whose refusal names the second is sent that. One that refuses
//!   the cap in any other words is sent none, and caps the answer itself.
//! * **A message's texts** go as one string, and as parts only beside an
//!   image, since some servers take no parts.
//! * **Thinking sent back** goes in the field it came in, as Pi sends it
//!   (line 1343): `reasoning_content` or `reasoning`. A server that refuses
//!   it there is sent none. One that refuses an answer without the field is
//!   sent it with every answer, empty where a step had no thinking, as Pi
//!   sends it to `DeepSeek` (line 1387).
//! * **Images** go as `image_url` parts. A model that reads none refuses the
//!   request, and every later one that carries the image, so a server that
//!   refuses one is sent words in its place ([`UNSEEN`]), as `OpenCode` 2
//!   does for a model that it knows takes none
//!   (`packages/opencode/src/provider/transform.ts:439`). A server can also
//!   refuse one image alone, which is too large for it or one too many. So the
//!   next image is tried again, and only the refused ones stay out. The session is
//!   told of each refusal, since the person who sent the image has to know.
//! * **The level of effort** goes only when somebody names one, and then in two
//!   fields, because no single one is read everywhere. The model's chat
//!   template reads `chat_template_kwargs.reasoning_effort`, on vLLM, on
//!   `TabbyAPI` (`endpoints/OAI/utils/chat_completion.py:476` at `be74bf0`)
//!   and on llama.cpp, which reads no other
//!   (`tools/server/server-common.cpp:1072` at `4fc4ec554`). Hosted servers
//!   and Ollama (`openai/openai.go:587`) read `reasoning_effort` at the top of
//!   the request, and so do Pi's (line 971) and `OpenCode` 2's requests to a
//!   server that they do not know (`packages/ai/src/protocols/openai-chat.ts:801`
//!   at `v2.0.32`). vLLM reads that one too, and then turns on the thinking of
//!   a model whose template has it off (`ChatCompletionRequest.build_chat_params`,
//!   `vllm/entrypoints/openai/chat_completion/protocol.py`). A server that
//!   refuses `chat_template_kwargs` is sent the other alone. One that refuses
//!   the field at the top is sent the template's argument alone, for that level:
//!   vLLM takes there only the levels that it knows itself, and a template can
//!   know another. One that refuses the level is sent the one that the session
//!   had before ([`Compatible::instead_of`]).
//!
//! A refusal is read for the name of a field that was sent, never for what
//! it means: the server's own complaint, as [`super::Client`]'s retry reads
//! it. What is learned holds for the session, the forks included, and for the
//! model that was asked: one gateway serves models that take different fields.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde_json::Value;

use super::shape::{EFFORT, Image, Message, REASONING_CONTENT, RequestShape, Role};
use super::stream::{Ended, Rejection};

/// Under which name the output cap goes, if any.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Cap {
    #[default]
    MaxTokens,
    MaxCompletionTokens,
    /// The server caps the answer itself.
    Unsent,
}

/// How an earlier answer's thinking goes back.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum ThinkingBack {
    /// In its field, where the answer had some.
    #[default]
    AsItCame,
    /// The same, and the field empty where it had none.
    WithEach,
    /// Not at all.
    Never,
}

/// What one server has been seen to take, as its requests are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Takes {
    cap: Cap,
    /// Whether it is asked for its token counts (`stream_options`).
    pub usage: bool,
    /// The field its thinking came in, once some has.
    thinks_in: Option<&'static str>,
    /// How thinking goes back.
    thinking_back: ThinkingBack,
    /// Whether it is sent arguments for its chat template
    /// (`chat_template_kwargs`).
    pub template: bool,
}

/// The level of effort that a request asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Level<'a> {
    /// It, in the server's own words.
    pub name: &'a str,
    /// Whether it goes at the top of the request, and not only to the chat
    /// template.
    pub at_the_top: bool,
}

/// What a server nobody registered is sent: the fields it takes, the level of
/// effort it is asked at, and the images that go as words, each by its
/// [`Image::id`].
pub type Fields<'a> = (Takes, Option<Level<'a>>, &'a BTreeSet<u64>);

/// What the refusal of a request is about, and goes again without.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// A field that it carried.
    Field,
    /// Images that it carried.
    Images,
    /// The level of effort that it asked for, in every field that held it.
    Level,
}

/// What stands in the place of an image that the server refused: the model is
/// told that something was there. A step that a rebuild keeps collapsed holds it
/// too, so the logs of v60 and later rebuild with these words.
pub const UNSEEN: &str = "(An image was here. The model server refused it, so it was left out.)";

/// `message` with [`UNSEEN`] in the place of each image, before its words: as the
/// wire writes one whose images were refused.
#[must_use]
pub fn without_images(message: &Message) -> Message {
    let texts: Vec<&str> = message
        .images
        .iter()
        .map(|_| UNSEEN)
        .chain([message.content.as_str()])
        .filter(|text| !text.is_empty())
        .collect();
    Message {
        content: texts.join("\n\n"),
        images: Vec::new(),
        ..message.clone()
    }
}

impl Default for Takes {
    fn default() -> Self {
        Self {
            cap: Cap::default(),
            usage: true,
            thinks_in: None,
            thinking_back: ThinkingBack::default(),
            template: true,
        }
    }
}

impl Takes {
    /// The field the output cap goes in, or none.
    #[must_use]
    pub fn cap_field(&self) -> Option<&'static str> {
        match self.cap {
            Cap::MaxTokens => Some("max_tokens"),
            Cap::MaxCompletionTokens => Some("max_completion_tokens"),
            Cap::Unsent => None,
        }
    }

    /// The field an earlier answer's thinking goes back in, or none: the one
    /// that most servers take, until this one has sent some.
    #[must_use]
    pub fn thinking_field(&self) -> Option<&'static str> {
        (self.thinking_back != ThinkingBack::Never)
            .then(|| self.thinks_in.unwrap_or(REASONING_CONTENT))
    }

    /// Whether that field goes with every earlier answer, empty where it had
    /// no thinking.
    #[must_use]
    pub fn thinking_with_each(&self) -> bool {
        self.thinking_back == ThinkingBack::WithEach
    }

    /// These, with no output cap.
    #[must_use]
    pub fn uncapped(self) -> Self {
        Self {
            cap: Cap::Unsent,
            ..self
        }
    }

    /// These, less the one field that `complaint` names of those they send:
    /// `None` when it names none, and the refusal is about something else. The
    /// request asked for `level`, and held arguments for the chat template
    /// where it had `arguments`.
    fn less(self, complaint: &str, (level, arguments): (Option<&str>, bool)) -> Option<Self> {
        let names = |field: &str| complaint.contains(field);
        // First: what it repeats of the field may name the level inside it.
        if self.template && arguments && names("chat_template_kwargs") {
            return Some(Self {
                template: false,
                ..self
            });
        }
        if self.usage && names("stream_options") {
            return Some(Self {
                usage: false,
                ..self
            });
        }
        // A server may say what is too large without the field's name:
        // "The maximum tokens you requested exceeds the model limit of 8192".
        let of_the_cap = |field: &str| {
            let complaint = complaint.to_lowercase();
            names(field)
                || ["maximum tokens", "max tokens", "output tokens"]
                    .iter()
                    .any(|said| complaint.contains(said))
        };
        if self.cap_field().is_some_and(of_the_cap) {
            // A refusal of `max_tokens` that names the other is asking for
            // it; anything else is about the number, or the cap itself.
            let cap = match self.cap {
                Cap::MaxTokens if names("max_completion_tokens") => Cap::MaxCompletionTokens,
                _ => Cap::Unsent,
            };
            return Some(Self { cap, ..self });
        }
        // The name of the level's field begins with vLLM's for thinking,
        // `reasoning`, so one about the level names both.
        let of_the_thinking = |field: &str| {
            names(field)
                && level.is_none_or(|level| {
                    let wrong = wrong_with(complaint);
                    !of_the_level(wrong, level)
                        || (names_apart(wrong, field) && !names_level(wrong, level))
                })
        };
        if self.thinking_field().is_some_and(of_the_thinking) {
            // `DeepSeek`: "reasoning_content is missing in assistant tool call
            // message", and "must be passed back to the API".
            let complaint = complaint.to_lowercase();
            let missed = ["missing", "must be passed"]
                .iter()
                .any(|said| complaint.contains(said));
            let thinking_back = if missed && !self.thinking_with_each() {
                ThinkingBack::WithEach
            } else {
                ThinkingBack::Never
            };
            return Some(Self {
                thinking_back,
                ..self
            });
        }
        None
    }
}

/// Whether the refusal `status`, `complaint` is of an image: `image_url`, "image
/// input is not supported" (llama.cpp), "At most 0 image(s) may be provided"
/// (vLLM), "not a multimodal model". One is refused with a 404 (`OpenRouter`,
/// which finds no endpoint for it) or a 500 (llama.cpp) too.
fn of_an_image(status: u16, complaint: &str) -> bool {
    let complaint = complaint.to_lowercase();
    matches!(status, 400 | 404 | 415 | 422 | 500)
        && (complaint.contains("image") || complaint.contains("multimodal"))
}

/// The images in `messages`, each by its [`Image::id`].
fn images_in(messages: &[Message]) -> BTreeSet<u64> {
    let images = messages.iter().flat_map(|message| &message.images);
    images.map(Image::id).collect()
}

/// The images of `shape` that came since the model's last message: no answer has
/// followed them yet.
#[must_use]
pub fn new_images(shape: &RequestShape) -> BTreeSet<u64> {
    let said = |message: &Message| message.role == Role::Assistant;
    let since = shape.messages.iter().rposition(said);
    images_in(&shape.messages[since.map_or(0, |at| at + 1)..])
}

/// One server, and what each model of it has been seen to take: shared by
/// every clone of the transport, so what the trunk learned no fork learns
/// again.
#[derive(Debug, Default)]
pub struct Compatible {
    seen: Mutex<Seen>,
}

/// What a server's answers have shown so far.
#[derive(Debug, Default)]
struct Seen {
    /// What a request to each model carries, by its name: the defaults for one
    /// that is not here yet.
    takes: BTreeMap<String, Takes>,
    /// The field that thinking came in last, whichever model's it was: where
    /// an earlier model's goes back to one that has not thought yet.
    thinks_in: Option<&'static str>,
    /// The level of effort that the session began at, then the one that a
    /// request was last answered at, whichever model's it was: none is the
    /// server's own.
    level: Option<String>,
    /// Each model, with a level that it takes from its chat template alone: the
    /// server refused it at the top of the request.
    from_the_template: BTreeSet<(String, String)>,
    /// The images that each model refused, by its name.
    images: BTreeMap<String, BTreeSet<u64>>,
}

impl Seen {
    fn takes(&self, model: &str) -> Takes {
        let takes = self.takes.get(model).copied().unwrap_or_default();
        Takes {
            thinks_in: takes.thinks_in.or(self.thinks_in),
            ..takes
        }
    }
}

/// What `complaint` says is wrong. After it, vLLM repeats the request that it
/// is wrong with, as `'input'`: what stands in there is not complained of.
fn wrong_with(complaint: &str) -> &str {
    complaint.split("'input'").next().unwrap_or(complaint)
}

/// `text` in one spelling: `reasoning_effort`, `reasoning.effort`,
/// `reasoningEffort` (xAI) and "reasoning effort" (chat templates) are one name.
fn spelled(text: &str) -> String {
    text.to_lowercase().replace(['_', '.', ' '], "")
}

/// The levels that are words of other refusals too, such as "`max_tokens` is
/// too low".
const COMMON: &[&str] = &["none", "minimal", "low", "medium", "high", "max"];

/// Whether `complaint` names the level itself: in quotes, as in Ollama's
/// "invalid reasoning value: 'high'", or, where it is no common word, as a word.
fn names_level(complaint: &str, level: &str) -> bool {
    let (complaint, level) = (complaint.to_lowercase(), level.to_lowercase());
    let common = COMMON.contains(&level.as_str());
    complaint.match_indices(&level).any(|(at, _)| {
        let before = complaint[..at].chars().next_back();
        let after = complaint[at + level.len()..].chars().next();
        let quote = |beside: Option<char>| matches!(beside, Some('\'' | '"' | '`'));
        let part = |beside: Option<char>| beside.is_some_and(char::is_alphanumeric);
        (quote(before) && quote(after)) || !(common || part(before) || part(after))
    })
}

/// Whether `complaint` is about the level of effort `level`.
fn of_the_level(complaint: &str, level: &str) -> bool {
    spelled(complaint).contains(&spelled(EFFORT)) || names_level(complaint, level)
}

/// Whether `complaint` names the field `field` of a message, and not only the
/// level's, which begins as vLLM's for thinking does. That one, `reasoning`, is
/// a word of other sentences too, so it counts after a dot or a quote.
fn names_apart(complaint: &str, field: &str) -> bool {
    complaint.match_indices(field).any(|(at, _)| {
        let before = complaint[..at].chars().next_back();
        let after = spelled(&complaint[at + field.len()..]);
        matches!(before, Some('.' | '\'' | '"' | '`')) && !after.starts_with("effort")
    })
}

impl Compatible {
    fn seen(&self) -> MutexGuard<'_, Seen> {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What a request to `model` carries now.
    #[must_use]
    pub fn takes(&self, model: &str) -> Takes {
        self.seen().takes(model)
    }

    /// The thinking of `model` came in `field`, where it goes back.
    pub fn thinks_in(&self, model: &str, field: &'static str) {
        let mut seen = self.seen();
        seen.thinks_in = Some(field);
        let mut takes = seen.takes(model);
        takes.thinks_in = Some(field);
        seen.takes.insert(model.to_owned(), takes);
    }

    /// `name`, as a request to `model` asks for that level: at the top too,
    /// unless the server refused it there and the chat template takes it.
    #[must_use]
    pub fn level<'a>(&self, model: &str, name: &'a str) -> Level<'a> {
        let (seen, named) = (self.seen(), (model.to_owned(), name.to_owned()));
        let from_the_template =
            seen.takes(model).template && seen.from_the_template.contains(&named);
        Level {
            name,
            at_the_top: !from_the_template,
        }
    }

    /// The images that go to `model` as words: the ones that it refused, but for
    /// those that are `tried` again.
    #[must_use]
    pub fn left_out(&self, model: &str, tried: &BTreeSet<u64>) -> BTreeSet<u64> {
        let seen = self.seen();
        let refused = seen.images.get(model).into_iter().flatten();
        refused.filter(|id| !tried.contains(id)).copied().collect()
    }

    /// What the refusal `status`, `body` of `shape`'s request is about, of what
    /// it carried: `sent`, and `level`, when it asked for one, with the images that
    /// were `left_out`. An optional field that it names is left out from here on:
    /// the same request, sent again, is another request, and that is so too when
    /// another lane's call learned as much meanwhile. Of the images, the
    /// [`new_images`] are left out first, since the model may have taken the others.
    /// `None` when it is about something else.
    pub fn learned(
        &self,
        shape: &RequestShape,
        (status, body): (u16, &str),
        (sent, level, left_out): Fields<'_>,
    ) -> Option<Refused> {
        if overflowed(status, body) {
            return None;
        }
        let complaint = complaint(body);
        let more = shape.template_kwargs.keys().any(|key| key != EFFORT);
        let asked = (level.map(|level| level.name), more || level.is_some());
        let less = sent.less(&complaint, asked);
        let mut seen = self.seen();
        if let Some(less) = less.filter(|_| matches!(status, 400 | 422)) {
            if seen.takes(&shape.model) == sent {
                seen.takes.insert(shape.model.clone(), less);
            }
            return Some(Refused::Field);
        }
        // One that carries no image is refused for something else, whatever word
        // the refusal holds.
        if of_an_image(status, &complaint) {
            let carried = |ids: BTreeSet<u64>| &ids - left_out;
            let mut refused = carried(new_images(shape));
            if refused.is_empty() {
                refused = carried(images_in(&shape.messages));
            }
            if !refused.is_empty() {
                let images = seen.images.entry(shape.model.clone()).or_default();
                images.extend(refused);
                return Some(Refused::Images);
            }
        }
        // llama.cpp answers 500 where its template raises.
        let (level, wrong) = (level?, wrong_with(&complaint));
        if !matches!(status, 400 | 422 | 500) || !of_the_level(wrong, level.name) {
            return None;
        }
        // The field, by its own name: the chat template may take the level yet.
        if wrong.contains(EFFORT) && level.at_the_top && sent.template {
            let level = (shape.model.clone(), level.name.to_owned());
            seen.from_the_template.insert(level);
            return Some(Refused::Field);
        }
        Some(Refused::Level)
    }

    /// The session has this level of effort: it began at it, or a request was
    /// answered at it.
    pub fn has_level(&self, level: Option<&str>) {
        self.seen().level = level.map(str::to_owned);
    }

    /// The level that a request goes again at where the server refused `level`:
    /// the one that the session had, or none, the server's own, where that is
    /// the one refused.
    #[must_use]
    pub fn instead_of(&self, level: &str) -> Option<String> {
        self.seen().level.clone().filter(|had| had != level)
    }

    /// `ended`, a refusal's body made the sentence the log and the surface
    /// show, and its kind read where the server typed none. `retry_after` is
    /// the wait it asked for, in seconds.
    #[must_use]
    pub fn said(ended: Ended, retry_after: Option<u64>, asked: Asked<'_>) -> Ended {
        match ended {
            Ended::Rejected {
                status,
                body,
                class,
            } if status != 0 => Ended::Rejected {
                class: class
                    .or_else(|| overflowed(status, &body).then_some(Rejection::ContextOverflow)),
                body: refusal((status, &body), retry_after, asked),
                status,
            },
            ended => ended,
        }
    }
}

/// What a refused request was, as its sentence names it.
#[derive(Debug, Clone, Copy)]
pub struct Asked<'a> {
    /// The model it asked for.
    pub model: &'a str,
    /// Whether it was sent with a key.
    pub keyed: bool,
    /// The context window it was sized to, in tokens, when one is known.
    pub window: Option<u64>,
}

/// Whether `ended` is a refusal of a prompt, or of a prompt and its output
/// cap, as longer than the server's context.
#[must_use]
pub fn overflows(ended: &Ended) -> bool {
    match ended {
        Ended::Rejected {
            status,
            body,
            class,
        } => *class == Some(Rejection::ContextOverflow) || overflowed(*status, body),
        _ => false,
    }
}

/// How a server says that the prompt is longer than it takes, where it types
/// no kind this client names: each phrase a server's own, as Pi lists them
/// (`packages/ai/src/utils/overflow.ts` at `42a3497d`), lower case.
const OVERFLOWS: &[&str] = &[
    // OpenAI's code, and what gateways repeat of it.
    "context_length_exceeded",
    // vLLM, OpenRouter, DeepSeek; a litellm gateway.
    "maximum context length",
    // OpenAI.
    "exceeds the context window",
    // Z.ai, in its two spellings.
    "prompt exceeds max length",
    "prompt too long",
    "prompt is too long",
    // llama.cpp, LM Studio.
    "exceeds the available context size",
    "greater than the context length",
    // Amazon Bedrock.
    "input is too long for requested model",
    // Together, Groq, xAI, Google, Kimi.
    "longer than the model's context length",
    "reduce the length of the messages",
    "maximum prompt length is",
    "exceeds the maximum number of tokens",
    "exceeded model token limit",
];

/// Whether a refusal says that the prompt overflowed the server's context.
/// A cost of reading words: one that quotes such a phrase about something
/// else costs the session one rebuild of its context.
fn overflowed(status: u16, body: &str) -> bool {
    let body = body.to_lowercase();
    matches!(status, 200 | 400 | 413 | 422) && OVERFLOWS.iter().any(|said| body.contains(said))
        // vLLM says the same words of an output cap that does not fit beside
        // a prompt that does: `max_tokens` is what it objects to.
        && !body.contains("is too large")
}

/// The context window that a server names as it refuses a prompt, in tokens:
/// the number beside the words that each uses, in `words`, lower case.
fn named_window(words: &str) -> Option<u64> {
    let number = |text: &str| {
        let digits: String = text
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == ',')
            .filter(char::is_ascii_digit)
            .collect();
        digits.parse().ok()
    };
    [
        // vLLM, OpenAI, OpenRouter, DeepSeek.
        "maximum context length is ",
        // llama.cpp, then TabbyAPI.
        "available context size (",
        "available context size of ",
    ]
    .iter()
    .find_map(|before| number(words.split_once(before)?.1))
    .or_else(|| {
        // Mistral: "too large for model with 32768 maximum context length".
        let (before, _) = words.split_once(" maximum context length")?;
        number(before.rsplit(' ').next()?)
    })
}

/// How a person makes the conversation shorter themselves, by the commands of
/// the ask box. A declared meditation is refused while nothing is held, so a
/// line is kept first. It does not bring back the message that was refused
/// (#1200).
const SHORTER: &str = "keep a line of the conversation (`/pin` and the line), make room \
     (`/refill`), then send your message again";

/// The sentence for a prompt that is longer than the server takes, sized to
/// `window`. The session rebuilds its context by itself when it holds
/// something to rebuild it from, and what a person can do is said for when
/// it does not.
fn too_long(words: &str, window: Option<u64>) -> String {
    match named_window(words).filter(|named| window.is_none_or(|sized_to| *named < sized_to)) {
        Some(tokens) => format!(
            "The conversation is longer than the {tokens} tokens that the model server accepts. \
             If the session does not go on by itself, start it again with a context window of \
             {tokens} (--context-window {tokens}, or Settings… in the app). To go on in this one, \
             {SHORTER}."
        ),
        None => format!(
            "The conversation is longer than the model server accepts. If the session does not go \
             on by itself, {SHORTER}. If this comes back, start again with a smaller context window \
             (--context-window, or Settings… in the app)."
        ),
    }
}

/// What the server said was wrong: its complaint, wherever this surface's
/// servers put one, else the body as it came.
fn complaint(body: &str) -> String {
    let Ok(value) = serde_json::from_str::<Value>(body) else {
        return body.to_owned();
    };
    // A gateway's own complaint is that a server behind it had one
    // (OpenRouter's `metadata.raw`).
    if let Some(raw) = value.pointer("/error/metadata/raw").and_then(Value::as_str)
        && raw != body
    {
        return complaint(raw);
    }
    let said = [
        "/error/message",
        "/error",
        "/message",
        "/detail",
        "/errors/0/message",
    ]
    .iter()
    .find_map(|at| value.pointer(at).and_then(Value::as_str))
    .map(str::to_owned);
    // FastAPI's own refusal: a list, each with where and why.
    let listed = || {
        let each: Vec<String> = value
            .get("detail")?
            .as_array()?
            .iter()
            .filter_map(|one| {
                let why = one.get("msg")?.as_str()?;
                let at = one
                    .get("loc")
                    .and_then(Value::as_array)
                    .and_then(|loc| loc.last())
                    .and_then(Value::as_str);
                Some(at.map_or_else(|| why.to_owned(), |at| format!("{at}: {why}")))
            })
            .collect();
        (!each.is_empty()).then(|| each.join("; "))
    };
    said.or_else(listed).unwrap_or_else(|| body.to_owned())
}

/// How much of a server's own words a sentence repeats.
const REPEATED_CHARS: usize = 300;

/// The server's own words: one line of them, cut at [`REPEATED_CHARS`]. None
/// for a web page, which a proxy sent.
#[must_use]
pub fn words(body: &str) -> String {
    let said = complaint(body)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if said.starts_with('<') {
        return String::new();
    }
    match said.char_indices().nth(REPEATED_CHARS) {
        Some((at, _)) => format!("{}…", &said[..at]),
        None => said,
    }
}

/// [`words`], ready to follow a sentence.
fn repeated(body: &str) -> String {
    match words(body) {
        said if said.is_empty() => said,
        said => format!(" The server said: {said}"),
    }
}

/// A refused chat request as a person reads it: what happened, the next
/// step, then the server's own words.
#[must_use]
pub fn refusal(
    (status, body): (u16, &str),
    retry_after: Option<u64>,
    Asked {
        model,
        keyed,
        window,
    }: Asked<'_>,
) -> String {
    let words = complaint(body).to_lowercase();
    let sentence = if overflowed(status, body) {
        too_long(&words, window)
    } else {
        match status {
            401 => refused_key(status, keyed),
            // An unknown model, by the names servers type it, or a path
            // that is no chat endpoint.
            404 | 400 if words.contains("model") && names_no_model(&words) => format!(
                "The model server does not serve `{model}`. Run `diet-drive models` with the \
                 same --endpoint, or open Settings… in the app, to see the models that it lists."
            ),
            403 => "The model server does not allow this request (HTTP 403). The key may not be \
                    allowed to use this model, or a gateway in front of the server may want a \
                    header of its own (--header-file, or `header_file` in the app's settings.json)."
                .to_owned(),
            404 => "The model server has nothing at this address (HTTP 404). Check the address \
                    (--endpoint, or Settings… in the app): one that does not end in /v1 is used \
                    as written, so it needs its /chat/completions."
                .to_owned(),
            402 => "The model server asks for payment (HTTP 402). Check the account that the key \
                    belongs to."
                .to_owned(),
            // As a gateway says it of a request's bytes. The session does not
            // rebuild its context for it, as it does for a prompt that is too
            // long: that rebuild keeps none of the conversation, and one large
            // message would be refused after it all the same.
            413 => format!(
                "The model server takes no request as large as this one (HTTP 413). If your last \
                 message is long or holds a picture, send a smaller one. If the conversation is \
                 long, {SHORTER}."
            ),
            429 => match retry_after {
                Some(seconds) => format!(
                    "The model server is limiting how fast it is asked (HTTP 429). Wait \
                     {seconds} second{}, then send the message again.",
                    if seconds == 1 { "" } else { "s" }
                ),
                None => "The model server is limiting how fast it is asked (HTTP 429). Wait a \
                         little, then send the message again."
                    .to_owned(),
            },
            200 => "The model server stopped in the middle of its answer with an error.".to_owned(),
            500.. => format!(
                "The model server failed (HTTP {status}). Send the message again, and look at \
                 the server's own log if it fails again."
            ),
            _ => format!("The model server refused the request (HTTP {status})."),
        }
    };
    format!("{sentence}{}", repeated(body))
}

/// A refused key, or none given (`keyed`), as every route of the server
/// answers it.
#[must_use]
pub fn refused_key(status: u16, keyed: bool) -> String {
    if status == 403 {
        format!(
            "The model server does not allow this (HTTP {status}), so check the key (--key-file, \
             or Settings… in the app), and whether a gateway in front of the server wants a header \
             of its own (--header-file, or `header_file` in the app's settings.json)."
        )
    } else if keyed {
        format!(
            "The model server refused the key (HTTP {status}), so check the key that you gave \
             (--key-file, or Settings… in the app) and start again."
        )
    } else {
        format!(
            "The model server asks for a key (HTTP {status}), so give one (--key-file, or \
             Settings… in the app) and start again."
        )
    }
}

/// Whether a complaint about a model says that there is none by that name:
/// vLLM's and `OpenAI`'s "does not exist", `OpenRouter`'s "is not a valid model
/// ID", Ollama's "not found", and `OpenAI`'s `model_not_found`.
fn names_no_model(words: &str) -> bool {
    [
        "does not exist",
        "not a valid model",
        "not found",
        "model_not_found",
        "unknown model",
        "no such model",
    ]
    .iter()
    .any(|said| words.contains(said))
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::super::shape::{Limits, SamplerCard};
    use super::super::stream::{Cancel, HttpStream, Piece, RetryPolicy, Streaming as _};
    use super::super::stub::{Act, PATIENCE, Stub};
    use super::super::transport::Endpoint;
    use super::super::wire;
    use super::*;
    use crate::drive::canned::hosted_error;

    /// No image was left out of a request.
    const NONE: &BTreeSet<u64> = &BTreeSet::new();

    /// One server, sent what it `takes`, refusing with `body`.
    fn after(server: &Compatible, status: u16, body: &str) -> Option<Takes> {
        let sent = (server.takes("m"), None, NONE);
        server
            .learned(&at("m", None), (status, body), sent)
            .is_some()
            .then(|| server.takes("m"))
    }

    /// `OpenAI`'s refusal of `max_tokens`, as its newer models send it.
    const WANTS_THE_OTHER_CAP: &str = "{\"error\":{\"message\":\"Unsupported parameter: \
        'max_tokens' is not supported with this model. Use 'max_completion_tokens' instead.\",\
        \"type\":\"invalid_request_error\",\"param\":\"max_tokens\",\
        \"code\":\"unsupported_parameter\"}}";

    #[test]
    fn a_refused_cap_goes_under_its_other_name_then_not_at_all() {
        let server = Compatible::default();
        assert_eq!(server.takes("m").cap_field(), Some("max_tokens"));
        let takes = after(&server, 400, WANTS_THE_OTHER_CAP).expect("it names the cap");
        assert_eq!(takes.cap_field(), Some("max_completion_tokens"));
        let takes = after(
            &server,
            400,
            "{\"error\":{\"message\":\"max_completion_tokens is too large: 64000. This model \
             supports at most 16384 completion tokens\"}}",
        )
        .expect("it names the cap again");
        assert_eq!(takes.cap_field(), None);
        assert_eq!(
            after(&server, 400, WANTS_THE_OTHER_CAP),
            None,
            "nothing is left to leave out"
        );
    }

    #[test]
    fn a_number_past_the_servers_own_cap_is_not_sent_again() {
        let server = Compatible::default();
        let takes = after(
            &server,
            400,
            "{\"error\":{\"message\":\"max_tokens is too large: 64000. This model supports at \
             most 16384 completion tokens\"}}",
        )
        .expect("it names the cap");
        assert_eq!(takes.cap_field(), None);
        assert!(takes.usage, "only the field it named is left out");
        // Bedrock's words, which name no field.
        let server = Compatible::default();
        let takes = after(
            &server,
            400,
            "{\"message\":\"The maximum tokens you requested exceeds the model limit of 8192. Try \
             again with a maximum tokens value that is lower than 8192.\"}",
        )
        .expect("it says which");
        assert_eq!(takes.cap_field(), None);
    }

    #[test]
    fn a_refused_stream_options_and_thinking_are_left_out_one_at_a_time() {
        let server = Compatible::default();
        // FastAPI's own shape, as a server that forbids extra fields answers.
        let takes = after(
            &server,
            422,
            "{\"detail\":[{\"type\":\"extra_forbidden\",\"loc\":[\"body\",\"stream_options\"],\
             \"msg\":\"Extra inputs are not permitted\"}]}",
        )
        .expect("it names the field");
        assert!(!takes.usage);
        server.thinks_in("m", "reasoning");
        assert_eq!(server.takes("m").thinking_field(), Some("reasoning"));
        let takes = after(
            &server,
            400,
            "{\"error\":{\"message\":\"property 'messages.1.reasoning' is unsupported\"}}",
        )
        .expect("it names the field");
        assert_eq!(takes.thinking_field(), None);
        assert_eq!(takes.cap_field(), Some("max_tokens"));
    }

    #[test]
    fn a_server_that_refuses_an_image_is_sent_words_in_its_place() {
        for (status, body) in [
            (
                400,
                "{\"error\":{\"message\":\"At most 0 image(s) may be provided in one prompt.\"}}",
            ),
            (
                500,
                "{\"error\":{\"message\":\"image input is not supported - hint: if this is \
                 unexpected, you may need to provide the mmproj\"}}",
            ),
            (
                404,
                "{\"error\":{\"message\":\"No endpoints found that support image input\"}}",
            ),
        ] {
            let server = Compatible::default();
            let (takes, shape) = (Takes::default(), conversation(&[1]));
            let learned =
                |left_out| server.learned(&shape, (status, body), (takes, None, left_out));
            assert_eq!(learned(NONE), Some(Refused::Images), "{body}");
            let left_out = server.left_out("my-model", NONE);
            assert_eq!(left_out, new_images(&shape), "{body}");
            assert_eq!(learned(&left_out), None, "{body}");
            // Another of the server's models may take it.
            assert_eq!(server.left_out("another-model", NONE), *NONE);
            // The same words are about something else where no image was sent.
            assert_eq!(after(&server, status, body), None, "{body}");
            assert_eq!(server.takes("m"), Takes::default());
        }
    }

    #[test]
    fn a_refusal_about_anything_else_is_not_sent_again() {
        let server = Compatible::default();
        for (status, body) in [
            (401, "{\"error\":\"Unauthorized\"}"),
            (400, "{\"error\":{\"message\":\"tools are not supported\"}}"),
            // A rate limit that names a field is still a rate limit.
            (429, WANTS_THE_OTHER_CAP),
            // The prompt is what does not fit, whatever else it names.
            (
                400,
                "{\"error\":{\"message\":\"This model's maximum context length is 8192 tokens. \
                 However, your request has 9000 input tokens. Please reduce max_tokens.\"}}",
            ),
        ] {
            assert_eq!(after(&server, status, body), None, "{body}");
        }
        assert_eq!(server.takes("m"), Takes::default());
    }

    #[test]
    fn a_call_refused_after_another_learned_is_sent_again_and_learns_nothing_twice() {
        let server = Compatible::default();
        let sent = server.takes("m");
        for _ in 0..2 {
            let learned = server.learned(
                &at("m", None),
                (400, WANTS_THE_OTHER_CAP),
                (sent, None, NONE),
            );
            assert_eq!(learned, Some(Refused::Field));
        }
        assert_eq!(
            server.takes("m").cap_field(),
            Some("max_completion_tokens"),
            "the second refusal is of the first body, not of what is sent now"
        );
    }

    /// A request with one ask, and a picture beside it when `pictured`.
    fn asking(pictured: bool) -> RequestShape {
        let mut ask = Message::new(Role::User, "hi");
        if pictured {
            ask.images.push(Image::carried(
                "image/png".to_owned(),
                "AAAA".to_owned(),
                Some((1, 1)),
            ));
        }
        RequestShape {
            model: "my-model".to_owned(),
            cache_prefix: None,
            messages: vec![Message::new(Role::System, "s"), ask],
            sampler: SamplerCard::empty(),
            limits: Limits {
                attempt: PATIENCE,
                call: PATIENCE,
                max_output_tokens: 64,
                retries: 0,
                context_window: None,
                idle: None,
            },
            grammar: None,
            template_kwargs: std::collections::BTreeMap::new(),
            tools: Vec::new(),
        }
    }

    /// One streamed answer whose only delta is `delta`.
    fn streamed(delta: &str) -> Act {
        Act::Answer(format!(
            "data: {{\"choices\":[{{\"index\":0,\"delta\":{delta},\"finish_reason\":null}}]}}\n\n\
             data: {{\"choices\":[{{\"index\":0,\"delta\":{{}},\"finish_reason\":\"stop\"}}]}}\n\n\
             data: [DONE]\n\n"
        ))
    }

    /// Each of `shapes` sent to a server that plays `acts`: how each call
    /// ended, the calls and resends each delivered, and every body the
    /// server was sent.
    fn sent(acts: Vec<Act>, shapes: &[RequestShape]) -> (Vec<Ended>, Vec<String>, Vec<Value>) {
        sent_under(None, acts, shapes)
    }

    /// [`sent`], in a session that begins at `level` of effort.
    fn sent_from(
        level: Option<&str>,
        acts: Vec<Act>,
        shapes: &[RequestShape],
    ) -> (Vec<Ended>, Vec<String>, Vec<Value>) {
        sent_by(|transport| transport.beginning_at(level), acts, shapes)
    }

    /// [`sent`], a 429 or 529 tried again under `policy`, when there is one.
    fn sent_under(
        policy: Option<RetryPolicy>,
        acts: Vec<Act>,
        shapes: &[RequestShape],
    ) -> (Vec<Ended>, Vec<String>, Vec<Value>) {
        let tries = |transport: HttpStream| match policy {
            Some(policy) => transport.with_retries(policy),
            None => transport,
        };
        sent_by(tries, acts, shapes)
    }

    /// [`sent`], by the transport that `made` makes of the plain one.
    fn sent_by(
        made: impl FnOnce(HttpStream) -> HttpStream,
        acts: Vec<Act>,
        shapes: &[RequestShape],
    ) -> (Vec<Ended>, Vec<String>, Vec<Value>) {
        let stub = Stub::serving(acts).expect("loopback");
        let endpoint = Endpoint::parse(&stub.url()).expect("an endpoint");
        let transport = made(HttpStream::new(endpoint).compatible());
        let mut delivered = Vec::new();
        let ended = shapes
            .iter()
            .map(|shape| {
                transport
                    .stream(
                        shape,
                        Instant::now() + PATIENCE,
                        &Cancel::new(),
                        &mut |piece| match piece {
                            Piece::ToolCall {
                                index,
                                id,
                                arguments,
                                ..
                            } => delivered.push(format!("{index} {id:?} {arguments}")),
                            Piece::Retried {
                                status,
                                level: Some(refused),
                                ..
                            } => delivered.push(format!(
                                "{status}: {} then {}: {}",
                                refused.level,
                                refused.to.unwrap_or("none"),
                                refused.said
                            )),
                            Piece::Retried {
                                images: Some(said), ..
                            } => delivered.push(format!("an image: {said}")),
                            Piece::Retried { status, .. } => delivered.push(format!("{status}")),
                            _ => {}
                        },
                    )
                    .expect("the server answered")
            })
            .collect();
        let bodies = stub
            .received()
            .iter()
            .map(|body| serde_json::from_str(body).expect("JSON"))
            .collect();
        (ended, delivered, bodies)
    }

    /// [`asking`] at `level` of effort, of `model`.
    fn at(model: &str, level: Option<&str>) -> RequestShape {
        let mut shape = asking(false);
        shape.model = model.to_owned();
        shape.at_effort(level);
        shape
    }

    /// The level in each field of each body: the chat template's argument, then
    /// the one at the top.
    fn levels(bodies: &[Value]) -> Vec<[Option<&str>; 2]> {
        let fields = [
            "/chat_template_kwargs/reasoning_effort",
            "/reasoning_effort",
        ];
        bodies
            .iter()
            .map(|body| fields.map(|field| body.pointer(field).and_then(Value::as_str)))
            .collect()
    }

    /// The level of effort goes to the model's chat template and at the top of
    /// the request, since each server reads one of the two. A hosted server that
    /// refuses the template's arguments is sent the other alone from there on.
    /// With no level, neither is sent.
    #[test]
    fn a_level_of_effort_goes_in_both_fields_that_servers_read_it_in() {
        let refused = "{\"error\":{\"message\":\"Unrecognized request argument supplied: \
                       chat_template_kwargs\"}}";
        let (_, delivered, bodies) = sent(
            vec![
                streamed("{\"content\":\"yes\"}"),
                streamed("{\"content\":\"yes\"}"),
                Act::Status(400, refused.to_owned()),
                streamed("{\"content\":\"yes\"}"),
                streamed("{\"content\":\"yes\"}"),
            ],
            &[
                at("m", None),
                at("m", Some("low")),
                at("hosted", Some("low")),
                at("hosted", Some("high")),
            ],
        );
        assert_eq!(delivered, ["400"]);
        assert_eq!(
            levels(&bodies),
            [
                [None, None],
                [Some("low"), Some("low")],
                [Some("low"), Some("low")],
                [None, Some("low")],
                [None, Some("high")],
            ]
        );
        assert!(
            bodies[0].get("chat_template_kwargs").is_none(),
            "{}",
            bodies[0]
        );
        assert!(
            bodies[3].get("chat_template_kwargs").is_none(),
            "{}",
            bodies[3]
        );
    }

    /// A chat template's refusal of a level that it does not know, as Qwen's
    /// writes it.
    const UNKNOWN_LEVEL: &str = "{\"error\":{\"message\":\"Unexpected reasoning effort high. \
        Supported types are xhigh (default), medium, and low.\"}}";

    /// A refused level costs one request: it goes again at the level that a
    /// request was last answered at. A model that refuses that one too is asked
    /// at its server's own default.
    #[test]
    fn a_refused_level_goes_again_at_the_one_that_was_answered_last() {
        let yes = || streamed("{\"content\":\"yes\"}");
        let no = || Act::Status(400, UNKNOWN_LEVEL.to_owned());
        // Its thinking comes in `reasoning`, a word that the refusal holds.
        let thinks = || streamed("{\"reasoning\":\"hm\"}");
        let (ended, delivered, bodies) = sent(
            vec![thinks(), no(), thinks(), no(), no(), yes(), no(), yes()],
            &[
                at("m", Some("low")),
                at("m", Some("high")),
                at("another", Some("high")),
                at("m", Some("hihg")),
            ],
        );
        assert!(
            ended
                .iter()
                .all(|ended| matches!(ended, Ended::Finished { .. })),
            "{ended:?}"
        );
        let said = "Unexpected reasoning effort high. Supported types are xhigh (default), \
                    medium, and low.";
        assert_eq!(
            delivered,
            [
                format!("400: high then low: {said}"),
                format!("400: high then low: {said}"),
                format!("400: low then none: {said}"),
                format!("400: hihg then none: {said}"),
            ]
        );
        let sent: Vec<Option<&str>> = levels(&bodies).into_iter().map(|[_, top]| top).collect();
        assert_eq!(
            sent,
            [
                Some("low"),
                Some("high"),
                Some("low"),
                Some("high"),
                Some("low"),
                None,
                Some("hihg"),
                None,
            ]
        );
        // Before any request was answered, it is the one that the session began
        // at.
        let (_, delivered, _) = sent_from(Some("low"), vec![no(), yes()], &[at("m", Some("high"))]);
        assert_eq!(delivered, [format!("400: high then low: {said}")]);
    }

    /// What a refusal of a request that asked for `level` is about, `status` and
    /// the server's `words` said, where the server was sent it in both fields.
    fn about(level: &str, status: u16, words: &str) -> Option<Refused> {
        let server = Compatible::default();
        let body = serde_json::json!({"error": {"message": words}}).to_string();
        let sent = (server.takes("m"), Some(server.level("m", level)), NONE);
        server.learned(&at("m", Some(level)), (status, &body), sent)
    }

    /// Each server's words for a level that it does not take, and for the field
    /// that holds it at the top of the request.
    #[test]
    fn a_refusal_of_a_level_is_read_from_the_words_that_servers_use() {
        for (level, status, words) in [
            // Qwen's chat template, on vLLM and on TabbyAPI. llama.cpp answers
            // 500 where a template raises.
            (
                "high",
                400,
                "Unexpected reasoning effort high. Supported types are low.",
            ),
            (
                "high",
                400,
                "TemplateError: Unexpected reasoning effort high.",
            ),
            ("high", 500, "Unexpected reasoning effort high."),
            // Ollama, xAI, OpenAI, and one that says no more than the level.
            (
                "high",
                400,
                "invalid reasoning value: 'high' (must be \"low\")",
            ),
            (
                "high",
                400,
                "Argument not supported on this model: reasoningEffort",
            ),
            (
                "low",
                400,
                "Invalid value: 'low'. Supported values are: 'high' and 'none'.",
            ),
            ("hihg", 422, "There is no level hihg."),
        ] {
            assert_eq!(about(level, status, words), Some(Refused::Level), "{words}");
        }
        for (status, words) in [
            // vLLM's type, OpenAI, Groq.
            (
                400,
                "[{'type': 'literal_error', 'loc': ('body', 'reasoning_effort'), 'msg': \"Input \
                 should be 'low', 'medium' or 'high'\", 'input': 'xhigh'}]",
            ),
            (
                400,
                "Unrecognized request argument supplied: reasoning_effort",
            ),
            (400, "`reasoning_effort` is not supported with this model"),
        ] {
            assert_eq!(
                about("xhigh", status, words),
                Some(Refused::Field),
                "{words}"
            );
        }
    }

    /// A refusal of something else costs no level, though it holds a word that a
    /// level or its field could be.
    #[test]
    fn a_refusal_of_something_else_leaves_the_level() {
        for (level, status, words) in [
            ("low", 400, "Best effort scheduling is not available."),
            ("low", 400, "The priority is too low."),
            ("high", 500, "The load of this server is too high."),
            ("max", 400, "At most a max of 20 tools can be sent."),
            ("high", 400, "messages: at least one message is required"),
            ("high", 404, "No endpoint takes reasoning_effort"),
            // vLLM repeats a request that is wrong in another way.
            (
                "low",
                400,
                "[{'type': 'value_error', 'loc': ('body',), 'msg': 'Value error, `tool_choice` \
                 needs `tools`.', 'input': {'reasoning_effort': 'low'}}]",
            ),
            (
                "low",
                400,
                "This model's maximum context length is 100 tokens. Lower reasoning_effort.",
            ),
        ] {
            assert_eq!(about(level, status, words), None, "{words}");
        }
    }

    /// A refusal of thinking that was sent back is about thinking, with a level
    /// or without one, though it names the level's field too. One of the level
    /// can speak of reasoning. And one that names the chat template's arguments
    /// is about something else where none were sent.
    #[test]
    fn a_refusal_that_names_the_levels_field_beside_another_is_about_the_other() {
        let learned = |level: Option<&str>, words: &str| {
            let server = Compatible::default();
            server.thinks_in("m", "reasoning");
            let body = serde_json::json!({"error": {"message": words}}).to_string();
            let sent = (
                server.takes("m"),
                level.map(|level| server.level("m", level)),
                NONE,
            );
            let learned = server.learned(&at("m", level), (400, &body), sent);
            let thinking = server.takes("m").thinking_field();
            (learned, thinking.is_some())
        };
        let words = "Unknown field: messages[2].reasoning. Did you mean reasoning_effort?";
        for level in [None, Some("low")] {
            let thinking = (Some(Refused::Field), false);
            assert_eq!(learned(level, words), thinking, "{level:?}");
        }
        // The word alone: with a level it can be about that.
        let words = "Reasoning effort is only for models with reasoning turned on.";
        assert_eq!(learned(Some("low"), words), (Some(Refused::Level), true));
        assert_eq!(learned(None, words), (Some(Refused::Field), false));
        let words = "{\"error\":{\"message\":\"Unknown field. Known: chat_template_kwargs.\"}}";
        assert_eq!(after(&Compatible::default(), 400, words), None);
    }

    /// vLLM takes at the top of a request only the levels that it knows itself,
    /// and hands its chat template any. A level that it refuses there goes to
    /// the template alone from then on, and any other goes in both fields. One
    /// that the template does not know either is refused.
    #[test]
    fn a_level_that_is_refused_at_the_top_goes_to_the_chat_template_alone() {
        let yes = || streamed("{\"content\":\"yes\"}");
        let no = |level: &str| {
            let words = format!(
                "[{{'type': 'literal_error', 'loc': ('body', 'reasoning_effort'), 'msg': \"Input \
                 should be 'low', 'medium' or 'high'\", 'input': '{level}'}}]"
            );
            Act::Status(
                400,
                serde_json::json!({"error": {"message": words}}).to_string(),
            )
        };
        let unknown = Act::Status(400, UNKNOWN_LEVEL.to_owned());
        let (ended, delivered, bodies) = sent(
            vec![
                no("xhigh"),
                yes(),
                yes(),
                yes(),
                no("ultra"),
                unknown,
                yes(),
            ],
            &[
                at("m", Some("xhigh")),
                at("m", Some("xhigh")),
                at("m", Some("low")),
                at("m", Some("ultra")),
            ],
        );
        assert!(
            ended
                .iter()
                .all(|ended| matches!(ended, Ended::Finished { .. })),
            "{ended:?}"
        );
        assert_eq!(delivered.len(), 3, "{delivered:?}");
        assert_eq!(delivered[..2], ["400", "400"]);
        assert!(
            delivered[2].starts_with("400: ultra then low: "),
            "{delivered:?}"
        );
        assert_eq!(
            levels(&bodies),
            [
                [Some("xhigh"), Some("xhigh")],
                [Some("xhigh"), None],
                [Some("xhigh"), None],
                [Some("low"), Some("low")],
                [Some("ultra"), Some("ultra")],
                [Some("ultra"), None],
                [Some("low"), Some("low")],
            ]
        );
        // One that refuses the template's arguments after that was sent the
        // level in no field that it takes.
        let unknown = |field: &str| {
            let words = format!("Unknown field: {field}");
            Act::Status(
                400,
                serde_json::json!({"error": {"message": words}}).to_string(),
            )
        };
        let (field, arguments) = ("reasoning_effort", "chat_template_kwargs");
        let (_, delivered, bodies) = sent(
            vec![unknown(field), unknown(arguments), unknown(field), yes()],
            &[at("m", Some("low"))],
        );
        assert_eq!(
            delivered,
            [
                "400",
                "400",
                "400: low then none: Unknown field: reasoning_effort"
            ]
        );
        assert_eq!(
            levels(&bodies),
            [
                [Some("low"), Some("low")],
                [Some("low"), None],
                [None, Some("low")],
                [None, None],
            ]
        );
    }

    /// vLLM's refusal of a prompt and its cap together.
    const TOO_LONG: &str = "{\"error\":{\"message\":\"This model's maximum context length is 100 \
        tokens. However, you requested 64 output tokens and your prompt contains 40 input \
        tokens, for a total of 104 tokens.\"}}";

    #[test]
    fn a_prompt_is_asked_with_no_cap_before_it_is_called_too_long() {
        // The prompt fits, and only its cap did not: the answer stands, and
        // the next request is capped as ever.
        let (ended, delivered, bodies) = sent(
            vec![
                Act::Status(400, TOO_LONG.to_owned()),
                streamed("{\"content\":\"yes\"}"),
                streamed("{\"content\":\"yes\"}"),
            ],
            &[asking(false), asking(false)],
        );
        assert!(
            ended
                .iter()
                .all(|ended| matches!(ended, Ended::Finished { .. })),
            "{ended:?}"
        );
        assert_eq!(delivered, ["400"]);
        let caps: Vec<bool> = bodies
            .iter()
            .map(|body| body.get("max_tokens").is_some())
            .collect();
        assert_eq!(caps, [true, false, true]);
        // Refused either way, it is the prompt that is too long.
        let (ended, _, bodies) = sent(
            vec![
                Act::Status(400, TOO_LONG.to_owned()),
                Act::Status(400, TOO_LONG.to_owned()),
            ],
            &[asking(false)],
        );
        assert!(
            matches!(
                &ended[..],
                [Ended::Rejected {
                    status: 400,
                    class: Some(Rejection::ContextOverflow),
                    ..
                }]
            ),
            "{ended:?}"
        );
        assert_eq!(bodies.len(), 2);
    }

    /// Two more tries, and no wait past a second.
    const TWICE: RetryPolicy = RetryPolicy {
        retries: 2,
        max_wait_seconds: 1,
    };

    /// A 429 that asks for a wait of `seconds`.
    fn limited(seconds: u64) -> Act {
        Act::Raw(hosted_error(429, Some(seconds)))
    }

    #[test]
    fn a_rate_limit_is_waited_out_as_the_policy_says() {
        // Refused twice, then answered: the same request three times.
        let (ended, delivered, bodies) = sent_under(
            Some(TWICE),
            vec![limited(0), limited(0), streamed("{\"content\":\"yes\"}")],
            &[asking(false)],
        );
        assert!(matches!(&ended[..], [Ended::Finished { .. }]), "{ended:?}");
        assert_eq!(delivered, ["429", "429"]);
        assert_eq!(bodies.len(), 3);
        assert!(bodies.iter().all(|body| *body == bodies[0]));
        // The tries are spent, the wait is past the cap, or there is no
        // policy: the refusal stands, as a sentence.
        for (policy, acts, tried) in [
            (Some(TWICE), vec![limited(0), limited(0), limited(0)], 2),
            (Some(TWICE), vec![limited(2)], 0),
            (None, vec![limited(0)], 0),
        ] {
            let (ended, delivered, bodies) = sent_under(policy, acts, &[asking(false)]);
            let [
                Ended::Rejected {
                    status: 429, body, ..
                },
            ] = &ended[..]
            else {
                panic!("{ended:?}");
            };
            assert!(
                body.starts_with("The model server is limiting how fast it is asked (HTTP 429)."),
                "{body}"
            );
            assert_eq!((delivered.len(), bodies.len()), (tried, tried + 1));
        }
    }

    #[test]
    fn a_rate_limit_spends_no_try_on_a_refused_field() {
        let refused = |field: &str| {
            Act::Status(
                400,
                format!("{{\"error\":{{\"message\":\"Unknown field: {field}\"}}}}"),
            )
        };
        // Two fields refused among two limits: both tries are the limits'.
        let (ended, delivered, _) = sent_under(
            Some(TWICE),
            vec![
                refused("stream_options"),
                limited(0),
                refused("max_tokens"),
                limited(0),
                streamed("{\"content\":\"yes\"}"),
            ],
            &[asking(false)],
        );
        assert!(matches!(&ended[..], [Ended::Finished { .. }]), "{ended:?}");
        assert_eq!(delivered, ["400", "429", "400", "429"]);
    }

    #[test]
    fn a_rate_limit_says_nothing_of_the_prompt() {
        // Limited while the prompt is asked with no cap: asked so again.
        let too_long = || Act::Status(400, TOO_LONG.to_owned());
        let (ended, _, bodies) = sent_under(
            Some(TWICE),
            vec![too_long(), limited(0), streamed("{\"content\":\"yes\"}")],
            &[asking(false)],
        );
        assert!(matches!(&ended[..], [Ended::Finished { .. }]), "{ended:?}");
        assert!(
            bodies[1..]
                .iter()
                .all(|body| body.get("max_tokens").is_none())
        );
        // And with no try left, it is the limit that ended it.
        let (ended, _, _) = sent_under(Some(TWICE), vec![too_long(), limited(2)], &[asking(false)]);
        assert!(
            matches!(
                &ended[..],
                [Ended::Rejected {
                    status: 429,
                    class: None,
                    ..
                }]
            ),
            "{ended:?}"
        );
    }

    #[test]
    fn a_stop_ends_the_wait_for_a_rate_limit() {
        let stub = Stub::serving(vec![limited(120)]).expect("loopback");
        let transport = HttpStream::new(Endpoint::parse(&stub.url()).expect("an endpoint"))
            .compatible()
            .with_retries(RetryPolicy {
                retries: 5,
                max_wait_seconds: 120,
            });
        let cancel = Cancel::new();
        let began = Instant::now();
        let ended = transport.stream(
            &asking(false),
            began + Duration::from_secs(240),
            &cancel,
            &mut |piece| {
                if let Piece::Retried { wait_ms, .. } = piece {
                    assert_eq!(wait_ms, 120_000);
                    let stop = cancel.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(100));
                        stop.ask();
                    });
                }
            },
        );
        assert!(matches!(ended, Ok(Ended::Cancelled)), "{ended:?}");
        assert!(began.elapsed() < PATIENCE);
        assert_eq!(stub.received().len(), 1);
    }

    /// A conversation with a message for each of `images`, all but the last
    /// answered. Each has an image, told from the others by its number, but for the
    /// ones at 0.
    fn conversation(images: &[u32]) -> RequestShape {
        let mut shape = asking(false);
        shape.messages.truncate(1);
        for n in images {
            let mut ask = Message::new(Role::User, "look");
            if *n > 0 {
                let image = Image::carried("image/png".to_owned(), format!("AAA{n}"), None);
                ask.images.push(image);
            }
            shape.messages.push(ask);
            shape.messages.push(Message::new(Role::Assistant, "yes"));
        }
        shape.messages.pop();
        shape
    }

    /// What each message of `body` that has an image went with, in order: the image,
    /// or the words in its place.
    fn went(body: &Value) -> Vec<String> {
        let messages = body["messages"].as_array().expect("messages");
        let words = |text: &str| text.starts_with(UNSEEN).then(|| "words".to_owned());
        messages
            .iter()
            .filter_map(|message| match &message["content"] {
                Value::String(text) => words(text),
                parts => Some(parts[0]["type"].as_str()?.to_owned()),
            })
            .collect()
    }

    /// `conversations` sent to a server that plays `acts`, where a text is its
    /// refusal and no text its answer: the refusals that were told, and what each
    /// image of each request went as.
    fn looks(acts: &[&str], conversations: &[&[u32]]) -> (Vec<String>, Vec<Vec<String>>) {
        let acts = acts.iter().map(|said| match *said {
            "" => streamed("{\"content\":\"yes\"}"),
            said => {
                let body = serde_json::json!({"error": {"message": said}});
                Act::Status(400, body.to_string())
            }
        });
        let shapes: Vec<RequestShape> = conversations.iter().map(|n| conversation(n)).collect();
        let (ended, told, bodies) = sent(acts.collect(), &shapes);
        let answered = |ended: &Ended| matches!(ended, Ended::Finished { .. });
        assert!(ended.iter().all(answered), "{ended:?}");
        (told, bodies.iter().map(went).collect())
    }

    /// A model's refusal of any image, and a server's of one more than it takes.
    const TAKES_NONE: &str = "my-model is not a multimodal model";
    const TOO_MANY: &str = "At most 1 image(s) may be provided in one prompt.";

    /// An image that was refused goes as words from then on, with no other refusal.
    /// The next one is tried, since the server may have refused that one alone. So is
    /// the same one again, where the person sends it again.
    #[test]
    fn an_image_a_server_refuses_is_words_from_then_on_and_the_next_is_tried() {
        let (told, went) = looks(
            &[TAKES_NONE, "", TAKES_NONE, "", "", TAKES_NONE, ""],
            &[&[1], &[1, 2], &[1, 2, 0], &[1, 2, 0, 1]],
        );
        assert_eq!(told, vec![format!("an image: {TAKES_NONE}"); 3]);
        assert_eq!(
            went,
            [
                vec!["image_url"],
                vec!["words"],
                vec!["words", "image_url"],
                vec!["words", "words"],
                vec!["words", "words"],
                vec!["image_url", "words", "image_url"],
                vec!["words", "words", "words"],
            ]
        );
    }

    /// One image too many leaves the model the ones that it has.
    #[test]
    fn a_server_that_takes_one_image_keeps_it_when_it_refuses_the_next() {
        let (told, went) = looks(&["", TOO_MANY, "", "", ""], &[&[1], &[1, 2], &[1, 2, 0]]);
        assert_eq!(told, [format!("an image: {TOO_MANY}")]);
        assert_eq!(
            went,
            [
                vec!["image_url"],
                vec!["image_url", "image_url"],
                vec!["image_url", "words"],
                vec!["image_url", "words"],
            ]
        );
    }

    /// A model that meets a whole conversation, after a change of model or in a
    /// session that goes on, may refuse the images that were there before. The new
    /// ones are left out first, and then the others.
    #[test]
    fn the_images_from_before_are_left_out_where_the_new_ones_are_not_why() {
        let (told, went) = looks(&[TAKES_NONE, TAKES_NONE, ""], &[&[1, 2]]);
        assert_eq!(told.len(), 2);
        assert_eq!(
            went,
            [
                vec!["image_url", "image_url"],
                vec!["image_url", "words"],
                vec!["words", "words"],
            ]
        );
        let (told, went) = looks(&[TAKES_NONE, "", ""], &[&[1, 0], &[1, 0, 0]]);
        assert_eq!(told.len(), 1);
        assert_eq!(went, [["image_url"], ["words"], ["words"]]);
    }

    /// The words in an image's place are the message's own, as [`without_images`]
    /// writes them. Beside an image that goes, they are a part of their own.
    #[test]
    fn a_refused_image_is_words_before_the_messages_own() {
        let mut shape = asking(true);
        let content = |shape: &RequestShape, left_out: &BTreeSet<u64>| {
            let body = wire::compatible_body(shape, (Takes::default(), None, left_out));
            let body: Value = serde_json::from_str(&body).expect("JSON");
            body["messages"][1]["content"].clone()
        };
        let refused = new_images(&shape);
        assert_eq!(content(&shape, &refused), format!("{UNSEEN}\n\nhi"));
        let words = without_images(&shape.messages[1]);
        assert_eq!(content(&shape, &refused), words.content);
        assert!(words.images.is_empty());
        let mut other = conversation(&[2]).messages.remove(1);
        shape.messages[1].images.append(&mut other.images);
        let parts = content(&shape, &refused);
        let text = |n: usize| parts[n]["text"].as_str();
        assert_eq!((text(0), text(2)), (Some(UNSEEN), Some("hi")));
        assert_eq!(parts[1]["type"], "image_url");
    }

    /// One gateway, two models: what the first refuses is sent to the second,
    /// and the first is not asked to refuse it again. The first model's
    /// thinking goes to the second in the field that the server sent it in,
    /// and a refusal of it costs one request, for that model alone.
    #[test]
    fn what_one_model_refuses_another_is_sent() {
        let refused = |field: &str| {
            Act::Status(
                400,
                format!("{{\"error\":{{\"message\":\"Unknown field: {field}\"}}}}"),
            )
        };
        let mut thought = Message::new(Role::Assistant, "one");
        thought.reasoning = Some("hm".to_owned());
        let asked = |model: &str| {
            let mut shape = asking(false);
            shape.model = model.to_owned();
            shape.messages.push(thought.clone());
            shape.messages.push(Message::new(Role::User, "go on"));
            shape
        };
        let answer = || streamed("{\"reasoning\":\"hm\",\"content\":\"yes\"}");
        let (ended, delivered, bodies) = sent(
            vec![
                refused("stream_options"),
                answer(),
                refused("reasoning"),
                answer(),
                answer(),
                answer(),
            ],
            &[
                asked("first"),
                asked("second"),
                asked("first"),
                asked("second"),
            ],
        );
        assert!(
            ended
                .iter()
                .all(|ended| matches!(ended, Ended::Finished { .. })),
            "{ended:?}"
        );
        assert_eq!(delivered, ["400", "400"]);
        let carried: Vec<(&str, bool, Option<&str>)> = bodies
            .iter()
            .map(|body| {
                let thinking = ["reasoning_content", "reasoning"]
                    .into_iter()
                    .find(|field| body["messages"][2].get(*field).is_some());
                (
                    body["model"].as_str().expect("a model"),
                    body.get("stream_options").is_some(),
                    thinking,
                )
            })
            .collect();
        assert_eq!(
            carried,
            [
                ("first", true, Some("reasoning_content")),
                ("first", false, Some("reasoning_content")),
                ("second", true, Some("reasoning")),
                ("second", true, None),
                ("first", false, Some("reasoning")),
                ("second", true, None),
            ]
        );
    }

    /// `DeepSeek`'s rule: while the model thinks, no earlier answer goes
    /// without the field. A step without thinking is sent it empty, and no
    /// thinking is dropped.
    #[test]
    fn a_server_that_misses_the_thinking_field_is_sent_it_empty() {
        let missing = || {
            Act::Status(
                400,
                "{\"error\":{\"message\":\"thinking is enabled but reasoning_content is missing in \
                 assistant tool call message at index 2\"}}"
                    .to_owned(),
            )
        };
        let mut thought = Message::new(Role::Assistant, "one");
        thought.reasoning = Some("hm".to_owned());
        let mut talk = asking(false);
        talk.messages.push(thought);
        talk.messages.push(Message::new(Role::Assistant, "two"));
        talk.messages.push(Message::new(Role::User, "go on"));
        let answer = || streamed("{\"content\":\"yes\"}");
        let (ended, delivered, bodies) = sent(
            vec![missing(), answer(), answer()],
            &[talk.clone(), talk.clone()],
        );
        assert!(
            ended
                .iter()
                .all(|ended| matches!(ended, Ended::Finished { .. })),
            "{ended:?}"
        );
        assert_eq!(delivered, ["400"]);
        let fields = |body: &Value| -> Vec<Value> {
            let messages = body["messages"].as_array().expect("messages");
            messages
                .iter()
                .map(|m| m["reasoning_content"].clone())
                .collect()
        };
        let none = Value::Null;
        assert_eq!(fields(&bodies[0])[2..4], ["hm".into(), none.clone()]);
        for body in &bodies[1..] {
            assert_eq!(
                fields(body),
                [
                    none.clone(),
                    none.clone(),
                    "hm".into(),
                    "".into(),
                    none.clone()
                ]
            );
        }
        // One that still refuses it is sent none, and then the refusal stands.
        let (ended, _, bodies) = sent(vec![missing(), missing(), missing()], &[talk]);
        assert!(
            matches!(&ended[..], [Ended::Rejected { status: 400, .. }]),
            "{ended:?}"
        );
        assert_eq!(bodies.len(), 3);
        assert_eq!(fields(&bodies[2]), vec![none; 5]);
    }

    #[test]
    fn a_messages_texts_go_as_one_string() {
        let mut noted = asking(false);
        noted.messages[1].notes = vec!["You are in DIR.".to_owned()];
        let (_, _, bodies) = sent(vec![streamed("{\"content\":\"yes\"}")], &[noted]);
        assert_eq!(bodies[0]["messages"][1]["content"], "You are in DIR.\n\nhi");
    }

    #[test]
    fn calls_a_server_does_not_number_are_told_apart_by_their_ids_or_names() {
        let calls = "{\"tool_calls\":[\
            {\"id\":\"a\",\"function\":{\"name\":\"bash\",\"arguments\":\"{\"}},\
            {\"function\":{\"arguments\":\"}\"}},\
            {\"id\":\"b\",\"function\":{\"name\":\"bash\",\"arguments\":\"{}\"}}]}";
        let (_, delivered, _) = sent(vec![streamed(calls)], &[asking(false)]);
        assert_eq!(
            delivered,
            ["0 Some(\"a\") {", "0 None }", "1 Some(\"b\") {}"]
        );
        // One that repeats the id with each fragment, or sends it empty.
        let calls = "{\"tool_calls\":[\
            {\"id\":\"a\",\"function\":{\"name\":\"bash\",\"arguments\":\"{\"}},\
            {\"id\":\"a\",\"function\":{\"arguments\":\"}\"}},\
            {\"id\":\"b\",\"function\":{\"name\":\"bash\",\"arguments\":\"{\"}},\
            {\"id\":\"\",\"function\":{\"arguments\":\"}\"}}]}";
        let (_, delivered, _) = sent(vec![streamed(calls)], &[asking(false)]);
        assert_eq!(
            delivered,
            [
                "0 Some(\"a\") {",
                "0 Some(\"a\") }",
                "1 Some(\"b\") {",
                "1 Some(\"\") }"
            ]
        );
        // One that sends no id either: a call begins where it is named.
        let calls = "{\"tool_calls\":[\
            {\"id\":\"\",\"function\":{\"name\":\"bash\",\"arguments\":\"{\"}},\
            {\"function\":{\"name\":\"\",\"arguments\":\"}\"}},\
            {\"function\":{\"name\":\"bash\",\"arguments\":\"{}\"}}]}";
        let (_, delivered, _) = sent(vec![streamed(calls)], &[asking(false)]);
        assert_eq!(delivered, ["0 Some(\"\") {", "0 None }", "1 None {}"]);
        // One that sends an empty id first, and the name after it.
        let calls = "{\"tool_calls\":[\
            {\"id\":\"\",\"function\":{\"arguments\":\"\"}},\
            {\"function\":{\"name\":\"bash\",\"arguments\":\"{}\"}},\
            {\"function\":{\"name\":\"bash\",\"arguments\":\"{}\"}}]}";
        let (_, delivered, _) = sent(vec![streamed(calls)], &[asking(false)]);
        assert_eq!(delivered, ["0 Some(\"\") ", "0 None {}", "1 None {}"]);
        // One that sends a call's id after its name.
        let calls = "{\"tool_calls\":[\
            {\"function\":{\"name\":\"bash\",\"arguments\":\"{\"}},\
            {\"id\":\"a\",\"function\":{\"arguments\":\"}\"}}]}";
        let (_, delivered, _) = sent(vec![streamed(calls)], &[asking(false)]);
        assert_eq!(delivered, ["0 None {", "0 Some(\"a\") }"]);
    }

    #[test]
    fn a_chunk_whose_error_is_null_ends_nothing() {
        let (ended, _, _) = sent(
            vec![Act::Answer(
                "data: {\"error\":null,\"choices\":[{\"index\":0,\"delta\":{\"content\":\"yes\"}}]}\n\n\
                 data: {\"error\":null,\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\
                 \"stop\"}]}\n\ndata: [DONE]\n\n"
                    .to_owned(),
            )],
            &[asking(false)],
        );
        assert!(matches!(&ended[..], [Ended::Finished { .. }]), "{ended:?}");
    }

    /// What the refused request was, in the sentences below.
    const ASKED: Asked<'static> = Asked {
        model: "my-model",
        keyed: true,
        window: Some(128_000),
    };

    /// What `said` makes of a refusal: its sentence, and its kind.
    fn read(status: u16, body: &str) -> (String, Option<Rejection>) {
        let ended = Ended::Rejected {
            status,
            body: body.to_owned(),
            class: Rejection::of(body),
        };
        match Compatible::said(ended, None, ASKED) {
            Ended::Rejected { body, class, .. } => (body, class),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn each_refusal_a_person_meets_is_a_sentence_with_the_next_step() {
        for (status, body, says, repeats) in [
            // vLLM's, `OpenAI`'s, and a proxy's page.
            (
                401,
                "{\"error\":\"Unauthorized\"}",
                "refused the key (HTTP 401)",
                "Unauthorized",
            ),
            (
                401,
                "{\"error\":{\"message\":\"Incorrect API key provided\",\"code\":\
                 \"invalid_api_key\"}}",
                "--key-file",
                "Incorrect API key provided",
            ),
            (
                404,
                "{\"error\":{\"message\":\"The model `my-model` does not exist.\",\"type\":\
                 \"NotFoundError\",\"param\":\"model\",\"code\":404}}",
                "does not serve `my-model`",
                "does not exist",
            ),
            (
                400,
                "{\"error\":{\"message\":\"my-model is not a valid model ID\",\"code\":400}}",
                "`diet-drive models`",
                "not a valid model ID",
            ),
            (
                404,
                "{\"detail\":\"Not Found\"}",
                "Check the address",
                "Not Found",
            ),
            (
                403,
                "{\"error\":\"Forbidden\"}",
                "`header_file` in the app",
                "Forbidden",
            ),
            (
                429,
                "{\"error\":{\"message\":\"Rate limit reached\"}}",
                "Wait a little",
                "Rate limit reached",
            ),
            (
                500,
                "{\"message\":\"CUDA out of memory\"}",
                "failed (HTTP 500)",
                "CUDA out of memory",
            ),
            // A gateway's complaint is the one it was given.
            (
                400,
                "{\"error\":{\"message\":\"Provider returned error\",\"metadata\":{\"raw\":\
                 \"{\\\"error\\\":{\\\"message\\\":\\\"tools are not supported\\\"}}\"}}}",
                "refused the request (HTTP 400)",
                "tools are not supported",
            ),
        ] {
            let (sentence, _) = read(status, body);
            assert!(
                sentence.starts_with("The model server") && sentence.contains(says),
                "{sentence}"
            );
            assert!(
                sentence.contains(&format!("The server said: {repeats}"))
                    || sentence.contains(repeats),
                "{sentence}"
            );
            assert!(!sentence.contains('{'), "a raw body: {sentence}");
            // A flag is nothing to a person in the desktop app.
            assert!(
                !sentence.contains("--") || sentence.contains("in the app"),
                "{sentence}"
            );
        }
        let (page, _) = read(502, "<html><body>Bad Gateway</body></html>");
        assert!(!page.contains('<'), "{page}");
    }

    #[test]
    fn a_wait_the_server_asks_for_is_named() {
        let ended = Ended::Rejected {
            status: 429,
            body: "{\"error\":{\"message\":\"slow down\"}}".to_owned(),
            class: None,
        };
        let Ended::Rejected { body, .. } = Compatible::said(ended, Some(20), ASKED) else {
            panic!("a refusal stays one");
        };
        assert!(body.contains("Wait 20 seconds"), "{body}");
    }

    /// The window that a server names is the one to start again with, when
    /// the session was sized to a larger one.
    #[test]
    fn a_window_the_server_names_is_told() {
        for (body, named) in [
            (
                "{\"error\":{\"message\":\"This model's maximum context length is 32768 tokens. \
                 However, your request has 40000 input tokens.\"}}",
                "32768",
            ),
            (
                "{\"error\":{\"message\":\"request (90000 tokens) exceeds the available context \
                 size (16384 tokens), try increasing it\"}}",
                "16384",
            ),
            (
                "{\"error\":{\"message\":\"Prompt length 40000 exceeds the available context \
                 size of 32768 tokens\",\"code\":\"context_length_exceeded\"}}",
                "32768",
            ),
            (
                "{\"message\":\"Prompt contains 40000 tokens and 0 draft tokens, too large for \
                 model with 32768 maximum context length\"}",
                "32768",
            ),
        ] {
            let (sentence, class) = read(400, body);
            assert_eq!(class, Some(Rejection::ContextOverflow), "{body}");
            assert!(
                sentence.contains(&format!(
                    "(--context-window {named}, or Settings… in the app)"
                )) && sentence.contains("keep a line"),
                "{sentence}"
            );
        }
        // Sized to that window already, or to a smaller one: starting again
        // with it changes nothing.
        let (sentence, _) = read(
            400,
            "{\"error\":{\"message\":\"This model's maximum context length is 128000 tokens.\"}}",
        );
        assert!(
            sentence
                .contains("a smaller context window (--context-window, or Settings… in the app)"),
            "{sentence}"
        );
    }

    /// #1200: a request that is too large for a gateway is no overflow, whose
    /// rebuild would drop the conversation for one large message. The sentence
    /// says how to send less.
    #[test]
    fn a_request_refused_by_the_server_as_too_large_says_how_to_send_less() {
        let (sentence, class) = read(413, "Request Entity Too Large");
        assert_eq!(class, None);
        for said in [
            "(HTTP 413)",
            "send a smaller one",
            "keep a line",
            "(`/pin` and the line)",
            "(`/refill`), then send your message again",
            "The server said: Request Entity Too Large",
        ] {
            assert!(sentence.contains(said), "{sentence}");
        }
        // One that says so of the prompt's length is one.
        let (_, class) = read(413, "{\"error\":{\"message\":\"prompt is too long\"}}");
        assert_eq!(class, Some(Rejection::ContextOverflow));
    }

    #[test]
    fn an_overflow_is_read_by_kind_from_each_servers_words() {
        for body in [
            // vLLM's (`vllm/renderers/params.py`), `OpenAI`'s, Z.ai's.
            "{\"error\":{\"message\":\"This model's maximum context length is 32768 tokens. \
             However, you requested 0 output tokens and your prompt contains 40000 input tokens, \
             for a total of 40000 tokens. Please reduce the length of the input prompt\",\
             \"type\":\"BadRequestError\",\"param\":\"input_tokens\",\"code\":400}}",
            "{\"error\":{\"message\":\"Your input exceeds the context window of this model.\",\
             \"code\":\"context_length_exceeded\"}}",
            "{\"error\":{\"code\":\"1261\",\"message\":\"Prompt exceeds max length\"}}",
            // Bedrock's.
            "{\"message\":\"Input is too long for requested model.\"}",
        ] {
            let (sentence, class) = read(400, body);
            assert_eq!(class, Some(Rejection::ContextOverflow), "{body}");
            assert!(sentence.contains("--context-window"), "{sentence}");
        }
        assert_eq!(
            read(429, "{\"error\":{\"message\":\"prompt too long\"}}").1,
            None
        );
        // vLLM of an output cap that does not fit beside a prompt that does.
        let too_large = "{\"error\":{\"message\":\"'max_tokens' or 'max_completion_tokens' is \
            too large: 64000. This model's maximum context length is 32768 tokens and your \
            request has 100 input tokens\"}}";
        assert_eq!(read(400, too_large).1, None);
        assert!(after(&Compatible::default(), 400, too_large).is_some());
    }
}
