//! The scripted three-turn drive, and the server that answers it.
//!
//! One copy, in the library, because the integration lane runs the drive as a
//! *program* and the unit tests run it as a function -- and a lane asserting
//! on a script the tests never ran would be two scripts that can disagree.
//! That is the same rule the rest of this crate is built on, applied to a
//! fixture.
//!
//! # What a canned server is, and is not
//!
//! [`acts`] is a list of replies played in order. It answers whatever it is
//! asked, so it decides nothing about compliance -- it is the floor below
//! #23's battery, not a substitute for it. What it buys is that the whole
//! round trip runs in milliseconds with no weights, no GPU and no network, so
//! a change to a router or a reconciler is answered in the time it takes to
//! run a test rather than in ten minutes.
//!
//! The acts are in **call order**, and the order is a property of
//! [`script`]: turn one's ask and its fork, turn two's ask and its fork and
//! the ratification the declared boundary triggers, turn three's ask. A
//! script that fires a meditation somewhere else needs its own acts, and
//! [`the_acts_are_exactly_what_the_script_asks_for`] is what stops the two
//! drifting apart.
//!
//! [`the_acts_are_exactly_what_the_script_asks_for`]: #

use crate::client::stub::Act;

use super::script::{Command, Script, Turn};
use crate::formats::record::Regime;

/// The answer every interview fork is given.
///
/// Prose with no tag, two tagged regions with values, and a decline -- so a
/// drive against this server exercises both sides of the capture census
/// rather than a fold that keeps everything.
pub const FORK_ANSWER: &str = "some prose nobody tagged\n\
                               DECISION: keep the reconciler\n\
                               LEARNED: the seam refills from the object\n\
                               EVIDENCE: (none)";

/// A reply that counts the prompt and not the answer.
///
/// Legal, and some serving stacks do it under some flags. A record's
/// `response.output_tokens` is required and zero is a measurement, so this is
/// the input that has to reach a [`super::Halt`] rather than six fabricated
/// zeroes -- and until it existed, nothing in the lane could tell the
/// difference.
#[must_use]
pub fn reply_counting_only_the_prompt(text: &str) -> String {
    let escaped = escaped(text);
    format!(
        "{{\"choices\":[{{\"message\":{{\"role\":\"assistant\",\"content\":\"{escaped}\"}},\
         \"finish_reason\":\"stop\"}}],\"usage\":{{\"prompt_tokens\":{PROMPT_TOKENS}}},\
         \"generation_settings\":{{}},\"timings\":{{\"cache_n\":512}}}}"
    )
}

/// A fork answer whose two regions say the SAME thing.
///
/// Two patches, one entry: the second dedupes onto the first. It is the only
/// shape that tells `capture.entries` counted from `Applied::touched` apart
/// from one counted from the patch list, and without it both readings agreed
/// on every fixture in the lane.
pub const FORK_REPEATS_ITSELF: &str = "DECISION: keep the reconciler\n\
                                       DECISION: keep the reconciler";

/// How many prompt tokens the canned server reports for every call.
///
/// A number rather than a silence, because a server that reports no usage
/// cannot produce a record -- see [`super::Halt::Unmeasured`] -- and a canned
/// server that could not be recorded from would make the lane test the halt
/// path forever.
pub const PROMPT_TOKENS: u64 = 600;

/// The scripted three-turn drive.
///
/// Turn two declares the boundary, so the meditation lands where the script chose
/// rather than where a cadence happened to put it.
#[must_use]
pub fn script(regime: Regime) -> Script {
    Script {
        regime,
        turns: vec![
            Turn {
                ask: "read the module and say what it exports".to_owned(),
                commands: vec![Command::new("shell", &["sh", "-c", "echo one > one.txt"])],
                fork: Some("what did that establish?".to_owned()),
                boundary: false,
                phase: None,
            },
            Turn {
                ask: "now change it".to_owned(),
                commands: Vec::new(),
                fork: Some("what did that establish?".to_owned()),
                boundary: true,
                phase: None,
            },
            Turn {
                ask: "and run the tests".to_owned(),
                commands: vec![Command::new(
                    "shell",
                    &["sh", "-c", "echo three > three.txt"],
                )],
                fork: None,
                boundary: false,
                phase: None,
            },
        ],
    }
}

/// The replies the canned server plays for [`script`], in call order.
///
/// Registered as substrate `canned-cache-n`: these bodies carry the cache
/// count under `timings.cache_n`, the key a llama.cpp server sends (#156).
#[must_use]
pub fn acts() -> Vec<Act> {
    SCRIPTED
        .into_iter()
        .map(|text| Act::Answer(reply(text)))
        .collect()
}

/// The acts as first registered, as substrate `canned`: the same answers,
/// with the cache count under `timings.prompt_n_cached`, a key no server
/// sends (#156). Nothing plays them any more. They are kept, byte for byte,
/// because records name their digest, and a digest is only an identity while
/// the bytes it was taken over can still be hashed.
#[must_use]
pub fn acts_as_first_registered() -> Vec<Act> {
    SCRIPTED
        .into_iter()
        .map(|text| Act::Answer(answer(text, "{\"prompt_n_cached\":512}")))
        .collect()
}

/// What [`script`]'s calls are answered with, in call order.
const SCRIPTED: [&str; 6] = [
    "turn one",
    FORK_ANSWER,
    "turn two",
    FORK_ANSWER,
    "DECISION: fold them",
    "turn three",
];

/// What the canned server is, as the registry's `canned-server` entry type
/// names it: its `serves` field, and the engine name a record carries
/// (`drive::regimen` writes it from here).
pub const SERVES: &str = "diet-drive canned";

/// The registry's `hardware_fingerprint` for a canned server playing acts
/// with digest `acts_sha256`: the sha256 of exactly the entry type's two
/// hardware fields, as canonical JSON (sorted keys, no spaces).
///
/// The rule's home is `substrates/check-fingerprints.py` (`digest_of`); this
/// is a second implementation of it, so it is never checked against itself.
/// Every test compares its result with a fingerprint that script produced
/// and the registry committed.
#[must_use]
pub fn hardware_fingerprint(acts_sha256: &str) -> String {
    crate::digest::sha256_hex(
        format!("{{\"acts_sha256\":\"{acts_sha256}\",\"serves\":\"{SERVES}\"}}").as_bytes(),
    )
}

/// The sha256 of the replies this server plays, as the record spells a digest.
///
/// A canned server serves no weights, and that is not the same as serving
/// nothing identifiable: its answers ARE these bytes, in this order. So this
/// is the substrate's weights identity -- COMPUTED from the artifact that
/// decided every reply rather than asserted about it, which is what
/// `Weights::Digest` means. It is also why a canned drive is reproducible by
/// config rather than a historical observation: replay it and the same acts
/// play again, byte for byte.
///
/// What it does NOT cover is how the stub plays them. A change there is a
/// change to this program, not to the substrate, and folding the two into one
/// digest would make every edit to the serving loop look like a different
/// substrate.
///
/// Every variant, and no fallback, for the reason `diet-drive`'s regimen
/// crossing has none: an act this function did not think of would otherwise
/// hash to whatever the acts it replaced hashed to, and a digest that cannot
/// tell two servers apart is not an identity. Each field is written with its
/// own length in front, so no two act lists can render to the same bytes by
/// agreeing across a separator.
#[must_use]
pub fn acts_digest() -> String {
    digest_of(&acts())
}

/// What the canned server answers `GET /props` with as its `build_info`:
/// `canned-` and the digest of the acts it plays. The registry's canned
/// entries declare it as their `engine_build_info`, so the engine check ties
/// a canned regime to the canned server like any other (#219 item 11).
#[must_use]
pub fn build_info() -> String {
    format!("canned-{}", acts_digest())
}

/// The reply the stream-replay substrate plays for every request (#411): a
/// warm second turn captured off llama.cpp `e7051ef`, byte for byte -- an
/// event stream that finishes `stop` and closes on `usage` and `timings`
/// (prompt 18, cached 160, predicted 66;
/// `substrates/measurements/2026-09-29-r30-captures/`, capture C2). So a
/// turn against it settles `final`, and its counts are that capture's.
pub const REPLAYED: &[u8] =
    include_bytes!("../../client/fixtures/llama-server-e7051ef-warm-turn2-stream.http");

/// The acts the stream-replay substrate plays: [`REPLAYED`], once, which
/// [`crate::client::stub::Stub::replaying`] plays for every request.
#[must_use]
pub fn replay_acts() -> Vec<Act> {
    vec![Act::Raw(REPLAYED.to_vec())]
}

/// The digest of [`replay_acts`]: the stream-replay substrate's identity, as
/// [`acts_digest`] is the canned one's.
#[must_use]
pub fn replay_digest() -> String {
    digest_of(&replay_acts())
}

/// What the stream-replay server answers `GET /props` with:
/// `canned-` and [`replay_digest`], the literal its registry entry declares.
#[must_use]
pub fn replay_build_info() -> String {
    format!("canned-{}", replay_digest())
}

/// The streamed tool call the tool-turn replay plays (#411's follow-up): a
/// real llama.cpp `e486f80` server calling `bash` with `ls | wc -l`
/// (`substrates/measurements/2026-10-02-i0-tool-call-captures/`, turn 1).
pub const REPLAYED_CALL: &[u8] =
    include_bytes!("../../../substrates/measurements/2026-10-02-i0-tool-call-captures/turn1.http");

/// The same server's answer once the call's output came back as a `tool`
/// message (the same captures, turn 2 in the `openai` shape): it settles
/// `stop`.
pub const REPLAYED_ANSWER: &[u8] = include_bytes!(
    "../../../substrates/measurements/2026-10-02-i0-tool-call-captures/turn2-openai.http"
);

/// The acts the tool-turn replay plays: [`REPLAYED_CALL`] for a request that
/// does not end in a tool result, [`REPLAYED_ANSWER`] for one that does
/// ([`crate::client::stub::Stub::replaying_tool_turns`]).
#[must_use]
pub fn replay_tool_acts() -> Vec<Act> {
    vec![
        Act::Raw(REPLAYED_CALL.to_vec()),
        Act::Raw(REPLAYED_ANSWER.to_vec()),
    ]
}

/// The digest of [`replay_tool_acts`]: substrate `canned-replay-tools`.
#[must_use]
pub fn replay_tools_digest() -> String {
    digest_of(&replay_tool_acts())
}

/// What the tool-turn replay answers `GET /props` with.
#[must_use]
pub fn replay_tools_build_info() -> String {
    format!("canned-{}", replay_tools_digest())
}

/// The routed scenario server's own acts (#760): none. What it plays is
/// each scenario's replies, which its run names by their own digest
/// ([`crate::drive::scenario::Scenario::replies_digest`]); the server
/// itself is fixed, so substrate `canned-scenario` pins this.
#[must_use]
pub fn scenario_acts() -> Vec<Act> {
    Vec::new()
}

/// The digest of [`scenario_acts`]: substrate `canned-scenario`.
#[must_use]
pub fn scenario_digest() -> String {
    digest_of(&scenario_acts())
}

/// What the routed scenario server answers `GET /props` with (#760).
#[must_use]
pub fn scenario_build_info() -> String {
    format!("canned-{}", scenario_digest())
}

/// The digest of any act list, which is what makes [`acts_digest`] checkable.
///
/// Split out because a digest that ignored its input would move the record and
/// every test that reads it TOGETHER, and pass: both sides would be asking the
/// same function. Taking the acts as an argument is what lets a test hand it
/// two different lists and require two different answers, which is the only
/// form of "this is an identity" that can fail.
#[must_use]
pub fn digest_of(acts: &[Act]) -> String {
    use std::fmt::Write as _;

    let mut canonical = String::new();
    let piece = |out: &mut String, text: &str| {
        let _ = write!(out, "{}:{text};", text.len());
    };
    for act in acts {
        match act {
            Act::Answer(body) => {
                canonical.push_str("answer;");
                piece(&mut canonical, body);
            }
            Act::Status(code, body) => {
                let _ = write!(canonical, "status;{code};");
                piece(&mut canonical, body);
            }
            Act::Stall(wait, body) => {
                let _ = write!(canonical, "stall;{};", wait.as_nanos());
                piece(&mut canonical, body);
            }
            Act::Chunked(chunks) => {
                let _ = write!(canonical, "chunked;{};", chunks.len());
                for chunk in chunks {
                    piece(&mut canonical, chunk);
                }
            }
            Act::StreamThenHold(chunks) => {
                let _ = write!(canonical, "stream-then-hold;{};", chunks.len());
                for chunk in chunks {
                    piece(&mut canonical, chunk);
                }
            }
            Act::Trickle(gap, chunks) => {
                let _ = write!(canonical, "trickle;{};{};", gap.as_nanos(), chunks.len());
                for chunk in chunks {
                    piece(&mut canonical, chunk);
                }
            }
            Act::Raw(bytes) => {
                // Hex rather than a lossy decode: two different byte strings
                // that are not UTF-8 must not canonicalise alike.
                let _ = write!(canonical, "raw;{};", bytes.len());
                for byte in bytes {
                    let _ = write!(canonical, "{byte:02x}");
                }
                canonical.push(';');
            }
            Act::AnswerAndHold(body, held) => {
                let _ = write!(canonical, "answer-and-hold;{};", held.as_nanos());
                piece(&mut canonical, body);
            }
            Act::Undercount(body, announced) => {
                let _ = write!(canonical, "undercount;{announced};");
                piece(&mut canonical, body);
            }
            Act::Hangup => canonical.push_str("hangup;"),
        }
        canonical.push('\n');
    }
    crate::digest::sha256_hex(canonical.as_bytes())
}

/// One reply in the shape a llama.cpp-dialect server sends.
///
/// Rendered here rather than read from a fixture file because it is six
/// strings and a usage block; a file would be a seventh thing to keep in
/// step.
#[must_use]
pub fn reply(text: &str) -> String {
    answer(text, "{\"cache_n\":512}")
}

/// [`reply`]'s body, with `timings` as given.
fn answer(text: &str, timings: &str) -> String {
    let escaped = escaped(text);
    format!(
        "{{\"choices\":[{{\"message\":{{\"role\":\"assistant\",\"content\":\"{escaped}\"}},\
         \"finish_reason\":\"stop\"}}],\"usage\":{{\"prompt_tokens\":{PROMPT_TOKENS},\
         \"completion_tokens\":7}},\"generation_settings\":{{}},\
         \"timings\":{timings}}}"
    )
}

/// A reply that says what it thought as well as what it answered.
///
/// The field is `reasoning_content`, which is where both dialects this client
/// carries declare it -- see `client::shape::Dialect::reasoning`. NOT folded
/// into `content`: a server that put its thinking in the answer would be a
/// different server, and #94's negative control reads the two apart.
///
/// NOT in [`acts`], and that is load-bearing. `acts_digest()` is the canned
/// substrate's whole identity, it is cited in `substrates/registry.toml` and
/// in a committed record fixture, and a new act in that list would move it --
/// so the reasoning acts are functions a test composes its own list out of.
#[must_use]
pub fn reply_with_reasoning(text: &str, reasoning: &str) -> String {
    format!(
        "{{\"choices\":[{{\"message\":{{\"role\":\"assistant\",\"content\":\"{}\",\
         \"reasoning_content\":\"{}\"}},\"finish_reason\":\"stop\"}}],\
         \"usage\":{{\"prompt_tokens\":{PROMPT_TOKENS},\"completion_tokens\":7}},\
         \"generation_settings\":{{}},\"timings\":{{\"cache_n\":512}}}}",
        escaped(text),
        escaped(reasoning),
    )
}

/// A reply whose whole budget went inside the think block.
///
/// `finish_reason` is `length` -- the server saying it ran out of room --
/// the reasoning is what it got through, and the answer is the empty string:
/// not "the model declined", not "the answer was cut off", but a generation
/// that never reached the answer at all. #94 design point 5's input.
#[must_use]
pub fn reply_exhausted_in_the_think_block(reasoning: &str) -> String {
    format!(
        "{{\"choices\":[{{\"message\":{{\"role\":\"assistant\",\"content\":\"\",\
         \"reasoning_content\":\"{}\"}},\"finish_reason\":\"length\"}}],\
         \"usage\":{{\"prompt_tokens\":{PROMPT_TOKENS},\"completion_tokens\":128}},\
         \"generation_settings\":{{}},\"timings\":{{\"cache_n\":512}}}}",
        escaped(reasoning),
    )
}

/// One call a [`streamed`] reply makes (#760).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamedCall<'a> {
    /// The call's id.
    pub id: &'a str,
    /// The tool it calls.
    pub name: &'a str,
    /// Its arguments, as the JSON text the model would write.
    pub arguments: &'a str,
}

/// A reply streamed as a llama.cpp server streams one (#760): the HTTP
/// head, then server-sent events -- the role, `text` and the arguments of
/// each of `calls` a few words at a time ([`frames`]), the finish
/// (`tool_calls` when there are calls, else `stop`), the usage and timings,
/// whose prompt is [`PROMPT_TOKENS`], and `[DONE]` -- written out and closed.
/// What a scenario's canned replies are served as, so the session reads them
/// as it reads a real server's.
#[must_use]
pub fn streamed(text: &str, calls: &[StreamedCall<'_>]) -> Vec<u8> {
    streamed_reporting(&CannedReply::plain(text, calls))
}

/// [`streamed`], saying all that `reply` says: its thinking before the text,
/// the frames that count its prompt's prefill, and in its usage and timings
/// the prompt (#798), of which so much came from the cache. A prompt it
/// reports is how a scenario makes the session measure a trunk large enough
/// for its budget.
#[must_use]
pub fn streamed_reporting(reply: &CannedReply<'_>) -> Vec<u8> {
    let body = streamed_events_reporting(reply);
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

/// [`streamed`]'s server-sent events alone, without the HTTP head (#782):
/// what a held-back reply trickles.
#[must_use]
pub fn streamed_events(text: &str, calls: &[StreamedCall<'_>]) -> String {
    streamed_events_reporting(&CannedReply::plain(text, calls))
}

/// [`streamed_events`], saying all that `reply` says
/// ([`streamed_reporting`]).
#[must_use]
pub fn streamed_events_reporting(reply: &CannedReply<'_>) -> String {
    let CannedReply { text, calls, .. } = *reply;
    let fresh = reply.prompt_tokens.saturating_sub(reply.cache_read);
    let chunk = |delta: serde_json::Value, finish: Option<&str>| {
        serde_json::json!({
            "choices": [{"index": 0, "delta": delta, "finish_reason": finish}],
            "object": "chat.completion.chunk",
        })
    };
    let role = chunk(
        serde_json::json!({"role": "assistant", "content": null}),
        None,
    );
    let mut events = vec![role.clone()];
    for processed in reply.prefilled {
        let mut frame = role.clone();
        frame["prompt_progress"] = serde_json::json!({
            "total": reply.prompt_tokens,
            "cache": reply.cache_read,
            "processed": processed,
            "time_ms": processed.saturating_sub(reply.cache_read) * 1000 / PREFILL_A_SECOND,
        });
        events.push(frame);
    }
    for thinking in frames(reply.thinking.unwrap_or_default()) {
        events.push(chunk(
            serde_json::json!({"reasoning_content": thinking}),
            None,
        ));
    }
    for text in frames(text) {
        events.push(chunk(serde_json::json!({"content": text}), None));
    }
    for (index, call) in calls.iter().enumerate() {
        let mut arguments = frames(call.arguments).into_iter();
        // The first names the call, and the others only go on with it.
        events.push(chunk(
            serde_json::json!({"tool_calls": [{
                "index": index,
                "id": call.id,
                "type": "function",
                "function": {"name": call.name, "arguments": arguments.next().unwrap_or_default()},
            }]}),
            None,
        ));
        for more in arguments {
            events.push(chunk(
                serde_json::json!({"tool_calls": [{"index": index, "function": {"arguments": more}}]}),
                None,
            ));
        }
    }
    let finish = if calls.is_empty() {
        "stop"
    } else {
        "tool_calls"
    };
    events.push(chunk(serde_json::json!({}), Some(finish)));
    let written = reply.written_tokens();
    let mut usage =
        serde_json::json!({"prompt_tokens": reply.prompt_tokens, "completion_tokens": written});
    if reply.cache_read > 0 {
        usage["prompt_tokens_details"] = serde_json::json!({"cached_tokens": reply.cache_read});
    }
    events.push(serde_json::json!({
        "choices": [],
        "object": "chat.completion.chunk",
        "usage": usage,
        "timings": {"cache_n": reply.cache_read, "prompt_n": fresh, "predicted_n": written},
    }));
    let mut body = String::new();
    for event in events {
        body.push_str("data: ");
        body.push_str(&event.to_string());
        body.push_str("\n\n");
    }
    body.push_str("data: [DONE]\n\n");
    body
}

/// How many tokens a second of a prompt a canned server says it prefilled:
/// what the `time_ms` of a prefill frame is worked out from. The published
/// example of a scenario is placed by the same number
/// (`exercise/src/drive/retime.ts`).
const PREFILL_A_SECOND: u64 = 6_000;

/// The least that one frame of a stream carries, in bytes. A frame goes on
/// to the end of its word, so most carry two or three tokens, as those of a
/// server that drafts ahead do.
const FRAME_AT_LEAST: usize = 8;

/// `text` in the pieces that a server streams it in, each ended after a
/// space. No word is cut, so a name that the stub fills in (`$job`) comes
/// whole. None of an empty text.
fn frames(text: &str) -> Vec<&str> {
    let mut pieces = Vec::new();
    let mut from = 0;
    for (at, character) in text.char_indices() {
        let next = at + character.len_utf8();
        if next == text.len() || (character.is_whitespace() && next - from >= FRAME_AT_LEAST) {
            pieces.push(&text[from..next]);
            from = next;
        }
    }
    pieces
}

/// What a canned reply streams, on either wire: its thinking, its text, its
/// calls, and the usage it reports -- the prompt, and of it what was read
/// from the cache and what was written to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CannedReply<'a> {
    /// The thinking before the answer, if any; a hosted API's is signed
    /// (#555).
    pub thinking: Option<&'a str>,
    /// The answer's text.
    pub text: &'a str,
    /// The calls it makes.
    pub calls: &'a [StreamedCall<'a>],
    /// The prompt its usage reports, in tokens.
    pub prompt_tokens: u64,
    /// Of the prompt, the tokens read from the cache.
    pub cache_read: u64,
    /// Of the prompt, the tokens written to the cache at the 5-minute
    /// lifetime: a hosted API's to report.
    pub cache_write: u64,
    /// How much of the prompt was prefilled at each frame that counts it,
    /// llama.cpp's to send.
    pub prefilled: &'a [u64],
}

impl<'a> CannedReply<'a> {
    /// `text` and `calls`, with no thinking and nothing cached, reporting a
    /// prompt of [`PROMPT_TOKENS`].
    #[must_use]
    pub fn plain(text: &'a str, calls: &'a [StreamedCall<'a>]) -> Self {
        Self {
            thinking: None,
            text,
            calls,
            prompt_tokens: PROMPT_TOKENS,
            cache_read: 0,
            cache_write: 0,
            prefilled: &[],
        }
    }

    /// The tokens that it says it wrote, its thinking and its calls among
    /// them: one for each four characters, as a session estimates them.
    fn written_tokens(&self) -> usize {
        let said = [self.thinking.unwrap_or_default(), self.text];
        let calls = self
            .calls
            .iter()
            .flat_map(|call| [call.name, call.arguments]);
        let characters: usize = said
            .into_iter()
            .chain(calls)
            .map(|text| text.chars().count())
            .sum();
        characters.div_ceil(4).max(1)
    }
}

/// The signature a hosted reply's thinking carries (#555): constructed,
/// never a provider's.
pub const HOSTED_SIGNATURE: &str = "canned-signature";

/// A reply streamed as Anthropic's Messages API streams one (#555): the
/// HTTP head, then server-sent events -- `message_start` with the usage,
/// the thinking block and its signature when there is thinking, the text
/// block when there is text, each call a `tool_use` block whose input
/// arrives as one `input_json_delta`, `message_delta` with the stop reason
/// (`tool_use` when there are calls, else `end_turn`), and `message_stop` --
/// written out and closed. What a hosted scenario's replies are served as.
#[must_use]
pub fn hosted_streamed(reply: &CannedReply<'_>) -> Vec<u8> {
    let body = hosted_events(reply);
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

/// [`hosted_streamed`]'s server-sent events alone, without the HTTP head:
/// what a held-back hosted reply trickles.
#[must_use]
pub fn hosted_events(reply: &CannedReply<'_>) -> String {
    use serde_json::json;
    let fresh = reply
        .prompt_tokens
        .saturating_sub(reply.cache_read)
        .saturating_sub(reply.cache_write);
    let mut events = vec![(
        "message_start",
        json!({"type": "message_start", "message": {
            "id": "msg_canned", "type": "message", "role": "assistant",
            "model": "canned", "content": [], "stop_reason": null,
            "usage": {
                "input_tokens": fresh,
                "cache_read_input_tokens": reply.cache_read,
                "cache_creation_input_tokens": reply.cache_write,
                "cache_creation": {
                    "ephemeral_5m_input_tokens": reply.cache_write,
                    "ephemeral_1h_input_tokens": 0,
                },
                "output_tokens": 1,
            },
        }}),
    )];
    let mut index = 0;
    let mut block = |events: &mut Vec<(&str, serde_json::Value)>,
                     start: serde_json::Value,
                     deltas: Vec<serde_json::Value>| {
        events.push((
            "content_block_start",
            json!({"type": "content_block_start", "index": index, "content_block": start}),
        ));
        for delta in deltas {
            events.push((
                "content_block_delta",
                json!({"type": "content_block_delta", "index": index, "delta": delta}),
            ));
        }
        events.push((
            "content_block_stop",
            json!({"type": "content_block_stop", "index": index}),
        ));
        index += 1;
    };
    if let Some(thinking) = reply.thinking {
        block(
            &mut events,
            json!({"type": "thinking", "thinking": "", "signature": ""}),
            vec![
                json!({"type": "thinking_delta", "thinking": thinking}),
                json!({"type": "signature_delta", "signature": HOSTED_SIGNATURE}),
            ],
        );
    }
    if !reply.text.is_empty() {
        block(
            &mut events,
            json!({"type": "text", "text": ""}),
            vec![json!({"type": "text_delta", "text": reply.text})],
        );
    }
    for call in reply.calls {
        block(
            &mut events,
            json!({"type": "tool_use", "id": call.id, "name": call.name, "input": {}}),
            vec![json!({"type": "input_json_delta", "partial_json": call.arguments})],
        );
    }
    let stop = if reply.calls.is_empty() {
        "end_turn"
    } else {
        "tool_use"
    };
    events.push((
        "message_delta",
        json!({"type": "message_delta", "delta": {"stop_reason": stop}, "usage": {"output_tokens": 7}}),
    ));
    events.push(("message_stop", json!({"type": "message_stop"})));
    let mut body = String::new();
    for (name, data) in events {
        body.push_str("event: ");
        body.push_str(name);
        body.push_str("\ndata: ");
        body.push_str(&data.to_string());
        body.push_str("\n\n");
    }
    body
}

/// [`refused`], as a hosted API answers it (#555), in words of no meaning.
#[must_use]
pub fn hosted_error(status: u16, retry_after: Option<u64>) -> Vec<u8> {
    refused(true, (status, retry_after), "a canned error")
}

/// An error in place of an answer: `status`, with its error type --
/// `rate_limit_error` for 429, `overloaded_error` for 529, `api_error`
/// otherwise -- and a `retry-after` header of `retry_after` seconds when
/// given. The body is as Anthropic's API writes one when `hosted` (#555), and
/// else as a server that speaks the `OpenAI` API does. `said` is the error's
/// own words.
#[must_use]
pub fn refused(hosted: bool, (status, retry_after): (u16, Option<u64>), said: &str) -> Vec<u8> {
    let kind = match status {
        429 => "rate_limit_error",
        529 => "overloaded_error",
        _ => "api_error",
    };
    let body = if hosted {
        serde_json::json!({"type": "error", "error": {"type": kind, "message": said}})
    } else {
        serde_json::json!({"error": {"type": kind, "message": said, "code": status}})
    }
    .to_string();
    let retry =
        retry_after.map_or_else(String::new, |seconds| format!("retry-after: {seconds}\r\n"));
    format!(
        "HTTP/1.1 {status} {kind}\r\nContent-Type: application/json\r\n{retry}Content-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

/// One string, as a JSON string literal's interior.
///
/// Four replies here escape the same way. Two of them spelled it out
/// inline, which is two copies of the same four lines: one fix and one
/// survivor.
fn escaped(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

/// How many calls [`script`] makes: one per turn, one per fork, one per meditation.
///
/// Derived rather than written down, so a script that grows a turn cannot
/// leave the count behind.
#[must_use]
pub fn calls(script: &Script) -> usize {
    script
        .turns
        .iter()
        .map(|turn| 1 + usize::from(turn.fork.is_some()) + usize::from(turn.boundary))
        .sum()
}

/// The regimen this lane ships, byte for byte.
///
/// `include_str!` rather than a path read at run time: a test that read the
/// file from the working directory would pass in a checkout and fail in a
/// lane that ran from anywhere else, and a fixture nothing reads is a fixture
/// that rots.
pub const DEV_LOOP: &str = include_str!("../../drive/dev-loop.toml");

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use std::collections::BTreeMap;

    use super::{
        Act, DEV_LOOP, acts, acts_as_first_registered, acts_digest, digest_of, hardware_fingerprint,
    };

    use crate::drive::registry::REGISTRY;

    /// Every `[kind.id]` table of a TOML document, with its one-line string
    /// values: `drive::registry`'s scan, the one copy of it.
    ///
    /// BY RULE (#162), every field read here stays a one-line
    /// `key = "value"` string in the registry and in `dev-loop.toml`:
    /// `entry_type`, `acts_sha256`, `hardware_fingerprint`, `weights_kind`,
    /// `weights_acts_sha256`, `engine_identity`, `equipment`, `substrate`
    /// and `substrate_hardware`. A field written another way is not read,
    /// and the tests fail rather than pass on nothing: `registered` panics
    /// on a missing key, and `every_registered_canned_digest_is_acts_this_crate_keeps`
    /// counts the canned entries it read against the raw text.
    fn tables(document: &str) -> BTreeMap<String, BTreeMap<String, String>> {
        crate::drive::registry::tables(document)
            .into_iter()
            .map(|(name, table)| (name, table.strings))
            .collect()
    }

    /// The registry's value of `key` in table `table`.
    fn registered<'a>(
        registry: &'a BTreeMap<String, BTreeMap<String, String>>,
        table: &str,
        key: &str,
    ) -> &'a str {
        registry
            .get(table)
            .and_then(|fields| fields.get(key))
            .unwrap_or_else(|| panic!("the registry has no `{key}` in `[{table}]`"))
    }

    /// A hosted error is Anthropic's (#555): its status, its error type
    /// by status, and a `retry-after` only when one is named.
    #[test]
    fn a_hosted_error_carries_its_type_and_its_retry_after() {
        for (status, retry_after, kind) in [
            (429, Some(7), "rate_limit_error"),
            (529, None, "overloaded_error"),
            (500, None, "api_error"),
        ] {
            let reply = String::from_utf8(super::hosted_error(status, retry_after)).expect("text");
            let (head, body) = reply.split_once("\r\n\r\n").expect("a head");
            assert!(head.starts_with(&format!("HTTP/1.1 {status} ")), "{head}");
            assert_eq!(
                head.contains("retry-after: 7\r\n"),
                retry_after.is_some(),
                "{head}"
            );
            assert!(
                head.contains(&format!("Content-Length: {}", body.len())),
                "{head}"
            );
            let value: serde_json::Value = serde_json::from_str(body).expect("JSON");
            assert_eq!(value["error"]["type"], kind);
        }
    }

    #[test]
    fn the_first_registered_acts_still_hash_to_their_registered_digest() {
        // D9 (#156): the acts records name are never mutated.
        let registry = tables(REGISTRY);
        let first = digest_of(&acts_as_first_registered());
        assert_eq!(
            registered(&registry, "substrate.canned", "weights_acts_sha256"),
            first
        );
        assert_eq!(
            registered(&registry, "equipment.canned-loopback", "acts_sha256"),
            first
        );
        assert_eq!(
            registered(
                &registry,
                "equipment.canned-loopback",
                "hardware_fingerprint"
            ),
            hardware_fingerprint(&first)
        );
    }

    #[test]
    fn every_registered_canned_digest_is_acts_this_crate_keeps() {
        let registry = tables(REGISTRY);
        let kept = [
            acts_digest(),
            digest_of(&acts_as_first_registered()),
            super::replay_digest(),
            super::replay_tools_digest(),
            super::scenario_digest(),
        ];
        let mut current_is_registered = false;
        let (mut servers, mut substrates) = (0, 0);
        for (table, fields) in &registry {
            if table.starts_with("equipment.")
                && fields.get("entry_type").map(String::as_str) == Some("canned-server")
            {
                servers += 1;
                let acts = registered(&registry, table, "acts_sha256");
                assert!(kept.iter().any(|digest| digest == acts), "[{table}] {acts}");
                assert_eq!(
                    registered(&registry, table, "hardware_fingerprint"),
                    hardware_fingerprint(acts),
                    "[{table}]"
                );
            }
            if table.starts_with("substrate.")
                && fields.get("weights_kind").map(String::as_str) == Some("canned")
            {
                substrates += 1;
                let acts = registered(&registry, table, "weights_acts_sha256");
                assert!(kept.iter().any(|digest| digest == acts), "[{table}] {acts}");
                assert_eq!(
                    registered(&registry, table, "engine_identity"),
                    acts,
                    "[{table}]"
                );
                // The literal its server would report (#219 item 11).
                assert_eq!(
                    registered(&registry, table, "engine_build_info"),
                    format!("canned-{acts}"),
                    "[{table}]"
                );
                current_is_registered |= *acts == acts_digest();
            }
        }
        assert!(
            current_is_registered,
            "no canned substrate is registered for the acts this crate plays, {}",
            acts_digest()
        );
        // Every canned entry the text declares was read: a line the scan
        // cannot parse drops its entry out of this check, and is caught here.
        let declaring = |key: &str, value: &str| {
            REGISTRY
                .lines()
                .filter(|line| line.trim_start().starts_with(key) && line.contains(value))
                .count()
        };
        assert_eq!(servers, declaring("entry_type", "\"canned-server\""));
        assert_eq!(substrates, declaring("weights_kind", "\"canned\""));
        assert!(servers > 0 && substrates > 0, "no canned entry was read");
    }

    #[test]
    fn the_regimen_names_the_substrate_that_plays_these_acts() {
        // `dev-loop.toml` cites a substrate and its hardware; both are now
        // checked against the acts, not only copied.
        let registry = tables(REGISTRY);
        let regimen = &tables(DEV_LOOP)[""];
        let substrate = format!("substrate.{}", regimen["substrate"]);
        assert_eq!(
            registered(&registry, &substrate, "weights_acts_sha256"),
            acts_digest(),
            "[{substrate}]"
        );
        let equipment = format!(
            "equipment.{}",
            registered(&registry, &substrate, "equipment")
        );
        assert_eq!(
            registered(&registry, &equipment, "hardware_fingerprint"),
            regimen["substrate_hardware"]
        );
        assert_eq!(
            regimen["substrate_hardware"],
            hardware_fingerprint(&acts_digest())
        );
    }

    #[test]
    fn the_digest_the_record_carries_is_the_digest_of_the_acts_that_were_played() {
        assert_eq!(
            acts_digest(),
            digest_of(&acts()),
            "the wiring, and the only reason a caller may take one for the other"
        );
    }

    #[test]
    fn a_digest_that_does_not_move_with_the_acts_is_not_an_identity() {
        // The failure this exists for: `digest_of` returning a constant, or
        // hashing something other than what it was handed. Both leave every
        // other test in this repository passing, because the record and the
        // test that reads it would ask the SAME function and get the same
        // wrong answer.
        let played = acts();
        let mut one_reply_different = played.clone();
        one_reply_different[0] = Act::Answer("something else entirely".to_owned());
        assert_ne!(
            digest_of(&played),
            digest_of(&one_reply_different),
            "a server that answers differently is a different server"
        );

        assert_ne!(
            digest_of(&played),
            digest_of(&[]),
            "and a server with no acts at all is not this one"
        );
    }

    #[test]
    fn the_order_the_acts_are_played_in_is_part_of_the_identity() {
        let played = acts();
        let mut swapped = played.clone();
        swapped.swap(0, 1);
        assert_ne!(
            digest_of(&played),
            digest_of(&swapped),
            "the acts are played IN ORDER, so two orders are two servers"
        );
    }

    #[test]
    fn a_body_that_spells_the_separators_is_still_one_act() {
        // What the length prefix is for, and the case that shows it. An
        // earlier version of this test compared `["ab", "c"]` with
        // `["a", "bc"]`; both survive without the prefix, because the act
        // terminator already falls between them -- it was a guard that could
        // not fire, and dropping the prefix proved it by passing.
        //
        // A body containing the delimiters is the collision. Without the
        // length in front, ONE act whose text spells the end of an act and the
        // start of the next renders to exactly the bytes that TWO acts do.
        assert_ne!(
            digest_of(&[Act::Answer("x;\nanswer;y".to_owned())]),
            digest_of(&[Act::Answer("x".to_owned()), Act::Answer("y".to_owned())]),
            "a server that answers once and a server that answers twice"
        );
        // And across variants, whose payloads are written into the same field
        // positions: a status body and an answer body are different acts.
        assert_ne!(
            digest_of(&[Act::Answer("x".to_owned())]),
            digest_of(&[Act::Status(200, "x".to_owned())]),
        );
        assert_ne!(
            digest_of(&[Act::Stall(Duration::from_secs(1), "x".to_owned())]),
            digest_of(&[Act::Stall(Duration::from_secs(2), "x".to_owned())]),
            "a wait is a property of the act, not decoration on it"
        );
    }

    /// The rehearsal regimen names the stream-replay substrate and the
    /// fingerprint of the acts the replay plays (#411).
    #[test]
    fn the_rehearsal_regimen_names_the_stream_replay_and_its_acts() {
        const REPLAY: &str = include_str!("../../drive/replay.toml");
        let value = |key: &str| {
            REPLAY
                .lines()
                .find_map(|line| line.strip_prefix(&format!("{key} = \"")))
                .and_then(|rest| rest.strip_suffix('"'))
                .unwrap_or_else(|| panic!("replay.toml declares no {key}"))
        };
        assert_eq!(value("substrate"), "canned-replay-tools");
        assert_eq!(
            value("substrate_hardware"),
            hardware_fingerprint(&super::replay_tools_digest())
        );
    }

    /// The tool-turn replay is cited (`projection::CITED`) because in each
    /// of its captures the server's `usage` equals its `timings`: completion
    /// tokens are `predicted_n`, prompt tokens `prompt_n + cache_n`.
    #[test]
    fn the_tool_turn_replays_usage_is_its_timings() {
        let last = |capture: &str, key: &str| -> u64 {
            let at = capture
                .rfind(&format!("\"{key}\":"))
                .unwrap_or_else(|| panic!("no {key}"));
            capture[at + key.len() + 3..]
                .chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
                .parse()
                .unwrap_or_else(|why| panic!("{key}: {why}"))
        };
        for bytes in [super::REPLAYED_CALL, super::REPLAYED_ANSWER] {
            let capture = String::from_utf8_lossy(bytes);
            assert_eq!(
                last(&capture, "completion_tokens"),
                last(&capture, "predicted_n")
            );
            assert_eq!(
                last(&capture, "prompt_tokens"),
                last(&capture, "prompt_n") + last(&capture, "cache_n")
            );
        }
    }
}
