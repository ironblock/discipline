//! A driven session's record, projected from its own log (#157, ruled).
//!
//! One source: the log `serve` streams and writes is what the record is
//! made from, at the session's end, and nothing else is consulted but the
//! regime it ran under and which engine served it. What the record cannot
//! spell is NAMED, never dropped: each such fact is an [`Unspellable`],
//! with its reason and, for a response, its text.
//!
//! # The counts
//!
//! A record's `response.output_tokens` and `turn.prefill_tokens` are
//! derived from the server's `timings` (`predicted_n`; `prompt_n +
//! cache_n`) for an engine in [`CITED`]: the engines on which the server's
//! `usage` was measured equal to its `timings`, on every capture
//! ([`MEASUREMENT`]). For any other engine they are the server's own
//! `usage` (`completion_tokens`; `prompt_tokens`) when the response carries
//! it (#645), and never a number derived from timings nobody measured
//! equal. Each count names what counted it (`output_from`,
//! `prefill_from`). A count neither gives is absent, named in the sidecar,
//! and its row is kept: no later row is lost with it (#645).
//!
//! # Head changes
//!
//! A live record names every change of a lane's head between its requests
//! (`prefix.changed`). The log carries each request's head digest, and the
//! trunk it was built from is in the log too: the session's head, then each
//! answered turn's ask and answer, appended as the session appends them.
//! Each request's shape is rebuilt from that -- `serve`'s trunk has no tools
//! and no template arguments, which is ASSERTED by the check, not assumed:
//! only where `client::head` over the rebuilt shape gives the logged digest
//! does the row carry its diff. Anywhere else it is `unattributed`, with
//! nothing guessed, and the mismatch is named (ruled on #157).

use std::collections::{BTreeMap, BTreeSet};

use crate::client::head::Head;
use crate::client::shape::{
    EFFORT, Limits, Message, RequestShape, Role, SamplerCard, ToolCall, ToolDefinition,
};
use crate::formats::log::{self, Event as Line, Lane};
use crate::formats::record::json::Decimal;
use crate::formats::record::{
    self, Count, CountSource, Event, Execution, PrefixReason, Regime, Source,
};

use super::registry::Identity;

/// Where the equality of `usage` and `timings` was measured (#157).
pub const MEASUREMENT: &str =
    "https://github.com/ironblock/discipline/issues/157#issuecomment-5941593602";

/// The engines the measurement covers: a commit prefix, or an
/// `engine_build_info` literal together with the binary measured. A literal
/// alone names no engine (every prebuilt release of a fork may report
/// `b0-unknown-dirty`), so it cites only beside the `engine_identity` the
/// captures were taken on (#264's review).
pub const CITED: &[Engine] = &[
    Engine::Commit("e7051ef"),
    Engine::Commit("4df29be"),
    Engine::Literal(
        "b0-unknown-dirty",
        "980845d60ae7a820f5e2a8b7081727a242b35d3ca8a4021a6fb1240f4a0aa3d4",
    ),
    // The stream-replay substrate (#411): it plays an `e7051ef` capture,
    // byte for byte, so its `usage` and `timings` are that capture's, which
    // the measurement covers. Its literal and acts digest, as
    // `canned::replay_build_info` and `canned::replay_digest` compute them.
    Engine::Literal(
        "canned-2087aa015ae2a2a05b36adedc25902d605ac2b2c461ef9139747a25ca1e566f8",
        "2087aa015ae2a2a05b36adedc25902d605ac2b2c461ef9139747a25ca1e566f8",
    ),
    // The tool-turn replay: two `e486f80` captures, in each of which
    // `usage` equals `timings` (`canned::tests::the_tool_turn_replays_usage_
    // is_its_timings`), as `canned::replay_tools_build_info` computes it.
    Engine::Literal(
        "canned-7336cc7fed1f2e64c6095c49f73317c9b30be3ba8d22d7cf3bf8fc2bc62c6966",
        "7336cc7fed1f2e64c6095c49f73317c9b30be3ba8d22d7cf3bf8fc2bc62c6966",
    ),
];

/// An engine, as the registry pins it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    /// A commit, by a prefix of its hash.
    Commit(&'static str),
    /// A `build_info` literal, exactly, and the sha256 of the engine binary
    /// it was measured on (the registry's `engine_identity`).
    Literal(&'static str, &'static str),
}

/// Which cited engine `identity` is, if any: its `engine_build_info`
/// literal and its engine's digest when it declares a literal (checked
/// first, as the engine check does), else its `engine_commit`.
#[must_use]
pub fn cited(identity: &Identity) -> Option<Engine> {
    CITED
        .iter()
        .copied()
        .find(|engine| match (engine, &identity.engine_build_info) {
            (Engine::Literal(literal, binary), Some(declared)) => {
                declared == literal && identity.engine.version_or_digest == *binary
            }
            (Engine::Commit(prefix), None) => identity
                .engine_commit
                .as_deref()
                .is_some_and(|commit| commit.starts_with(prefix)),
            (Engine::Literal(..), None) | (Engine::Commit(_), Some(_)) => false,
        })
}

impl Engine {
    /// How the sidecar names it.
    #[must_use]
    pub fn describes(self) -> String {
        match self {
            Self::Commit(prefix) => format!("commit {prefix}"),
            Self::Literal(literal, binary) => {
                format!("build_info {literal}, engine binary sha256 {binary}")
            }
        }
    }
}

/// The sidecar beside a record (ruled on #157): everything the record could
/// not spell, and -- when counts were derived -- the engine and the
/// measurement they were derived on. Canonical JSON, one line.
#[must_use]
pub fn sidecar(projection: &Projection) -> String {
    let mut out = String::new();
    crate::formats::record::json::render(&sidecar_value(projection), &mut out);
    out
}

/// [`sidecar`], as a value.
#[must_use]
pub fn sidecar_value(projection: &Projection) -> crate::formats::record::json::Value {
    use crate::formats::record::json::Value;
    let mut fields = BTreeMap::new();
    if let Some(engine) = projection.engine {
        fields.insert("engine".to_owned(), Value::String(engine.describes()));
        fields.insert(
            "measurement".to_owned(),
            Value::String(MEASUREMENT.to_owned()),
        );
    }
    let items = projection
        .unspellable
        .iter()
        .map(|item| {
            let mut object = BTreeMap::from([
                (
                    "seq".to_owned(),
                    Value::Integer(i64::try_from(item.seq).unwrap_or(i64::MAX)),
                ),
                ("kind".to_owned(), Value::String(item.kind.to_owned())),
                ("why".to_owned(), Value::String(item.why.clone())),
            ]);
            if let Some(text) = &item.text {
                object.insert("text".to_owned(), Value::String(text.clone()));
            }
            Value::Object(object)
        })
        .collect();
    fields.insert("unspellable".to_owned(), Value::Array(items));
    // What the read-back repaired, and why it refused, when it did (#645):
    // absent otherwise, so a record that read back first time has the
    // sidecar it always had.
    if !projection.repairs.is_empty() {
        fields.insert(
            "repairs".to_owned(),
            Value::Array(
                projection
                    .repairs
                    .iter()
                    .map(|repair| {
                        Value::Object(BTreeMap::from([
                            (
                                "at_request".to_owned(),
                                Value::String(repair.at_request.clone()),
                            ),
                            ("why".to_owned(), Value::String(repair.why.clone())),
                        ]))
                    })
                    .collect(),
            ),
        );
    }
    if let Some(refusal) = &projection.refusal {
        fields.insert("refusal".to_owned(), Value::String(refusal.clone()));
    }
    // Each shadow warrant's fires and acts (#1031): absent with none.
    if !projection.shadows.is_empty() {
        let count = |many: usize| Value::Integer(i64::try_from(many).unwrap_or(i64::MAX));
        fields.insert(
            "shadows".to_owned(),
            Value::Object(
                projection
                    .shadows
                    .iter()
                    .map(|(why, counted)| {
                        (
                            (*why).to_owned(),
                            Value::Object(BTreeMap::from([
                                ("fires".to_owned(), count(counted.fires)),
                                ("acts".to_owned(), count(counted.acts)),
                            ])),
                        )
                    })
                    .collect(),
            ),
        );
    }
    // An offline projection's gaps (#879): absent for serve's own.
    if !projection.unfilled.is_empty() {
        fields.insert(
            "unfilled".to_owned(),
            Value::Object(
                projection
                    .unfilled
                    .iter()
                    .map(|(field, why)| (field.clone(), Value::String(why.clone())))
                    .collect(),
            ),
        );
    }
    Value::Object(fields)
}

/// A fact the record could not spell, named rather than dropped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unspellable {
    /// The log line it came from.
    pub seq: u64,
    /// The log line's kind.
    pub kind: &'static str,
    /// Why the record cannot carry it.
    pub why: String,
    /// The text the line carried, when it carried any: a response's answer,
    /// a cancelled call's partial, a failure's message.
    pub text: Option<String>,
}

/// The record's rows, and everything the record could not spell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Projection {
    /// The rows, in the log's order.
    pub events: Vec<Event>,
    /// What the rows do not carry.
    pub unspellable: Vec<Unspellable>,
    /// The cited engine the counts were derived on, or `None` when none was.
    pub engine: Option<Engine>,
    /// What [`read_back`] repaired before the record read back (#645): a
    /// row the projection should have written, added in its honest form.
    pub repairs: Vec<Repair>,
    /// Why the record did not read back, when it did not and nothing in
    /// [`read_back`]'s table could repair it (#645): the projected rows are
    /// kept beside it, never passed off as a record.
    pub refusal: Option<String>,
    /// What a projection made offline from a finished log left out because
    /// only the running session held it (#879), each with why: a field's
    /// dotted name, and the reason.
    pub unfilled: BTreeMap<String, String>,
    /// Each shadow warrant's counts (#1031), by its tag: fires, the
    /// `fork.shadowed` lines, and acts, the ones a suggestion accepted. The
    /// start line's `interview_shadow_offer` lever says whether they were
    /// offered at all.
    pub shadows: BTreeMap<&'static str, ShadowCount>,
}

/// One shadow warrant's two numbers (#1031), never one rate.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ShadowCount {
    /// The shadows it logged.
    pub fires: usize,
    /// Of them, the ones the operator accepted as a suggestion.
    pub acts: usize,
}

/// Each shadow warrant's fires and acts in `lines` (#1031).
fn shadow_counts(lines: &[log::Line]) -> BTreeMap<&'static str, ShadowCount> {
    let mut whys = BTreeMap::new();
    let mut counts: BTreeMap<&'static str, ShadowCount> = BTreeMap::new();
    for line in lines {
        match &line.event {
            Line::ForkShadowed { why, .. } => {
                whys.insert(line.seq, why.tag());
                counts.entry(why.tag()).or_default().fires += 1;
            }
            Line::Suggestion {
                shadow,
                outcome: log::SuggestionOutcome::Accepted,
                ..
            } => {
                if let Some(why) = whys.get(shadow) {
                    counts.entry(why).or_default().acts += 1;
                }
            }
            _ => {}
        }
    }
    counts
}

/// What [`kept`] wrote for a projection (#645).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kept {
    /// The record, which read back, as written.
    Record(String),
    /// The projected rows that did not read back, kept at `path` beside the
    /// record and never passed off as one, and the reader's refusal.
    Refused {
        /// Where they were kept: `<record>.refused.jsonl`.
        path: String,
        /// The rows, as written there.
        rows: String,
        /// The reader's refusal, in words.
        refusal: String,
    },
}

/// `projection` kept beside the record at `path` (#645): read back through
/// [`read_back`]'s repairs and written to `record`; or, refused, its rows
/// written to `<path>.refused.jsonl` with `record` left empty -- so the
/// projection is never lost. Either way the sidecar, `<path>.unspellable.json`,
/// names the repairs or the refusal; it is returned with its path.
///
/// # Errors
///
/// A file that could not be written.
pub fn kept(
    projection: &mut Projection,
    path: &str,
    record: &mut std::fs::File,
) -> Result<(Kept, String, String), String> {
    let kept = match read_back(projection) {
        Ok(text) => {
            record
                .set_len(0)
                .and_then(|()| std::io::Write::write_all(record, text.as_bytes()))
                .map_err(|why| format!("{path}: {why}"))?;
            Kept::Record(text)
        }
        Err(refusal) => {
            projection.refusal = Some(refusal.clone());
            let rows = crate::formats::record::render(&crate::formats::record::Record {
                events: projection.events.clone(),
            });
            let refused = format!("{path}.refused.jsonl");
            std::fs::write(&refused, &rows).map_err(|why| format!("{refused}: {why}"))?;
            record.set_len(0).map_err(|why| format!("{path}: {why}"))?;
            Kept::Refused {
                path: refused,
                rows,
                refusal,
            }
        }
    };
    let sidecar = sidecar(projection) + "\n";
    let sidecar_path = format!("{path}.unspellable.json");
    std::fs::write(&sidecar_path, &sidecar).map_err(|why| format!("{sidecar_path}: {why}"))?;
    Ok((kept, sidecar_path, sidecar))
}

/// A row [`read_back`] added (#645): which refusal it answered, and what.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repair {
    /// The request it was added at.
    pub at_request: String,
    /// The refusal it answered, and the row it added, as a sentence.
    pub why: String,
}

/// The record `projection`'s rows render to, read back by
/// [`crate::formats::record::parse`] -- after the repairs its table allows,
/// each recorded in [`Projection::repairs`] (#645). The table holds only
/// refusals of a MISSING row, whose honest form is known: a `prefix.changed`
/// the record's reader proves was owed and the projection did not write
/// (`ChangeNotNamed`) is added at its request as `unattributed`, which is
/// what the projection writes for a move it cannot attribute. Every other
/// refusal is a row that contradicts the record, which no repair can make
/// true: it is the `Err`, in words, and nothing is repaired around it.
///
/// # Errors
///
/// The reader's refusal that the table does not repair.
pub fn read_back(projection: &mut Projection) -> Result<String, String> {
    use crate::formats::record::{
        self, ParseError, PrefixChangeError, PrefixReason, Record, StructureError,
    };
    // Each repair adds a row the reader proved owed; a reader that asked for
    // more than one per row would be a loop, not a repair.
    for _ in 0..=projection.events.len() {
        let text = record::render(&Record {
            events: projection.events.clone(),
        });
        let Err(refusal) = record::parse(&text) else {
            return Ok(text);
        };
        let ParseError::Structure(StructureError::PrefixChange(
            PrefixChangeError::ChangeNotNamed { at_request, lane },
        )) = &refusal
        else {
            return Err(format!("{refusal:?}"));
        };
        let Some(at) = projection
            .events
            .iter()
            .position(|event| matches!(event, Event::Request { id, .. } if id == at_request))
        else {
            return Err(format!("{refusal:?}"));
        };
        projection.events.insert(
            at + 1,
            Event::PrefixChanged {
                id: format!("{at_request}#prefix"),
                at_request: at_request.clone(),
                reason: PrefixReason::Unattributed,
                diff: Vec::new(),
            },
        );
        projection.repairs.push(Repair {
            at_request: at_request.clone(),
            why: format!(
                "the reader proved a move of lane `{lane}`'s head at `{at_request}` that no \
                 row named (ChangeNotNamed); added as `unattributed`"
            ),
        });
    }
    Err("a repair the reader kept asking for".to_owned())
}

/// The client's role for a log's.
fn role_of(role: log::Role) -> Role {
    match role {
        log::Role::System => Role::System,
        log::Role::User => Role::User,
        log::Role::Assistant => Role::Assistant,
    }
}

/// The record id of the request logged at `seq`.
fn request_id(seq: u64) -> String {
    format!("q/{seq}")
}

/// The record's spelling of the log's `timings`, or `None` when a value is
/// past what the record can spell.
fn timings_of(timings: &log::Timings) -> Option<record::Timings> {
    let count = |n: Option<u64>| match n {
        None => Some(None),
        Some(n) => Count::new(n).ok().map(Some),
    };
    let millis = |m: &Option<log::Millis>| match m {
        None => Some(None),
        Some(m) => {
            let text = m.as_str();
            match text.parse::<u64>() {
                Ok(n) if n.to_string() == text => {
                    Count::new(n).ok().map(|n| Some(record::Millis::Whole(n)))
                }
                _ => Decimal::new(text).map(|d| Some(record::Millis::Exact(d))),
            }
        }
    };
    Some(record::Timings {
        prompt_n: count(timings.prompt_n)?,
        cache_n: count(timings.cache_n)?,
        prompt_ms: millis(&timings.prompt_ms)?,
        predicted_n: count(timings.predicted_n)?,
        predicted_ms: millis(&timings.predicted_ms)?,
        draft_n: count(timings.draft_n)?,
        draft_n_accepted: count(timings.draft_n_accepted)?,
    })
}

/// A response's `output_tokens` and what counted it, or why it has none
/// (#645): `predicted_n` on a cited engine, else the server's own `usage`.
fn output_tokens(
    usage: Option<&log::Usage>,
    timings: Option<&log::Timings>,
    engine: Option<Engine>,
) -> Result<(Count, CountSource), &'static str> {
    let bounded = |n: u64| Count::new(n).map_err(|_| "a count past the record's bound");
    if engine.is_some()
        && let Some(predicted) = timings.and_then(|timings| timings.predicted_n)
    {
        return Ok((bounded(predicted)?, CountSource::Timings));
    }
    if let Some(usage) = usage {
        return Ok((bounded(usage.completion_tokens)?, CountSource::Usage));
    }
    Err(if engine.is_some() {
        "the server reported no predicted_n and no usage"
    } else {
        "equality unmeasured for this engine, and the server reported no usage"
    })
}

/// A turn's `prefill_tokens` and what counted it, or why it has none
/// (#645): on a cited engine its trunk response's `prompt_n + cache_n`,
/// both as the server reported them; else the server's own `usage`
/// `prompt_tokens`, the cached share included. A hosted API's response,
/// which carries `usage` and no timings, is counted the same way: its
/// whole prompt, uncached, read and written (#555).
fn prefill_tokens(
    usage: Option<&log::Usage>,
    timings: Option<&log::Timings>,
    engine: Option<Engine>,
) -> Result<(Count, CountSource), &'static str> {
    if engine.is_some()
        && let Some((Some(prompt), Some(cache))) =
            timings.map(|timings| (timings.prompt_n, timings.cache_n))
    {
        return prompt
            .checked_add(cache)
            .and_then(|total| Count::new(total).ok())
            .map(|count| (count, CountSource::Timings))
            .ok_or("a count past the record's bound");
    }
    if let Some(usage) = usage {
        return Count::new(usage.prompt_tokens)
            .map(|count| (count, CountSource::Usage))
            .map_err(|_| "a count past the record's bound");
    }
    Err(if engine.is_some() {
        "its trunk response carried no prompt_n and cache_n, and no usage"
    } else {
        "equality unmeasured for this engine, and the server reported no usage"
    })
}

/// The record `lines` project to, under `regime`, on `engine`.
///
/// # Errors
///
/// When the log does not begin with its session, or a request carries no
/// `head_sha256`: a live record's request names the head it sent, and
/// record validation refuses one that does not.
pub fn project(
    lines: &[log::Line],
    regime: &Regime,
    engine: Option<Engine>,
) -> Result<Projection, String> {
    project_in(lines, regime, engine, None)
}

/// [`project`], reading each `ask`'s attached files back from `recording`,
/// the directory their `path`s are relative to (#372): a head the
/// operator's image rode in is rebuilt with it, through the one
/// [`crate::client::attach`] the loop sent it with. With no `recording`, or
/// a copy that is missing or not its digest, that head is named
/// unattributed with the reason.
///
/// # Errors
///
/// As [`project`].
pub fn project_in(
    lines: &[log::Line],
    regime: &Regime,
    engine: Option<Engine>,
    recording: Option<&std::path::Path>,
) -> Result<Projection, String> {
    // A turn that was taken back has no row.
    let lines = &*log::holding(lines);
    let Some(log::Line {
        event:
            Line::SessionStart {
                fork_delivery,
                tool_output,
                levers,
                phase_document,
                run,
                rehearsing_as,
                carried_from,
                resumed_from,
                ..
            },
        ..
    }) = lines.first()
    else {
        return Err("the log does not begin with its session".to_owned());
    };
    let substrate = regime
        .substrates
        .first()
        .map(|substrate| substrate.id.clone())
        .ok_or("the regime declares no substrate")?;
    let mut walk = walk_of(lines, (substrate, engine), recording)?;
    for line in &lines[1..] {
        walk.line(line)?;
    }
    // A warm no meditation line followed: its head is not rebuilt.
    walk.resolve_warm(false);
    let mut events = vec![Event::Start {
        regime: Box::new(regime.clone()),
        source: Source::Live,
        regimen_sha256: None,
        // The fork delivery lever's state, as `session.start` names it.
        fork_delivery: *fork_delivery,
        // The tool output cap, as `session.start` names it (#554).
        tool_output: *tool_output,
        // Each lever's state, as `session.start` names it (#573): the
        // record's start says what the log says.
        levers: levers.clone(),
        phase: phase_document.as_ref().map(phase_named),
        // #583: the version this crate writes, spelling it `meditation`.
        version: Some(crate::formats::record::VERSION),
        // Which repeat of which script, as `session.start` names it (#910).
        run: run.clone(),
        // The rung a rehearsal ran under the declarations of (#926).
        rehearsing_as: rehearsing_as.clone(),
        carried_from: carried_from.clone(),
        resumed_from: resumed_from.as_ref().map(|from| {
            Box::new(record::ResumedFrom {
                log_sha256: from.log_sha256.clone(),
                turns: from.turns,
            })
        }),
    }];
    events.extend(walk.events);
    Ok(Projection {
        events,
        unspellable: walk.unspellable,
        engine,
        repairs: Vec::new(),
        refusal: None,
        unfilled: BTreeMap::new(),
        shadows: shadow_counts(lines),
    })
}

/// How the conversation stands where `lines` end, for a session that is
/// carried from the meditation made there; and the turns that leave nothing in
/// it: what was told in one of them was told to nobody. A turn that still ran
/// is one of them, unless it `rides` on (#1151). The conversation's messages
/// are left out, since that meditation kept them as `trunk`, which takes on
/// the operator's wraps that no request had carried yet. No head is checked,
/// since a session may be carried from a log that does not rebuild. `None`,
/// where the lines do not walk.
#[must_use]
pub fn before_a_carry(
    lines: &[log::Line],
    recording: Option<&std::path::Path>,
    trunk: &mut Vec<Message>,
    rides: bool,
) -> Option<(Standing, BTreeSet<u32>)> {
    let (mut nothing, mut running) = (BTreeSet::new(), None);
    let mut walk = walk_of(lines, (String::new(), None), recording).ok()?;
    walk.heads_from = u64::MAX;
    for line in lines.iter().skip(1) {
        walk.line(line).ok()?;
        match line.event {
            Line::Ask { turn, .. } => running = Some(turn),
            Line::TurnSettled { turn, .. } => {
                nothing.insert(turn);
                running = None;
            }
            _ => {}
        }
    }
    let gone = running.filter(|_| !rides);
    nothing.extend(gone);
    nothing.retain(|turn| !walk.kept.contains(turn));
    let (unheard, answered) = walk.unsaid();
    std::mem::swap(&mut walk.trunk, trunk);
    walk.waiting_wraps(lines);
    std::mem::swap(&mut walk.trunk, trunk);
    let standing = Standing {
        gone,
        joined: walk.kept,
        unheard,
        answered,
        ..Standing::default()
    };
    Some((standing, nothing))
}

/// The walk over `lines`, set up from their `session.start`, before it has
/// walked any line after it: the session's model, tools, template
/// arguments and head, where its notes ride, and the phase it opened in.
fn walk_of<'a>(
    lines: &'a [log::Line],
    (substrate, engine): (String, Option<Engine>),
    recording: Option<&std::path::Path>,
) -> Result<Walk<'a>, String> {
    let Some(log::Line {
        event:
            Line::SessionStart {
                version,
                model,
                head,
                tools,
                phases,
                template_kwargs,
                levers,
                bash_timeout_ms,
                notes_in_the_ask,
                compaction_persists,
                phase_document,
                carried_from,
                resumed_from,
                mcp_servers,
                mcp_results,
                ..
            },
        ..
    }) = lines.first()
    else {
        return Err("the log does not begin with its session".to_owned());
    };
    let mut walk = Walk::over(lines, substrate, engine);
    walk.recording = recording.map(std::path::Path::to_path_buf);
    // From v38 (#1050) the phase tool's `to` is an enum of the session's
    // phases, and a refill's ground rules close with the phase's moves.
    walk.version = *version;
    let library = (*version >= 38).then(|| phases.clone().unwrap_or_default());
    walk.tools = servers_tools(mcp_servers.as_deref(), recording).and_then(|theirs| {
        tools_of(
            tools.as_deref().unwrap_or_default(),
            *bash_timeout_ms,
            capture_contract_of(levers.as_ref()),
            library.as_deref(),
            &theirs,
        )
    });
    walk.mcp_results.clone_from(mcp_results);
    walk.template_kwargs = kwargs_of(template_kwargs.as_ref());
    walk.model.clone_from(model);
    // Where its notes ride (#609): in the ask's message, from this build on.
    walk.notes_in_the_ask = notes_in_the_ask.unwrap_or(false);
    walk.compaction_persists = compaction_persists.unwrap_or(false);
    walk.head = head
        .iter()
        .map(|message| Message::new(role_of(message.role), message.content.clone()))
        .collect();
    walk.trunk.clone_from(&walk.head);
    // A carried session's trunk (#1151's re-review), as it was started from
    // it: kept beside the log by the digest its start names -- the rerooted
    // text's, else the variant's, else the kept trunk's.
    if let (Some(from), Some(dir)) = (carried_from, recording) {
        let answered = |sha256: &String| super::resume::answered(dir, sha256);
        let answered = from.beside_sha256.as_ref().and_then(answered);
        walk.taken = answered.unwrap_or_default().then_some(0);
        let digests = from
            .rerooted
            .as_ref()
            .map(|rerooted| rerooted.trunk_sha256.clone())
            .into_iter()
            .chain(from.variant_sha256.clone())
            .chain(std::iter::once(from.trunk_sha256.clone()));
        if let Some(trunk) = digests
            .into_iter()
            .find_map(|sha256| kept_messages(dir, &sha256))
        {
            // Before log v58 its next refill took that one for a turn.
            walk.refilled = walk.version >= log::BESIDE_A_CARRY
                && trunk
                    .get(walk.head.len())
                    .is_some_and(crate::meditation::render::is_refill);
            walk.trunk = trunk;
        }
    }
    // The conversation that a session goes on with from another's end (v55),
    // kept the same way, and what its start says of it.
    if let (Some(from), Some(dir)) = (resumed_from, recording) {
        match kept_messages(dir, &from.trunk_sha256) {
            Some(trunk) => {
                walk.refilled = from.refilled;
                walk.tangent_trunk = from.tangent.as_ref().map(|(_, messages)| {
                    let messages = usize::try_from(*messages).unwrap_or(usize::MAX);
                    trunk[..messages.min(trunk.len())].to_vec()
                });
                // Before log v58 nothing says whether its end was answered. What
                // was said there was, since the rest came back.
                let said = || trunk.last().is_some_and(|last| last.steered);
                let answered = super::resume::answered(dir, &from.beside_sha256);
                walk.taken = answered.unwrap_or_else(said).then_some(0);
                walk.trunk = trunk;
            }
            None => {
                walk.trunk_unrebuilt = Some(format!(
                    "the conversation that the session started from, files/{}, is not kept \
                     beside the log",
                    from.trunk_sha256
                ));
            }
        }
    }
    // The phase it opened in (#787), which the start row names.
    walk.phase = phase_document.as_ref().map(phase_named);
    walk.phase_named.clone_from(&walk.phase);
    Ok(walk)
}

/// Whether the session of `every` line of a log asked nobody any more before a call,
/// where the log stops: it never did, or the operator had said yes to everything. That
/// holds on where the turn is taken back in which they said it. An older yes for the
/// session says why, and was for one kind of command.
fn asked_nobody(every: &[log::Line]) -> bool {
    every.iter().any(|line| match &line.event {
        Line::SessionStart { approvals_off, .. } => *approvals_off == Some(true),
        Line::ToolCall { approval, .. } => approval
            .as_ref()
            .is_some_and(|given| given.scope == log::ApprovalScope::Session && given.why.is_none()),
        _ => false,
    })
}

/// A session's conversation as it stood where its log stops ([`standing`]):
/// what its next request would have sent, before the ask it was sent for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Standing {
    /// The messages after the session's head.
    pub messages: Vec<Message>,
    /// Whether the first of them is a meditation's refill.
    pub refilled: bool,
    /// How many of them stood where the open tangent began, when one is open.
    pub tangent: Option<usize>,
    /// The last turn, when nothing of it stands in the conversation: it was
    /// cancelled before the model said a word, or it failed or the log stops
    /// before a call of it had run.
    pub gone: Option<u32>,
    /// The turns of this log that joined the conversation. What was told with
    /// the message of any other was told to nobody.
    pub joined: BTreeSet<u32>,
    /// What the operator said since the conversation's last calls, where no
    /// answered request has held it. It stands there while its session runs, and
    /// no longer: it comes back to them.
    pub unheard: Vec<Message>,
    /// Whether an answered request has held the end of the conversation
    /// ([`super::refused`]).
    pub answered: bool,
    /// Whether the last turn stands there with no answer: it was cancelled or
    /// it failed, or the log stops in the middle of it once a call of it had
    /// run. Then its ask, and every step whose answer the log holds, stand
    /// there as a turn that failed leaves them.
    pub cut_short: bool,
}

/// The conversation `lines` leave, rebuilt from them as every trunk head is
/// ([`walked`]), what was attached to it read back from `recording`. They are the ones
/// that hold of `every` line that the log has ([`log::holding`]).
///
/// A call that has no result, since the log stopped while it ran or before,
/// is answered as the session answers one that a cancel reached before it
/// ran ([`super::session::UNRECORDED_CALL`]), so that no call is left
/// without its result.
///
/// # Errors
///
/// When the log does not begin with its session; or, in one clause, why the
/// conversation cannot be rebuilt from it.
pub fn standing(
    (lines, every): (&[log::Line], &[log::Line]),
    recording: Option<&std::path::Path>,
) -> Result<Standing, String> {
    let (mut walk, unchecked) = walked(lines, recording)?;
    walk.waiting_wraps(lines);
    let (gone, cut_short) = walk.last_turn(lines, asked_nobody(every));
    // What the server refused last would be refused again, whatever its log's
    // version made of it.
    let last = walk.asks.keys().next_back().copied();
    let mut unheard = last.map_or_else(Vec::new, |turn| walk.leave_out(turn));
    let (said, answered) = walk.unsaid();
    unheard.extend(said);
    if let Some(why) = unchecked.or_else(|| walk.trunk_unrebuilt.clone()) {
        return Err(why);
    }
    let head = walk.head.len();
    let mut messages = walk.trunk.split_off(head.min(walk.trunk.len()));
    // A log from before a refill was a message of its own (#597) holds it in
    // the system prompt, which the session that goes on writes anew.
    if let Some(sent) = &walk.in_the_head {
        messages.insert(0, crate::meditation::render::refill_message(sent));
    }
    let refilled = walk.in_the_head.is_some()
        || walk.refilled
        || (was_carried(lines)
            && messages
                .first()
                .is_some_and(crate::meditation::render::is_refill));
    Ok(Standing {
        messages,
        refilled,
        tangent: walk
            .tangent_trunk
            .map(|trunk| trunk.len().saturating_sub(head)),
        gone,
        joined: walk.kept,
        unheard,
        answered,
        cut_short,
    })
}

/// Whether the session of `lines` was started from another's refill.
fn was_carried(lines: &[log::Line]) -> bool {
    matches!(
        lines.first().map(|line| &line.event),
        Some(Line::SessionStart {
            carried_from: Some(_),
            ..
        })
    )
}

/// The conversation of a session that goes on with it ([`at_rest`]).
#[derive(Debug)]
pub struct AtRest {
    /// The whole of it, its head too, as the session holds it.
    pub trunk: Vec<Message>,
    /// The one that the open tangent's close goes back to.
    pub fork_point: Option<Vec<Message>>,
    /// The turns that joined it.
    pub joined: BTreeSet<u32>,
}

/// The conversation of a session where `lines`, the ones of its own log, end
/// between two turns, for the session itself to go on with (#1180). So nothing
/// comes back to the operator, and what they have wrapped since the last request
/// is as it was: the next request wraps it.
///
/// # Errors
///
/// As [`standing`].
pub fn at_rest(lines: &[log::Line], recording: Option<&std::path::Path>) -> Result<AtRest, String> {
    let (walk, unchecked) = walked(lines, recording)?;
    match unchecked.or(walk.trunk_unrebuilt) {
        Some(why) => Err(why),
        None => Ok(AtRest {
            trunk: walk.trunk,
            fork_point: walk.tangent_trunk,
            joined: walk.kept,
        }),
    }
}

/// The walk over `lines` to their end, and in one clause why what it holds of
/// the conversation is not what was sent, where that shows.
///
/// The head of the last trunk request is checked against its logged digest,
/// which covers everything the conversation held when it was sent but its
/// last message; and so is the trunk of a meditation made since. No earlier
/// head is checked, since the last covers what they covered.
fn walked<'a>(
    lines: &'a [log::Line],
    recording: Option<&std::path::Path>,
) -> Result<(Walk<'a>, Option<String>), String> {
    let mut walk = walk_of(lines, (String::new(), None), recording)?;
    if was_carried(lines) && walk.trunk == walk.head {
        walk.trunk_unrebuilt = Some(
            "the conversation that the session was carried with is not kept beside the log"
                .to_owned(),
        );
    }
    let last_request = lines.iter().rev().find_map(|line| match line.event {
        Line::Request {
            lane: Lane::Trunk, ..
        } => Some(line.seq),
        _ => None,
    });
    walk.heads_from = last_request.unwrap_or(u64::MAX);
    let mut unchecked = None;
    for line in &lines[1..] {
        walk.line(line)?;
        let (sent, rebuilt) = match &line.event {
            Line::Request { .. } if Some(line.seq) == last_request => (
                "the last request",
                walk.last_head
                    .as_ref()
                    .is_some_and(|(_, head)| head.is_some()),
            ),
            Line::Meditation {
                prefix_hash_after, ..
            } if last_request.is_none_or(|request| line.seq > request) => (
                "the last rebuild",
                walk.rebuilt_trunk_head(&walk.model, prefix_hash_after)
                    .is_some(),
            ),
            _ => continue,
        };
        unchecked = (!rebuilt).then(|| {
            walk.why_unrebuilt(line).unwrap_or_else(|| {
                format!(
                    "what it says of the conversation is not what {sent}, at seq {}, was sent \
                     with",
                    line.seq
                )
            })
        });
    }
    walk.resolve_warm(false);
    Ok((walk, unchecked))
}

/// The requests a ride after the meditation at `at`, an index into `lines`,
/// is checked against (#1151), each by its index in `lines`: the turn's next
/// trunk request before it settled, the line that request ended on, and the
/// next trunk request after it before another refill or tangent. The one
/// source of the lines [`riding`] checks and `carry::lines_for` reads.
#[must_use]
pub fn ride_requests(
    lines: &[log::Line],
    at: usize,
) -> (Option<usize>, Option<usize>, Option<usize>) {
    let turn = match &lines[at].event {
        Line::Meditation { at_turn, .. } => Some(*at_turn),
        _ => None,
    };
    let trunk = |line: &log::Line| {
        matches!(
            &line.event,
            Line::Request {
                lane: Lane::Trunk,
                ..
            }
        )
    };
    let Some(sent) = (at + 1..lines.len())
        .take_while(|&i| {
            !matches!(&lines[i].event, Line::TurnSettled { turn: settled, .. } if Some(*settled) == turn)
        })
        .find(|&i| trunk(&lines[i]))
    else {
        return (None, None, None);
    };
    let request = lines[sent].seq;
    let outcome = (sent + 1..lines.len()).find(|&i| match &lines[i].event {
        Line::Response { to_request, .. } => *to_request == request,
        Line::Cancelled { request: ended, .. } | Line::RequestFailed { request: ended, .. } => {
            *ended == request
        }
        _ => false,
    });
    let next = (sent + 1..lines.len())
        .take_while(|&i| {
            !matches!(
                lines[i].event,
                Line::Meditation { .. } | Line::TangentOpen { .. } | Line::TangentClose { .. }
            )
        })
        .find(|&i| trunk(&lines[i]));
    (Some(sent), outcome, next)
}

/// What rode after a refilled trunk (#1151): the running turn's ask with
/// its notes, then the steps the split kept, and the ask's files with their
/// bytes, read back from the recording.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ride {
    /// The messages, in the order they were sent after the trunk.
    pub messages: Vec<Message>,
    /// The ask's attached files, each with its bytes.
    pub files: Vec<(log::RecordedFile, Vec<u8>)>,
    /// The measured prompt of the request sent after the refill, when the
    /// log names one: its timings, or a hosted API's usage.
    pub prompt: Option<u64>,
    /// The steps the turn had taken at the refill (#1151's re-review): each
    /// earlier refill's compacted ones in the turn, then this refill's
    /// compacted and kept ones; for a log whose compactions did not persist,
    /// this refill's alone, which counted the whole turn.
    pub steps: u64,
    /// Whether the server answered the request that carried it, so that it had
    /// taken it all ([`super::refused`]).
    pub answered: bool,
    /// What the operator said that joined the turn after the refill, by its
    /// `steer` lines, in order: the last of the messages.
    pub joined: Vec<u64>,
}

/// What rode after the trunk the meditation at `seq` refilled, when it cut
/// a turn (#1151): the running turn's ask with its notes, then every step
/// the split kept, rebuilt from `lines` as every trunk head is, the ask's
/// files read back from `recording`. `None` when the meditation cut no
/// turn: it was made between turns, or before the first.
///
/// What is checked, against `trunk` (the trunk the meditation kept) and
/// the heads the log names: the turn's next trunk request after the refill
/// must have the head of `trunk` and what rode, which covers every message
/// but the last (`client::head` leaves the last out). The last is checked
/// against the next trunk request after that one, when the log sent one
/// before another refill or tangent and it still carries what rode as it
/// rode. Neither check is made where the log's tools do not rebuild here.
/// A ride with no request after the refill is not checked at all, and is
/// refused from a log that was itself carried (`carried_from`).
///
/// # Errors
///
/// When the log does not begin with its session, the line at `seq` is no
/// meditation, a line does not walk, the turn's ask cannot be rebuilt, a
/// step that rode into a carried turn is still kept, a logged head is not
/// the trunk and what rode, or the ride from a carried log is unchecked.
#[allow(clippy::too_many_lines)]
pub fn riding(
    lines: &[log::Line],
    recording: Option<&std::path::Path>,
    (seq, trunk): (u64, &[Message]),
) -> Result<Option<Ride>, String> {
    let Some(at) = lines.iter().position(|line| line.seq == seq) else {
        return Err(format!("the log has no line at seq {seq}"));
    };
    let Line::Meditation { at_turn, .. } = &lines[at].event else {
        return Err(format!("the line at seq {seq} is no meditation"));
    };
    let turn = *at_turn;
    let settled = lines[..at].iter().any(
        |line| matches!(&line.event, Line::TurnSettled { turn: settled, .. } if *settled == turn),
    );
    let asked = lines[..at]
        .iter()
        .any(|line| matches!(&line.event, Line::Ask { turn: asked, .. } if *asked == turn));
    if turn == 0 || settled || !asked {
        return Ok(None);
    }
    let carried = matches!(
        lines.first().map(|line| &line.event),
        Some(Line::SessionStart {
            carried_from: Some(_),
            ..
        })
    );
    let mut walk = walk_of(lines, (String::new(), None), recording)?;
    for line in &lines[1..=at] {
        walk.line(line)?;
    }
    // A step that rode into this turn from the log it was carried from, and
    // that this refill kept: this log does not hold it.
    if let Some(kept) = walk.ridden.get(&turn).filter(|kept| **kept > 0) {
        return Err(format!(
            "{kept} step(s) that rode into turn {turn} from the log it was carried from are \
             kept after the refill at seq {seq}, and this log does not hold them"
        ));
    }
    // The ask and steps as sent; the walk's own trunk, which the kept one
    // stands in for, and the tools, which this build sends anew, aside.
    if let Err(why) = walk.user_message(turn) {
        return Err(format!("turn {turn}'s ask: {why}"));
    }
    let joined = walk.joined_the_ask.get(&turn);
    if let Some(why) = joined.and_then(|(_, why)| why.as_ref()).or_else(|| {
        let mut steps = walk.steps.get(&turn).into_iter().flatten();
        steps.find_map(Step::unrebuilt)
    }) {
        return Err(format!("turn {turn}'s step: {why}"));
    }
    // The request the recording sent after the refill: the turn's next on
    // the trunk, before the turn settled. What the operator said joins the
    // turn between the two (v53), and rides with it.
    let (sent_at, _, next_at) = ride_requests(lines, at);
    let joins = |i: usize| {
        sent_at.is_some_and(|sent| i < sent)
            && matches!(
                lines[i].event,
                Line::Steer { .. } | Line::Steered { .. } | Line::Notice { .. }
            )
    };
    let mut since = Vec::new();
    for i in (at + 1..sent_at.unwrap_or(at + 1)).filter(|i| joins(*i)) {
        walk.line(&lines[i])?;
        if let Line::Steered { steer, .. } = lines[i].event {
            since.push(steer);
        }
    }
    let (messages, _) = walk.request_messages(turn);
    let at_trunk = walk.trunk.clone();
    let rode = messages[at_trunk.len()..].to_vec();
    let mut files = Vec::new();
    for file in walk.ask_files.get(&turn).into_iter().flatten() {
        let from = recording.map(|dir| dir.join(&file.path));
        let bytes = from
            .as_deref()
            .map(std::fs::read)
            .transpose()
            .map_err(|why| format!("{}: {why}", file.path))?
            .ok_or_else(|| format!("{}: no recording to read it back from", file.path))?;
        files.push((file.clone(), bytes));
    }
    let persists = matches!(
        lines.first().map(|line| &line.event),
        Some(Line::SessionStart {
            compaction_persists: Some(true),
            ..
        })
    );
    let steps = lines[..=at]
        .iter()
        .filter_map(|line| match &line.event {
            Line::Meditation {
                at_turn,
                turn_steps: Some(steps),
                ..
            } if *at_turn == turn => Some((line.seq, *steps)),
            _ => None,
        })
        .filter(|(at_seq, _)| persists || *at_seq == seq)
        .map(|(at_seq, steps)| steps.compacted + if at_seq == seq { steps.kept } else { 0 })
        .sum::<u64>();
    let sent_on = |carried: &[Message]| {
        let mut messages = trunk.to_vec();
        messages.extend(carried.iter().cloned());
        messages
    };
    let head_at = |i: usize| match &lines[i].event {
        Line::Request {
            head_sha256: Some(head),
            turn: of_turn,
            ..
        } => Some((lines[i].seq, *of_turn, head.clone())),
        _ => None,
    };
    let sent = sent_at
        .and_then(head_at)
        .map(|(request, _, head)| (request, head));
    let Some((request, logged)) = sent else {
        if carried {
            return Err(format!(
                "nothing was sent after the refill at seq {seq} to check what rode against, \
                 and this log was itself carried (`carried_from`): what rode is not known"
            ));
        }
        return Ok(Some(Ride {
            messages: rode,
            files,
            prompt: None,
            steps,
            answered: false,
            joined: since,
        }));
    };
    let answered = walk.outcome.get(&request).is_some_and(|outcome| {
        matches!(outcome, Line::Response { .. })
            || matches!(outcome, Line::Cancelled { partial, .. } if !partial.is_empty())
    });
    let prompt = walk
        .outcome
        .get(&request)
        .and_then(|outcome| match outcome {
            Line::Response { timings, usage, .. } => timings
                .as_ref()
                .filter(|timings| timings.prompt_n.is_some() || timings.cache_n.is_some())
                .map(|timings| timings.prompt_n.unwrap_or(0) + timings.cache_n.unwrap_or(0))
                .or_else(|| usage.as_ref().map(|usage| usage.prompt_tokens)),
            _ => None,
        });
    if walk.tools.is_err() {
        return Ok(Some(Ride {
            messages: rode,
            files,
            prompt,
            steps,
            answered,
            joined: since,
        }));
    }
    let contradicted = |request: u64| {
        format!(
            "the head the log names for request {request}, sent after the refill at seq {seq}, \
             is not the kept trunk and the turn's ask and steps rebuilt from the log: what rode \
             is not known"
        )
    };
    if walk
        .rebuilt_head(&walk.model, &sent_on(&rode), &logged)
        .is_none()
    {
        return Err(contradicted(request));
    }
    // The ride's last message, which that head leaves out: the next trunk
    // request's head covers it, when one was sent before another refill or
    // tangent and still carries what rode as it rode.
    let next = next_at.and_then(head_at);
    for i in (at + 1..next_at.unwrap_or(at + 1)).filter(|i| !joins(*i)) {
        walk.line(&lines[i])?;
    }
    if let Some((request, of_turn, logged)) = next {
        let (messages, unrebuilt) = walk.request_messages(of_turn);
        if let Some(after) = messages
            .strip_prefix(at_trunk.as_slice())
            .filter(|after| unrebuilt.is_none() && after.starts_with(&rode))
            && walk
                .rebuilt_head(&walk.model, &sent_on(after), &logged)
                .is_none()
        {
            return Err(contradicted(request));
        }
    }
    Ok(Some(Ride {
        messages: rode,
        files,
        prompt,
        steps,
        answered,
        joined: since,
    }))
}

/// The messages kept as `sha256` in `dir`'s recording, when they are there,
/// are those bytes and read as messages.
fn kept_messages(dir: &std::path::Path, sha256: &str) -> Option<Vec<Message>> {
    let bytes = std::fs::read(dir.join("files").join(sha256)).ok()?;
    if crate::digest::sha256_hex(&bytes) != sha256 {
        return None;
    }
    crate::client::shape::messages_of_json(std::str::from_utf8(&bytes).ok()?).ok()
}

/// What rode into a resumed turn after its ask (#1151's re-review), from the
/// messages: what joined the turn before its first step (v53), then the
/// steps, each an assistant message, its calls, the result shown each, and
/// what joined the turn after them.
fn ridden_steps(messages: &[Message]) -> (Vec<Message>, Vec<Step>) {
    let joined = |from: usize| -> Vec<Message> {
        messages[from..]
            .iter()
            .take_while(|message| message.role != Role::Assistant)
            .filter(|message| message.role == Role::User)
            .cloned()
            .collect()
    };
    let steps = messages
        .iter()
        .enumerate()
        .filter(|(_, message)| message.role == Role::Assistant)
        .map(|(at, said)| Step {
            request: 0,
            said: said.clone(),
            calls: said
                .tool_calls
                .iter()
                .map(|call| {
                    let shown = messages[at + 1..]
                        .iter()
                        .take_while(|message| message.role == Role::Tool)
                        .find(|message| message.tool_call_id.as_deref() == Some(call.id.as_str()))
                        .cloned();
                    (call.clone(), shown)
                })
                .collect(),
            after: (joined(at + 1), None),
            unrebuilt: None,
            unseen: false,
        })
        .collect();
    (joined(0), steps)
}

/// The walk over a log's lines after its first.
/// A phase document as a record row names it (#787).
fn phase_named(document: &log::PhaseDocument) -> crate::formats::record::PhaseNamed {
    crate::formats::record::PhaseNamed {
        name: document.name.clone(),
        sha256: document.digest.clone(),
    }
}

struct Walk<'a> {
    /// What each request (by `seq`) came to: its response, cancel or failure.
    outcome: BTreeMap<u64, &'a Line>,
    /// Each turn's trunk request, by `seq`.
    trunk_of: BTreeMap<u32, u64>,
    substrate: String,
    engine: Option<Engine>,
    events: Vec<Event>,
    unspellable: Vec<Unspellable>,
    /// The kinds with no row at all, named once each.
    named_kinds: BTreeSet<&'static str>,
    /// The model the session's requests name: its first line's, then each one
    /// that a `model.changed` line names (#1182).
    model: String,
    /// The forks that asked another model than the session's, each its model
    /// (#1182).
    asked_elsewhere: BTreeMap<u64, String>,
    /// The trunk as the session holds it: its head, then each answered
    /// turn's ask and answer -- or, after a meditation, the head refilled from the
    /// meditation's render (v6, #493).
    trunk: Vec<Message>,
    /// The session's head, from `session.start`: what a meditation refills from.
    head: Vec<Message>,
    /// The folder that its start names for what the tools of MCP servers
    /// returned (#1184).
    mcp_results: Option<String>,
    /// Each turn's ask.
    asks: BTreeMap<u32, String>,
    /// Each trunk request's turn, by `seq`.
    turn_of: BTreeMap<u64, u32>,
    /// The turns whose last trunk request the server would not take.
    not_taken: BTreeSet<u32>,
    /// The calls that came in answer to each request, by its `seq`.
    asked_for: BTreeSet<(u64, String)>,
    /// The last trunk request that the server answered; or 0, the start's own
    /// line, where the session before had an answer to it all
    /// ([`super::refused`]).
    taken: Option<u64>,
    /// The turn of each `steered` line since that answer. A refused turn's end
    /// took out what was said before it.
    said_since: Vec<u32>,
    /// The trunk's last request: its logged digest, and its head rebuilt
    /// from the log when that gave the same digest.
    last_head: Option<(String, Option<Head>)>,
    /// The forks with a row, by `seq` (v5, #374).
    forks: BTreeSet<u64>,
    /// Each fork's capture row, by the fork's `seq`: its place in `events`.
    captures: BTreeMap<u64, usize>,
    /// The directory an `ask`'s attached files are read back from (#372).
    recording: Option<std::path::PathBuf>,
    /// Each turn's attached files, from its `ask` line.
    ask_files: BTreeMap<u32, Vec<log::RecordedFile>>,
    /// Each turn's notes after its ask (v7): its `delivered` and `recalled` lines.
    notes: BTreeMap<u32, Vec<String>>,
    /// Whether the log's notes ride in their ask's message (#609).
    notes_in_the_ask: bool,
    /// Whether the log's mid-turn compactions persist (#886): absent, an
    /// earlier log's compacted steps rejoined the trunk at the settle.
    compaction_persists: bool,
    /// The phase the session is in (#787), by its document, and the one
    /// the record last named: a turn row names its phase when they differ.
    phase: Option<crate::formats::record::PhaseNamed>,
    phase_named: Option<crate::formats::record::PhaseNamed>,
    /// The tools the session's requests declared, rebuilt from
    /// `session.start`'s names (#472), or why they cannot be.
    tools: Result<Vec<ToolDefinition>, String>,
    /// The template variables every request sent, from `session.start`
    /// (v7, R1).
    template_kwargs: BTreeMap<String, crate::formats::record::json::Value>,
    /// The trunk requests that were tool steps: a `tool_call` line cites
    /// them.
    stepped: BTreeSet<u64>,
    /// The requests with a call that was given a result. The turn went on
    /// from their answers, one that its output cap ended among them (#1205).
    given: BTreeSet<u64>,
    /// The requests whose answer their output cap ended: no call of it ran.
    capped: BTreeSet<u64>,
    /// What each turn cancelled while generating had said, from its
    /// `cancelled` line (#575).
    cancelled_text: BTreeMap<u32, String>,
    /// Each turn's tool steps so far, in order: what the session sent after
    /// the ask, and what it put back on the trunk.
    steps: BTreeMap<u32, Vec<Step>>,
    /// What the operator said while a turn ran (v53), by its `steer` line:
    /// its words and the files attached to it.
    said_meanwhile: BTreeMap<u64, (String, Option<Vec<log::RecordedFile>>)>,
    /// What joined each turn after its ask and before its first step (v53),
    /// what they said during the steps a refill compacted among it.
    joined_the_ask: BTreeMap<u32, Joined>,
    /// The turn whose latest message is one that joined it (v53): the notes
    /// after it ride in that message, and not in the ask's.
    joined: Option<u32>,
    /// The steps that rode into a resumed turn from the log this one was
    /// carried from (v50, #1151), by turn, as many as no refill has
    /// compacted yet: this log holds none of them.
    ridden: BTreeMap<u32, u64>,
    /// The turns that steps of the session before rode into (#1209).
    rode: BTreeSet<u32>,
    /// Each turn's steps a window meditation compacted out of its requests
    /// (#813, #884): the session's exchange keeps them, and they rejoin the
    /// trunk with the turn when it settles. An empty list is of a turn that is
    /// over: what it ran may be compacted for good, and its ask joins the trunk
    /// all the same (#1205).
    compacted: BTreeMap<u32, Vec<Step>>,
    /// Why the trunk stopped being rebuildable, from the first turn whose
    /// attachment could not be read back: every later head names it (#471's
    /// review, NB3).
    trunk_unrebuilt: Option<String>,
    /// Whether the trunk carries a meditation's refill message after the head
    /// (#597): the turns start after it.
    refilled: bool,
    /// The version the log declares: from v38 (#1050) a refill's ground
    /// rules close with the sentence naming the phase's moves.
    version: i64,
    /// Each lane but the trunk's last logged head digest (v5, #374): a live
    /// record names every move of a lane's head, and an interview head moves
    /// with the trunk it is cut from.
    side_heads: BTreeMap<Lane, (String, Option<Head>)>,
    /// A warm request whose head waits for its meditation's line (the audit
    /// of 2026-11-11): its `seq`, its logged digest, and where its row goes.
    /// The warm sends the refilled trunk, which the meditation's line --
    /// logged after it, with the warm's timings -- is what rebuilds.
    warm_pending: Option<(u64, String, usize)>,
    /// The forks whose head is the trunk's own (#157): a whole-trunk view,
    /// on the trunk's server -- what [`Walk::side_head_change`] can rebuild.
    whole_trunk_forks: BTreeSet<u64>,
    /// Each `tool_call` line, by its `seq`: the call's id and what the trunk
    /// carried as its result -- what an operator's wrap names (#1030).
    call_lines: BTreeMap<u64, (String, Option<String>)>,
    /// Each fork's call, by its request's `seq`, and what its responses'
    /// usage counted: cache reads over whole prompts (#555).
    fork_calls: BTreeMap<u64, u64>,
    fork_cache: BTreeMap<u64, (u64, u64)>,
    /// The trunk at an open tangent's fork point (v7, #22): what its close
    /// rolls the rebuilt trunk back to, as the session's close does.
    tangent_trunk: Option<Vec<Message>>,
    /// The last turn of this log before that tangent opened.
    tangent_after: Option<u32>,
    /// The turns that joined the trunk.
    kept: BTreeSet<u32>,
    /// What the last refill carried, when it stands in the system prompt (a
    /// log before #597).
    in_the_head: Option<String>,
    /// The first trunk request, by `seq`, whose head is checked: every one,
    /// but for [`standing`].
    heads_from: u64,
}

/// One tool step of a turn (#472): what the model said, its calls, and what
/// each was given back -- the messages the session sent after it.
struct Step {
    /// The step's request, by `seq`.
    request: u64,
    /// The step's response: its text and reasoning.
    said: Message,
    /// Its calls, in order, each with the result message it was shown, when
    /// it was shown anything: `read`'s images on it, read back (#557).
    calls: Vec<(ToolCall, Option<Message>)>,
    /// What the operator said while it ran, which joined the turn after its
    /// results (v53).
    after: Joined,
    /// Why a result's image could not be read back, from the first that
    /// could not: every head that carries the step names it (#557).
    unrebuilt: Option<String>,
    /// Whether the server refused the images in its results, in the request that
    /// carried them first (v60): the model never got one of them.
    unseen: bool,
}

/// What the operator said while a turn ran and joined it at one place (v53),
/// and why an attachment among it could not be read back.
type Joined = (Vec<Message>, Option<String>);

impl Step {
    /// The messages the session sent after this step: the assistant's call
    /// message, then a result for each call that was shown one, then what
    /// joined the turn after them.
    fn messages(&self) -> Vec<Message> {
        let mut said = self.said.clone();
        said.tool_calls = self.calls.iter().map(|(call, _)| call.clone()).collect();
        let mut messages = vec![said];
        messages.extend(self.calls.iter().filter_map(|(_, shown)| shown.clone()));
        messages.extend(self.after.0.iter().cloned());
        messages
    }

    /// Why one of [`Step::messages`] could not be rebuilt, when one could
    /// not.
    fn unrebuilt(&self) -> Option<&String> {
        self.unrebuilt.as_ref().or(self.after.1.as_ref())
    }

    /// The step as a refill that kept it collapsed carries it
    /// ([`super::mcp_servers::collapsed`]), what the tools of MCP servers
    /// returned being kept in the folder `kept_in`.
    fn collapse(&mut self, kept_in: Option<&str>) {
        let by = (kept_in, self.unseen);
        for (call, shown) in &mut self.calls {
            if let Some(shown) = shown {
                *shown = super::mcp_servers::collapsed(&call.name, shown, by);
            }
        }
    }
}

/// The template variables `session.start` says every request sent (R1), as
/// a request carries them.
fn kwargs_of(
    kwargs: Option<&log::TemplateKwargs>,
) -> BTreeMap<String, crate::formats::record::json::Value> {
    use crate::formats::record::json::Value;
    let mut sent = BTreeMap::new();
    if let Some(kwargs) = kwargs {
        if let Some(thinking) = kwargs.enable_thinking {
            sent.insert("enable_thinking".to_owned(), Value::Boolean(thinking));
        }
        if let Some(effort) = &kwargs.reasoning_effort {
            sent.insert("reasoning_effort".to_owned(), Value::String(effort.clone()));
        }
        if let Some(preserve) = kwargs.preserve_thinking {
            sent.insert("preserve_thinking".to_owned(), Value::Boolean(preserve));
        }
    }
    sent
}

/// The self-capture contract set a session offered (#609), as its
/// `self_capture` lever names it (`on:every:<n>:<set>:<digest>`): `c1` for a
/// session whose lever names none, which is every session before c2.
fn capture_contract_of(
    levers: Option<&BTreeMap<String, String>>,
) -> &'static crate::dogma::capture::CaptureSet {
    levers
        .and_then(|levers| levers.get("self_capture"))
        .and_then(|word| word.split(':').nth(3))
        .and_then(crate::dogma::capture::set)
        .unwrap_or(crate::dogma::capture::DEFAULT)
}

/// The definitions of the tools of the MCP `servers` that a session was
/// started with (#1184), as they were offered: kept beside the log by the
/// digests that its start names.
fn servers_tools(
    servers: Option<&[log::McpServer]>,
    recording: Option<&std::path::Path>,
) -> Result<Vec<ToolDefinition>, String> {
    let mut tools = Vec::new();
    for server in servers.unwrap_or_default() {
        let Ok(offers) = &server.offers else {
            continue;
        };
        let read = recording
            .and_then(|dir| super::resume::kept_text(dir, &offers.sha256))
            .and_then(|text| super::mcp_servers::definitions_in(&text));
        tools.extend(read.ok_or_else(|| {
            format!(
                "the tools of the MCP server `{}`, files/{}, are not kept beside the log",
                server.name, offers.sha256
            )
        })?);
    }
    Ok(tools)
}

/// The tools `session.start` names, as the session declared them (#472):
/// each name to the definition its requests carried, those of MCP servers as
/// `theirs` has them. The head's digest is the check: a definition that
/// differs from what was sent leaves the head unverified, never wrongly
/// verified.
fn tools_of(
    names: &[String],
    bash_timeout_ms: Option<u64>,
    capture_contract: &crate::dogma::capture::CaptureSet,
    phases: Option<&[String]>,
    theirs: &[ToolDefinition],
) -> Result<Vec<ToolDefinition>, String> {
    // Background commands (#614) were on exactly when `task_stop` was
    // declared: `bash` then took `is_background`.
    let background = names
        .iter()
        .any(|name| name == super::background::TASK_STOP);
    names
        .iter()
        .map(|name| {
            if name == super::tool_loop::BASH {
                // A session since #613 names its default timeout, 0 for
                // none, and its `bash` took `timeout`; one before it did
                // not.
                Ok(match bash_timeout_ms {
                    Some(ms) => {
                        super::tool_loop::bash_tool_timed(background, (ms > 0).then_some(ms))
                    }
                    None => super::tool_loop::bash_tool_with(background),
                })
            } else if name == super::background::TASK_STOP {
                Ok(super::background::task_stop_tool())
            } else if name == super::session::PHASE_TOOL {
                // The phase tool (#788), offered whenever a phase library is
                // active: from v38 (#1050) its `to` an enum of the session's
                // phases; before, one fixed definition, whatever the library held.
                Ok(phases.map_or_else(
                    super::session::phase_tool_before_v38,
                    super::session::phase_tool,
                ))
            } else if name == crate::dogma::refutation::NAME {
                // The refutation tool (#878), offered whenever the interview
                // is on: its pinned definition.
                Ok(crate::dogma::refutation::definition())
            } else if let Some(tool) = super::standard::definitions()
                .into_iter()
                .find(|tool| tool.name == *name)
            {
                Ok(tool)
            } else if let Some(tool) = theirs.iter().find(|tool| tool.name == *name) {
                Ok(tool.clone())
            } else if let Some(tool) = crate::capture::tools::contract_of(capture_contract)
                .ok()
                .map(|contract| crate::capture::tools::definitions(&contract))
                .and_then(|tools| tools.into_iter().find(|tool| tool.name == *name))
            {
                // Self-capture's tools (#609), as the session's pinned set has
                // them.
                Ok(tool)
            } else {
                Err(format!(
                    "the session declared `{name}`, a tool with no definition here"
                ))
            }
        })
        .collect()
}

/// `tools`, then each earlier form a log may have sent them in, for a head
/// check to try in turn: `bash` before its description (#558), the timed
/// background line before it named `task_stop` as a tool (#1133), and the
/// phase tool before it said "the user" (dogma 21), and both of the last
/// two, as a log written before either sent them.
fn earlier_tools(tools: &[ToolDefinition]) -> Vec<Vec<ToolDefinition>> {
    use super::session::with_the_phase_tool_before_the_user;
    let bash_before_task_stop = super::tool_loop::with_bash_before_the_task_stop_tool(tools);
    let before_both = bash_before_task_stop
        .as_deref()
        .and_then(with_the_phase_tool_before_the_user);
    std::iter::once(tools.to_vec())
        .chain(earlier_bash(tools))
        .chain(bash_before_task_stop)
        .chain(with_the_phase_tool_before_the_user(tools))
        .chain(before_both)
        .collect()
}

/// `tools` with `bash` as it was declared before its description (#558),
/// when `tools` declares `bash`.
fn earlier_bash(tools: &[ToolDefinition]) -> Option<Vec<ToolDefinition>> {
    let at = tools
        .iter()
        .position(|tool| tool.name == super::tool_loop::BASH)?;
    let mut earlier = tools.to_vec();
    earlier[at] = super::tool_loop::bash_tool_before_its_description();
    Some(earlier)
}

impl<'a> Walk<'a> {
    #[allow(clippy::too_many_lines)]
    fn over(lines: &'a [log::Line], substrate: String, engine: Option<Engine>) -> Self {
        let mut outcome = BTreeMap::new();
        let mut trunk_of = BTreeMap::new();
        let mut stepped = BTreeSet::new();
        let (mut given, mut capped) = (BTreeSet::new(), BTreeSet::new());
        for line in lines {
            if let Line::ToolCall {
                request,
                shown: Some(_),
                ..
            } = &line.event
            {
                given.insert(*request);
            }
            match &line.event {
                Line::Request {
                    turn,
                    lane: Lane::Trunk,
                    ..
                } => {
                    trunk_of.entry(*turn).or_insert(line.seq);
                }
                Line::Response {
                    to_request,
                    capped: at,
                    ..
                } => {
                    outcome.insert(*to_request, &line.event);
                    if *at == Some(true) {
                        capped.insert(*to_request);
                    }
                }
                // A step's first call may still run where the log stops: its
                // response then has its streamed fragments alone.
                Line::ToolCall { request, .. }
                | Line::Delta {
                    request,
                    piece: log::Piece::ToolCall { .. },
                } => {
                    stepped.insert(*request);
                }
                Line::Cancelled { request, .. } | Line::RequestFailed { request, .. } => {
                    outcome.insert(*request, &line.event);
                }
                _ => {}
            }
        }
        Self {
            outcome,
            trunk_of,
            substrate,
            engine,
            events: Vec::new(),
            unspellable: Vec::new(),
            named_kinds: BTreeSet::new(),
            tangent_trunk: None,
            tangent_after: None,
            kept: BTreeSet::new(),
            in_the_head: None,
            heads_from: 0,
            model: String::new(),
            asked_elsewhere: BTreeMap::new(),
            trunk: Vec::new(),
            head: Vec::new(),
            mcp_results: None,
            asks: BTreeMap::new(),
            turn_of: BTreeMap::new(),
            not_taken: BTreeSet::new(),
            asked_for: BTreeSet::new(),
            taken: None,
            said_since: Vec::new(),
            last_head: None,
            forks: BTreeSet::new(),
            captures: BTreeMap::new(),
            recording: None,
            ask_files: BTreeMap::new(),
            notes: BTreeMap::new(),
            notes_in_the_ask: false,
            compaction_persists: false,
            phase: None,
            phase_named: None,
            tools: Ok(Vec::new()),
            template_kwargs: BTreeMap::new(),
            stepped,
            given,
            capped,
            cancelled_text: BTreeMap::new(),
            steps: BTreeMap::new(),
            said_meanwhile: BTreeMap::new(),
            joined_the_ask: BTreeMap::new(),
            joined: None,
            ridden: BTreeMap::new(),
            rode: BTreeSet::new(),
            compacted: BTreeMap::new(),
            trunk_unrebuilt: None,
            refilled: false,
            version: 0,
            side_heads: BTreeMap::new(),
            warm_pending: None,
            whole_trunk_forks: BTreeSet::new(),
            call_lines: BTreeMap::new(),
            fork_calls: BTreeMap::new(),
            fork_cache: BTreeMap::new(),
        }
    }

    fn name(&mut self, seq: u64, kind: &'static str, why: String, text: Option<String>) {
        self.unspellable.push(Unspellable {
            seq,
            kind,
            why,
            text,
        });
    }

    /// A failed call, named: the record has no row for one. An overflow's
    /// why carries its prompt as sized and the window (#616), and whether
    /// the engine said so or its size did.
    fn failed(
        &mut self,
        seq: u64,
        reason: log::FailReason,
        message: &str,
        overflow: Option<log::Overflow>,
    ) {
        let sizes = overflow.map_or_else(String::new, |overflow| {
            format!(
                ", {}: a prompt of {} tokens as sized, against a window of {}",
                if overflow.inferred {
                    "told from its size"
                } else {
                    "as the engine said"
                },
                overflow.prompt_tokens,
                overflow.window
            )
        });
        self.name(
            seq,
            "request.failed",
            format!(
                "a failed call ({}{sizes}): the record has no row for one",
                reason.tag()
            ),
            Some(message.to_owned()),
        );
    }

    /// A tangent's line (v7, #22): its open keeps the rebuilt trunk as the
    /// fork point, its close restores it, and neither has a row.
    fn tangent(&mut self, line: &log::Line) {
        let opened = matches!(line.event, Line::TangentOpen { .. });
        if opened {
            self.tangent_trunk = Some(self.trunk.clone());
            self.tangent_after = self.asks.keys().next_back().copied();
        } else if let Some(fork_point) = self.tangent_trunk.take() {
            self.trunk = fork_point;
            let before = self.tangent_after.take();
            self.said_since.retain(|turn| Some(*turn) <= before);
        }
        let kind = if opened {
            log::Kind::TangentOpen
        } else {
            log::Kind::TangentClose
        }
        .tag();
        if self.named_kinds.insert(kind) {
            self.name(
                line.seq,
                kind,
                format!("the record has no row for a `{kind}` line"),
                None,
            );
        }
    }

    /// A scenario runner's grade (#942): no row, as the session did not
    /// grade it; a results check that needs grades reads the log. Named
    /// once.
    fn graded(&mut self, line: &log::Line) {
        let kind = log::Kind::Grade.tag();
        if self.named_kinds.insert(kind) {
            self.name(
                line.seq,
                kind,
                "the record has no row for a `grade` line: graded by the runner, not the session; \
                 a results check reads the log"
                    .to_owned(),
                None,
            );
        }
    }

    /// A fact the record has no row for at all, named once per kind, by the
    /// kind it is written as.
    fn no_row(&mut self, line: &log::Line) {
        let Some(kind) = log::kind_of(line).and_then(|kind| log::Kind::from_tag(&kind)) else {
            return;
        };
        let kind = kind.tag();
        if self.named_kinds.insert(kind) {
            self.name(
                line.seq,
                kind,
                format!("the record has no row for a `{kind}` line"),
                None,
            );
        }
    }

    // One arm per kind, exhaustive so a new kind cannot pass unhandled.
    #[allow(clippy::too_many_lines)]
    fn line(&mut self, line: &log::Line) -> Result<(), String> {
        // A move of phase (#787): the next turn's row names where it went.
        if let Line::PhaseRuled {
            phase_document: Some(document),
            ..
        }
        | Line::Meditation {
            phase_document: Some(document),
            ..
        }
        // The starting phase the operator chose (#788).
        | Line::PhaseStarted {
            phase_document: Some(document),
            ..
        } = &line.event
        {
            self.phase = Some(phase_named(document));
        }
        // What the server has answered, and what its answers asked for.
        match &line.event {
            Line::Response {
                to_request: request,
                ..
            } if self.turn_of.contains_key(request) => {
                (self.taken, self.said_since) = (Some(*request), Vec::new());
            }
            Line::Cancelled {
                request, partial, ..
            } if !partial.is_empty() && self.turn_of.contains_key(request) => {
                (self.taken, self.said_since) = (Some(*request), Vec::new());
            }
            Line::Steered { turn, .. } => self.said_since.push(*turn),
            Line::ToolCall { request, id, .. } => {
                self.asked_for.insert((*request, id.clone()));
            }
            _ => {}
        }
        match &line.event {
            // The operator's wrap (#1030): no row; the trunk it rebuilds the
            // next head from carries it.
            Line::Wrapped { .. } => {
                self.wrapped_line(line);
                self.no_row(line);
            }
            Line::Ask {
                turn,
                text,
                files,
                resumed,
                ..
            } => {
                // The steps that rode into a resumed turn (#1151's
                // re-review): kept beside the log, its first steps; else
                // only counted, as this log does not hold them.
                if let Some(resumed) = resumed {
                    // Before log v58 the session did not count them as its own.
                    if self.version >= log::BESIDE_A_CARRY && resumed.turn_steps_kept > 0 {
                        self.rode.insert(*turn);
                    }
                    match self
                        .recording
                        .as_deref()
                        .and_then(|dir| kept_messages(dir, &resumed.steps_sha256))
                    {
                        Some(messages) => {
                            let (joined, steps) = ridden_steps(&messages);
                            self.joined_the_ask.insert(*turn, (joined, None));
                            self.steps.insert(*turn, steps);
                        }
                        None => {
                            self.ridden.insert(*turn, resumed.turn_steps_kept);
                        }
                    }
                }
                self.asks.insert(*turn, text.clone());
                self.joined = None;
                self.ask(line.seq, *turn, files.as_ref());
            }
            // What the operator said while a turn ran (v53): no row of its
            // own; the trunk it rebuilds the next heads from carries it.
            Line::Steer { text, files, .. } => {
                self.said_meanwhile
                    .insert(line.seq, (text.clone(), files.clone()));
                self.no_row(line);
            }
            Line::Steered { turn, steer } => {
                self.steered(*turn, *steer);
                self.no_row(line);
            }
            Line::Request {
                turn,
                lane,
                head_sha256,
                fork,
                ..
            } => {
                if let Some(fork) = fork {
                    self.fork_calls.insert(line.seq, *fork);
                }
                self.request(line.seq, (*turn, *lane, *fork), head_sha256.as_deref())?;
            }
            Line::Response {
                to_request,
                text,
                reasoning,
                reasoning_signature,
                redacted,
                timings,
                usage,
                ..
            } => {
                // A capped call is not an answer (#290, ruled 5969297103): no
                // row, its text named, and nothing put on the rebuilt trunk,
                // unless the turn went on from its calls (#1205).
                let capped = self.capped.contains(to_request);
                if capped {
                    let why = "a capped call: its output cap ended it before an answer".to_owned();
                    self.name(line.seq, "response", why, Some(text.clone()));
                    if !self.given.contains(to_request) {
                        return Ok(());
                    }
                }
                let mut said = Message::new(Role::Assistant, text.clone());
                said.reasoning.clone_from(reasoning);
                // A hosted model's thinking goes back as it was signed (#555).
                said.reasoning_signature.clone_from(reasoning_signature);
                said.redacted = redacted.clone().unwrap_or_default();
                self.answered(*to_request, said);
                if !capped {
                    self.response(
                        line.seq,
                        *to_request,
                        text,
                        timings.as_ref(),
                        usage.as_ref(),
                    );
                }
            }
            Line::Cancelled {
                request, partial, ..
            } => self.cancelled_call(line.seq, *request, partial),
            Line::RequestFailed {
                request,
                reason,
                message,
                overflow,
                ..
            } => {
                if let Some(turn) = self.turn_of.get(request)
                    && log::not_taken(&line.event)
                {
                    self.not_taken.insert(*turn);
                }
                self.failed(line.seq, *reason, message, *overflow);
            }
            // A fork (v5, #374): its row, and its patches as one capture row.
            Line::Fork { .. } => self.fork(line),
            Line::Patch {
                fork: Some(fork),
                op,
                ..
            } => self.patch(line.seq, *fork, *op),
            // The record's fork row carries no outcome: a fork that settled
            // `value` is carried by its capture row, and any other outcome is
            // named with its word.
            Line::ForkSettled { fork, outcome, .. } => self.fork_settled(line.seq, *fork, *outcome),
            // A meditation (v6, #493): its row, and the trunk refilled exactly as
            // the session refills it, so the next request's head is rebuilt
            // and checked like any other.
            Line::Meditation { .. } => self.meditation(line),
            // A tangent (v7, #22): its close rolls the rebuilt trunk back to
            // the fork point, as the session's does; neither line has a row.
            Line::TangentOpen { .. } | Line::TangentClose { .. } => self.tangent(line),
            // Forks' patches delivered (v7): the note follows its turn's ask
            // on the rebuilt trunk, as it does on the session's.
            // Archived items recalled (v7, #566): a note after it too, in
            // the log's order.
            // Background commands' notices (v7, #614), the self-capture
            // reminder (v7, #609): notes after it too, in the log's order.
            Line::Delivered { turn, text, .. }
            | Line::Recalled { turn, text, .. }
            | Line::Reminded { turn, text }
            | Line::Notice { turn, text, .. }
            // A phase's ground rules (v8, #787), entered with no meditation.
            | Line::PhaseNoted { turn, text } => self.noted(*turn, text),
            // Facts the record has no row for at all, named once per kind.
            Line::IdleGap { .. }
            | Line::Refused { .. }
            | Line::Progress { .. }
            | Line::BackgroundEnded { .. }
            | Line::McpEnded { .. }
            | Line::TimeoutNear { .. }
            | Line::ForkSkipped { .. }
            | Line::ForkShadowed { .. }
            | Line::Suggestion { .. }
            | Line::Correction { .. }
            // An operator's wrap, accepted (#1030): its `wrapped` line, when
            // applied, changes the trunk.
            | Line::WrapAccepted { .. }
            // The operator's note on a gesture (#1037): no row; the gesture has
            // its own.
            | Line::OperatorNote { .. }
            // The operator's fork queued while a turn ran (audit 7): no row;
            // the fork that fires has its own.
            | Line::ForkQueued { .. }
            // What they said while one ran and the conversation never took,
            // and what the session it goes on from gave back.
            | Line::SteerReturned { .. }
            | Line::AskReturned { .. }
            | Line::EarlierLeftOut { .. }
            // A command of theirs, which no call of the model's made.
            | Line::Shell { .. }
            | Line::ShellEnded { .. }
            // The files that a turn changed, counted from the project folder, and
            // a call that waited for the first copy of them.
            | Line::FilesChanged { .. }
            | Line::FilesAwaited { .. }
            | Line::Capture { .. }
            // The operator's ruling on a phase proposal (#124): a meditation it
            // declares has its own row.
            | Line::PhaseRuled { .. }
            // A phase proposal, the model's answer to the operator's, and the
            // starting phase chosen (#788): the turn's rows name the phase.
            | Line::PhaseProposed { .. }
            | Line::PhaseAnswered { .. }
            | Line::PhaseStarted { .. }
            // The trunk held to the pool beside its forks: the request's
            // row names its cap.
            | Line::TrunkClamped { .. }
            | Line::TrunkWaited { .. }
            // The operator's flag, and a model patch refused over the
            // operator's entry (#150): the meditation row names what was carried.
            | Line::Flag { .. }
            | Line::PatchRefused { .. }
            // A meditation held for the operator (#150's gate): the trunk was
            // not refilled, so no meditation row; the one that refills has it.
            | Line::MeditationHeld { .. }
            // A meditation never made (#932): no meditation row.
            | Line::MeditationSkipped { .. }
            // The trunk's own self-capture patch (#609): no fork row to
            // count it on, as its `capture` line has none.
            | Line::Patch { fork: None, .. } => self.no_row(line),
            // A request sent again. Where the server refused images of the trunk's,
            // the last step's are among them.
            Line::RequestRetried {
                request,
                image_refused,
                ..
            } => {
                let turn = self.turn_of.get(request);
                let steps = turn.and_then(|turn| self.steps.get_mut(turn));
                if let Some(step) = steps.and_then(|steps| steps.last_mut()) {
                    step.unseen |= image_refused.is_some();
                }
                self.no_row(line);
            }
            Line::Grade { .. } => self.graded(line),
            // A turn taken back (#1180): none of its lines is walked, and the
            // turn after it has its number.
            Line::TurnUndone { turn, from, .. } => self.name(
                line.seq,
                log::Kind::TurnUndone.tag(),
                format!(
                    "the record has no row for a turn that was taken back: turn {turn}, from the \
                     line at seq {from} on"
                ),
                None,
            ),
            // The operator's change of model (#1182): every later head names
            // it. No row; the first request that asks the new model has a
            // `prefix.changed` row that names both.
            Line::ModelChanged {
                from, to, window, ..
            } => {
                self.model.clone_from(to);
                let why = if from == to {
                    format!(
                        "the record has no row for a context window that was read again: `{to}` is \
                         asked in {window} tokens from here on"
                    )
                } else {
                    format!(
                        "the record has no row for a change of model: from here on `{to}` is asked \
                         and not `{from}`, and a request's row names the substrate, whose \
                         `model_id` names every model that the session asked"
                    )
                };
                self.name(line.seq, log::Kind::ModelChanged.tag(), why, None);
            }
            // The level of effort (#1182): every later head carries it. No
            // row either; the first request at another has a `prefix.changed`
            // row that names both.
            Line::EffortChanged {
                from, to, request, ..
            } => self.effort(line.seq, (from.as_deref(), to.as_deref()), *request),
            // A tool call (v3, #302): its row carries how it ran under the
            // log's own words, so the record says what confined it.
            Line::ToolCall { .. }
            | Line::TurnSettled {
                reason: log::SettleReason::MaxSteps,
                ..
            } => self.stepping(line),
            // A turn that failed after a step keeps the steps that completed,
            // as the session does (`State::keep_ran_steps`).
            Line::TurnSettled {
                turn,
                reason:
                    reason @ (log::SettleReason::Failed
                    | log::SettleReason::Timeout
                    | log::SettleReason::Cancelled),
            } => self.cut_short(*turn, *reason),
            // A turn whose next request was never sent keeps every step it
            // ran, as the session does.
            Line::TurnSettled {
                turn,
                reason:
                    log::SettleReason::ApiCap
                    | log::SettleReason::Stopped
                    | log::SettleReason::SummaryFailed,
            } => {
                self.leave_cut_off_out(*turn);
                if self.steps.contains_key(turn) || self.compacted.contains_key(turn) {
                    self.onto_the_trunk(*turn, usize::MAX);
                }
            }
            // A turn the model's own phase proposal ended (#788): its last
            // step was a step, not an answer, and the session put the turn
            // on the trunk with every step and its results, as here. A turn
            // that ended with an answer has already put them there.
            Line::TurnSettled {
                turn,
                reason: log::SettleReason::Final,
            } if self.steps.contains_key(turn) => self.onto_the_trunk(*turn, usize::MAX),
            // Carried by the rows above: a delta by its response's text, a
            // settlement and a settled turn by the turn and response rows.
            Line::Delta { .. }
            | Line::Settlement { .. }
            | Line::StopAsked { .. }
            | Line::TurnSettled { .. }
            | Line::SessionStart { .. } => {}
        }
        // Before log v56 a turn kept what the server had refused.
        if let Line::TurnSettled { turn, .. } = line.event
            && self.version >= 56
        {
            self.leave_out(turn);
        }
        Ok(())
    }

    /// [`Self::tool_call`], from a `tool_call` line.
    fn tool_call_line(&mut self, seq: u64, line: &Line) {
        let Line::ToolCall {
            turn,
            name,
            arguments,
            outcome,
            argv,
            confined,
            isolation,
            network,
            exit,
            reason,
            policy,
            stdout,
            cwd,
            approval,
            files,
            ..
        } = line
        else {
            return;
        };
        self.tool_call(
            seq,
            *turn,
            name,
            arguments,
            Execution {
                outcome: *outcome,
                reason: *reason,
                argv: argv.clone(),
                confined: confined.clone(),
                isolation: *isolation,
                network: *network,
                policy: policy.clone(),
                cwd: cwd.clone(),
                approval: approval.clone(),
                files: files.clone(),
            },
            *exit,
            stdout.as_ref().map(|out| out.text.clone()),
        );
    }

    /// A tool call's row, `t/<seq>`, under the turn that made it. Named
    /// rather than written when that turn has no row (the record ties a call
    /// to its turn), it names no tool, or its exit does not fit a row's; its arguments are named
    /// beside the row when they are not a JSON object, which `args` holds.
    #[allow(clippy::too_many_arguments)] // one row's fields, as the line holds them
    fn tool_call(
        &mut self,
        seq: u64,
        turn: u32,
        name: &str,
        arguments: &str,
        exec: Execution,
        exit: Option<u64>,
        output: Option<String>,
    ) {
        let turned = self
            .events
            .iter()
            .any(|event| matches!(event, Event::Turn { index, .. } if *index == turn));
        if !turned {
            self.name(
                seq,
                "tool_call",
                format!("a tool call of turn {turn}, which has no row"),
                None,
            );
            return;
        }
        // The answer was cut off before it said which function it calls
        // (#431), and a row names one.
        if name.is_empty() {
            self.name(
                seq,
                "tool_call",
                "a tool call with no name: a row names the tool that was called".to_owned(),
                Some(arguments.to_owned()),
            );
            return;
        }
        let args = record::json::line(arguments).ok();
        if args.is_none() {
            self.name(
                seq,
                "tool_call",
                "a tool call's arguments that are not a JSON object: its row carries no `args`"
                    .to_owned(),
                Some(arguments.to_owned()),
            );
        }
        let exit = match exit.map(i64::try_from) {
            Some(Err(_)) => {
                self.name(seq, "tool_call", "an exit status past i64".to_owned(), None);
                return;
            }
            Some(Ok(code)) => Some(code),
            None => None,
        };
        self.events.push(Event::ToolCall {
            id: format!("t/{seq}"),
            at_turn: turn,
            tool: name.to_owned(),
            args,
            exit,
            output,
            exec: Some(exec),
            lane: None,
        });
    }

    /// A fork's row, `f/<seq>`, off the turn it follows: served on the
    /// regime's substrate, like every row this projection writes. Named
    /// rather than written when that turn has no row.
    fn fork(&mut self, forked: &log::Line) {
        let Line::Fork {
            lane,
            of_turn,
            view,
            model,
            ..
        } = &forked.event
        else {
            return;
        };
        let (seq, lane, of_turn) = (forked.seq, *lane, *of_turn);
        // A whole-trunk fork on the trunk's own server: its head is the
        // trunk's, and its request's head can be rebuilt (#157).
        if view.is_none() {
            self.whole_trunk_forks.insert(seq);
        }
        if let Some(model) = model {
            self.asked_elsewhere.insert(seq, model.clone());
            self.name(
                seq,
                "fork",
                format!("it asked `{model}`, not the session's model, and a fork's row names none"),
                None,
            );
        }
        let turned = self
            .events
            .iter()
            .any(|event| matches!(event, Event::Turn { index, .. } if *index == of_turn));
        if !turned {
            self.name(
                seq,
                "fork",
                format!("a fork of turn {of_turn}, which has no row"),
                None,
            );
            return;
        }
        self.forks.insert(seq);
        self.events.push(Event::Fork {
            cache_read_share: None,
            id: format!("f/{seq}"),
            lane: lane.tag().to_owned(),
            substrate: self.substrate.clone(),
            of_turn,
        });
    }

    /// An operator's wrap (#1030): the result it names, replaced by its text
    /// wherever the rebuilt trunk carries it -- the trunk, a running turn's
    /// steps, the steps a window meditation compacted -- as the session
    /// replaced it before the next trunk request.
    fn wrapped_line(&mut self, line: &log::Line) {
        if let Line::Wrapped { call, text, .. } = &line.event {
            // Before log v58 a tangent's close brought the result back.
            let older = self.version < log::BESIDE_A_CARRY;
            let fork_point = self.tangent_trunk.take_if(|_| older);
            self.wrap(*call, text);
            self.tangent_trunk = fork_point.or_else(|| self.tangent_trunk.take());
        }
    }

    /// The operator's wraps where the log stops, each as the next request
    /// carries it: the words of the entry it names in the result's place, or
    /// the cleared stub. No request had carried some of them yet. Another may
    /// stand in the way it was before its wrap, since a tangent's close brought
    /// it back in a log from before v58. One whose call left the conversation
    /// holds for no later call that has its id.
    fn waiting_wraps(&mut self, lines: &[log::Line]) {
        let mut written: BTreeMap<&str, &str> = BTreeMap::new();
        for line in lines {
            match &line.event {
                Line::Patch { entry, .. } => {
                    written.insert(&entry.id, &entry.text);
                }
                Line::WrapAccepted { call, entry, .. } if !self.came_again(*call) => {
                    let text = match entry {
                        Some(entry) => written.get(entry.as_str()).copied(),
                        None => Some(crate::dogma::compaction::QWEN_CODE_CLEARED),
                    };
                    if let Some(text) = text {
                        self.wrap(*call, text);
                    }
                }
                _ => {}
            }
        }
    }

    /// Whether a later call has the id of the one logged at `call`, as the
    /// session tells (`came_again`).
    fn came_again(&self, call: u64) -> bool {
        let mut since = self.call_lines.range(call..).map(|(_, (id, _))| id);
        let id = since.next();
        since.any(|later| Some(later) == id)
    }

    /// The result of the call logged at `call`, replaced by `text`.
    fn wrap(&mut self, call: u64, text: &str) {
        let Some((id, Some(shown))) = self.call_lines.get(&call).cloned() else {
            return;
        };
        let wrapped = |message: &mut Message| {
            if message.role == Role::Tool
                && message.tool_call_id.as_deref() == Some(id.as_str())
                && message.content == shown
            {
                text.clone_into(&mut message.content);
                message.images.clear();
            }
        };
        self.trunk.iter_mut().for_each(wrapped);
        for steps in self.steps.values_mut().chain(self.compacted.values_mut()) {
            for step in steps {
                for (_, result) in &mut step.calls {
                    if let Some(result) = result.as_mut() {
                        wrapped(result);
                    }
                }
            }
        }
        if let Some(tangent) = self.tangent_trunk.as_mut() {
            tangent.iter_mut().for_each(wrapped);
        }
    }

    /// A meditation's row, `s/<seq>`, at the turn it follows, and the trunk
    /// refilled from `render` and the section of tool outputs it carried
    /// through [`crate::meditation::render::refill`]. The
    /// row is named rather than written when that turn has no row; the
    /// trunk is refilled either way, since the session's was.
    #[allow(clippy::too_many_lines)]
    fn meditation(&mut self, line: &log::Line) {
        let Line::Meditation {
            at_turn,
            render,
            tail_tokens,
            outputs,
            asks,
            background,
            placement,
            fired,
            operator_changes,
            unaddressed,
            phase_document,
            turn_steps,
            earlier_left_out,
            ..
        } = &line.event
        else {
            return;
        };
        let (seq, at_turn, tail_tokens) = (line.seq, *at_turn, tail_tokens.unwrap_or(0));
        // A running turn it split (#813, #884): the session compacted the
        // turn's oldest steps with the turns before it, and its ask and the
        // steps it kept ride after the refill -- so do they here. The
        // compaction persists (#886); before it did, the session's exchange
        // still held the compacted steps, and they rejoined the trunk with
        // the turn when it settled.
        // The steps that rode into a resumed turn (#1151) are its first, so
        // a compaction takes them first, and those it leaves are the oldest
        // of the ones that ride collapsed (v51).
        let compacted_steps = turn_steps.map(|steps| {
            let ridden = self.ridden.entry(at_turn).or_default();
            let from_ridden = (*ridden).min(steps.compacted);
            *ridden -= from_ridden;
            log::TurnSteps {
                compacted: steps.compacted - from_ridden,
                collapsed: steps.collapsed.saturating_sub(*ridden),
                ..steps
            }
        });
        if let Some(log::TurnSteps {
            compacted,
            collapsed,
            ..
        }) = compacted_steps
            && let Some(steps) = self.steps.get_mut(&at_turn)
        {
            let compacted = usize::try_from(compacted).unwrap_or(usize::MAX);
            let mut out: Vec<Step> = steps.drain(..compacted.min(steps.len())).collect();
            // What the operator said during them rides on behind the ask.
            let (joined, unrebuilt) = self.joined_the_ask.entry(at_turn).or_default();
            for (said, why) in out.iter_mut().map(|step| std::mem::take(&mut step.after)) {
                joined.extend(said);
                *unrebuilt = unrebuilt.take().or(why);
            }
            if !self.compaction_persists {
                self.compacted.entry(at_turn).or_default().extend(out);
            }
            // The kept steps that ride collapsed, by the session's own
            // function: every later head carries them so.
            let collapsed = usize::try_from(collapsed).unwrap_or(usize::MAX);
            for step in steps.iter_mut().take(collapsed) {
                step.collapse(self.mcp_results.as_deref());
            }
        }
        // Every change addressed is the log's `unaddressed: []` and the
        // record's `unaddressed` absent beside its `operator_changes`: a
        // record row's list is never empty (#688).
        let (operator_changes, unaddressed) = (
            operator_changes.clone(),
            unaddressed.clone().filter(|left| !left.is_empty()),
        );
        // The tail the session kept after the refill (#552), cut from the
        // rebuilt trunk by the same function.
        let mut turns = self
            .trunk
            .get(self.head.len() + usize::from(self.refilled)..)
            .unwrap_or_default();
        if *earlier_left_out == Some(true) {
            turns = &[];
        }
        // Before log v56 it kept whole turns alone. From v58 on it does not
        // count an answer in the session before.
        let before = |taken: &u64| *taken == 0 && self.version >= log::BESIDE_A_CARRY;
        let unheard = if self.version >= 56 {
            self.unheard_since(self.taken.filter(|taken| !before(taken)))
        } else {
            0
        };
        let kept = super::refused::tail(turns, tail_tokens, unheard).to_vec();
        let carried_turns = kept.iter().filter(|message| message.begins_turn()).count() as u64;
        let carried_tokens = kept
            .iter()
            .map(crate::meditation::render::estimated_tokens)
            .sum::<u64>();
        // The section the meditation carried of the outputs it compacted away
        // (#553), after the render, as sent.
        let mut sent = outputs
            .as_ref()
            .map_or_else(|| render.clone(), |section| format!("{render}{section}"));
        // And the operator's asks it compacted away (v45, N3), after them.
        sent.push_str(asks.as_deref().unwrap_or_default());
        // Where the meditation put it (#597): a user message after the head, or --
        // a meditation logged before #597 -- appended to the system message.
        self.refilled = *placement == Some(log::RenderPlacement::Message);
        self.in_the_head = (!self.refilled).then(|| sent.clone());
        self.trunk = if self.refilled {
            // Its list of the background commands still running (#614),
            // after the summary.
            // The phase's ground rules after the system prompt (v8, #787).
            let head = if self.version >= 38 {
                crate::meditation::render::with_ground_rules(&self.head, phase_document.as_ref())
            } else {
                crate::meditation::render::with_ground_rules_before_v38(
                    &self.head,
                    phase_document.as_ref(),
                )
            };
            crate::meditation::render::refill_with(&head, &sent, background.as_deref())
        } else {
            crate::meditation::render::refill_in_the_system_message(&self.head, &sent)
        };
        self.trunk.extend(kept);
        // An attachment the old trunk carried and could not be read back is
        // not on the refilled one.
        self.trunk_unrebuilt = None;
        // The warm sent before this line sent the trunk just rebuilt.
        self.resolve_warm(true);
        let turned = self
            .events
            .iter()
            .any(|event| matches!(event, Event::Turn { index, .. } if *index == at_turn));
        if !turned {
            self.name(
                seq,
                "meditation",
                format!("a meditation at turn {at_turn}, which has no row"),
                None,
            );
            return;
        }
        let Ok(rendered_bytes) = Count::new(render.len() as u64) else {
            self.name(
                seq,
                "meditation",
                "a render past the record's bound".to_owned(),
                None,
            );
            return;
        };
        let tailed = tail_tokens > 0;
        self.events.push(Event::Meditation {
            id: format!("s/{seq}"),
            at_turn,
            rendered_bytes,
            tail_tokens: tailed.then_some(tail_tokens),
            carried_turns: tailed.then_some(carried_turns),
            carried_tokens: tailed.then_some(carried_tokens),
            // An automatic meditation names the prompt that fired it (#617).
            prompt_tokens: fired.map(|fired| fired.prompt_tokens),
            window: fired.map(|fired| fired.window),
            // The operator's changes it carried, and those left unaddressed
            // (#150), as its line says.
            operator_changes,
            unaddressed,
        });
    }

    /// A patch, counted on its fork's capture row, `c/<fork>`: the row
    /// written at the fork's first patch, its `entries` the entries the
    /// patches WROTE (#443) -- an `add` or a `supersede`; a `retire`,
    /// `resolve` or `park` changes an entry and writes none.
    fn patch(&mut self, seq: u64, fork: u64, op: log::PatchOp) {
        if !self.forks.contains(&fork) {
            self.name(
                seq,
                "patch",
                format!("a patch of fork {fork}, which has no row"),
                None,
            );
            return;
        }
        let wrote = u32::from(matches!(op, log::PatchOp::Add | log::PatchOp::Supersede));
        if let Some(&at) = self.captures.get(&fork) {
            if let Some(Event::Capture { entries, .. }) = self.events.get_mut(at) {
                *entries += wrote;
            }
            return;
        }
        self.captures.insert(fork, self.events.len());
        self.events.push(Event::Capture {
            id: format!("c/{fork}"),
            from_fork: format!("f/{fork}"),
            entries: wrote,
        });
    }

    fn ask(&mut self, seq: u64, turn: u32, files: Option<&Vec<log::RecordedFile>>) {
        if let Some(files) = files {
            self.ask_files.insert(turn, files.clone());
        }
        let (trunk_timings, trunk_usage) = self
            .trunk_of
            .get(&turn)
            .and_then(|request| match self.outcome.get(request) {
                // A capped call's prompt was still prefilled: the cap
                // bounds the output, not the prompt (#313's review).
                Some(Line::Response { timings, usage, .. }) => {
                    Some((timings.as_ref(), usage.as_ref()))
                }
                _ => None,
            })
            .unwrap_or_default();
        // The turn keeps its row whatever its count (#645): a count the log
        // cannot spell is named, and no later row is lost with it.
        let counted = prefill_tokens(trunk_usage, trunk_timings, self.engine);
        if let Err(why) = counted {
            self.name(
                seq,
                "ask",
                format!("turn {turn}'s prefill_tokens: {why}"),
                None,
            );
        }
        let (prefill_tokens, prefill_from) = counted.ok().unzip();
        // The phase it ran in, when the session moved since the record last
        // named one (#787).
        let phase = (self.phase != self.phase_named)
            .then(|| self.phase.clone())
            .flatten();
        if phase.is_some() {
            self.phase_named.clone_from(&phase);
        }
        self.events.push(Event::Turn {
            index: turn,
            prefill_tokens,
            prefill_from,
            files: files.cloned(),
            phase,
        });
    }

    fn request(
        &mut self,
        seq: u64,
        (turn, lane, fork): (u32, Lane, Option<u64>),
        head_sha256: Option<&str>,
    ) -> Result<(), String> {
        let Some(head_sha256) = head_sha256 else {
            return Err(format!(
                "the request at seq {seq} carries no head_sha256, and a live record's request \
                 names the head it sent"
            ));
        };
        self.events.push(Event::Request {
            id: request_id(seq),
            lane: lane.tag().to_owned(),
            substrate: self.substrate.clone(),
            retry_of: None,
            text: None,
            head_sha256: Some(head_sha256.to_owned()),
        });
        if lane == Lane::Trunk {
            self.joined = None;
            self.turn_of.insert(seq, turn);
            self.not_taken.remove(&turn);
            if seq >= self.heads_from {
                self.head_change(seq, turn, head_sha256);
            }
        } else if lane == Lane::Warm {
            // Its head is the refilled trunk, which the meditation's line
            // after it rebuilds: its row waits for that line, in its place.
            self.resolve_warm(false);
            self.warm_pending = Some((seq, head_sha256.to_owned(), self.events.len()));
        } else {
            self.side_head_change(seq, (lane, fork), head_sha256);
        }
        if !self.outcome.contains_key(&seq) {
            self.name(
                seq,
                "request",
                "a request with no outcome in the log".to_owned(),
                None,
            );
        }
        Ok(())
    }

    /// The trunk request at `seq`'s head, rebuilt from the log and checked
    /// against its logged digest, and the change row from the trunk's last
    /// request when the head moved.
    /// A trunk request of turn `turn`'s messages as the session sent them,
    /// rebuilt from the log: the trunk, the turn's ask with its notes, then
    /// its steps; and why they could not be rebuilt, when they could not.
    fn request_messages(&self, turn: u32) -> (Vec<Message>, Option<String>) {
        let mut messages = self.trunk.clone();
        let asked = self.user_message(turn);
        let notes = self.notes.get(&turn).cloned().unwrap_or_default();
        let unrebuilt = asked
            .as_ref()
            .err()
            .map(|why| format!("turn {turn}'s attachment: {why}"))
            .or_else(|| self.tools.as_ref().err().cloned())
            .or_else(|| self.trunk_unrebuilt.clone())
            .or_else(|| self.joined_the_ask.get(&turn)?.1.clone())
            .or_else(|| {
                self.steps
                    .get(&turn)
                    .into_iter()
                    .flatten()
                    .find_map(|step| step.unrebuilt().cloned())
            });
        let asked = asked.unwrap_or_else(|_| Message::new(Role::User, String::new()));
        messages.extend(self.with_notes(asked, notes));
        if let Some((joined, _)) = self.joined_the_ask.get(&turn) {
            messages.extend(joined.iter().cloned());
        }
        for step in self.steps.get(&turn).into_iter().flatten() {
            messages.extend(step.messages());
        }
        (messages, unrebuilt)
    }

    /// What the operator said at the `steer` line `steer`, joined to turn
    /// `turn` as the session joins it (v53): after its last step's results,
    /// or after its ask when it has taken none.
    fn steered(&mut self, turn: u32, steer: u64) {
        let (text, files) = self.said_meanwhile.remove(&steer).unwrap_or_default();
        let read = self.attached(&text, files.as_ref());
        let why = read.as_ref().err().cloned();
        let mut message = read.unwrap_or_else(|_| Message::new(Role::User, text));
        message.steered = true;
        let last = self.steps.get_mut(&turn).and_then(|steps| steps.last_mut());
        let (joined, unrebuilt) = match last {
            Some(step) => &mut step.after,
            None => self.joined_the_ask.entry(turn).or_default(),
        };
        joined.push(message);
        if unrebuilt.is_none() {
            *unrebuilt = why.map(|why| format!("a message sent while it ran: {why}"));
        }
        self.joined = Some(turn);
    }

    /// A note of the harness's in turn `turn`: in the message that joined it
    /// last (v53), or in its ask.
    fn noted(&mut self, turn: u32, text: &str) {
        let joined = if self.joined == Some(turn) {
            let last = self.steps.get_mut(&turn).and_then(|steps| steps.last_mut());
            match last {
                Some(step) => step.after.0.last_mut(),
                None => self
                    .joined_the_ask
                    .get_mut(&turn)
                    .and_then(|(joined, _)| joined.last_mut()),
            }
        } else {
            None
        };
        match joined {
            Some(message) => message.notes.push(text.to_owned()),
            None => self.notes.entry(turn).or_default().push(text.to_owned()),
        }
    }

    fn head_change(&mut self, seq: u64, turn: u32, logged: &str) {
        let (messages, unrebuilt) = self.request_messages(turn);
        let tools = self.tools.clone().unwrap_or_default();
        let head = |tools: Vec<ToolDefinition>| {
            Head::of(&RequestShape {
                model: self.model.clone(),
                cache_prefix: None,
                messages: messages.clone(),
                sampler: SamplerCard::empty(),
                limits: Limits {
                    attempt: std::time::Duration::ZERO,
                    call: std::time::Duration::ZERO,
                    max_output_tokens: 0,
                    retries: 0,
                    context_window: None,
                    idle: None,
                },
                grammar: None,
                // From `session.start` (R1), and ASSERTED by the digest check
                // below: a kwarg the log cannot carry leaves the head unverified.
                template_kwargs: self.template_kwargs.clone(),
                // The session's declared tools, from `session.start` (#472).
                tools,
            })
        };
        // A log written before a model-facing tool text changed sent the
        // earlier text: its heads rebuild with that one, and the digest
        // still decides (`earlier_tools`).
        let verified = earlier_tools(&tools)
            .into_iter()
            .map(head)
            .find_map(|rebuilt| rebuilt.logged_as(logged));
        // A head whose attachment could not be read back is never verified,
        // whatever the digest of what the rebuild could reach.
        let verified = verified.filter(|_| unrebuilt.is_none());
        if let Some(why) = unrebuilt {
            self.name(
                seq,
                "request",
                format!(
                    "its head could not be rebuilt from the log: {why}; a change at it is \
                     unattributed"
                ),
                None,
            );
        } else if verified.is_none() {
            self.name(
                seq,
                "request",
                format!(
                    "its head could not be rebuilt from the log: the logged {logged} is not what \
                     client::head gives over the log's trunk, so a change at it is unattributed"
                ),
                None,
            );
        }
        let previous = self
            .last_head
            .replace((logged.to_owned(), verified.clone()));
        let Some((previous_digest, previous_head)) = previous else {
            return;
        };
        if previous_digest == logged {
            return;
        }
        let id = format!("{}#prefix", request_id(seq));
        let at_request = request_id(seq);
        let row = match (previous_head, verified) {
            (Some(previous), Some(now)) => now
                .change_from(&previous)
                .map(|change| change.event(id.clone(), at_request.clone())),
            _ => None,
        };
        self.events.push(row.unwrap_or(Event::PrefixChanged {
            id,
            at_request,
            reason: PrefixReason::Unattributed,
            diff: Vec::new(),
        }));
    }

    /// The level of effort from here on (#1182): `to`, where the operator
    /// asked for it, or where the server refused the one that `request`
    /// carried. A refusal by another model than the session's is that model's
    /// alone, and one that another request met first changes nothing more.
    fn effort(&mut self, seq: u64, (from, to): (Option<&str>, Option<&str>), request: Option<u64>) {
        use crate::formats::record::json::Value;
        let named = |level: Option<&str>| {
            level.map_or_else(
                || "the server's own default".to_owned(),
                |level| format!("`{level}`"),
            )
        };
        let why = request.map_or_else(
            || {
                format!(
                    "the record has no row for a change of effort: from here on {} is asked for \
                     and not {}",
                    named(to),
                    named(from)
                )
            },
            |request| {
                format!(
                    "the record has no row for a refused effort: the server refused {} of request \
                     {request}, which went again at {}",
                    named(from),
                    named(to)
                )
            },
        );
        self.name(seq, log::Kind::EffortChanged.tag(), why, None);
        let asks = |level: &str| Value::String(level.to_owned());
        let another = |request| {
            let fork = self.fork_calls.get(&request);
            fork.is_some_and(|fork| self.asked_elsewhere.contains_key(fork))
        };
        let in_force = self.template_kwargs.get(EFFORT) == from.map(asks).as_ref();
        if !in_force || request.is_some_and(another) {
            return;
        }
        match to {
            Some(level) => self.template_kwargs.insert(EFFORT.to_owned(), asks(level)),
            None => self.template_kwargs.remove(EFFORT),
        };
    }

    /// A side lane's head moving (v5, #374). A whole-trunk fork on the
    /// trunk's own server sends the trunk as it stands, then its call's last
    /// message, so its head is rebuilt from the projected trunk and verified
    /// by digest (#157); a meditation's audit (#504) is such a fork. A move between
    /// two verified heads on a lane is attributed as the trunk's moves are --
    /// the record names every move a lane's digests prove (`ChangeNotNamed`),
    /// so a verified move is named, never left out. A move from or to a head
    /// that is not rebuilt here (a `last:N` view, one that
    /// does not verify) is named `unattributed`; a lane's first head is no
    /// move at all.
    fn side_head_change(&mut self, seq: u64, (lane, fork): (Lane, Option<u64>), logged: &str) {
        let verified = fork
            .filter(|fork| self.whole_trunk_forks.contains(fork))
            .and_then(|fork| {
                let asked = self.asked_elsewhere.get(&fork).unwrap_or(&self.model);
                self.rebuilt_trunk_head(asked, logged)
            });
        self.side_head_moved(seq, lane, logged, verified, None);
    }

    /// The warm request waiting for its meditation's line (the audit of
    /// 2026-11-11), its row written in its place: when `refilled`, its head
    /// is the trunk just rebuilt -- the warm sends that trunk, so its head
    /// leaves out the trunk's last message, as a request's leaves out its
    /// ask -- verified by digest; else (no meditation line followed, as a
    /// native summary's warm has none) it is not rebuilt.
    fn resolve_warm(&mut self, refilled: bool) {
        let Some((seq, logged, at)) = self.warm_pending.take() else {
            return;
        };
        let verified = refilled
            .then(|| self.rebuilt_head(&self.model, &self.trunk, &logged))
            .flatten();
        self.side_head_moved(seq, Lane::Warm, &logged, verified, Some(at));
    }

    /// A side lane's head now `logged`, `verified` when it was rebuilt: a
    /// move from the lane's last head is a row, attributed when both heads
    /// were rebuilt, pushed -- or put `at` its request's place.
    fn side_head_moved(
        &mut self,
        seq: u64,
        lane: Lane,
        logged: &str,
        verified: Option<Head>,
        at: Option<usize>,
    ) {
        let previous = self
            .side_heads
            .insert(lane, (logged.to_owned(), verified.clone()));
        let Some((previous_digest, previous_head)) = previous else {
            return;
        };
        if previous_digest == logged {
            return;
        }
        let id = format!("{}#prefix", request_id(seq));
        let at_request = request_id(seq);
        let row = match (previous_head, verified) {
            (Some(previous), Some(now)) => now
                .change_from(&previous)
                .map(|change| change.event(id.clone(), at_request.clone())),
            _ => None,
        };
        let row = row.unwrap_or(Event::PrefixChanged {
            id,
            at_request,
            reason: PrefixReason::Unattributed,
            diff: Vec::new(),
        });
        match at {
            Some(at) => {
                let at = at.min(self.events.len());
                self.events.insert(at, row);
                // A capture row written since sits one later now (#1144's
                // review): its fork's next patch counts on it there.
                for place in self.captures.values_mut().filter(|place| **place >= at) {
                    *place += 1;
                }
            }
            None => self.events.push(row),
        }
    }

    /// The head a request to `model` on the projected trunk carries, when
    /// `logged` is its digest -- the trunk, then the request's own last message, which
    /// `client::head` leaves out -- under the session's tools (or the `bash`
    /// definition an older log sent, #558). Never while the trunk carries
    /// something the log cannot rebuild.
    fn rebuilt_trunk_head(&self, model: &str, logged: &str) -> Option<Head> {
        let mut messages = self.trunk.clone();
        messages.push(Message::new(Role::User, String::new()));
        self.rebuilt_head(model, &messages, logged)
    }

    /// The head a request sending `messages` to `model` carries, when `logged`
    /// is its digest -- `client::head` leaves out the last message -- under the
    /// session's tools (or an earlier form of them, #558). Never while the
    /// trunk carries something the log cannot rebuild.
    fn rebuilt_head(&self, model: &str, messages: &[Message], logged: &str) -> Option<Head> {
        if self.trunk_unrebuilt.is_some() {
            return None;
        }
        let tools = self.tools.clone().ok()?;
        earlier_tools(&tools)
            .into_iter()
            .map(|tools| {
                Head::of(&RequestShape {
                    model: model.to_owned(),
                    cache_prefix: None,
                    messages: messages.to_vec(),
                    sampler: SamplerCard::empty(),
                    limits: Limits {
                        attempt: std::time::Duration::ZERO,
                        call: std::time::Duration::ZERO,
                        max_output_tokens: 0,
                        retries: 0,
                        context_window: None,
                        idle: None,
                    },
                    grammar: None,
                    template_kwargs: self.template_kwargs.clone(),
                    tools,
                })
            })
            .find_map(|rebuilt| rebuilt.logged_as(logged))
    }

    /// A turn's ask and its notes as the session sent them (#609): the
    /// notes in the ask's own message, before its words, for a log that
    /// says so (`notes_in_the_ask`); an earlier log's, each a user message
    /// of its own after the ask.
    fn with_notes(&self, mut asked: Message, notes: Vec<String>) -> Vec<Message> {
        if self.notes_in_the_ask {
            asked.notes = notes;
            return vec![asked];
        }
        std::iter::once(asked)
            .chain(notes.into_iter().map(|note| Message::new(Role::User, note)))
            .collect()
    }

    /// Turn `turn`'s user message as the session sent it: the ask's words,
    /// and each attached file read back from the recording and attached
    /// through [`crate::client::attach`], in the line's order (#372).
    fn user_message(&self, turn: u32) -> Result<Message, String> {
        self.attached(
            self.asks.get(&turn).map_or("", String::as_str),
            self.ask_files.get(&turn),
        )
    }

    /// A user message of `text`, with each of `files` read back from the
    /// recording and attached to it.
    fn attached(
        &self,
        text: &str,
        files: Option<&Vec<log::RecordedFile>>,
    ) -> Result<Message, String> {
        let mut message = Message::new(Role::User, text);
        let Some(files) = files else {
            return Ok(message);
        };
        let Some(recording) = &self.recording else {
            return Err("no recording directory to read it back from".to_owned());
        };
        for file in files {
            let bytes = std::fs::read(recording.join(&file.path))
                .map_err(|why| format!("{}: {why}", file.path))?;
            message = crate::client::attach(message, file, &bytes)
                .map_err(|why| format!("{}: {why}", file.path))?;
        }
        Ok(message)
    }

    /// The trunk after an answered trunk request: its ask and its answer,
    /// appended as the session appends them.
    fn answered(&mut self, to_request: u64, said: Message) {
        let Some(turn) = self.turn_of.get(&to_request) else {
            return;
        };
        let turn = *turn;
        // A tool step: the session goes on with it, and puts it on the
        // trunk only when the turn settles (#472).
        if self.stepped.contains(&to_request) {
            self.steps.entry(turn).or_default().push(Step {
                request: to_request,
                said,
                calls: Vec::new(),
                after: Joined::default(),
                unrebuilt: None,
                unseen: false,
            });
            return;
        }
        self.onto_the_trunk(turn, usize::MAX);
        self.trunk.push(said);
    }

    /// Why the conversation at `line` could not be rebuilt, when an
    /// attachment, a tool or what the session started from is what is
    /// missing.
    fn why_unrebuilt(&self, line: &log::Line) -> Option<String> {
        match &line.event {
            Line::Request { turn, .. } => self.request_messages(*turn).1,
            _ => self
                .trunk_unrebuilt
                .clone()
                .or_else(|| self.tools.as_ref().err().cloned()),
        }
    }

    /// The last turn where the log stops: its number when nothing of it stands
    /// in the conversation, and whether it was cut short ([`Standing`]). One
    /// that never settled joins the trunk here, as a turn that failed leaves
    /// it but for its last step: the one the log stopped under rides too, each
    /// call with no result answered as one a cancel reached before it ran. It
    /// joins once a call of it had run, by its line; or, where the session
    /// asked nobody before a call by then (`ran_at_once`, [`asked_nobody`]), once
    /// an answer had called for one, since that call was run at once.
    fn last_turn(&mut self, lines: &[log::Line], ran_at_once: bool) -> (Option<u32>, bool) {
        let Some(turn) = self.asks.keys().next_back().copied() else {
            return (None, false);
        };
        let (mut settled, mut unanswered, mut ran) = (false, false, false);
        for line in lines {
            match line.event {
                Line::TurnSettled { turn: of, reason } if of == turn => {
                    settled = true;
                    unanswered = !matches!(
                        reason,
                        log::SettleReason::Final | log::SettleReason::MaxSteps
                    );
                }
                // The conversation went back to before the turn.
                Line::TangentClose { .. } => unanswered = false,
                Line::ToolCall {
                    turn: of, request, ..
                } => ran |= of == turn && !self.capped.contains(&request),
                _ => {}
            }
        }
        let mut steps = self.steps.get(&turn).into_iter().flatten();
        ran |= ran_at_once && steps.any(|step| !self.capped.contains(&step.request));
        if self.kept.contains(&turn) {
            return (None, unanswered);
        }
        if let Some(gone) = self.ridden.get(&turn).filter(|gone| **gone > 0) {
            self.trunk_unrebuilt = Some(format!(
                "{gone} step(s) of turn {turn} are in the log it was carried from, and not in \
                 this one"
            ));
        }
        if settled || !ran {
            return (Some(turn), false);
        }
        let (sent, _) = self.request_messages(turn);
        if let Some(step) = self.steps.get_mut(&turn).and_then(|steps| steps.last_mut()) {
            // Each call's line is written before the next call begins.
            let begun = streamed_calls(lines, step.request, &sent)
                .into_iter()
                .filter(|call| !call.name.is_empty());
            step.calls
                .extend(begun.skip(step.calls.len()).map(|call| (call, None)));
            for (call, result) in &mut step.calls {
                result.get_or_insert_with(|| {
                    Message::tool_result(call.id.clone(), super::session::UNRECORDED_CALL)
                });
            }
        }
        self.leave_cut_off_out(turn);
        self.onto_the_trunk(turn, usize::MAX);
        (None, true)
    }

    /// The steps of turn `turn` without the answers that their output cap ended
    /// (#1205), as the session leaves them out of a turn that fails, is cancelled
    /// or is stopped (`State::keep_ran_steps`). What the operator said after one
    /// stays.
    fn leave_cut_off_out(&mut self, turn: u32) {
        let steps = self.steps.remove(&turn).unwrap_or_default();
        if self.went_on(turn) {
            // A rebuild may have kept these alone, and compacted the steps that
            // ran. The ask stays for them.
            self.compacted.entry(turn).or_default();
        }
        let mut kept: Vec<Step> = Vec::new();
        for step in steps {
            if !self.capped.contains(&step.request) {
                kept.push(step);
                continue;
            }
            let (said, unrebuilt) = step.after;
            let before = match kept.last_mut() {
                Some(step) => &mut step.after,
                None => self.joined_the_ask.entry(turn).or_default(),
            };
            before.0.extend(said);
            before.1 = before.1.take().or(unrebuilt);
        }
        if !kept.is_empty() {
            self.steps.insert(turn, kept);
        }
    }

    /// Whether turn `turn` went on from a step that ran: a request of its
    /// before the last one was answered, and the answer was whole. Or steps of
    /// the session before rode into it.
    fn went_on(&self, turn: u32) -> bool {
        let requests = self.turn_of.iter().filter(|(_, of)| **of == turn);
        let mut requests = requests.rev().skip(1);
        self.rode.contains(&turn)
            || requests.any(|(request, _)| {
                let answer = self.outcome.get(request);
                matches!(answer, Some(Line::Response { .. })) && !self.capped.contains(request)
            })
    }

    /// Turn `turn`'s exchange onto the trunk, as the session puts it there:
    /// the user message, then its first `steps` tool steps (#472). A final
    /// answer keeps every step; a `max_steps` settle keeps all but the last.
    fn onto_the_trunk(&mut self, turn: u32, steps: usize) {
        self.kept.insert(turn);
        let asked = self.user_message(turn).unwrap_or_else(|why| {
            self.trunk_unrebuilt.get_or_insert_with(|| {
                format!("the trunk carries turn {turn}'s attachment: {why}")
            });
            Message::new(
                Role::User,
                self.asks.get(&turn).cloned().unwrap_or_default(),
            )
        });
        let notes = self.notes.get(&turn).cloned().unwrap_or_default();
        let opening = self.with_notes(asked, notes);
        self.trunk.extend(opening);
        if let Some((joined, unrebuilt)) = self.joined_the_ask.remove(&turn) {
            if let Some(why) = unrebuilt {
                self.trunk_unrebuilt
                    .get_or_insert_with(|| format!("the trunk carries turn {turn}'s {why}"));
            }
            self.trunk.extend(joined);
        }
        // The steps a split compacted from its requests first: the session's
        // exchange kept them (#884), and counts of steps count them.
        let compacted = self.compacted.remove(&turn).unwrap_or_default();
        let steps = steps.saturating_add(compacted.len());
        let taken: Vec<Step> = compacted
            .into_iter()
            .chain(self.steps.remove(&turn).unwrap_or_default())
            .collect();
        for step in taken.iter().take(steps) {
            if let Some(why) = step.unrebuilt() {
                self.trunk_unrebuilt
                    .get_or_insert_with(|| format!("the trunk carries turn {turn}'s {why}"));
            }
            self.trunk.extend(step.messages());
        }
    }

    /// Turn `turn` is over, or its log stops. Where the server would not take
    /// its last request, what may be why leaves the conversation, as the
    /// session takes it out ([`super::refused`]). What is given back is what the
    /// operator had said of that in a session before.
    fn leave_out(&mut self, turn: u32) -> Vec<Message> {
        if !self.not_taken.remove(&turn) {
            return Vec::new();
        }
        let unheard = self.unheard();
        let since = std::mem::take(&mut self.said_since).into_iter();
        let here = since.filter(|turn| self.kept.contains(turn)).count();
        let calls = super::refused::last_calls(&self.trunk);
        if let Some(before) = self.tangent_trunk.as_mut()
            && super::refused::last_calls(before) == calls
        {
            super::refused::withhold(before, unheard);
        }
        let mut said = super::refused::withhold(&mut self.trunk, unheard);
        said.truncate(said.len().saturating_sub(here));
        // What had an answer in the session before stays at the first refusal
        // alone, from log v58 on.
        if self.version >= log::BESIDE_A_CARRY && self.taken == Some(0) {
            self.taken = None;
        }
        said
    }

    /// What the operator said at the end of the conversation that no answered
    /// request has held, which this takes out of there, and out of the one that
    /// a tangent's close goes back to, where they end alike. And whether one has
    /// held the rest.
    fn unsaid(&mut self) -> (Vec<Message>, bool) {
        let unheard = self.unheard();
        let calls = super::refused::last_calls(&self.trunk);
        if let Some(before) = self.tangent_trunk.as_mut()
            && super::refused::last_calls(before) == calls
        {
            super::refused::unsaid(before, unheard);
        }
        let said = super::refused::unsaid(&mut self.trunk, unheard);
        let rest = unheard - said.len();
        (said, rest == 0)
    }

    /// How many messages at the end of the conversation no answered request has
    /// held ([`super::refused::unheard`]).
    fn unheard(&self) -> usize {
        self.unheard_since(self.taken)
    }

    /// The same, where `taken` is the last request that was answered.
    fn unheard_since(&self, taken: Option<u64>) -> usize {
        let calls = super::refused::last_calls(&self.trunk);
        let made = taken.is_none_or(|taken| {
            let mut calls = calls.iter();
            calls.any(|call| self.asked_for.contains(&(taken, (*call).to_owned())))
        });
        let joined = self.said_since.iter();
        let said = joined.filter(|turn| self.kept.contains(turn)).count();
        // Before log v58 what was said behind a refill alone was not counted.
        let made = made && (self.version >= log::BESIDE_A_CARRY || !calls.is_empty());
        super::refused::unheard(&self.trunk, made, said)
    }

    /// A fork's settling: the record's fork row carries no outcome, so a
    /// fork settled `value` is carried by its capture row and any other
    /// outcome is named with its word.
    fn fork_settled(&mut self, seq: u64, fork: u64, outcome: log::ForkOutcome) {
        if outcome != log::ForkOutcome::Value {
            self.name(
                seq,
                "fork.settled",
                format!(
                    "fork f/{fork} settled `{}`: the record's fork row carries no outcome, and \
                     only a fork settled `value` captures",
                    outcome.tag()
                ),
                None,
            );
        }
    }

    /// A tool step's lines (#472): a `tool_call` -- onto its step, and its
    /// row -- or a `max_steps` settle, which puts the steps that ran on the
    /// trunk but not the last.
    fn stepping(&mut self, line: &log::Line) {
        if let Line::TurnSettled { turn, .. } = &line.event {
            let ran = self.steps.get(turn).map_or(0, Vec::len).saturating_sub(1);
            self.onto_the_trunk(*turn, ran);
            return;
        }
        if let Line::ToolCall { id, shown, .. } = &line.event {
            self.call_lines
                .insert(line.seq, (id.clone(), shown.clone()));
        }
        self.step_call(&line.event);
        self.tool_call_line(line.seq, &line.event);
    }

    /// A turn settled `failed` or `timeout`: the steps the turn went on from
    /// -- every step but one whose request was the turn's last, and none that
    /// the output cap ended -- join the trunk with its ask, as the session puts
    /// them there. None completed, and nothing joins it.
    fn failed_after_steps(&mut self, turn: u32) {
        let last_request = self
            .turn_of
            .iter()
            .filter(|(_, of)| **of == turn)
            .map(|(request, _)| *request)
            .max();
        self.leave_cut_off_out(turn);
        let steps = self.steps.get(&turn).map_or(0, Vec::len);
        let unfinished = self
            .steps
            .get(&turn)
            .and_then(|steps| steps.last())
            .is_some_and(|step| Some(step.request) == last_request);
        let completed = steps - usize::from(unfinished);
        // None completed since a split, but the steps it compacted did
        // (#884): they join the trunk, as the session's ran steps do.
        if completed == 0 && !self.compacted.contains_key(&turn) {
            self.steps.remove(&turn);
            return;
        }
        self.onto_the_trunk(turn, completed);
    }

    /// A turn that settled short of an answer: what of it joins the trunk,
    /// as the session puts it there (#541, #575).
    fn cut_short(&mut self, turn: u32, reason: log::SettleReason) {
        if reason == log::SettleReason::Cancelled {
            self.cancelled_turn(turn);
        } else {
            self.failed_after_steps(turn);
        }
    }

    /// A cancelled call: named, since the record has no row for one, and
    /// its text kept for its turn's settling (#575).
    fn cancelled_call(&mut self, seq: u64, request: u64, partial: &str) {
        if let Some(turn) = self.turn_of.get(&request) {
            self.cancelled_text.insert(*turn, partial.to_owned());
        }
        self.name(
            seq,
            "cancelled",
            "a cancelled call: the record has no row for one".to_owned(),
            Some(partial.to_owned()),
        );
    }

    /// A turn settled `cancelled` (#575): every step it took joins the trunk
    /// with its ask -- the one a cancel cut short has each call answered on
    /// its line -- and then, when the cancel came while it was generating,
    /// the text it had said. Nothing taken and nothing said, and nothing
    /// joins it.
    fn cancelled_turn(&mut self, turn: u32) {
        self.leave_cut_off_out(turn);
        let steps = self.steps.get(&turn).map_or(0, Vec::len);
        let said = self
            .cancelled_text
            .remove(&turn)
            .filter(|text| !text.is_empty());
        if steps == 0 && said.is_none() && !self.compacted.contains_key(&turn) {
            return;
        }
        self.onto_the_trunk(turn, usize::MAX);
        if let Some(text) = said {
            self.trunk.push(Message::new(Role::Assistant, text));
        }
    }

    /// A `tool_call` line's call, onto its step (#472).
    fn step_call(&mut self, line: &Line) {
        let Line::ToolCall {
            request,
            turn,
            id,
            name,
            arguments,
            shown,
            files,
            recovered_from,
            ..
        } = line
        else {
            return;
        };
        // The session sends none back that was cut off before its name.
        if name.is_empty() {
            return;
        }
        let result = shown
            .as_ref()
            .map(|shown| self.tool_result(id, shown, files.as_deref().unwrap_or_default()));
        if let Some(step) = self
            .steps
            .get_mut(turn)
            .and_then(|steps| steps.iter_mut().rfind(|step| step.request == *request))
        {
            let (result, why) = match result {
                Some((result, why)) => (Some(result), why),
                None => (None, None),
            };
            if step.unrebuilt.is_none() {
                step.unrebuilt = why.map(|why| format!("call {id}'s image: {why}"));
            }
            // A call recovered from the answer's text (#560): the session put
            // what was left of the answer on the trunk, and so does this --
            // the same recovery, once, at the step's first call.
            if recovered_from.is_some()
                && step.calls.is_empty()
                && let Some(recovery) = crate::client::xml_fallback::try_recover(&step.said.content)
            {
                step.said.content = recovery.remaining;
            }
            step.calls.push((
                ToolCall {
                    id: id.clone(),
                    name: name.clone(),
                    arguments: arguments.clone(),
                },
                result,
            ));
        }
    }

    /// Call `id`'s result message as the session sent it: what it was shown,
    /// and each image among the line's `files` -- `read`'s (#557), never a
    /// capped output's whole -- read back from the recording and attached
    /// through [`crate::client::attach`]; with why, when one could not be.
    fn tool_result(
        &self,
        id: &str,
        shown: &str,
        files: &[log::RecordedFile],
    ) -> (Message, Option<String>) {
        let mut message = Message::tool_result(id.to_owned(), shown.to_owned());
        for file in files
            .iter()
            .filter(|file| file.media_type.starts_with("image/"))
        {
            let Some(recording) = &self.recording else {
                return (
                    message,
                    Some("no recording directory to read it back from".to_owned()),
                );
            };
            let attached = std::fs::read(recording.join(&file.path))
                .map_err(|why| format!("{}: {why}", file.path))
                .and_then(|bytes| {
                    crate::client::attach(message.clone(), file, &bytes)
                        .map_err(|why| format!("{}: {why}", file.path))
                });
            match attached {
                Ok(attached) => message = attached,
                Err(why) => return (message, Some(why)),
            }
        }
        (message, None)
    }

    fn response(
        &mut self,
        seq: u64,
        to_request: u64,
        text: &str,
        timings: Option<&log::Timings>,
        usage: Option<&log::Usage>,
    ) {
        // A fork's cache share, over its responses' usage (#555).
        if let (Some(&fork), Some(usage)) = (self.fork_calls.get(&to_request), usage)
            && usage.cached_tokens.is_some()
        {
            let (read, prompt) = self.fork_cache.entry(fork).or_default();
            *read += usage.cached_tokens.unwrap_or(0);
            *prompt += usage.prompt_tokens;
            let share = cache_read_share(*read, *prompt);
            let id = format!("f/{fork}");
            if let Some(Event::Fork {
                cache_read_share, ..
            }) = self
                .events
                .iter_mut()
                .find(|event| matches!(event, Event::Fork { id: row, .. } if *row == id))
            {
                *cache_read_share = share;
            }
        }
        // The response keeps its row whatever its count (#645).
        let counted = output_tokens(usage, timings, self.engine);
        if let Err(why) = counted {
            self.name(seq, "response", format!("output_tokens: {why}"), None);
        }
        let (output_tokens, output_from) = counted.ok().unzip();
        self.events.push(Event::Response {
            cache_read: usage.and_then(|usage| usage.cached_tokens),
            cache_creation: usage.and_then(|usage| usage.cache_creation_tokens),
            cache_creation_5m: usage.and_then(|usage| usage.cache_creation_5m_tokens),
            cache_creation_1h: usage.and_then(|usage| usage.cache_creation_1h_tokens),
            id: format!("{}#response", request_id(to_request)),
            to_request: request_id(to_request),
            output_tokens,
            output_from,
            text: Some(text.to_owned()),
            timings: timings.and_then(timings_of),
            model: None,
        });
    }
}

/// The calls that `request`'s answer streamed, put together as the session
/// puts them together, in the order it runs them. `sent` is the conversation
/// that they came in, which their ids are told apart from.
fn streamed_calls(lines: &[log::Line], request: u64, sent: &[Message]) -> Vec<ToolCall> {
    let mut calls = super::tool_loop::Calls::default();
    for line in lines {
        let Line::Delta {
            request: of,
            piece:
                log::Piece::ToolCall {
                    index,
                    id,
                    name,
                    arguments,
                },
        } = &line.event
        else {
            continue;
        };
        if *of == request {
            calls.piece(*index, id.as_deref(), name.as_deref(), arguments);
        }
    }
    calls
        .into_calls(request, sent)
        .into_iter()
        .map(|call| ToolCall {
            id: call.id,
            name: call.name,
            arguments: call.arguments,
        })
        .collect()
}

/// `read` over `prompt` to four places, half up, as a record decimal; none
/// for an empty prompt (#555).
fn cache_read_share(read: u64, prompt: u64) -> Option<record::json::Decimal> {
    if prompt == 0 {
        return None;
    }
    let ten_thousandths =
        (u128::from(read) * 10_000 * 2 + u128::from(prompt)) / (2 * u128::from(prompt));
    record::json::Decimal::new(&format!(
        "{}.{:04}",
        ten_thousandths / 10_000,
        ten_thousandths % 10_000
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::log::{
        FailReason, HeadMessage, Lane, Role, SettleReason, State, Timings, Usage, VERSION,
    };
    use crate::formats::record::Record;

    /// A log written before #1133 and before dogma 21 sent both the timed
    /// background line that did not name `task_stop` as a tool and the phase
    /// tool that said "the operator": its heads rebuild only with both.
    #[test]
    fn a_log_before_both_tool_text_changes_has_its_tools_among_the_earlier_forms() {
        use super::super::{session, tool_loop};
        let phases = ["plan".to_owned(), "build".to_owned()];
        let tools = vec![
            tool_loop::bash_tool_timed(true, Some(180_000)),
            session::phase_tool(&phases),
        ];
        let mut sent = tools.clone();
        sent[0].description = sent[0].description.as_deref().map(|text| {
            text.replace(
                tool_loop::BACKGROUND_RUNNING,
                tool_loop::BACKGROUND_RUNNING_BEFORE_THE_TASK_STOP_TOOL,
            )
        });
        sent[1].description = Some(session::PHASE_TOOL_BEFORE_THE_USER.to_owned());
        assert_ne!(sent[0], tools[0], "the bash line changed");
        assert_ne!(sent[1], tools[1], "the phase tool changed");
        assert!(
            earlier_tools(&tools).contains(&sent),
            "the tools a log sent before both changes are not among the earlier forms"
        );
    }

    /// #609's c2: a session's self-capture tools are rebuilt from the set its
    /// lever names, c1 where it names none, so a c2 session's described
    /// parameters are the ones its requests carried.
    #[test]
    fn self_capture_tools_are_rebuilt_from_the_set_the_lever_names() {
        use crate::dogma::capture::{C1, C2};
        let lever = |word: &str| BTreeMap::from([("self_capture".to_owned(), word.to_owned())]);
        assert_eq!(capture_contract_of(None), &C1);
        assert_eq!(capture_contract_of(Some(&lever("on:every:3"))), &C1);
        let c2 = lever(&format!("on:every:3:c2:{}", C2.digest()));
        assert_eq!(capture_contract_of(Some(&c2)), &C2);
        let names = ["update_record".to_owned()];
        let rebuilt =
            tools_of(&names, None, capture_contract_of(Some(&c2)), None, &[]).expect("declared");
        let sent = crate::capture::tools::definitions(
            &crate::capture::tools::contract_of(&C2).expect("c2"),
        );
        assert_eq!(rebuilt[0], sent[0]);
        assert_ne!(
            tools_of(&names, None, &C1, None, &[]).expect("declared")[0],
            sent[0],
            "c1's and c2's update_record differ"
        );
    }

    fn regime() -> Regime {
        let regimen =
            crate::formats::regimen::parse(crate::drive::canned::DEV_LOOP).expect("a regimen");
        crate::drive::regimen::regime_of(&regimen, false).expect("a regime")
    }

    fn head() -> String {
        "a".repeat(64)
    }

    fn numbered(events: Vec<Line>) -> Vec<log::Line> {
        events
            .into_iter()
            .enumerate()
            .map(|(seq, event)| log::Line {
                seq: seq as u64,
                t: seq as u64 * 5,
                event,
            })
            .collect()
    }

    fn start() -> Line {
        Line::SessionStart {
            phase_document: None,
            bash_timeout_ms: None,
            shown_roots: None,
            scenario_fixed: None,
            version: VERSION,
            opened: 1_790_000_000_000,
            model: "a-model".to_owned(),
            head: vec![HeadMessage {
                role: Role::System,
                content: "you are the trunk".to_owned(),
            }],
            serving: None,
            claim: None,
            provenance: None,
            tools: None,
            template_kwargs: None,
            unsent: None,
            approvals_off: None,
            fork_delivery: None,
            reasoning_effort_default: None,
            instruction_files: None,
            levers: None,
            tool_output: None,
            phases: None,
            phase_transitions: None,
            opening_phase: None,
            fork_asks: None,
            notes_in_the_ask: None,
            compaction_persists: None,
            build_dirty: None,
            build_commit: None,
            api_unchecked: None,
            sampler_pins: None,
            max_api_requests: None,
            api_retries: None,
            api_retry_after_max_seconds: None,
            run: None,
            rehearsing_as: None,
            head_nonce: None,
            phase_tool_description_sha256: None,
            answer_tool_sha256: None,
            answer_tools_sha256: None,
            carried_from: None,
            carried_source: None,
            cwd: None,
            resumed_from: None,
            worktree_start_sha256: None,
            mcp_servers: None,
            mcp_results: None,
        }
    }

    /// The warm turn-2 capture's counts (`e7051ef`): 18 prefilled, 160 from
    /// the cache, 66 generated.
    fn warm() -> Timings {
        Timings {
            prompt_n: Some(18),
            cache_n: Some(160),
            predicted_n: Some(66),
            ..Timings::default()
        }
    }

    /// A line with no record row is named by its own kind, never as
    /// `progress`: a trunk self-capture's `patch`, which has no fork (#609),
    /// and what the session logs beside its turns.
    #[test]
    fn a_line_with_no_row_is_named_by_its_own_kind() {
        let mut events = vec![start()];
        events.extend(answered(1, 3, None, None));
        events.push(Line::Patch {
            fork: None,
            lane: Some("self-capture".to_owned()),
            op: log::PatchOp::Add,
            entry: log::PatchEntry {
                id: "r3/call-1/fact".to_owned(),
                text: "Hello".to_owned(),
                category: None,
                authority: None,
                kept_from: None,
                confirms: None,
                pinned: None,
            },
            supersedes: None,
            tangent: None,
            reason: None,
            refuted: None,
            carried: None,
        });
        let steer = events.len() as u64;
        events.extend([
            Line::Steer {
                turn: 1,
                text: "and the tests".to_owned(),
                files: None,
            },
            Line::Steered { turn: 1, steer },
            Line::SteerReturned { steer },
            Line::ForkQueued {
                question: "what next?".to_owned(),
            },
            Line::TrunkClamped {
                turn: 1,
                window_cap: 8_192,
                cap: 4_096,
                forks: Vec::new(),
            },
            Line::TrunkWaited {
                turn: 1,
                forks: Vec::new(),
                wait_ms: 5,
                window_cap: 8_192,
                cap: 4_096,
            },
            Line::RequestRetried {
                request: 3,
                status: 429,
                retry_after: None,
                attempt: 1,
                wait_ms: 5,
                image_refused: None,
            },
        ]);
        let projection = project(&numbered(events), &regime(), None).expect("projected");
        let kinds: Vec<&str> = projection
            .unspellable
            .iter()
            .map(|item| item.kind)
            .collect();
        let own = [
            "patch",
            "steer",
            "steered",
            "steer.returned",
            "fork.queued",
            "trunk.clamped",
            "trunk.waited",
            "request.retried",
        ];
        for kind in own {
            assert!(kinds.contains(&kind), "{kind} in {kinds:?}");
        }
        assert!(!kinds.contains(&"progress"), "{kinds:?}");
    }

    /// One answered turn, its request at `request`.
    fn answered(
        turn: u32,
        request: u64,
        timings: Option<Timings>,
        usage: Option<Usage>,
    ) -> Vec<Line> {
        vec![
            Line::Ask {
                turn,
                text: "say hello".to_owned(),
                scoping: None,
                files: None,
                task: None,
                resumed: None,
                steer: None,
            },
            Line::Settlement {
                from: State::Awaiting,
                to: State::Turn,
            },
            Line::Request {
                turn,
                lane: Lane::Trunk,
                head_sha256: Some(head()),
                fork: None,
                max_tokens: None,
                beside: None,
                sized_tokens: None,
            },
            Line::Delta {
                request,
                piece: log::Piece::Text("Hello".to_owned()),
            },
            Line::Response {
                reasoning_signature: None,
                redacted: None,
                to_request: request,
                text: "Hello".to_owned(),
                finish_reason: Some("stop".to_owned()),
                reasoning: None,
                timings,
                usage,
                capped: None,
            },
            Line::TurnSettled {
                turn,
                reason: SettleReason::Final,
            },
            Line::Settlement {
                from: State::Turn,
                to: State::Awaiting,
            },
        ]
    }

    /// [`warm`], as the client's transport reports it.
    fn warm_client() -> crate::client::stream::Timings {
        crate::client::stream::Timings {
            prompt_n: Some(18),
            cache_n: Some(160),
            predicted_n: Some(66),
            ..crate::client::stream::Timings::default()
        }
    }

    fn validates(projection: &Projection) {
        let rendered = record::render(&Record {
            events: projection.events.clone(),
        });
        record::parse(&rendered).unwrap_or_else(|why| panic!("{why:?}\n{rendered}"));
    }

    /// A TabbyAPI-shaped log (#645): each response carries the server's
    /// `timings` and its `usage`. On an uncited engine every turn and
    /// response is counted by `usage` and says so; on a cited one by
    /// `timings`, as before; and nothing goes unspelled either way.
    #[test]
    fn a_response_with_usage_counts_every_row_on_an_uncited_engine() {
        let mut lines = a_real_session_log_timed(Some(warm_client()));
        for line in &mut lines {
            if let Line::Response { usage, .. } = &mut line.event {
                *usage = Some(log::Usage {
                    prompt_tokens: 2647,
                    completion_tokens: 904,
                    cached_tokens: None,
                    cache_creation_tokens: None,
                    cache_creation_5m_tokens: None,
                    cache_creation_1h_tokens: None,
                });
            }
        }
        let counted = |engine: Option<Engine>| {
            let projection = project(&lines, &regime(), engine).expect("projected");
            assert!(
                projection.unspellable.is_empty(),
                "{:?}",
                projection.unspellable
            );
            validates(&projection);
            projection
                .events
                .iter()
                .filter_map(|event| match event {
                    Event::Turn {
                        prefill_tokens,
                        prefill_from,
                        ..
                    } => Some(("turn", prefill_tokens.map(Count::get), *prefill_from)),
                    Event::Response {
                        output_tokens,
                        output_from,
                        ..
                    } => Some(("response", output_tokens.map(Count::get), *output_from)),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let by_usage = counted(None);
        assert_eq!(by_usage.len(), 4, "{by_usage:?}");
        assert!(
            by_usage.iter().all(|(kind, count, from)| {
                *from == Some(CountSource::Usage)
                    && *count == Some(if *kind == "turn" { 2647 } else { 904 })
            }),
            "{by_usage:?}"
        );
        let by_timings = counted(Some(Engine::Commit("e7051ef")));
        assert!(
            by_timings
                .iter()
                .all(|(_, _, from)| *from == Some(CountSource::Timings)),
            "{by_timings:?}"
        );
    }

    #[test]
    fn on_a_cited_engine_the_counts_derive_from_timings() {
        let projection = project(
            &a_real_session_log_timed(Some(warm_client())),
            &regime(),
            Some(Engine::Commit("e7051ef")),
        )
        .expect("projected");
        assert!(
            projection.unspellable.is_empty(),
            "{:?}",
            projection.unspellable
        );
        let turns: Vec<(u32, u64)> = projection
            .events
            .iter()
            .filter_map(|event| match event {
                Event::Turn {
                    index,
                    prefill_tokens,
                    ..
                } => Some((*index, prefill_tokens.map_or(0, Count::get))),
                _ => None,
            })
            .collect();
        assert_eq!(turns, [(1, 178), (2, 178)], "prompt_n + cache_n");
        let outputs: Vec<(String, u64)> = projection
            .events
            .iter()
            .filter_map(|event| match event {
                Event::Response {
                    to_request,
                    output_tokens,
                    ..
                } => Some((to_request.clone(), output_tokens.map_or(0, Count::get))),
                _ => None,
            })
            .collect();
        assert_eq!(
            outputs
                .iter()
                .map(|(_, output)| *output)
                .collect::<Vec<_>>(),
            [66, 66],
            "predicted_n: {outputs:?}"
        );
        validates(&projection);
    }

    #[test]
    fn on_an_uncited_engine_no_count_is_derived_and_every_one_is_named() {
        let projection = project(
            &a_real_session_log_timed(Some(warm_client())),
            &regime(),
            None,
        )
        .expect("projected");
        // Every turn and response keeps its row (#645), its count absent:
        // never a number derived from timings nobody measured equal.
        let counts: Vec<(&str, Option<u64>)> = projection
            .events
            .iter()
            .filter_map(|event| match event {
                Event::Turn { prefill_tokens, .. } => {
                    Some(("turn", prefill_tokens.map(Count::get)))
                }
                Event::Response { output_tokens, .. } => {
                    Some(("response", output_tokens.map(Count::get)))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            counts,
            [
                ("turn", None),
                ("response", None),
                ("turn", None),
                ("response", None)
            ],
            "{:?}",
            projection.events
        );
        let named: Vec<&str> = projection
            .unspellable
            .iter()
            .map(|item| item.kind)
            .collect();
        assert_eq!(
            named,
            ["ask", "response", "ask", "response"],
            "each count, named"
        );
        assert!(
            projection.unspellable[1]
                .why
                .contains("equality unmeasured for this engine")
        );
        validates(&projection);
    }

    /// A meditation (log v6, #493) is the record's `meditation` row at its turn, its
    /// `rendered_bytes` the render's length.
    #[test]
    fn a_meditation_is_a_meditation_row_at_its_turn() {
        let render = "# working set\nd1\ta tracker\n";
        let mut events = vec![start()];
        events.extend(answered(1, 3, Some(warm()), None));
        events.push(Line::Meditation {
            asks: None,
            phase_document: None,
            newest_turn_tokens: None,
            refilled_anyway: None,
            earlier_left_out: None,
            empty: None,
            carry: None,
            summary_tokens: None,
            operator_changes: None,
            unaddressed: None,
            at_turn: 1,
            reason: log::MeditationReason::Operator,
            prefix_hash_before: "a".repeat(64),
            prefix_hash_after: "b".repeat(64),
            frame: crate::meditation::render::FRAME_VERSION.to_owned(),
            render: render.to_owned(),
            carried_entries: 1,
            carried_turns: 0,
            tail_tokens: None,
            carried_tokens: None,
            phase: None,
            tool_outputs: None,
            outputs: None,
            carried_outputs: None,
            carried_output_bytes: None,
            background: None,
            placement: None,
            render_budget: None,
            fired: None,
            warm: None,
            turn_steps: None,
            audit_notes: None,
            audit_notes_unreached: None,
            trunk_sha256: None,
            object_sha256: None,
            restored_files: None,
            worktree_sha256: None,
        });
        let projection = project(
            &numbered(events),
            &regime(),
            Some(Engine::Commit("e7051ef")),
        )
        .expect("projected");
        assert!(
            projection.events.iter().any(|event| matches!(
                event,
                Event::Meditation { at_turn: 1, rendered_bytes, .. }
                    if rendered_bytes.get() == render.len() as u64
            )),
            "{:#?}",
            projection.events
        );
        validates(&projection);
    }

    /// A meditation that kept a tail (#552): its row names the depth and what
    /// the projection's own cut of the rebuilt trunk kept -- the turn before
    /// it, whole -- and the record validates.
    #[test]
    fn a_meditation_that_kept_a_tail_names_its_depth_and_what_it_kept() {
        let mut events = vec![start()];
        events.extend(answered(1, 3, Some(warm()), None));
        events.push(Line::Meditation {
            asks: None,
            phase_document: None,
            newest_turn_tokens: None,
            refilled_anyway: None,
            earlier_left_out: None,
            empty: None,
            carry: None,
            summary_tokens: None,
            operator_changes: None,
            unaddressed: None,
            at_turn: 1,
            reason: log::MeditationReason::Operator,
            prefix_hash_before: "a".repeat(64),
            prefix_hash_after: "b".repeat(64),
            frame: crate::meditation::render::FRAME_VERSION.to_owned(),
            render: "# working set\n".to_owned(),
            carried_entries: 1,
            carried_turns: 1,
            tail_tokens: Some(10_000),
            carried_tokens: Some(1),
            phase: None,
            tool_outputs: None,
            outputs: None,
            carried_outputs: None,
            carried_output_bytes: None,
            background: None,
            placement: None,
            render_budget: None,
            fired: None,
            warm: None,
            turn_steps: None,
            audit_notes: None,
            audit_notes_unreached: None,
            trunk_sha256: None,
            object_sha256: None,
            restored_files: None,
            worktree_sha256: None,
        });
        let projection = project(
            &numbered(events),
            &regime(),
            Some(Engine::Commit("e7051ef")),
        )
        .expect("projected");
        let row = projection
            .events
            .iter()
            .find_map(|event| match event {
                Event::Meditation {
                    tail_tokens,
                    carried_turns,
                    carried_tokens,
                    ..
                } => Some((*tail_tokens, *carried_turns, carried_tokens.is_some())),
                _ => None,
            })
            .expect("a meditation row");
        assert_eq!(row, (Some(10_000), Some(1), true));
        validates(&projection);
    }

    /// The steps a refill kept collapsed (v51) are the oldest it kept. In a
    /// resumed turn those are first the steps that rode in from the log it
    /// was carried from, which this log may not hold (#1151). Here two rode:
    /// the refill compacts one, and of the three it collapses the other is
    /// one. So this log's first two steps are collapsed, and its last is not.
    #[test]
    fn a_refills_collapsed_steps_count_those_this_log_does_not_hold_first() {
        let mut lines = log::parse(include_str!(
            "../../formats/log/fixtures/valid/a-v51-refill-that-keeps-a-step-collapsed.jsonl"
        ))
        .expect("the fixture");
        for line in &mut lines {
            match &mut line.event {
                Line::Request { head_sha256, .. } => *head_sha256 = Some(head()),
                Line::Meditation { turn_steps, .. } => {
                    *turn_steps = Some(log::TurnSteps {
                        kept: 4,
                        compacted: 1,
                        collapsed: 3,
                    });
                }
                _ => {}
            }
        }
        let refill = lines
            .iter()
            .position(|line| matches!(line.event, Line::Meditation { .. }))
            .expect("its refill");
        let mut walk = walk_of(&lines, (String::new(), None), None).expect("a walk");
        walk.ridden.insert(1, 2);
        for line in &lines[1..=refill] {
            walk.line(line).expect("a line");
        }
        let results: Vec<String> = walk.steps[&1]
            .iter()
            .flat_map(Step::messages)
            .filter(|message| message.role == crate::client::shape::Role::Tool)
            .map(|message| message.content)
            .collect();
        assert_eq!(
            results[..2],
            [
                "recorded: r3/call-1/fact",
                "(You have read this output: 464 characters, 11 lines. It is no longer shown here. The same call shows it again.)"
            ]
        );
        assert!(results[2].starts_with("08:30 the tests of part 1"));
    }

    #[test]
    fn a_response_with_the_servers_usage_counts_by_it() {
        let mut events = vec![start()];
        events.extend(answered(
            1,
            3,
            None,
            Some(Usage {
                cache_creation_1h_tokens: None,
                cache_creation_5m_tokens: None,
                cache_creation_tokens: None,
                prompt_tokens: 12,
                completion_tokens: 2,
                cached_tokens: None,
            }),
        ));
        let projection = project(&numbered(events), &regime(), None).expect("projected");
        assert!(projection.events.iter().any(|event| matches!(
            event,
            Event::Response { output_tokens, .. } if output_tokens.map_or(0, Count::get) == 2
        )));
        validates(&projection);
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn a_cancelled_a_failed_and_an_unanswered_call_are_named_not_dropped() {
        let mut events = vec![start()];
        for (turn, outcome) in [
            (
                1,
                Line::Cancelled {
                    request: 3,
                    partial: "Hel".to_owned(),
                    reasoning: None,
                },
            ),
            (
                2,
                // #616: TabbyAPI's abort, told an overflow from its size.
                Line::RequestFailed {
                    request: 7,
                    reason: FailReason::ContextOverflow,
                    message: "Chat completion aborted.".to_owned(),
                    status: Some(500),
                    partial: None,
                    overflow: Some(log::Overflow {
                        prompt_tokens: 161_840,
                        window: 163_840,
                        inferred: true,
                    }),
                },
            ),
        ] {
            events.extend([
                Line::Ask {
                    turn,
                    text: "say hello".to_owned(),
                    scoping: None,
                    files: None,
                    task: None,
                    resumed: None,
                    steer: None,
                },
                Line::Settlement {
                    from: State::Awaiting,
                    to: State::Turn,
                },
                Line::Request {
                    turn,
                    lane: Lane::Trunk,
                    head_sha256: Some(head()),
                    fork: None,
                    max_tokens: None,
                    beside: None,
                    sized_tokens: None,
                },
                outcome,
            ]);
        }
        events.push(Line::Request {
            turn: 2,
            lane: Lane::Trunk,
            head_sha256: Some(head()),
            fork: None,
            max_tokens: None,
            beside: None,
            sized_tokens: None,
        });
        let events_len = events.len();
        let projection = project(
            &numbered(events),
            &regime(),
            Some(Engine::Commit("e7051ef")),
        )
        .expect("projected");
        let kinds: Vec<&str> = projection
            .unspellable
            .iter()
            .map(|item| item.kind)
            .collect();
        assert!(
            kinds.contains(&"cancelled") && kinds.contains(&"request.failed"),
            "{kinds:?}"
        );
        assert!(
            projection.unspellable.iter().any(|item| item.why
                == "a failed call (context_overflow, told from its size: a prompt of 161840 \
                    tokens as sized, against a window of 163840): the record has no row for one"),
            "{:?}",
            projection.unspellable
        );
        // The unanswered request by its own seq and reason: every request
        // here is also named for its unrebuildable head, so a bare "request"
        // proves nothing (#264's review).
        let unanswered = u64::try_from(events_len - 1).expect("a seq");
        assert!(
            projection
                .unspellable
                .iter()
                .any(|item| item.seq == unanswered
                    && item.kind == "request"
                    && item.why == "a request with no outcome in the log"),
            "{:?}",
            projection.unspellable
        );
        assert!(
            projection
                .unspellable
                .iter()
                .any(|item| item.text.as_deref() == Some("Hel"))
        );
        validates(&projection);
    }

    #[test]
    fn a_request_without_its_head_is_refused_rather_than_written() {
        let mut events = vec![start()];
        let mut turn = answered(1, 3, Some(warm()), None);
        turn[2] = Line::Request {
            turn: 1,
            lane: Lane::Trunk,
            head_sha256: None,
            fork: None,
            max_tokens: None,
            beside: None,
            sized_tokens: None,
        };
        events.extend(turn);
        let refused = project(
            &numbered(events),
            &regime(),
            Some(Engine::Commit("e7051ef")),
        )
        .expect_err("no head");
        assert!(refused.contains("head_sha256"), "{refused}");
    }

    /// A real session's log: two turns on a canned transport, ended.
    fn a_real_session_log() -> Vec<log::Line> {
        a_real_session_log_timed(None)
    }

    /// The same, each answer reporting `timings` when given.
    fn a_real_session_log_timed(timings: Option<crate::client::stream::Timings>) -> Vec<log::Line> {
        a_real_session_log_shaped(timings, BTreeMap::new())
    }

    /// The same, the trunk sending `template_kwargs`.
    fn a_real_session_log_shaped(
        timings: Option<crate::client::stream::Timings>,
        template_kwargs: BTreeMap<String, crate::formats::record::json::Value>,
    ) -> Vec<log::Line> {
        a_real_session_log_of(timings, template_kwargs, false)
    }

    /// The same, the first turn ended by its output cap when `capped`.
    fn a_real_session_log_of(
        timings: Option<crate::client::stream::Timings>,
        template_kwargs: BTreeMap<String, crate::formats::record::json::Value>,
        capped: bool,
    ) -> Vec<log::Line> {
        use crate::client::stream::{Canned, Step};
        use crate::client::stub::PATIENCE;
        use crate::drive::session::{Session, Settlement, line_of};
        let shape = RequestShape {
            model: "a-model".to_owned(),
            cache_prefix: None,
            messages: vec![Message::new(
                crate::client::shape::Role::System,
                "you are the trunk",
            )],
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
            template_kwargs,
            tools: Vec::new(),
        };
        let session = Session::open(
            Canned::new([
                [
                    Step::Reasoning("thinking\n".to_owned()),
                    Step::Delta("Hello".to_owned()),
                ]
                .into_iter()
                .chain(timings.clone().map(Step::Timings))
                .chain(capped.then(|| Step::FinishReason("length".to_owned())))
                .collect::<Vec<_>>(),
                [Step::Delta("Again".to_owned())]
                    .into_iter()
                    .chain(timings.map(Step::Timings))
                    .collect::<Vec<_>>(),
            ]),
            shape,
        );
        for ask in ["say hello", "say it again"] {
            session.ask(ask, None).expect("accepted");
            let deadline = std::time::Instant::now() + PATIENCE;
            while session.settlement() != Settlement::Awaiting
                && std::time::Instant::now() < deadline
            {
                let _ = session.wait_from(0, std::time::Duration::from_millis(20));
            }
        }
        assert_eq!(session.end(None), Ok(()));
        session.events_from(0).iter().map(line_of).collect()
    }

    #[test]
    fn a_real_sessions_head_changes_are_rebuilt_and_named_by_client_head() {
        let projection = project(&a_real_session_log(), &regime(), None).expect("projected");
        let changes: Vec<&Event> = projection
            .events
            .iter()
            .filter(|event| matches!(event, Event::PrefixChanged { .. }))
            .collect();
        assert_eq!(changes.len(), 1, "{:?}", projection.events);
        let Event::PrefixChanged { reason, diff, .. } = changes[0] else {
            unreachable!()
        };
        assert_ne!(
            *reason,
            PrefixReason::Unattributed,
            "the log's trunk rebuilt to the logged digest: {:?}",
            projection.unspellable
        );
        assert!(!diff.is_empty());
        assert!(
            !projection
                .unspellable
                .iter()
                .any(|item| item.why.contains("could not be rebuilt")),
            "{:?}",
            projection.unspellable
        );
        validates(&projection);
    }

    #[test]
    fn a_capped_call_is_named_not_answered_and_the_next_head_still_rebuilds() {
        // #290, ruled 5969297103: a capped call settles `failed`, stays off
        // the trunk, and is no answer -- so the record has no row for it, and
        // the next request's head, rebuilt without it, matches the log.
        let projection = project(
            &a_real_session_log_of(None, BTreeMap::new(), true),
            &regime(),
            None,
        )
        .expect("projected");
        assert!(
            projection
                .unspellable
                .iter()
                .any(|item| item.kind == "response"
                    && item.why.starts_with("a capped call")
                    && item.text.as_deref() == Some("Hello")),
            "{:?}",
            projection.unspellable
        );
        assert!(
            projection.events.iter().all(|event| !matches!(
                event,
                Event::PrefixChanged {
                    reason: PrefixReason::Unattributed,
                    ..
                }
            )),
            "{:?}",
            projection.events
        );
        validates(&projection);
    }

    #[test]
    fn on_a_cited_engine_a_capped_turn_keeps_its_prefill_and_the_next_turn_is_rowed() {
        // #313's review: the cap bounds the output, not the prompt, so a
        // capped call's reported prefill is a turn row's, and the turns after
        // it are not broken by it.
        let projection = project(
            &a_real_session_log_of(Some(warm_client()), BTreeMap::new(), true),
            &regime(),
            Some(Engine::Commit("e7051ef")),
        )
        .expect("projected");
        let turns: Vec<(u32, u64)> = projection
            .events
            .iter()
            .filter_map(|event| match event {
                Event::Turn {
                    index,
                    prefill_tokens,
                    ..
                } => Some((*index, prefill_tokens.map_or(0, Count::get))),
                _ => None,
            })
            .collect();
        assert_eq!(turns, [(1, 178), (2, 178)], "{:?}", projection.unspellable);
        validates(&projection);
    }

    #[test]
    fn a_trunk_with_a_shape_the_rebuild_does_not_assume_is_unattributed() {
        // The rebuild carries only the kwargs `session.start` names (R1); a
        // trunk that sends one the log cannot carry is caught by the digest,
        // not rebuilt wrong.
        let log = a_real_session_log_shaped(
            None,
            BTreeMap::from([(
                "thinking_budget".to_owned(),
                crate::formats::record::json::Value::Integer(512),
            )]),
        );
        let projection = project(&log, &regime(), None).expect("projected");
        let reasons: Vec<&PrefixReason> = projection
            .events
            .iter()
            .filter_map(|event| match event {
                Event::PrefixChanged { reason, .. } => Some(reason),
                _ => None,
            })
            .collect();
        assert_eq!(reasons, [&PrefixReason::Unattributed]);
        assert!(
            projection
                .unspellable
                .iter()
                .any(|item| item.why.starts_with("its head could not be rebuilt")),
            "{:?}",
            projection.unspellable
        );
    }

    #[test]
    fn a_trunk_sending_the_reasoning_state_is_rebuilt_from_its_start() {
        // R1: `enable_thinking` and `reasoning_effort` are logged on
        // `session.start`, so the rebuilt head carries them and verifies.
        let log = a_real_session_log_shaped(
            None,
            BTreeMap::from([
                (
                    "enable_thinking".to_owned(),
                    crate::formats::record::json::Value::Boolean(true),
                ),
                (
                    "reasoning_effort".to_owned(),
                    crate::formats::record::json::Value::String("medium".to_owned()),
                ),
            ]),
        );
        let projection = project(&log, &regime(), None).expect("projected");
        assert!(
            !projection.events.iter().any(|event| matches!(
                event,
                Event::PrefixChanged {
                    reason: PrefixReason::Unattributed,
                    ..
                }
            )),
            "{:?}",
            projection.events
        );
        assert!(
            !projection
                .unspellable
                .iter()
                .any(|item| item.why.starts_with("its head could not be rebuilt")),
            "{:?}",
            projection.unspellable
        );
    }

    #[test]
    fn a_head_the_log_cannot_rebuild_is_unattributed_and_named() {
        // The second request's logged head is not what its trunk rebuilds to:
        // nothing is guessed.
        let mut lines = a_real_session_log();
        let second = lines
            .iter_mut()
            .filter(|line| matches!(line.event, Line::Request { .. }))
            .nth(1)
            .expect("two requests");
        if let Line::Request { head_sha256, .. } = &mut second.event {
            *head_sha256 = Some("c".repeat(64));
        }
        let projection = project(&lines, &regime(), None).expect("projected");
        assert!(projection.events.iter().any(|event| matches!(
            event,
            Event::PrefixChanged { reason: PrefixReason::Unattributed, diff, .. } if diff.is_empty()
        )));
        assert!(
            projection
                .unspellable
                .iter()
                .any(|item| item.why.contains("could not be rebuilt"))
        );
        validates(&projection);
    }

    #[test]
    fn the_cited_engines_are_matched_as_the_engine_check_matches_them() {
        let mut identity = crate::drive::registry::identity(
            crate::drive::registry::REGISTRY,
            "accel24-llamacpp-qwen38-27b-iq3s",
        )
        .expect("registered");
        identity.engine_commit = Some("e7051efc8002847f7269c5606318431179b5904e".to_owned());
        identity.engine_build_info = None;
        assert_eq!(cited(&identity), Some(Engine::Commit("e7051ef")));
        identity.engine_commit = Some("e486f802d3b46d9aa98b38d162e952b150cb5082".to_owned());
        assert_eq!(cited(&identity), None, "e486f80 is unmeasured");
        identity.engine_build_info = Some("b0-unknown-dirty".to_owned());
        assert_eq!(
            cited(&identity),
            None,
            "the literal on another engine's binary is unmeasured"
        );
        let beellama = crate::drive::registry::identity(
            crate::drive::registry::REGISTRY,
            "cpu-beellama-qwen3-1p7b-q4km",
        )
        .expect("registered");
        assert_eq!(cited(&beellama), Some(CITED[2]), "the binary measured");
        let replay =
            crate::drive::registry::identity(crate::drive::registry::REGISTRY, "canned-replay")
                .expect("registered");
        let Engine::Literal(literal, binary) = CITED[3] else {
            panic!("the replay is cited by its literal");
        };
        assert_eq!(
            (literal.to_owned(), binary.to_owned()),
            (
                crate::drive::canned::replay_build_info(),
                crate::drive::canned::replay_digest()
            ),
            "the cited literal is the one the replay computes"
        );
        assert_eq!(cited(&replay), Some(CITED[3]), "the stream replay");
        let tools = crate::drive::registry::identity(
            crate::drive::registry::REGISTRY,
            "canned-replay-tools",
        )
        .expect("registered");
        assert_eq!(cited(&tools), Some(CITED[4]), "the tool-turn replay");
        assert_eq!(
            CITED[4],
            Engine::Literal(
                "canned-7336cc7fed1f2e64c6095c49f73317c9b30be3ba8d22d7cf3bf8fc2bc62c6966",
                "7336cc7fed1f2e64c6095c49f73317c9b30be3ba8d22d7cf3bf8fc2bc62c6966",
            )
        );
        assert_eq!(
            crate::drive::canned::replay_tools_build_info(),
            "canned-7336cc7fed1f2e64c6095c49f73317c9b30be3ba8d22d7cf3bf8fc2bc62c6966"
        );
        let canned =
            crate::drive::registry::identity(crate::drive::registry::REGISTRY, "canned-cache-n")
                .expect("registered");
        assert_eq!(cited(&canned), None, "the canned acts are not a capture");
        // A literal governs: a cited commit beside an uncited literal is not cited.
        identity.engine_commit = Some("e7051efc8002847f7269c5606318431179b5904e".to_owned());
        identity.engine_build_info = Some("b9-somethingelse".to_owned());
        assert_eq!(cited(&identity), None);
    }

    /// A tool call's row carries how it ran from its own line (#302): the
    /// isolation, network, argv and policy each line says, never one value
    /// for every row -- the projection's mirror of the isolation lane's
    /// `the-record-is-a-constant`.
    #[test]
    fn a_tool_calls_row_carries_its_confinement_from_its_line() {
        type Row = (
            Option<log::Isolation>,
            Option<log::ToolOutcome>,
            Option<i64>,
            Option<String>,
        );
        let call = |id: &str, outcome: log::ToolOutcome, isolation: Option<log::Isolation>| {
            Line::ToolCall {
                request: 3,
                turn: 1,
                id: id.to_owned(),
                name: "bash".to_owned(),
                arguments: r#"{"command":"ls"}"#.to_owned(),
                outcome,
                argv: Some(vec!["sh".to_owned(), "-c".to_owned(), "ls".to_owned()]),
                confined: isolation
                    .map(|_| vec!["sh".to_owned(), "-c".to_owned(), "ls".to_owned()]),
                isolation,
                network: isolation.map(|_| log::Network::None),
                exit: (outcome == log::ToolOutcome::Ran).then_some(0),
                reason: (outcome == log::ToolOutcome::Refused)
                    .then_some(log::ToolRefusal::NotAllowed),
                policy: None,
                stdout: (outcome == log::ToolOutcome::Ran).then(|| log::Output {
                    text: "a.txt\n".to_owned(),
                    bytes: 6,
                }),
                stderr: (outcome == log::ToolOutcome::Ran).then(|| log::Output {
                    text: String::new(),
                    bytes: 0,
                }),
                cwd: isolation.map(|_| "/work".to_owned()),
                approval: None,
                files: None,
                shown: None,
                recovered_from: None,
                background: None,
                timeout_ms: None,
            }
        };
        let mut events = vec![start()];
        let mut turn = answered(1, 3, Some(warm()), None);
        let settled = turn.len() - 2;
        turn.splice(
            settled..settled,
            [
                call("c1", log::ToolOutcome::Ran, Some(log::Isolation::Sandbox)),
                call("c2", log::ToolOutcome::Ran, Some(log::Isolation::None)),
                call("c3", log::ToolOutcome::Refused, None),
            ],
        );
        events.extend(turn);
        let lines = numbered(events);
        let projection =
            project(&lines, &regime(), Some(Engine::Commit("e7051ef"))).expect("projected");
        validates(&projection);
        let rows: Vec<Row> = projection
            .events
            .iter()
            .filter_map(|event| match event {
                Event::ToolCall {
                    exec, exit, output, ..
                } => Some((
                    exec.as_ref().and_then(|e| e.isolation),
                    exec.as_ref().map(|e| e.outcome),
                    *exit,
                    output.clone(),
                )),
                _ => None,
            })
            .collect();
        assert_eq!(
            rows,
            vec![
                (
                    Some(log::Isolation::Sandbox),
                    Some(log::ToolOutcome::Ran),
                    Some(0),
                    Some("a.txt\n".to_owned())
                ),
                (
                    Some(log::Isolation::None),
                    Some(log::ToolOutcome::Ran),
                    Some(0),
                    Some("a.txt\n".to_owned())
                ),
                (None, Some(log::ToolOutcome::Refused), None, None),
            ]
        );
        assert!(
            projection.unspellable.iter().all(|u| u.kind != "tool_call"),
            "{:?}",
            projection.unspellable
        );
    }

    #[test]
    fn a_tool_calls_arguments_that_are_not_json_are_named_beside_its_row() {
        let mut events = vec![start()];
        let mut turn = answered(1, 3, Some(warm()), None);
        let settled = turn.len() - 2;
        turn.insert(
            settled,
            Line::ToolCall {
                request: 3,
                turn: 1,
                id: "c1".to_owned(),
                name: "bash".to_owned(),
                arguments: "ls -la (".to_owned(),
                outcome: log::ToolOutcome::Refused,
                argv: None,
                confined: None,
                isolation: None,
                network: None,
                exit: None,
                reason: Some(log::ToolRefusal::Unparsable),
                policy: None,
                stdout: None,
                stderr: None,
                cwd: None,
                approval: None,
                files: None,
                shown: None,
                recovered_from: None,
                background: None,
                timeout_ms: None,
            },
        );
        events.extend(turn);
        let lines = numbered(events);
        let projection =
            project(&lines, &regime(), Some(Engine::Commit("e7051ef"))).expect("projected");
        validates(&projection);
        let args: Vec<bool> = projection
            .events
            .iter()
            .filter_map(|event| match event {
                Event::ToolCall { args, .. } => Some(args.is_some()),
                _ => None,
            })
            .collect();
        assert_eq!(args, vec![false]);
        let named: Vec<Option<&str>> = projection
            .unspellable
            .iter()
            .filter(|u| u.kind == "tool_call")
            .map(|u| u.text.as_deref())
            .collect();
        assert_eq!(named, vec![Some("ls -la (")]);
    }

    /// #1031: the sidecar counts each warrant's shadows -- fires, the
    /// shadows logged, and acts, the ones the operator accepted -- as two
    /// numbers, never one rate.
    #[test]
    fn the_sidecar_counts_each_warrants_fires_and_acts() {
        use crate::formats::record::json::Value;
        let text = include_str!("../../formats/log/fixtures/valid/a-v34-shadow-suggestions.jsonl");
        let lines = log::parse(text).expect("the fixture reads");
        let projected = project(&lines, &regime(), None).expect("projected");
        let count = |fires: i64, acts: i64| {
            Value::Object(BTreeMap::from([
                ("acts".to_owned(), Value::Integer(acts)),
                ("fires".to_owned(), Value::Integer(fires)),
            ]))
        };
        let Value::Object(sidecar) = sidecar_value(&projected) else {
            unreachable!("an object");
        };
        assert_eq!(
            sidecar.get("shadows"),
            Some(&Value::Object(BTreeMap::from([
                ("open".to_owned(), count(1, 0)),
                ("read".to_owned(), count(1, 1)),
                ("trouble".to_owned(), count(1, 0)),
            ])))
        );
    }

    /// #1144's review: a warm head's row is put in its request's place when
    /// its meditation line arrives, and a fork's capture row written between
    /// them -- a gap fork's patch landing during the meditation -- is still
    /// the row its fork's later patches count on.
    #[test]
    fn a_capture_written_before_the_warms_row_is_put_in_place_still_counts() {
        let mut walk = Walk::over(&[], "s".to_owned(), None);
        // A warm head before this one, so this one's is a move with a row.
        walk.side_heads.insert(Lane::Warm, ("a".repeat(64), None));
        walk.request(20, (1, Lane::Warm, None), Some(&"b".repeat(64)))
            .expect("a request");
        walk.forks.insert(7);
        walk.patch(21, 7, log::PatchOp::Add);
        // The meditation line's step: the warm's row, put in its place.
        walk.resolve_warm(true);
        walk.patch(22, 7, log::PatchOp::Add);
        let counted: Vec<u32> = walk
            .events
            .iter()
            .filter_map(|event| match event {
                Event::Capture { id, entries, .. } if id == "c/7" => Some(*entries),
                _ => None,
            })
            .collect();
        assert_eq!(counted, [2], "{:?}", walk.events);
        assert!(walk.events.iter().any(|event| matches!(
            event,
            Event::PrefixChanged { at_request, .. } if at_request == "q/20"
        )));
    }

    /// A v5 session with two forks, projected and validated: turn 1's
    /// scoping fork settled `value` with three patches, a plain turn 2, and
    /// turn 3's read fork, declined.
    #[allow(clippy::too_many_lines)] // one session's lines, written out
    fn two_forks() -> Projection {
        let fork = |at: u64, of_turn: u32, why: log::Warrant| Line::Fork {
            after_meditation: None,
            lane: Lane::Interview,
            of_turn,
            at,
            why,
            question: "what did the operator decide".to_owned(),
            view: None,
            trigger: None,
            ask: None,
            hazard: None,
            cut: None,
            timing: None,
            view_overridden: None,
            prefix_shared: None,
            reserved: None,
            chunk: None,
            offered: None,
            queued_at: None,
            imperative: None,
            model: None,
        };
        let call = |turn: u32, fork: u64| {
            [
                // Each fork's head is the trunk's tail at its gap plus its
                // question, so two forks never share one.
                Line::Request {
                    turn,
                    lane: Lane::Interview,
                    head_sha256: Some(format!("{fork:064x}")),
                    fork: Some(fork),
                    max_tokens: None,
                    beside: None,
                    sized_tokens: None,
                },
                Line::Response {
                    reasoning_signature: None,
                    redacted: None,
                    to_request: fork + 1,
                    text: "{}".to_owned(),
                    finish_reason: Some("stop".to_owned()),
                    reasoning: None,
                    timings: Some(warm()),
                    usage: None,
                    capped: None,
                },
            ]
        };
        let patch = |fork: u64, id: &str| Line::Patch {
            fork: Some(fork),
            lane: None,
            op: log::PatchOp::Add,
            entry: log::PatchEntry {
                id: id.to_owned(),
                text: format!("decision {id}"),
                category: Some("scope".to_owned()),
                authority: None,
                kept_from: None,
                confirms: None,
                pinned: None,
            },
            supersedes: None,
            tangent: None,
            reason: None,
            refuted: None,
            carried: None,
        };
        let mut events = vec![start()];
        events.extend(answered(1, 3, Some(warm()), None));
        events.push(fork(3, 1, log::Warrant::Scoping));
        events.extend(call(1, 8));
        events.push(Line::ForkSettled {
            trailer: None,
            fork: 8,
            outcome: log::ForkOutcome::Value,
            refused: None,
            pool: None,
            not_run: None,
            not_run_tools: Some(Vec::new()),
            passed_over: Vec::new(),
        });
        events.extend(["d1", "d2", "d3"].map(|id| patch(8, id)));
        events.extend(answered(2, 17, Some(warm()), None));
        events.extend(answered(3, 24, Some(warm()), None));
        events.push(fork(24, 3, log::Warrant::Read));
        events.extend(call(3, 29));
        events.push(Line::ForkSettled {
            trailer: None,
            fork: 29,
            outcome: log::ForkOutcome::Decline,
            refused: None,
            pool: None,
            not_run: None,
            not_run_tools: Some(Vec::new()),
            passed_over: Vec::new(),
        });
        let lines = numbered(events);
        let document: String = lines.iter().map(|line| log::render(line) + "\n").collect();
        log::parse(&document).expect("a v5 log the reader accepts");
        let projection =
            project(&lines, &regime(), Some(Engine::Commit("e7051ef"))).expect("projected");
        validates(&projection);
        projection
    }

    /// A fork and what it captured (v5, #374): the scope-boundary gap's fork
    /// is a row with its three patches as one capture of three entries; a
    /// plain gap has no fork and so no row; a fork that declined is a row,
    /// captures nothing, and its outcome is named.
    #[test]
    fn a_forks_row_and_its_patches_capture_and_a_declined_fork_is_named() {
        let projection = two_forks();
        let forks: Vec<(&str, &str, u32)> = projection
            .events
            .iter()
            .filter_map(|event| match event {
                Event::Fork {
                    id, lane, of_turn, ..
                } => Some((id.as_str(), lane.as_str(), *of_turn)),
                _ => None,
            })
            .collect();
        assert_eq!(
            forks,
            vec![("f/8", "interview", 1), ("f/29", "interview", 3)]
        );
        let captures: Vec<(&str, &str, u32)> = projection
            .events
            .iter()
            .filter_map(|event| match event {
                Event::Capture {
                    id,
                    from_fork,
                    entries,
                } => Some((id.as_str(), from_fork.as_str(), *entries)),
                _ => None,
            })
            .collect();
        assert_eq!(captures, vec![("c/8", "f/8", 3)]);
        let named: Vec<(u64, &str)> = projection
            .unspellable
            .iter()
            .filter(|u| u.kind.starts_with("fork") || u.kind == "patch")
            .map(|u| (u.seq, u.kind))
            .collect();
        assert_eq!(named, vec![(32, "fork.settled")]);
    }

    /// Two forks never share a head -- each is the trunk's tail at its gap
    /// plus its question -- so the second's moved from the first's, and is
    /// named: the live record refuses an unnamed move (#442's review, B1).
    #[test]
    fn a_second_forks_moved_head_is_named_and_the_record_validates() {
        let projection = two_forks();
        let moves: Vec<(&str, PrefixReason)> = projection
            .events
            .iter()
            .filter_map(|event| match event {
                Event::PrefixChanged {
                    at_request, reason, ..
                } if at_request.as_str() == "q/30" => Some((at_request.as_str(), *reason)),
                _ => None,
            })
            .collect();
        assert_eq!(moves, vec![("q/30", PrefixReason::Unattributed)]);
    }

    /// #645: a record the reader refuses for a MISSING row -- a lane's move
    /// no `prefix.changed` names -- is repaired in the row's honest form,
    /// `unattributed`, the repair named, and the record reads back.
    #[test]
    fn a_missing_prefix_row_is_repaired_and_the_record_reads_back() {
        let mut projection = two_forks();
        projection.events.retain(
            |event| !matches!(event, Event::PrefixChanged { at_request, .. } if at_request == "q/30"),
        );
        let text = read_back(&mut projection).expect("repaired");
        record::parse(&text).expect("it reads back");
        assert_eq!(
            projection
                .repairs
                .iter()
                .map(|repair| repair.at_request.as_str())
                .collect::<Vec<_>>(),
            ["q/30"]
        );
        assert!(projection.events.iter().any(|event| matches!(
            event,
            Event::PrefixChanged { at_request, reason: PrefixReason::Unattributed, .. }
                if at_request == "q/30"
        )));
        assert!(sidecar(&projection).contains("\"repairs\""));
    }

    /// #645: a record the reader refuses for a row that CONTRADICTS it is
    /// never repaired: its rows are kept at `<record>.refused.jsonl`, the
    /// refusal named in the sidecar, and no record is written.
    #[test]
    fn a_contradicting_row_keeps_the_rows_beside_an_empty_record() {
        let mut projection = two_forks();
        let start = projection.events[0].clone();
        projection.events.push(start);
        let dir = std::env::temp_dir().join(format!("diet-kept-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a directory");
        let path = dir.join("session.record.jsonl");
        let path = path.to_str().expect("utf-8");
        let mut record = std::fs::File::create(path).expect("the record");
        let (kept, sidecar_path, sidecar) = kept(&mut projection, path, &mut record).expect("kept");
        let Kept::Refused {
            path: refused,
            rows,
            refusal: _,
        } = kept
        else {
            panic!("a second start is refused, not repaired");
        };
        assert_eq!(refused, format!("{path}.refused.jsonl"));
        assert_eq!(std::fs::read_to_string(&refused).expect("the rows"), rows);
        assert!(rows.lines().count() >= projection.events.len());
        assert_eq!(
            std::fs::metadata(path).expect("the record").len(),
            0,
            "no record"
        );
        assert_eq!(
            std::fs::read_to_string(&sidecar_path).expect("the sidecar"),
            sidecar
        );
        assert!(sidecar.contains("\"refusal\""), "{sidecar}");
        assert!(projection.repairs.is_empty(), "nothing repaired around it");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A call's files (#372): the line's `files` on the row, by reference,
    /// as the log wrote them.
    #[test]
    fn a_tool_calls_files_are_carried_onto_its_row() {
        let file = log::RecordedFile {
            path: "files/shot.png".to_owned(),
            sha256: "3f1a8e0c5b2d4f6a7e9c1b3d5f7a9c2e4b6d8f0a1c3e5b7d9f1a3c5e7b9d2f4a".to_owned(),
            media_type: "image/png".to_owned(),
            bytes: 48_213,
        };
        let mut events = vec![start()];
        let mut turn = answered(1, 3, Some(warm()), None);
        let settled = turn.len() - 2;
        turn.insert(
            settled,
            Line::ToolCall {
                request: 3,
                turn: 1,
                id: "c1".to_owned(),
                name: "bash".to_owned(),
                arguments: r#"{"command":"screenshot shot.png"}"#.to_owned(),
                outcome: log::ToolOutcome::Ran,
                argv: Some(vec![
                    "sh".to_owned(),
                    "-c".to_owned(),
                    "screenshot shot.png".to_owned(),
                ]),
                confined: Some(vec!["sh".to_owned()]),
                isolation: Some(log::Isolation::None),
                network: Some(log::Network::Host),
                exit: Some(0),
                reason: None,
                policy: None,
                stdout: Some(log::Output {
                    text: String::new(),
                    bytes: 0,
                }),
                stderr: Some(log::Output {
                    text: String::new(),
                    bytes: 0,
                }),
                cwd: Some("/work".to_owned()),
                approval: None,
                files: Some(vec![file.clone()]),
                shown: None,
                recovered_from: None,
                background: None,
                timeout_ms: None,
            },
        );
        events.extend(turn);
        let lines = numbered(events);
        let projection =
            project(&lines, &regime(), Some(Engine::Commit("e7051ef"))).expect("projected");
        validates(&projection);
        let files: Vec<Option<Vec<log::RecordedFile>>> = projection
            .events
            .iter()
            .filter_map(|event| match event {
                Event::ToolCall { exec, .. } => Some(exec.as_ref().and_then(|e| e.files.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(files, vec![Some(vec![file])]);
    }

    /// The operator's attachment (#372, 5989411005): the ask's `files` on its
    /// turn's row, by reference, as the log wrote them.
    #[test]
    fn an_asks_attached_files_are_carried_onto_its_turn_row() {
        let file = log::RecordedFile {
            path: "files/screenshot.png".to_owned(),
            sha256: "3f1a8e0c5b2d4f6a7e9c1b3d5f7a9c2e4b6d8f0a1c3e5b7d9f1a3c5e7b9d2f4a".to_owned(),
            media_type: "image/png".to_owned(),
            bytes: 48_213,
        };
        let mut turn = answered(1, 3, Some(warm()), None);
        if let Line::Ask { files, .. } = &mut turn[0] {
            *files = Some(vec![file.clone()]);
        }
        let mut events = vec![start()];
        events.extend(turn);
        let lines = numbered(events);
        let projection =
            project(&lines, &regime(), Some(Engine::Commit("e7051ef"))).expect("projected");
        validates(&projection);
        let files: Vec<Option<Vec<log::RecordedFile>>> = projection
            .events
            .iter()
            .filter_map(|event| match event {
                Event::Turn { files, .. } => Some(files.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(files, vec![Some(vec![file])]);
    }
}
