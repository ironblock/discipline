//! What the regimen says about when a meditation fires.
//!
//! Every trigger is read from the regimen and is a number or a list. Nothing
//! here is a judgment. The scripted drive has no budget. A served session's
//! budget is trunk tokens as a fraction of the substrate's serving context
//! ([`MEDITATION_AT_CONTEXT_FRACTION`]): prefill cost scales with the trunk, which
//! is the premise's unit, and the threshold in tokens is reported with the
//! policy so a reader need not do the arithmetic.
//!
//! A regimen may declare no trigger at all. That is the scale-adaptive case
//! the issue asks for -- forcing a three-phase ceremony onto a one-line
//! change is a known rigidity cost -- and it is spelled by leaving the keys
//! out, not by setting them to zero.

use std::error::Error;
use std::fmt;

use crate::formats::regimen::{Regimen, Value};

use super::phase::PhaseGraph;

levers! {
    /// The count of operator turns after which a meditation fires.
    pub MEDITATION_EVERY_TURNS = "meditation_every_turns";

    /// The fraction of the serving context the trunk may reach before a served
    /// session meditations, written as a decimal in (0, 1].
    pub MEDITATION_AT_CONTEXT_FRACTION = "meditation_at_context_fraction";

    /// The compaction depth (#552): how many estimated tokens of the old
    /// trunk's most recent whole turns a served meditation keeps after the
    /// refill; and, under a running turn, of that turn's last whole steps,
    /// its last one whatever its size. The number is an upper bound. Under a
    /// running turn it is also held to a fifth of what the window's line, the
    /// prompt at which [`MEDITATION_WINDOW`] meditates, has above 30,000
    /// tokens, but never below 500, so that what is kept leaves room to work.
    /// Between turns it is held to half of the room that the next message's
    /// prompt has, above the system prompt and the tools or a larger pad,
    /// before the context is rebuilt again. A turn over the bound is not kept.
    /// Absent is 15,000 ([`TAIL_TOKENS_DEFAULT`]). 0, with
    /// [`MEDITATION_COLLAPSED_TOKENS`] at 0 too, is the total refill (#505).
    pub MEDITATION_TAIL_TOKENS = "meditation_tail_tokens";

    /// Under a running turn, how many estimated tokens of its older steps a
    /// meditation keeps with their outputs collapsed. They are the steps
    /// before the ones [`MEDITATION_TAIL_TOKENS`] keeps whole, taken from the
    /// newest back and counted as collapsed. A collapsed step
    /// ([`super::render::collapsed`]) holds the model's thinking, words and
    /// calls as they were, and one line in place of each long output, which
    /// the same call shows again. The number is an upper bound, held as the
    /// tail's is under a running turn. Absent is 15,000
    /// ([`COLLAPSED_TOKENS_DEFAULT`]); at 0, no step is kept this way.
    pub MEDITATION_COLLAPSED_TOKENS = "meditation_collapsed_tokens";

    /// What a served meditation's refill carries of the tool outputs it compacts away
    /// (#553): `evict` (the default), `reference`, `salient` or `keep`, read
    /// leniently -- any other value is unset.
    pub MEDITATION_TOOL_OUTPUTS = "meditation_tool_outputs";

    /// What a served meditation's refill carries (#936): `render` (the default),
    /// working memory rendered; or `native_summary`, a compaction summary the
    /// model writes with the vote's prompt, and what Qwen Code puts beside it
    /// ([`super::native`]). Read leniently: any other value is the default.
    pub MEDITATION_CARRY = "meditation_carry";

    /// What a declared meditation does with an empty working memory (#942):
    /// `refuse` (the default), the product's own, which keeps a person's session
    /// from a refill that carries nothing; or `refill`, an experiment's, which
    /// refills anyway, carrying nothing, so a run whose interviews captured
    /// nothing still crosses its refill.
    pub MEDITATION_EMPTY = "meditation_empty";

    /// The automatic meditation (#617): on unless the regimen says `"off"`. Before
    /// every trunk request a served session that keeps working memory and knows
    /// its window refills the trunk when the prompt would leave less than the
    /// [`native_reserve`] of the window -- plus, with interview forks on, a
    /// fork's room (#931), or with [`MEDITATION_INTERVIEW`] on its fork's.
    /// Under that key no native summary is written, so on a window above
    /// 33,000 tokens the 20,000 of the native reserve that hold one's output
    /// are released.
    pub MEDITATION_WINDOW = "meditation_window";

    /// A meditation's audit (#504): `"on"` (or `true`) puts the dogma's pinned audit
    /// ask over working memory before the refill and folds its answer; off by
    /// default.
    pub MEDITATION_AUDIT = "meditation_audit";

    /// The notes one audit fork asks over: an audit over more is split into
    /// chunks of this many, each its own fork, the operator's changed notes in
    /// the first. A whole number above 0; [`AUDIT_CHUNK_NOTES_DEFAULT`] unless
    /// declared.
    pub MEDITATION_AUDIT_CHUNK_NOTES = "meditation_audit_chunk_notes";

    /// How many of an audit's chunks may be in flight at once: a whole number
    /// above 0, 1 -- one after another -- unless declared. The chunks overlap
    /// no further than the trunk's server batches (its entry's
    /// `served_max_batch_size`) and its pool holds them, and only on the lines
    /// route: through the record tools (#610) a chunk's patches may supersede
    /// another chunk's note, so there they run one at a time
    /// ([`Served::audit_concurrency`]).
    pub MEDITATION_AUDIT_CONCURRENCY = "meditation_audit_concurrency";

    /// A meditation's interview: `"on"` (or `true`), the default, has a
    /// meditation ask the model, before it rebuilds the context, for what so
    /// far stands only in its own thinking, and keep the answer. Any other
    /// value turns it off. It is off too where no meditation is made
    /// ([`MEDITATION_TAIL_TOKENS`] `"none"`).
    ///
    /// The ask is one fork on the conversation as it stands, waited for: the
    /// dogma's pinned `MEDITATION_INTERVIEW`, or over rows already kept
    /// `MEDITATION_INTERVIEW_KEPT`. It is sent before a meditation made
    /// under a turn, at a step's boundary (the window's, or a phase move the
    /// model accepted); before the window's meditation due at a turn's first
    /// request, as the user's message arrives; and before any meditation
    /// made between turns, when the latest turn settled `final` and no
    /// meditation has rebuilt the context since. Not before the meditation
    /// of the retry after an overflow. Once it is asked, the meditation is
    /// made, whatever the answer did to the window's line, unless it has
    /// nothing left to drop: an answer that drops rows raises the line, and
    /// with it what [`MEDITATION_TAIL_TOKENS`] and
    /// [`MEDITATION_COLLAPSED_TOKENS`] keep under a running turn. Its answer is
    /// read by the `rows` format and folded into working memory
    /// ([`super::rows`]), and the rebuilt context opens with one sentence
    /// saying whose record it is. With it on, an empty working memory stops
    /// no meditation that asks first; one that asks nothing keeps the rule.
    /// It asks nothing under [`MEDITATION_CARRY`] `native_summary`, which
    /// carries no working memory.
    ///
    /// It exists because a rebuilt context carries what working memory
    /// holds, and what the model decided only in its thinking is not there.
    pub MEDITATION_INTERVIEW = "meditation_interview";

    /// A meditation's pre-warm (#504): `"on"` (or `true`) sends the refilled trunk
    /// once, with an output cap of one, so the next ask finds it cached; off by
    /// default, and never after a `window` meditation, whose request warms it.
    pub MEDITATION_WARM = "meditation_warm";

    /// Whether a meditation refills over an operator change no audit addressed
    /// (#150): `"carry"`, the default, refills and carries the change to the
    /// next meditation; `"refuse"` re-asks the reconciling audit once over the
    /// changes left, then holds the meditation for the operator. `"refuse"` needs
    /// [`MEDITATION_AUDIT`] on: only an audit addresses a change.
    pub RECONCILE_GATE = "reconcile_gate";

    /// The render budget (#565): estimated tokens the meditation's render may run to.
    /// Read leniently: absent, or anything but a positive integer, is no budget.
    pub RENDER_BUDGET_TOKENS = "render_budget_tokens";

    /// What the render does past its budget (#565): `"tier"` (the default) or
    /// `"elide"`.
    pub RENDER_OVER_BUDGET = "render_over_budget";

    /// The phase library a session runs in (#787): `starter`, `user`, or a
    /// directory of phase documents.
    pub PHASE_LIBRARY = "phase_library";

    /// The library's phase the session starts in (#787).
    pub STARTING_PHASE = "starting_phase";
}

/// The least the native reserve keeps, in tokens (#931): Qwen Code's
/// `SUMMARY_RESERVE` of 20,000 and its 13,000 beside it
/// (`qc:packages/core/src/services/chatCompressionService.ts:58,109-124` at
/// `v0.25.3`).
pub const NATIVE_RESERVE_MIN: u64 = 33_000;

/// The room the automatic meditation keeps of a `window` (#617, #931), by
/// the harness vote: Pi keeps 16,384
/// (`pi:packages/coding-agent/src/core/settings-defaults.ts:9-13` at
/// `v1.3.0`) and `OpenCode` 2 the larger of a tenth of the window and 16,000
/// (`oc:packages/core/src/session/compaction.ts:97,911-918` at `v2.0.32`).
/// They differ, so Qwen Code decides: it compacts above min(0.85 × window,
/// window − 33,000), and above 0.85 × window when the window is no larger
/// than 33,000 (`qc:packages/core/src/services/chatCompressionService.ts:210-232`).
#[must_use]
pub fn native_reserve(window: u64) -> u64 {
    let fraction = window / 20 * 17 + window % 20 * 17 / 20;
    let line = if window > NATIVE_RESERVE_MIN {
        fraction.min(window - NATIVE_RESERVE_MIN)
    } else {
        fraction
    };
    window - line
}
/// The notes an audit fork asks over unless the regimen says: the most whose
/// reasoning and answer fit a 32,768 cap in the T1 runs' audits (2026-10-11
/// and 12). At 69 and 95 notes, reasoning ran 13-15k tokens and the answer
/// 7-8 a note, inside the cap; at 231 to 517 notes, reasoning alone took the
/// whole cap and four answers never began.
pub const AUDIT_CHUNK_NOTES_DEFAULT: usize = 100;

/// The tail a meditation keeps whole unless the regimen says, in estimated
/// tokens ([`MEDITATION_TAIL_TOKENS`]): as much as `OpenCode` 2 keeps
/// (`oc:packages/core/src/session/compaction.ts:197` at `v2.0.32`).
pub const TAIL_TOKENS_DEFAULT: u64 = 15_000;

/// What a meditation keeps with its outputs collapsed unless the regimen
/// says, in estimated tokens ([`MEDITATION_COLLAPSED_TOKENS`]).
pub const COLLAPSED_TOKENS_DEFAULT: u64 = 15_000;

/// Whether `regimen` turns `key` on: `"on"` or `true`.
fn on(regimen: &Regimen, key: &str) -> bool {
    said(regimen, key).unwrap_or(false)
}

/// What `regimen` says of `key`: on for `"on"` or `true`, off for any other
/// value, and `None` where it says nothing.
fn said(regimen: &Regimen, key: &str) -> Option<bool> {
    regimen.get(key).map(|value| match value {
        Value::Boolean(on) => *on,
        Value::String(word) => word == "on",
        _ => false,
    })
}

/// When this session's meditations fire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Policy {
    /// A meditation every N turns, if a cadence is declared.
    pub every_turns: Option<u32>,
    /// The phase graph, which may be empty.
    pub phases: PhaseGraph,
}

/// Why a regimen does not describe a meditation policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PolicyError {
    /// A key that must hold a whole number holds something else.
    NotAnInteger(&'static str),
    /// A key that must hold a whole number above 0 holds something else:
    /// a count of what runs at once, which a typo must not turn into the
    /// default.
    NotACount(&'static str),
    /// A count that must be positive is zero or negative. Zero is not "no
    /// cadence": a cadence of zero would fire on every turn or on none
    /// depending on how it is read, and the way to declare no cadence is to
    /// leave the key out.
    NotPositive(&'static str),
    /// A count too large for the field it names. Refused rather than
    /// clamped: a cadence silently becoming `u32::MAX` is a cadence that
    /// never fires, declared by somebody who thought it would.
    DoesNotFit {
        /// The key.
        key: &'static str,
        /// What was written.
        value: u64,
    },
    /// A key that must hold a list of names holds something else.
    NotAListOfNames(String),
    /// A transition table names a phase the phase list does not.
    UnknownPhase {
        /// The phase the edge is written under, or the edge's target.
        named: String,
        /// Where it was named.
        under: String,
    },
    /// A key that must hold one word holds something else.
    NotAWord(&'static str),
    /// The same phase appears twice in the list.
    DuplicatePhase(String),
    /// A key that must hold a fraction in (0, 1] holds something else.
    NotAFraction(&'static str),
    /// A context fraction was declared and the substrate's serving context
    /// is not known, so no token count can be derived from it.
    NoServingContext,
    /// [`RECONCILE_GATE`] holds a word other than `carry` or `refuse`.
    NotAGate,
    /// [`MEDITATION_EMPTY`] is neither `refuse` nor `refill`.
    NotAnEmptyRule,
    /// [`RECONCILE_GATE`] is `refuse` with the audit off: nothing could
    /// address a change, so every meditation with one would hold.
    GateWithoutAudit,
    /// [`PHASE_LIBRARY`] without [`STARTING_PHASE`], or the other way round.
    HalfAPhaseStart,
    /// The library [`PHASE_LIBRARY`] names does not read: why.
    PhaseLibrary(String),
    /// [`STARTING_PHASE`] names no phase of the library.
    NotInTheLibrary(String),
    /// Compaction depth `none` (#932, never meditate) beside a key that
    /// asks a meditation for something: no meditation would ever do it.
    NeverMeditates(&'static str),
}

impl fmt::Display for PolicyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAnInteger(key) => write!(f, "`{key}` is not a whole number"),
            Self::NotACount(key) => write!(f, "`{key}` is a whole number above 0"),
            Self::NotPositive(key) => write!(
                f,
                "`{key}` must be positive; leave the key out to declare none"
            ),
            Self::DoesNotFit { key, value } => write!(
                f,
                "`{key} = {value}` is larger than the field can hold; it would have \
                 become a cadence that never fires"
            ),
            Self::NotAListOfNames(key) => {
                write!(f, "`{key}` is not a list of names")
            }
            Self::UnknownPhase { named, under } => write!(
                f,
                "`{named}`, named under `{under}`, is not one of the declared phases"
            ),
            Self::NotAWord(key) => write!(f, "`{key}` is not a quoted word"),
            Self::DuplicatePhase(name) => {
                write!(f, "`{name}` appears twice in the phase list")
            }
            Self::HalfAPhaseStart => write!(
                f,
                "`{PHASE_LIBRARY}` and `{STARTING_PHASE}` name one start: both or neither"
            ),
            Self::PhaseLibrary(why) => write!(f, "`{PHASE_LIBRARY}`: {why}"),
            Self::NotInTheLibrary(name) => write!(
                f,
                "`{STARTING_PHASE}` is `{name}`, a phase the library has no document for"
            ),
            Self::NotAFraction(key) => {
                write!(f, "`{key}` must be a decimal greater than 0 and at most 1")
            }
            Self::NoServingContext => write!(
                f,
                "`{MEDITATION_AT_CONTEXT_FRACTION}` is declared and the substrate's \
                 `serving_context` is not in the registry, so it names no token count"
            ),
            Self::NotAGate => write!(
                f,
                "`{RECONCILE_GATE}` takes \"carry\" (the default) or \"refuse\""
            ),
            Self::NotAnEmptyRule => write!(
                f,
                "`{MEDITATION_EMPTY}` takes \"refuse\" (the default) or \"refill\""
            ),
            Self::NeverMeditates(key) => write!(
                f,
                "`{MEDITATION_TAIL_TOKENS} = \"none\"` never meditates, so `{key}` would never \
                 do anything: declare one or the other"
            ),
            Self::GateWithoutAudit => write!(
                f,
                "`{RECONCILE_GATE} = \"refuse\"` needs `{MEDITATION_AUDIT}` on: only the \
                 audit addresses an operator change, so every meditation with one would hold"
            ),
        }
    }
}

impl Error for PolicyError {}

/// [`MEDITATION_TOOL_OUTPUTS`] read, leniently: a state's word, or `evict`.
#[must_use]
pub fn meditation_tool_outputs(regimen: &Regimen) -> crate::formats::log::MeditationToolOutputs {
    use crate::formats::log::MeditationToolOutputs;
    match regimen.get(MEDITATION_TOOL_OUTPUTS) {
        Some(Value::String(word)) => MeditationToolOutputs::from_tag(word).unwrap_or_default(),
        _ => MeditationToolOutputs::default(),
    }
}

/// [`MEDITATION_CARRY`] read, leniently: a state's word, or `render`.
#[must_use]
pub fn meditation_carry(regimen: &Regimen) -> crate::formats::log::MeditationCarry {
    use crate::formats::log::MeditationCarry;
    match regimen.get(MEDITATION_CARRY) {
        Some(Value::String(word)) => MeditationCarry::from_tag(word).unwrap_or_default(),
        _ => MeditationCarry::default(),
    }
}

impl Policy {
    /// Read the policy `regimen` declares.
    ///
    /// # Errors
    ///
    /// Returns [`PolicyError`] for a key of the wrong shape, a non-positive
    /// count, or a transition naming a phase that was never declared.
    pub fn from_regimen(regimen: &Regimen) -> Result<Self, PolicyError> {
        let every_turns = Self::from_regimen_cadence(regimen)?;
        Ok(Self {
            every_turns,
            phases: phase_graph(regimen)?,
        })
    }
}

/// The phase graph `regimen` declares under [`PHASE_LIBRARY`] and
/// [`STARTING_PHASE`]: the one reader the scripted drive and a served
/// session share (#563). Empty when none is declared.
///
/// # Errors
///
/// [`PolicyError`] for a key of the wrong shape, a duplicate phase, or a
/// transition naming a phase that was never declared.
pub fn phase_graph(regimen: &Regimen) -> Result<PhaseGraph, PolicyError> {
    let word = |key: &'static str| match regimen.get(key) {
        None => Ok(None),
        Some(Value::String(word)) => Ok(Some(word.clone())),
        Some(_) => Err(PolicyError::NotAWord(key)),
    };
    match (word(PHASE_LIBRARY)?, word(STARTING_PHASE)?) {
        (None, None) => Ok(PhaseGraph::none()),
        (Some(library), Some(start)) => {
            let library = super::library::named(&library).map_err(PolicyError::PhaseLibrary)?;
            PhaseGraph::from_library(&library, &start)
        }
        _ => Err(PolicyError::HalfAPhaseStart),
    }
}

impl Policy {
    /// The cadence `regimen` declares under [`MEDITATION_EVERY_TURNS`], which the
    /// scripted and the served policy read alike.
    fn from_regimen_cadence(regimen: &Regimen) -> Result<Option<u32>, PolicyError> {
        Ok(match positive(regimen, MEDITATION_EVERY_TURNS)? {
            // The comment here used to say the cast was safe because
            // `positive` had refused anything that did not fit. It had not:
            // `positive` refuses non-positive numbers and the regimen carries
            // an `i64`, so `meditation_every_turns = 5000000000` clamped silently to
            // `u32::MAX` -- a declared cadence turning into a different,
            // effectively-never one with no error anywhere.
            Some(count) => Some(u32::try_from(count).map_err(|_| PolicyError::DoesNotFit {
                key: MEDITATION_EVERY_TURNS,
                value: count,
            })?),
            None => None,
        })
    }

    /// Whether anything in this policy can fire a meditation.
    ///
    /// A controller under a policy that declares nothing never renders, which
    /// is a legal session and a surprising one; a caller that wants to know
    /// asks here rather than inspecting two fields and getting it wrong.
    #[must_use]
    pub fn declares_a_trigger(&self) -> bool {
        self.every_turns.is_some() || !self.phases.is_empty()
    }
}

/// What meditates on its own (#617, #932).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Meditating {
    /// The window meditation too: the default.
    #[default]
    WithTheWindow,
    /// Not the window ([`MEDITATION_WINDOW`] `off`).
    WindowOff,
    /// Nothing: compaction depth `none` ([`MEDITATION_TAIL_TOKENS`] `"none"`,
    /// #932). No derived or window meditation fires; a declared one is
    /// acknowledged and logged skipped; an overflow is the request's data.
    Never,
}

impl Meditating {
    /// Whether the window meditation is off.
    #[must_use]
    pub fn window_off(self) -> bool {
        self != Self::WithTheWindow
    }
}

/// When a served session's derived meditations fire: after an operator turn
/// returns the session to awaiting, a cadence of operator turns since the
/// last meditation, or the trunk reaching a token count. The operator's own
/// declaration is not here: it is a command, always available.
///
/// Its `Default` asks nothing and keeps nothing. It is not what a regimen
/// that says nothing gives, which [`Served::from_regimen`] reads.
// Each flag is one of the regimen's own on-or-off keys, as it wrote it.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Served {
    /// A meditation once this many operator turns have settled since the last.
    pub every_turns: Option<u32>,
    /// A meditation once the trunk holds this many tokens:
    /// [`MEDITATION_AT_CONTEXT_FRACTION`] of the serving context, rounded down.
    pub at_trunk_tokens: Option<u64>,
    /// The compaction depth: estimated tokens of recent whole turns a meditation
    /// keeps after the refill ([`MEDITATION_TAIL_TOKENS`]); 0, none.
    pub tail_tokens: u64,
    /// Under a running turn, the estimated tokens of its older steps a
    /// meditation keeps with their outputs collapsed
    /// ([`MEDITATION_COLLAPSED_TOKENS`]); 0, none.
    pub collapsed_tokens: u64,
    /// What a meditation carries of the tool outputs it compacts away
    /// ([`MEDITATION_TOOL_OUTPUTS`]).
    pub outputs: crate::formats::log::MeditationToolOutputs,
    /// What a meditation's refill carries ([`MEDITATION_CARRY`], #936).
    pub carry: crate::formats::log::MeditationCarry,
    /// The render's budget ([`RENDER_BUDGET_TOKENS`], #565), when declared.
    pub render_budget: Option<super::render::Budget>,
    /// What meditates on its own: the window meditation too, by default, as
    /// Pi and `OpenCode` 2 both have it (#617); not the window, under
    /// [`MEDITATION_WINDOW`] `off`; or nothing at all, under compaction
    /// depth `none` (#932).
    pub meditating: Meditating,
    /// Whether a meditation puts the dogma's audit ask to the model before its
    /// refill ([`MEDITATION_AUDIT`], #504).
    pub audit: bool,
    /// Whether a meditation asks the model, before it rebuilds the context,
    /// for what stands only in its thinking ([`MEDITATION_INTERVIEW`]).
    pub interview: bool,
    /// Whether a meditation sends its refilled trunk once to warm the cache
    /// ([`MEDITATION_WARM`], #504).
    pub warm: bool,
    /// Whether a meditation refills over an unaddressed operator change
    /// ([`RECONCILE_GATE`], #150).
    pub reconcile_gate: ReconcileGate,
    /// Whether a declared meditation refills from an empty working memory,
    /// carrying nothing ([`MEDITATION_EMPTY`] `refill`, #942).
    pub refill_empty: bool,
    /// The notes one audit fork asks over
    /// ([`MEDITATION_AUDIT_CHUNK_NOTES`]), when declared.
    pub audit_chunk_notes: Option<usize>,
    /// The audit chunks in flight at once ([`MEDITATION_AUDIT_CONCURRENCY`]),
    /// when declared.
    pub audit_concurrency: Option<usize>,
}

impl Served {
    /// Whether a meditation asks its interview before it rebuilds the
    /// context ([`MEDITATION_INTERVIEW`]): the key on, and the rebuilt
    /// context carrying working memory's render, where the answer is kept.
    /// A native summary (#936) carries none of it, so nothing is asked.
    #[must_use]
    pub fn asks_first(&self) -> bool {
        self.interview && self.carry == crate::formats::log::MeditationCarry::Render
    }

    /// The notes one audit fork asks over: the regimen's, else
    /// [`AUDIT_CHUNK_NOTES_DEFAULT`].
    #[must_use]
    pub fn audit_chunk(&self) -> usize {
        self.audit_chunk_notes
            .unwrap_or(AUDIT_CHUNK_NOTES_DEFAULT)
            .max(1)
    }

    /// The audit chunks in flight at once, and what lowered it from the
    /// regimen's: the regimen's (1 unless declared), no more than the
    /// trunk's server batches (`served_batch`, its entry's
    /// `served_max_batch_size`, when declared), and 1 on the record tools'
    /// route (`tools`). The pool's room lowers it further as the chunks go.
    #[must_use]
    pub fn audit_concurrency(
        &self,
        served_batch: Option<usize>,
        tools: bool,
    ) -> (usize, Option<&'static str>) {
        let declared = self.audit_concurrency.unwrap_or(1).max(1);
        if tools && declared > 1 {
            return (1, Some("tools_route"));
        }
        match served_batch.filter(|batch| *batch < declared) {
            Some(batch) => (batch.max(1), Some("served_max_batch_size")),
            None => (declared, None),
        }
    }
}

/// The audit chunks `regimen` declares in flight at once
/// ([`MEDITATION_AUDIT_CONCURRENCY`]), `None` when it declares none.
///
/// # Errors
///
/// [`PolicyError::NotACount`] for anything but a whole number above 0.
pub fn audit_concurrency_declared(regimen: &Regimen) -> Result<Option<usize>, PolicyError> {
    match regimen.get(MEDITATION_AUDIT_CONCURRENCY) {
        None => Ok(None),
        Some(Value::Integer(n)) if *n > 0 => usize::try_from(*n)
            .map(Some)
            .map_err(|_| PolicyError::NotACount(MEDITATION_AUDIT_CONCURRENCY)),
        Some(_) => Err(PolicyError::NotACount(MEDITATION_AUDIT_CONCURRENCY)),
    }
}

/// What a meditation does about an operator change no audit addressed
/// ([`RECONCILE_GATE`], #150).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ReconcileGate {
    /// Refill, and carry the change to the next meditation: the default.
    #[default]
    Carry,
    /// Re-ask the reconciling audit once over what is left, then hold the
    /// meditation for the operator.
    Refuse,
}

/// The render budget `regimen` declares (#565), leniently: a positive
/// [`RENDER_BUDGET_TOKENS`], with [`RENDER_OVER_BUDGET`] `"elide"` or else
/// tier; anything else is no budget.
#[must_use]
pub fn render_budget(regimen: &Regimen) -> Option<super::render::Budget> {
    use super::render::{Budget, OverBudget};
    let tokens = match regimen.get(RENDER_BUDGET_TOKENS) {
        Some(Value::Integer(count)) if *count > 0 => count.unsigned_abs(),
        _ => return None,
    };
    let over = match regimen.get(RENDER_OVER_BUDGET) {
        Some(Value::String(word)) if word == "elide" => OverBudget::Elide,
        _ => OverBudget::Tier,
    };
    Some(Budget { tokens, over })
}

impl Served {
    /// Read the served policy `regimen` declares, against the substrate's
    /// `serving_context` when the registry has one.
    ///
    /// # Errors
    ///
    /// [`PolicyError`] for a cadence that is not a positive whole number, a
    /// fraction outside (0, 1], or a fraction with no serving context to take
    /// it of.
    pub fn from_regimen(
        regimen: &Regimen,
        serving_context: Option<u64>,
    ) -> Result<Self, PolicyError> {
        // The phase graph is read beside this, by `phase_graph` (#563).
        let every_turns = Policy::from_regimen_cadence(regimen)?;
        let at_trunk_tokens = match regimen.get(MEDITATION_AT_CONTEXT_FRACTION) {
            None => None,
            Some(value) => {
                let fraction = fraction(value)
                    .ok_or(PolicyError::NotAFraction(MEDITATION_AT_CONTEXT_FRACTION))?;
                let window = serving_context.ok_or(PolicyError::NoServingContext)?;
                // An f64 holds every serving context exactly (they are far
                // below 2^53), and the product is floored, so the threshold
                // never exceeds the fraction declared.
                #[allow(
                    clippy::cast_precision_loss,
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss
                )]
                let tokens = (fraction * window as f64).floor() as u64;
                Some(tokens.max(1))
            }
        };
        let never = matches!(regimen.get(MEDITATION_TAIL_TOKENS), Some(Value::String(word)) if word == "none");
        if never {
            // A key that asks a meditation for something, beside one that
            // never meditates (#932).
            for key in [
                MEDITATION_EVERY_TURNS,
                MEDITATION_AT_CONTEXT_FRACTION,
                MEDITATION_AUDIT,
                MEDITATION_INTERVIEW,
                MEDITATION_WARM,
                MEDITATION_CARRY,
                MEDITATION_WINDOW,
            ] {
                if regimen.get(key).is_some() {
                    return Err(PolicyError::NeverMeditates(key));
                }
            }
        }
        let tail_tokens = match regimen.get(MEDITATION_TAIL_TOKENS) {
            None => TAIL_TOKENS_DEFAULT,
            Some(Value::String(word)) if word == "none" => 0,
            Some(Value::Integer(count)) if *count >= 0 => count.unsigned_abs(),
            Some(Value::Integer(_)) => {
                return Err(PolicyError::NotPositive(MEDITATION_TAIL_TOKENS));
            }
            Some(_) => return Err(PolicyError::NotAnInteger(MEDITATION_TAIL_TOKENS)),
        };
        let collapsed_tokens = match regimen.get(MEDITATION_COLLAPSED_TOKENS) {
            None => COLLAPSED_TOKENS_DEFAULT,
            Some(Value::Integer(count)) if *count >= 0 => count.unsigned_abs(),
            Some(Value::Integer(_)) => {
                return Err(PolicyError::NotPositive(MEDITATION_COLLAPSED_TOKENS));
            }
            Some(_) => return Err(PolicyError::NotAnInteger(MEDITATION_COLLAPSED_TOKENS)),
        };
        let reconcile_gate = match regimen.get(RECONCILE_GATE) {
            None => ReconcileGate::Carry,
            Some(Value::String(word)) if word == "carry" => ReconcileGate::Carry,
            Some(Value::String(word)) if word == "refuse" => ReconcileGate::Refuse,
            Some(_) => return Err(PolicyError::NotAGate),
        };
        if reconcile_gate == ReconcileGate::Refuse && !on(regimen, MEDITATION_AUDIT) {
            return Err(PolicyError::GateWithoutAudit);
        }
        let refill_empty = match regimen.get(MEDITATION_EMPTY) {
            None => false,
            Some(Value::String(word)) if word == "refuse" => false,
            Some(Value::String(word)) if word == "refill" => true,
            Some(_) => return Err(PolicyError::NotAnEmptyRule),
        };
        Ok(Self {
            reconcile_gate,
            refill_empty,
            every_turns,
            at_trunk_tokens,
            tail_tokens,
            collapsed_tokens,
            outputs: meditation_tool_outputs(regimen),
            carry: meditation_carry(regimen),
            render_budget: render_budget(regimen),
            audit: on(regimen, MEDITATION_AUDIT),
            audit_chunk_notes: match regimen.get(MEDITATION_AUDIT_CHUNK_NOTES) {
                Some(Value::Integer(n)) if *n > 0 => usize::try_from(*n).ok(),
                _ => None,
            },
            audit_concurrency: audit_concurrency_declared(regimen)?,
            // On unless the regimen turns it off, where a meditation is made.
            interview: !never && said(regimen, MEDITATION_INTERVIEW).unwrap_or(true),
            warm: on(regimen, MEDITATION_WARM),
            meditating: if never {
                Meditating::Never
            } else if matches!(regimen.get(MEDITATION_WINDOW), Some(Value::String(word)) if word == "off")
                || matches!(regimen.get(MEDITATION_WINDOW), Some(Value::Boolean(false)))
            {
                Meditating::WindowOff
            } else {
                Meditating::WithTheWindow
            },
        })
    }

    /// Whether anything in this policy can fire a derived meditation.
    #[must_use]
    pub fn declares_a_trigger(&self) -> bool {
        self.every_turns.is_some() || self.at_trunk_tokens.is_some()
    }

    /// The trigger due, if any: the budget first, as [`super::Reason`]
    /// ranks it. `since_meditation` counts operator turns settled since
    /// the last meditation, or since the session opened; `trunk_tokens` is the
    /// trunk as the latest trunk call measured it.
    #[must_use]
    pub fn due(&self, since_meditation: u32, trunk_tokens: Option<u64>) -> Option<super::Reason> {
        if let (Some(limit), Some(tokens)) = (self.at_trunk_tokens, trunk_tokens)
            && tokens >= limit
        {
            return Some(super::Reason::Budget);
        }
        if self
            .every_turns
            .is_some_and(|every| since_meditation >= every)
        {
            return Some(super::Reason::Cadence);
        }
        None
    }
}

/// A value in (0, 1], written as a decimal or as the integer 1.
fn fraction(value: &Value) -> Option<f64> {
    let parsed = match value {
        Value::Float(decimal) => decimal.as_str().parse::<f64>().ok()?,
        Value::Integer(1) => 1.0,
        _ => return None,
    };
    (parsed > 0.0 && parsed <= 1.0).then_some(parsed)
}

/// A positive integer under `key`, if the regimen carries one.
fn positive(regimen: &Regimen, key: &'static str) -> Result<Option<u64>, PolicyError> {
    let Some(value) = regimen.get(key) else {
        return Ok(None);
    };
    let Value::Integer(count) = value else {
        return Err(PolicyError::NotAnInteger(key));
    };
    if *count <= 0 {
        return Err(PolicyError::NotPositive(key));
    }
    // The cast is safe: the branch above has established the value is
    // positive, so it fits an unsigned integer of the same width.
    Ok(Some(count.unsigned_abs()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #931: the native reserve is Qwen Code's -- the window less
    /// min(0.85 × window, window − 33,000), or less 0.85 × window at a
    /// window of 33,000 or under.
    #[test]
    fn the_native_reserve_is_qwen_codes() {
        assert_eq!(
            native_reserve(128_000),
            33_000,
            "w − 33,000 is the lower line"
        );
        assert_eq!(
            native_reserve(262_144),
            39_322,
            "0.85 × w is the lower line"
        );
        assert_eq!(native_reserve(220_000), 33_000, "where the two lines meet");
        assert_eq!(native_reserve(32_768), 4_916, "a small window keeps 15%");
        assert_eq!(native_reserve(0), 0);
    }
    use crate::formats::regimen;
    use crate::meditation::Reason;

    fn served(text: &str, window: Option<u64>) -> Result<Served, PolicyError> {
        Served::from_regimen(&regimen::parse(text).expect("a regimen"), window)
    }

    /// #150's gate: `carry` by default and as written, `refuse` as
    /// written with the audit on; any other word, or `refuse` with the audit
    /// off, is refused.
    #[test]
    fn the_reconcile_gate_is_carry_or_refuse_and_refuse_needs_the_audit() {
        let gate = |text: &str| served(text, None).map(|read| read.reconcile_gate);
        assert_eq!(gate(""), Ok(ReconcileGate::Carry));
        assert_eq!(
            gate("reconcile_gate = \"carry\"\n"),
            Ok(ReconcileGate::Carry)
        );
        assert_eq!(
            gate("meditation_audit = \"on\"\nreconcile_gate = \"refuse\"\n"),
            Ok(ReconcileGate::Refuse)
        );
        assert_eq!(
            gate("reconcile_gate = \"refuse\"\n"),
            Err(PolicyError::GateWithoutAudit)
        );
        assert_eq!(
            gate("meditation_audit = \"on\"\nreconcile_gate = \"hold\"\n"),
            Err(PolicyError::NotAGate)
        );
    }

    /// The audit chunks in flight at once: 1 unless declared, a whole number
    /// above 0 as written, and anything else refused at start, naming the key
    /// -- never read as the default.
    #[test]
    fn the_audit_concurrency_is_a_whole_number_above_0_or_refused() {
        let beside = |text: &str| served(text, None).map(|read| read.audit_concurrency);
        assert_eq!(beside(""), Ok(None));
        assert_eq!(beside("meditation_audit_concurrency = 4\n"), Ok(Some(4)));
        for wrong in ["0", "-1", "\"4\"", "4.0"] {
            let refused = beside(&format!("meditation_audit_concurrency = {wrong}\n"))
                .expect_err(wrong)
                .to_string();
            assert!(
                refused.contains("`meditation_audit_concurrency`")
                    && refused.contains("a whole number above 0"),
                "{wrong}: {refused}"
            );
        }
    }

    /// The compaction depth (#552): 15,000 tokens unless the regimen says;
    /// a whole number of tokens as written, 0 included, which keeps none;
    /// anything else refused.
    #[test]
    fn the_meditation_tail_is_a_whole_number_of_tokens_defaulting_to_15_000() {
        assert_eq!(served("", None).map(|s| s.tail_tokens), Ok(15_000));
        assert_eq!(
            served("meditation_tail_tokens = 0\n", None).map(|s| s.tail_tokens),
            Ok(0)
        );
        assert_eq!(
            served("meditation_tail_tokens = 8000\n", None).map(|s| s.tail_tokens),
            Ok(8000)
        );
        assert!(served("meditation_tail_tokens = -1\n", None).is_err());
        assert!(served("meditation_tail_tokens = \"lots\"\n", None).is_err());
    }

    /// The steps that ride collapsed: 15,000 tokens of them unless the
    /// regimen says; a whole number of tokens as written, 0 included, which
    /// keeps none; anything else refused, as the tail is.
    #[test]
    fn the_collapsed_steps_are_a_whole_number_of_tokens_defaulting_to_15_000() {
        let collapsed = |text: &str| served(text, None).map(|s| s.collapsed_tokens);
        assert_eq!(collapsed(""), Ok(15_000));
        assert_eq!(collapsed("meditation_tail_tokens = 0\n"), Ok(15_000));
        assert_eq!(collapsed("meditation_collapsed_tokens = 0\n"), Ok(0));
        assert_eq!(collapsed("meditation_collapsed_tokens = 8000\n"), Ok(8000));
        assert_eq!(
            collapsed("meditation_collapsed_tokens = -1\n"),
            Err(PolicyError::NotPositive(MEDITATION_COLLAPSED_TOKENS))
        );
        assert_eq!(
            collapsed("meditation_collapsed_tokens = \"lots\"\n"),
            Err(PolicyError::NotAnInteger(MEDITATION_COLLAPSED_TOKENS))
        );
    }

    #[test]
    fn a_served_policy_is_read_from_the_regimen_or_refused_with_a_reason() {
        // A regimen that says nothing asks before a rebuild, and keeps the
        // last steps.
        assert_eq!(
            served("", Some(160_000)),
            Ok(Served {
                tail_tokens: 15_000,
                collapsed_tokens: 15_000,
                interview: true,
                ..Served::default()
            })
        );
        assert_eq!(
            served(
                "meditation_every_turns = 4\nmeditation_at_context_fraction = 0.6\n",
                Some(160_000)
            ),
            Ok(Served {
                reconcile_gate: ReconcileGate::Carry,
                refill_empty: false,
                every_turns: Some(4),
                at_trunk_tokens: Some(96_000),
                tail_tokens: 15_000,
                collapsed_tokens: 15_000,
                outputs: crate::formats::log::MeditationToolOutputs::Evict,
                carry: crate::formats::log::MeditationCarry::Render,
                render_budget: None,
                meditating: Meditating::WithTheWindow,
                interview: true,
                warm: false,
                audit: false,
                audit_chunk_notes: None,
                audit_concurrency: None,
            })
        );
        assert_eq!(
            served("meditation_at_context_fraction = 1\n", Some(8192)),
            Ok(Served {
                reconcile_gate: ReconcileGate::Carry,
                refill_empty: false,
                every_turns: None,
                at_trunk_tokens: Some(8192),
                tail_tokens: 15_000,
                collapsed_tokens: 15_000,
                outputs: crate::formats::log::MeditationToolOutputs::Evict,
                carry: crate::formats::log::MeditationCarry::Render,
                render_budget: None,
                meditating: Meditating::WithTheWindow,
                interview: true,
                warm: false,
                audit: false,
                audit_chunk_notes: None,
                audit_concurrency: None,
            })
        );
        for bad in ["0.0", "1.5", "-0.2", "\"half\""] {
            assert_eq!(
                served(
                    &format!("meditation_at_context_fraction = {bad}\n"),
                    Some(8192)
                ),
                Err(PolicyError::NotAFraction(MEDITATION_AT_CONTEXT_FRACTION)),
                "{bad}"
            );
        }
        assert_eq!(
            served("meditation_at_context_fraction = 0.5\n", None),
            Err(PolicyError::NoServingContext)
        );
        assert_eq!(
            served("meditation_every_turns = 0\n", None),
            Err(PolicyError::NotPositive(MEDITATION_EVERY_TURNS))
        );
        // #563: a served session reads its phase graph (`phase_graph`).
        assert!(served("phases = [\"plan\", \"build\"]\n", None).is_ok());
    }

    /// A meditation's interview is on by absence, as `"on"` and as `true`,
    /// and off as any other word. Where no meditation is made it is off.
    #[test]
    fn the_interview_is_on_unless_turned_off() {
        let interview = |text: &str| served(text, None).map(|read| read.interview);
        assert_eq!(interview(""), Ok(true));
        assert_eq!(interview("meditation_interview = \"on\"\n"), Ok(true));
        assert_eq!(interview("meditation_interview = true\n"), Ok(true));
        assert_eq!(interview("meditation_interview = \"off\"\n"), Ok(false));
        assert_eq!(interview("meditation_interview = false\n"), Ok(false));
        assert_eq!(interview("meditation_tail_tokens = \"none\"\n"), Ok(false));
        // It asks where the render is carried, which is where its answer is kept.
        let asks = |text: &str| served(text, None).map(|read| read.asks_first());
        assert_eq!(asks("meditation_interview = \"on\"\n"), Ok(true));
        assert_eq!(
            asks("meditation_interview = \"on\"\nmeditation_carry = \"native_summary\"\n"),
            Ok(false)
        );
        assert_eq!(asks(""), Ok(true));
        assert_eq!(asks("meditation_carry = \"native_summary\"\n"), Ok(false));
    }

    #[test]
    fn the_budget_outranks_the_cadence_and_each_fires_only_when_reached() {
        let policy = Served {
            reconcile_gate: ReconcileGate::Carry,
            refill_empty: false,
            every_turns: Some(3),
            at_trunk_tokens: Some(1000),
            tail_tokens: 0,
            collapsed_tokens: 0,
            outputs: crate::formats::log::MeditationToolOutputs::Evict,
            carry: crate::formats::log::MeditationCarry::Render,
            render_budget: None,
            meditating: Meditating::WithTheWindow,
            interview: false,
            warm: false,
            audit: false,
            audit_chunk_notes: None,
            audit_concurrency: None,
        };
        assert_eq!(policy.due(2, Some(999)), None);
        assert_eq!(policy.due(2, None), None);
        assert_eq!(policy.due(3, Some(999)), Some(Reason::Cadence));
        assert_eq!(policy.due(2, Some(1000)), Some(Reason::Budget));
        assert_eq!(policy.due(3, Some(1000)), Some(Reason::Budget));
        assert_eq!(Served::default().due(100, Some(u64::MAX)), None);
    }

    /// #932: compaction depth `none` never meditates. It turns the window
    /// meditation off and fires nothing; beside a key that asks a meditation
    /// for something, it is refused at start, naming the key.
    #[test]
    fn compaction_depth_none_never_meditates_and_refuses_a_trigger_beside_it() {
        let never = served("meditation_tail_tokens = \"none\"\n", Some(160_000)).expect("never");
        assert_eq!(never.meditating, Meditating::Never, "{never:?}");
        assert!(never.meditating.window_off());
        assert_eq!(never.tail_tokens, 0);
        assert!(!never.declares_a_trigger());
        assert_eq!(never.due(100, Some(u64::MAX)), None);
        for key in [
            "meditation_every_turns = 3",
            "meditation_at_context_fraction = 0.5",
            "meditation_audit = \"on\"",
            "meditation_interview = \"on\"",
            "meditation_warm = \"on\"",
            "meditation_carry = \"native_summary\"",
            "meditation_window = \"on\"",
        ] {
            let refused = served(
                &format!("meditation_tail_tokens = \"none\"\n{key}\n"),
                Some(160_000),
            )
            .expect_err(key);
            let named = key.split(' ').next().unwrap_or(key);
            assert_eq!(refused, PolicyError::NeverMeditates(named), "{key}");
            assert!(refused.to_string().contains(named), "{refused}");
        }
        assert!(served("meditation_tail_tokens = \"some\"\n", None).is_err());
        assert_eq!(
            served("meditation_tail_tokens = 0\n", None)
                .expect("total")
                .meditating,
            Meditating::WithTheWindow
        );
    }
}
