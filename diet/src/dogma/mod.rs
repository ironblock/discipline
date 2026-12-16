//! The dogma: what this program asks a model, in what words, and at which
//! site.
//!
//! A *template* is the text of one ask, pinned byte for byte. The words are
//! the intellectual content of the program: change one and every result
//! produced before the change stops being comparable with every result
//! produced after it. So the templates are data files under
//! `diet/dogma/templates/`, embedded at compile time, and `diet/dogma/
//! MANIFEST.tsv` pins each by digest and length. The test that checks the
//! manifest fails on a single changed byte, at the developer's `cargo test`,
//! long before CI.
//!
//! Three things the types hold rather than a convention:
//!
//! * **The vocabulary is closed.** [`Template`] is an enum, so capture code
//!   names an ask as a variant and the compiler knows every ask there is. A
//!   template file without a manifest line, a manifest line without a
//!   variant, or a variant absent from [`Template::ALL`] each fail a test.
//! * **A hole is typed.** Where a template reads `{path}` the caller fills
//!   [`Hole::Path`], and [`Template::fill`] refuses a hole left empty, a hole
//!   the template does not have, and a hole filled twice. The prior harness
//!   filled holes by string replacement at each call site, and a template
//!   whose holes changed kept compiling while its asks went out with the
//!   braces still in them. The fill is one pass, so a value that happens to
//!   contain `{intent}` is not substituted a second time.
//! * **A sentence is a claim about its site.** Three fork templates say "the
//!   main session continues in parallel", which is true inside a capture fork
//!   and false on the compaction path. Every template declares its [`Site`],
//!   and a test holds that no compaction-site template carries the fork-local
//!   sentence.
//!
//! Changing a template is a dogma version bump, never an edit: bump
//! [`VERSION`], regenerate the manifest, and say why in the commit message. A
//! record's regime carries the version it ran under as `dogma_version`.
//!
//! The same rule holds for every pin, adopted from review as a repository
//! rule: a diff that touches any pin constant ([`MANIFEST_DIGEST`],
//! [`OPERATING_POINTS_DIGEST`], the vocabulary's pins) carries a version bump
//! with its reason stated, and a reviewer reads for it by eye, because
//! nothing mechanical can know a bump is due. A test can hold that text and
//! pin agree; only a person can hold that the version moved for the reason
//! the diff gives.
//!
//! This module is the interface between the seat that owns the dogma and the
//! capture code that reads it. Capture code takes a [`Template`] and asks it
//! for text; it never carries ask text of its own. The operating points are
//! read the same way, through [`operating_points`], which holds the text
//! against its digest before handing it out.

use std::error::Error;
use std::fmt;

pub mod asks;
pub mod audits;
pub mod capture;
pub mod compaction;
pub mod record;
pub mod refutation;
pub mod vocabulary;

/// The version of the dogma this crate carries.
///
/// A record produced under these templates carries this number as its
/// regime's `dogma_version`. Two records with different versions were asked
/// different questions, and their numbers do not compare.
///
/// History, one line per bump, with its reason:
///
/// * 0: the twenty templates, as the research program froze them.
/// * 1, 2026-09-04: the operating points and the trigger vocabulary joined
///   the templates under this number; a record at 0 ran under the templates
///   alone, with neither pinned.
/// * 2, 2026-09-13: `fallback` respelled. The operating points' `qwen3` entry
///   is marked `fallback = true` instead of relying on being written below
///   the two entries it shadows, and `operating_points::parse` now refuses an
///   unmarked entry that shadows another. Serving-invariant: the entry every
///   harvested name reaches is unchanged, held by the pinned table in
///   `formats::operating_points::tests`. Carried in the same bump because it
///   is the same file: case-folding in `serves` was a BUG FIX, not an
///   invariance — 316 occurrences of `Qwen3.6-27B` in the mined provenance
///   record, the most frequent model id in the corpus, served no entry at all
///   and now serve `qwen3_6`.
/// * 3, 2026-10-09: two trunk notes joined, the fork delivery lever's
///   (`FORK_NOTE_ADVISORY`, `FORK_NOTE_IMPERATIVE`): the (b′) framings,
///   verbatim from `results/2026-09-27-false-nomination-edit-rate/plan.json`
///   (identical in its 2026-09-29 sibling), so the measured rates transfer.
///   No earlier template changed.
/// * 4, 2026-10-09: the self-capture contract joined as set `c1` (#609,
///   [`capture`]): `capture::tools`' contract and its reminder's words, moved
///   in unchanged and pinned. No template changed.
/// * 5, 2026-10-10: the fork asks joined as named sets (#595,
///   [`asks`]): the router's asks moved in unchanged as set `v3`, and set
///   `v4`, whose judgment ask shows the working record and asks for
///   SUPERSEDE, the maintainer's approval of (a) and (c). No template and no
///   set already pinned changed.
/// * 6, 2026-10-10: fork ask set `t1` joined (#610): v4's asks with each
///   answer instruction asking for the self-capture tools instead of
///   fields, its modality `tools`, the maintainer's approval as drafted ("Good
///   starting point"). No template and no set already pinned changed.
/// * 7, 2026-10-10: self-capture set `c2` joined (#609, [`capture`]): c1's
///   contract with a description on every parameter, the maintainer's
///   approval of the wording. No template and no set already pinned changed.
/// * 8, 2026-10-10: tools-route audit set `t1` joined ([`audits`]): the
///   three pinned audit asks' openings, the notes as `<id>\t<note>` lines,
///   and one instruction naming the record tools, the maintainer's wording,
///   asked by a session whose forks answer through the tools. No template and
///   no set already pinned changed.
/// * 9, 2026-10-10: the audit asks' reconciling variants joined (#150):
///   `AUDIT_Q_RECONCILE`, `AUDIT_Q_CADENCE_RECONCILE` and
///   `AUDIT_Q_HUMAN_RECONCILE`, each its ask with one sentence saying what
///   the operator's markers mean and one asking for each marked note to be
///   addressed, the maintainer's approval of the drafted wording. No
///   template already pinned changed.
/// * 10, 2026-10-10: fork ask set `t2` joined (#598): t1's asks each
///   wrapped in `<interview>` tags, and a priming paragraph the system prompt
///   carries from the session's start saying what the tags mean, the
///   maintainer's approval of the drafted wording. The record names the
///   priming by the set's digest. No template and no set already pinned
///   changed.
/// * 11, 2026-10-12: the phase tool's own pins (#788, the maintainer's
///   approval of the drafted wording, W1-W3): `PHASE_TOOL`, its description,
///   now offered whenever phases are active rather than in a self-capture
///   set; `PHASE_PROPOSED`, what the model is shown when its own proposal
///   ends its turn; and `PHASE_OPERATOR_PROPOSAL`, the note that puts the
///   operator's proposal to it. `propose_phase_transition` left the `c1`
///   and `c2` contracts, so both sets' contract pins moved.
/// * 12, 2026-10-16: `REFUTE_Q` joined (#878): the refutation interview's
///   ask, put after a failed command or the operator's message over the
///   live notes most like it, naming the one tool it is answered through;
///   and `refutation/tool`, that tool's definition, `refute_beliefs` -- one
///   call listing every belief shown wrong, each by note id or quoted claim,
///   how firmly it was held then (1 to 10), why and what is believed now,
///   `[]` for none; offered on the trunk too. The maintainer's wording from
///   his second review, approved verbatim on 2026-10-16 (relayed by
///   Dispatch). No template already pinned changed.
/// * 13, 2026-10-20: `compaction/qwen-code-v0.25.3` joined (#936): Qwen
///   Code's compression prompt at its `v0.25.3` tag, verbatim and under its
///   Apache-2.0 notice (`diet/dogma/compaction/README.md`), the system
///   message of `meditation_carry = "native_summary"`'s summary request, by
///   the harness vote Dispatch relayed on 2026-10-20. No template already
///   pinned changed.
/// * 14, 2026-11-03: self-capture set `c3` joined (#1016): `update_record`
///   takes a note in the model's own words, no field kind, and an optional
///   evidence quote, the maintainer's approval of the drafted wording on
///   2026-11-03 (relayed by Dispatch). `resolve_entry`, the reminder and the
///   sweep are c2's, byte for byte. No template and no set already pinned
///   changed.
/// * 15, 2026-11-04: `PHASE_TOOL_TO` and `PHASE_TOOL_REASON` joined
///   (#1050, item 1): the phase tool's `to`, now an enum of the library's
///   phases, and `reason`, described, the maintainer's wording approved on
///   2026-11-04 (relayed by Dispatch). No template and no set already pinned
///   changed.
/// * 16, 2026-11-05: fork ask sets `v5` and `t3` joined (#1050, item 4):
///   `v4` and `t2`, each with its route's imperative -- "No tool can run
///   here: answer in text, from what you have already read." on the fields
///   route, "No tool runs here except `update_record` and `resolve_entry`,
///   which are how you answer." on the tools route -- and under them a fork
///   the operator fires, in their own words or a pinned ask, is sent with it
///   first. The maintainer's wording approved on 2026-11-04 (relayed by
///   Dispatch). No template and no set already pinned changed.
/// * 17, 2026-11-05: `compaction/qwen-code-v0.25.3-cleared` joined (#1050,
///   item 6): Qwen Code's stub for a cleared tool result,
///   `[Old tool result content cleared]`, verbatim at `v0.25.3`, what the
///   trunk carries in the place of a result the operator wraps with no span.
///   The maintainer's ruling ("Yes" to a wrap that keeps nothing). No
///   template already pinned changed.
/// * 18, 2026-11-05: self-capture set `c4` and fork ask set `v6` joined
///   (#1050, item 3): c4's `update_record` takes `replaces` and `with` --
///   "the words in that entry this note corrects, copied exactly; give the
///   new words in with" and "the words that replace them" -- and `confirms`,
///   "id of an entry this note checks against tool output you saw; omit
///   otherwise" -- and its `content` is optional, required unless `replaces`
///   and `with` are given; the rest is c3's, byte for byte. v6 is v5 with the
///   judgment ask's SUPERSEDE sentence asking for the corrected entry in
///   full. The maintainer's approved wording (relayed by Dispatch). No
///   template and no set already pinned changed.
/// * 19: `START_CWD` joins, the line that names the working directory, in
///   v6's own words ("You are in {cwd}."): a note on the session's first ask,
///   and the last of every refill's computed render lines, since a refill
///   drops that note. Before, the model was never told where it was. The
///   maintainer's approved wording (relayed by Dispatch). No template and no
///   set already pinned changed.
/// * 20: `PHASE_DECLINED` joins, the note on the next ask that tells the
///   model the user declined its phase proposal (`stay`), which before
///   sent it nothing: "The user declined your move from phase {from} to
///   phase {to}. You stay in phase {from}." The maintainer's approved
///   wording, cut to the fact, saying "the user" by his rule (relayed by
///   Dispatch). No template and no set already pinned changed.
/// * 21: the model-facing "the operator" says "the user", the maintainer's
///   rule (relayed by Dispatch), in seven templates and the word alone:
///   `PHASE_OPERATOR_PROPOSAL`, `PHASE_PROPOSED`, `PHASE_TOOL`,
///   `AUDIT_Q_HUMAN`, `AUDIT_Q_RECONCILE`, `AUDIT_Q_HUMAN_RECONCILE` and
///   `AUDIT_Q_CADENCE_RECONCILE`, the reconciling asks quoting the edited
///   note's marker as `[edited by the user]`, as it now renders. The t2
///   audit set joins, t1 with `AUDIT_Q_HUMAN` saying "the user", and is the
///   set a tools-route audit asks in. No set already pinned changed: t1, and
///   the t2 and t3 fork-ask sets' priming, still say "operator".
/// * 22, 2026-12-15: `MEDITATION_INTERVIEW` and `MEDITATION_INTERVIEW_KEPT`
///   join: the interview a meditation asks before it rebuilds the context,
///   under `meditation_interview`. It asks for what so far stands only in the
///   model's own thinking, in at most five rows of `found`, `see` and `then`,
///   or `NONE`, and then for the plan under `PLAN`; over rows already kept,
///   it shows them numbered, asks only for what is new since, and takes
///   `drop N`. The words are the ask a recorder put to the same model
///   before another harness's compactions, kept word for word so that what
///   was measured of it there still describes it here. No template and no
///   set already pinned changed.
/// * 23, 2026-12-15: the record step a meditation asks before it rebuilds
///   the context, under `meditation_interview`, answered through two tools
///   in place of prose a grammar reads. `MEDITATION_RECORD` shows the model
///   the record that will replace the conversation (`{source}`) and asks it
///   to add what the record lacks with `revise_record`, then to call
///   `confirm_record`. `record/revise_record` changes the record in one
///   call: at most five new lines of `found`, `see` and `then`, the numbers
///   of kept lines that no longer hold, and the plan in at most twelve
///   lines, each part optional. `record/confirm_record` takes nothing
///   ([`record`]). `MEDITATION_RECORD_UNASKED` is what a call to either is
///   shown on the conversation, where no step asked for it. The ask and the
///   tools' descriptions are the words of a trial of the step on
///   recordings of the same model, its tools' names changed; the sentence
///   is drafted. No template and no set already pinned changed.
pub const VERSION: u32 = 23;

/// The digest of `diet/dogma/MANIFEST.tsv` that [`VERSION`] was declared
/// against.
///
/// A regenerated manifest is a changed dogma, and this constant is what makes
/// the version site the place that change has to be written down: the test
/// that recomputes it fails until both lines are edited together. Without it
/// the manifest could be regenerated after an edit and the version left at
/// what it was, which is a bump that never happened.
pub const MANIFEST_DIGEST: &str = "6bddb392845232ab";

/// The per-model operating points, as TOML text, exactly as pinned.
///
/// Transcribed measurements, with their receipts beside them; the tables are
/// the research program's byte for byte. Text rather than a parsed table
/// because this crate has no TOML reader beyond the regimen subset, and the
/// operating points use tables and floats that subset does not admit.
///
/// Private, and read by [`operating_points`] alone. Text with a digest
/// beside it is an interface only while nothing reads the text around the
/// check. The compiler refuses a reader of this constant outside the module;
/// it refuses nothing about the file the constant embeds, which a second
/// `include_str!` or a read from disk opens just as well. So a test refuses
/// any other mention of this constant's name or of the file's name under
/// `diet/src` and `diet/tests`, this module and its submodules included,
/// which privacy does not bar.
const OPERATING_POINTS_TEXT: &str = include_str!("../../dogma/operating-points.toml");

/// The digest the operating points' text is pinned by, declared against
/// [`VERSION`].
///
/// Public where the text is not: a run reports the pin it ran under, and
/// [`operating_points`] holds the text against this number before a byte of
/// it is handed out.
pub const OPERATING_POINTS_DIGEST: &str = "d4782474e9880963";

/// The manifest, exactly as pinned: one line per template, `name`, digest
/// and byte length, tab-separated, after the comment lines.
///
/// Public so that anything reporting which dogma it ran under can print or
/// record the pin itself rather than a copy of it.
pub const MANIFEST: &str = include_str!("../../dogma/MANIFEST.tsv");

/// The sentence that closes a fork-local ask.
///
/// It tells a forked model to answer and stop, and it is true only in a
/// fork: the main session does continue in parallel there. On the compaction
/// path it would be a lie, which is why [`Site`] exists and why the test
/// `no_compaction_template_carries_the_fork_local_sentence` exists.
pub const FORK_LOCAL_SENTENCE: &str = "Answer only this question, then end your turn. \
     Do not run a command — the main session continues in parallel.";

/// Where a template's text is sent.
///
/// A template's sentences are claims about the context they run in, and a
/// claim true at one site is false at another. The site is declared per
/// template so that a check can hold the claim rather than a reviewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Site {
    /// A disposable fork off the warm tail of the canonical session: one
    /// turn, or the rounds of a meditation's record step, which the session
    /// waits for. Otherwise the session continues in parallel.
    Fork,
    /// The control's summarise-and-replace turn. Nothing continues in
    /// parallel: the answer replaces the conversation.
    Compaction,
    /// The trunk itself: a note at the tail of a trunk request, which stays
    /// on the trunk (the fork delivery lever).
    Trunk,
}

impl Site {
    /// Every site.
    pub const ALL: &'static [Self] = &[Self::Fork, Self::Compaction, Self::Trunk];

    /// A stable name, for records and fixtures.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Fork => "fork",
            Self::Compaction => "compaction",
            Self::Trunk => "trunk",
        }
    }

    /// The site `name` names, if there is one.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|site| site.name() == name)
    }
}

impl fmt::Display for Site {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// A hole in a template's text that the caller fills.
///
/// A hole is written `{tag}` in the template file, braces included; the
/// braces are part of the pinned bytes. Typed rather than named so that a
/// call site cannot fill a hole that is not there and cannot forget one that
/// is: the template declares its holes in [`Template::holes`], and a test
/// holds that declaration against the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Hole {
    /// The path of the file the model just read.
    Path,
    /// How deeply it read that file, in the harness's own words.
    Depth,
    /// What the model said it was about to do, quoted back.
    Intent,
    /// Which category of working note is being audited.
    Category,
    /// How many lines the audited list has, and so how many the answer must.
    LineCount,
    /// The list of working notes an ask is about: numbered, to audit; by
    /// id, for a refutation (#878); the rows kept, numbered, for a
    /// meditation's interview.
    Items,
    /// The material the ask is about: its name in one template, its full
    /// text in another, the record a meditation's step shows in a third.
    /// Which is which is the template's business.
    Source,
    /// The material's size, in characters, as a number.
    Size,
    /// An entry recorded earlier, for a supersession verdict.
    OldEntry,
    /// What the model said latest, for the same verdict.
    NewQuote,
    /// A working-memory entry's text, for a fork's note on the trunk.
    Entry,
    /// The phase a move starts from (#788).
    From,
    /// The phase a move goes to (#788).
    To,
    /// The working directory, as a call's line names it.
    Cwd,
}

impl Hole {
    /// Every hole any template has.
    pub const ALL: &'static [Self] = &[
        Self::Path,
        Self::Depth,
        Self::Intent,
        Self::Category,
        Self::LineCount,
        Self::Items,
        Self::Source,
        Self::Size,
        Self::OldEntry,
        Self::NewQuote,
        Self::Entry,
        Self::From,
        Self::To,
        Self::Cwd,
    ];

    /// The tag written between the braces in a template file.
    #[must_use]
    pub fn tag(self) -> &'static str {
        match self {
            Self::Path => "path",
            Self::Depth => "depth",
            Self::Intent => "intent",
            Self::Category => "category",
            Self::LineCount => "n",
            Self::Items => "items",
            Self::Source => "source",
            Self::Size => "size",
            Self::OldEntry => "old_entry",
            Self::NewQuote => "new_quote",
            Self::Entry => "entry",
            Self::From => "from",
            Self::To => "to",
            Self::Cwd => "cwd",
        }
    }

    /// The hole `tag` names, if there is one.
    #[must_use]
    pub fn from_tag(tag: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|hole| hole.tag() == tag)
    }
}

/// One ask, pinned.
///
/// The variant is the name capture code uses; [`Template::name`] is the name
/// the manifest and the template file use. The two are paired here, once,
/// and a test holds each pairing against the files on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Template {
    /// After a source read: the exports the model will code against.
    ApiSurface,
    /// After reading project rules or guidance: the constraints it imposes.
    Doctrine,
    /// After reading a document: the load-bearing excerpt, verbatim.
    DocRead,
    /// Once per settled turn: the judgment the turn produced.
    TurnBoundary,
    /// After a large ingestion: what in it was load-bearing.
    Evidence,
    /// Span-grounded facts from material already in the session.
    Extract,
    /// The same extraction, with the material carried in the ask.
    ExtractMinimal,
    /// What behaved differently than expected this step.
    Gotchas,
    /// What was decided this step, and why.
    Decisions,
    /// What constraint was learned or committed to this step.
    Constraints,
    /// The invisible why: context a later session could not reconstruct.
    Rationale,
    /// What is open, and what comes next.
    OpenNext,
    /// Whether a later statement replaces an earlier record.
    Supersede,
    /// Audit the working notes at a phase boundary. Legacy wording, kept for
    /// replaying the archive that was recorded under it.
    AuditQ,
    /// Audit the working notes at a scheduled checkpoint, which says so.
    AuditQCadence,
    /// Audit the working notes at a boundary the operator declared.
    AuditQHuman,
    /// [`Self::AuditQ`], with operator changes to address (#150).
    AuditQReconcile,
    /// [`Self::AuditQCadence`], with operator changes to address (#150).
    AuditQCadenceReconcile,
    /// [`Self::AuditQHuman`], with operator changes to address (#150).
    AuditQHumanReconcile,
    /// Audit rider: the goal must state the current mission.
    /// After a failed command or the operator's message: what it shows
    /// was wrong of what the model believed (#878).
    RefuteQ,
    AuditGoalNote,
    /// Audit rider: an answered question is updated, not dropped.
    AuditOpenNote,
    /// The audit's last question: what important thing is missing.
    AddQ,
    /// The control's summarise-and-replace ask, deliberately plain.
    NativeGenerate,
    /// A fork's patch, delivered to the trunk as advice: (b′)'s advisory.
    ForkNoteAdvisory,
    /// The same, as an instruction: (b′)'s imperative.
    ForkNoteImperative,
    /// The phase tool's description (#788).
    PhaseTool,
    /// The phase tool's `to`, described (#1050).
    PhaseToolTo,
    /// The phase tool's `reason`, described (#1050).
    PhaseToolReason,
    /// What the model is shown when its own phase proposal is pending
    /// (#788): its turn ends.
    PhaseProposed,
    /// The note that puts the operator's phase proposal to the model (#788).
    PhaseOperatorProposal,
    /// The line that names the working directory: a note on the session's
    /// first ask, and the last line of every refill's render.
    StartCwd,
    /// The note that tells the model the operator declined its phase
    /// proposal (`stay`).
    PhaseDeclined,
    /// Before a meditation rebuilds the context: what so far stands only in
    /// the model's own thinking, in rows, and its plan.
    MeditationInterview,
    /// [`Self::MeditationInterview`] over the rows already kept: what is new
    /// since them, and which of them to drop.
    MeditationInterviewKept,
    /// Before a meditation rebuilds the context: the record that will
    /// replace the conversation, and the two tools that change it and
    /// confirm it ([`record`]).
    MeditationRecord,
    /// What a call to the record tools is shown on the conversation, where
    /// no step asked for it: it changed nothing.
    MeditationRecordUnasked,
}

impl Template {
    /// Every template, in declaration order.
    pub const ALL: &'static [Self] = &[
        Self::ApiSurface,
        Self::Doctrine,
        Self::DocRead,
        Self::TurnBoundary,
        Self::Evidence,
        Self::Extract,
        Self::ExtractMinimal,
        Self::Gotchas,
        Self::Decisions,
        Self::Constraints,
        Self::Rationale,
        Self::OpenNext,
        Self::Supersede,
        Self::AuditQ,
        Self::AuditQCadence,
        Self::AuditQHuman,
        Self::AuditQReconcile,
        Self::AuditQCadenceReconcile,
        Self::AuditQHumanReconcile,
        Self::RefuteQ,
        Self::AuditGoalNote,
        Self::AuditOpenNote,
        Self::AddQ,
        Self::NativeGenerate,
        Self::ForkNoteAdvisory,
        Self::ForkNoteImperative,
        Self::PhaseTool,
        Self::PhaseToolTo,
        Self::PhaseToolReason,
        Self::PhaseProposed,
        Self::PhaseOperatorProposal,
        Self::StartCwd,
        Self::PhaseDeclined,
        Self::MeditationInterview,
        Self::MeditationInterviewKept,
        Self::MeditationRecord,
        Self::MeditationRecordUnasked,
    ];

    /// The name the manifest pins this template under, and the stem of its
    /// file under `diet/dogma/templates/`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::ApiSurface => "API_SURFACE",
            Self::Doctrine => "DOCTRINE",
            Self::DocRead => "DOC_READ",
            Self::TurnBoundary => "TURN_BOUNDARY",
            Self::Evidence => "EVIDENCE",
            Self::Extract => "EXTRACT",
            Self::ExtractMinimal => "EXTRACT_MINIMAL",
            Self::Gotchas => "GOTCHAS",
            Self::Decisions => "DECISIONS",
            Self::Constraints => "CONSTRAINTS",
            Self::Rationale => "RATIONALE",
            Self::OpenNext => "OPEN_NEXT",
            Self::Supersede => "SUPERSEDE",
            Self::AuditQ => "AUDIT_Q",
            Self::AuditQCadence => "AUDIT_Q_CADENCE",
            Self::AuditQHuman => "AUDIT_Q_HUMAN",
            Self::AuditQReconcile => "AUDIT_Q_RECONCILE",
            Self::AuditQCadenceReconcile => "AUDIT_Q_CADENCE_RECONCILE",
            Self::AuditQHumanReconcile => "AUDIT_Q_HUMAN_RECONCILE",
            Self::RefuteQ => "REFUTE_Q",
            Self::AuditGoalNote => "AUDIT_GOAL_NOTE",
            Self::AuditOpenNote => "AUDIT_OPEN_NOTE",
            Self::AddQ => "ADD_Q",
            Self::NativeGenerate => "NATIVE_GENERATE_PROMPT",
            Self::ForkNoteAdvisory => "FORK_NOTE_ADVISORY",
            Self::ForkNoteImperative => "FORK_NOTE_IMPERATIVE",
            Self::PhaseTool => "PHASE_TOOL",
            Self::PhaseToolTo => "PHASE_TOOL_TO",
            Self::PhaseToolReason => "PHASE_TOOL_REASON",
            Self::PhaseProposed => "PHASE_PROPOSED",
            Self::PhaseOperatorProposal => "PHASE_OPERATOR_PROPOSAL",
            Self::StartCwd => "START_CWD",
            Self::PhaseDeclined => "PHASE_DECLINED",
            Self::MeditationInterview => "MEDITATION_INTERVIEW",
            Self::MeditationInterviewKept => "MEDITATION_INTERVIEW_KEPT",
            Self::MeditationRecord => "MEDITATION_RECORD",
            Self::MeditationRecordUnasked => "MEDITATION_RECORD_UNASKED",
        }
    }

    /// The template `name` pins, if there is one.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|template| template.name() == name)
    }

    /// The text, exactly as pinned, holes unfilled.
    #[must_use]
    pub fn text(self) -> &'static str {
        match self {
            Self::ApiSurface => include_str!("../../dogma/templates/API_SURFACE.txt"),
            Self::Doctrine => include_str!("../../dogma/templates/DOCTRINE.txt"),
            Self::DocRead => include_str!("../../dogma/templates/DOC_READ.txt"),
            Self::TurnBoundary => include_str!("../../dogma/templates/TURN_BOUNDARY.txt"),
            Self::Evidence => include_str!("../../dogma/templates/EVIDENCE.txt"),
            Self::Extract => include_str!("../../dogma/templates/EXTRACT.txt"),
            Self::ExtractMinimal => include_str!("../../dogma/templates/EXTRACT_MINIMAL.txt"),
            Self::Gotchas => include_str!("../../dogma/templates/GOTCHAS.txt"),
            Self::Decisions => include_str!("../../dogma/templates/DECISIONS.txt"),
            Self::Constraints => include_str!("../../dogma/templates/CONSTRAINTS.txt"),
            Self::Rationale => include_str!("../../dogma/templates/RATIONALE.txt"),
            Self::OpenNext => include_str!("../../dogma/templates/OPEN_NEXT.txt"),
            Self::Supersede => include_str!("../../dogma/templates/SUPERSEDE.txt"),
            Self::AuditQ => include_str!("../../dogma/templates/AUDIT_Q.txt"),
            Self::AuditQCadence => include_str!("../../dogma/templates/AUDIT_Q_CADENCE.txt"),
            Self::AuditQHuman => include_str!("../../dogma/templates/AUDIT_Q_HUMAN.txt"),
            Self::AuditQReconcile => include_str!("../../dogma/templates/AUDIT_Q_RECONCILE.txt"),
            Self::AuditQCadenceReconcile => {
                include_str!("../../dogma/templates/AUDIT_Q_CADENCE_RECONCILE.txt")
            }
            Self::AuditQHumanReconcile => {
                include_str!("../../dogma/templates/AUDIT_Q_HUMAN_RECONCILE.txt")
            }
            Self::RefuteQ => include_str!("../../dogma/templates/REFUTE_Q.txt"),
            Self::AuditGoalNote => include_str!("../../dogma/templates/AUDIT_GOAL_NOTE.txt"),
            Self::AuditOpenNote => include_str!("../../dogma/templates/AUDIT_OPEN_NOTE.txt"),
            Self::AddQ => include_str!("../../dogma/templates/ADD_Q.txt"),
            Self::NativeGenerate => {
                include_str!("../../dogma/templates/NATIVE_GENERATE_PROMPT.txt")
            }
            Self::ForkNoteAdvisory => include_str!("../../dogma/templates/FORK_NOTE_ADVISORY.txt"),
            Self::ForkNoteImperative => {
                include_str!("../../dogma/templates/FORK_NOTE_IMPERATIVE.txt")
            }
            Self::PhaseTool => include_str!("../../dogma/templates/PHASE_TOOL.txt"),
            Self::PhaseToolTo => include_str!("../../dogma/templates/PHASE_TOOL_TO.txt"),
            Self::PhaseToolReason => include_str!("../../dogma/templates/PHASE_TOOL_REASON.txt"),
            Self::PhaseProposed => include_str!("../../dogma/templates/PHASE_PROPOSED.txt"),
            Self::PhaseOperatorProposal => {
                include_str!("../../dogma/templates/PHASE_OPERATOR_PROPOSAL.txt")
            }
            Self::StartCwd => include_str!("../../dogma/templates/START_CWD.txt"),
            Self::PhaseDeclined => include_str!("../../dogma/templates/PHASE_DECLINED.txt"),
            Self::MeditationInterview => {
                include_str!("../../dogma/templates/MEDITATION_INTERVIEW.txt")
            }
            Self::MeditationInterviewKept => {
                include_str!("../../dogma/templates/MEDITATION_INTERVIEW_KEPT.txt")
            }
            Self::MeditationRecord => include_str!("../../dogma/templates/MEDITATION_RECORD.txt"),
            Self::MeditationRecordUnasked => {
                include_str!("../../dogma/templates/MEDITATION_RECORD_UNASKED.txt")
            }
        }
    }

    /// Where this template's text is sent.
    #[must_use]
    pub fn site(self) -> Site {
        match self {
            Self::NativeGenerate => Site::Compaction,
            Self::ForkNoteAdvisory
            | Self::ForkNoteImperative
            | Self::PhaseTool
            | Self::PhaseToolTo
            | Self::PhaseToolReason
            | Self::PhaseProposed
            | Self::PhaseOperatorProposal
            | Self::StartCwd
            | Self::PhaseDeclined
            | Self::MeditationRecordUnasked => Site::Trunk,
            Self::ApiSurface
            | Self::Doctrine
            | Self::DocRead
            | Self::TurnBoundary
            | Self::Evidence
            | Self::RefuteQ
            | Self::Extract
            | Self::ExtractMinimal
            | Self::Gotchas
            | Self::Decisions
            | Self::Constraints
            | Self::Rationale
            | Self::OpenNext
            | Self::Supersede
            | Self::AuditQ
            | Self::AuditQCadence
            | Self::AuditQHuman
            | Self::AuditQReconcile
            | Self::AuditQCadenceReconcile
            | Self::AuditQHumanReconcile
            | Self::AuditGoalNote
            | Self::AuditOpenNote
            | Self::AddQ
            | Self::MeditationInterview
            | Self::MeditationInterviewKept
            | Self::MeditationRecord => Site::Fork,
        }
    }

    /// The holes this template's text has, in the order they first appear.
    ///
    /// Declared here and held against the text by a test, so that a hole
    /// added to a file fails `cargo test` rather than reaching a caller; and
    /// [`Template::fill`] refuses such a hole on its own, so it does not reach
    /// the wire even when the tests were not run.
    #[must_use]
    pub fn holes(self) -> &'static [Hole] {
        match self {
            Self::ApiSurface => &[Hole::Path, Hole::Depth, Hole::Intent],
            Self::Doctrine | Self::DocRead => &[Hole::Path],
            Self::Evidence => &[Hole::Source, Hole::Size],
            Self::RefuteQ => &[Hole::Source, Hole::Items],
            Self::ExtractMinimal | Self::MeditationRecord => &[Hole::Source],
            Self::Supersede => &[Hole::OldEntry, Hole::NewQuote],
            Self::ForkNoteAdvisory | Self::ForkNoteImperative => &[Hole::Entry],
            Self::PhaseProposed => &[Hole::To],
            Self::PhaseOperatorProposal | Self::PhaseDeclined => &[Hole::From, Hole::To],
            Self::StartCwd => &[Hole::Cwd],
            Self::MeditationInterviewKept => &[Hole::Items],
            Self::AuditQ
            | Self::AuditQCadence
            | Self::AuditQHuman
            | Self::AuditQReconcile
            | Self::AuditQCadenceReconcile
            | Self::AuditQHumanReconcile => &[Hole::Category, Hole::LineCount, Hole::Items],
            Self::TurnBoundary
            | Self::Extract
            | Self::Gotchas
            | Self::Decisions
            | Self::Constraints
            | Self::Rationale
            | Self::OpenNext
            | Self::AuditGoalNote
            | Self::AuditOpenNote
            | Self::AddQ
            | Self::NativeGenerate
            | Self::PhaseTool
            | Self::PhaseToolTo
            | Self::PhaseToolReason
            | Self::MeditationInterview
            | Self::MeditationRecordUnasked => &[],
        }
    }

    /// Whether the operator's `fork` may name this template (#1021): a
    /// holeless fork-site ask, but for the interview a meditation asks,
    /// which is the meditation's alone.
    #[must_use]
    pub fn operator_may_ask(self) -> bool {
        self.site() == Site::Fork
            && self.holes().is_empty()
            && !matches!(
                self,
                Self::MeditationInterview | Self::MeditationInterviewKept
            )
    }

    /// The text with every hole filled.
    ///
    /// One value per hole, every hole filled, no hole the template lacks.
    /// The substitution is a single left-to-right pass over the pinned text,
    /// so a value containing `{path}` stays as written rather than being
    /// filled in turn.
    ///
    /// # Errors
    ///
    /// Returns [`FillError::NotAHole`] for a value whose hole this template
    /// does not have, [`FillError::FilledTwice`] for a hole given two values,
    /// and [`FillError::Unfilled`] for a hole given none.
    pub fn fill(self, values: &[(Hole, &str)]) -> Result<String, FillError> {
        let declared = self.holes();
        let mut seen: Vec<Hole> = Vec::with_capacity(values.len());
        for (hole, _) in values {
            if !declared.contains(hole) {
                return Err(FillError::NotAHole {
                    template: self,
                    hole: *hole,
                });
            }
            if seen.contains(hole) {
                return Err(FillError::FilledTwice {
                    template: self,
                    hole: *hole,
                });
            }
            seen.push(*hole);
        }
        if let Some(hole) = declared.iter().find(|hole| !seen.contains(hole)) {
            return Err(FillError::Unfilled {
                template: self,
                hole: *hole,
            });
        }

        fill_text(self, self.text(), values)
    }
}

/// The single-pass substitution behind [`Template::fill`], over `text`.
///
/// Separate from the method so that the refusal of an undeclared hole can be
/// exercised on a text no pinned template is allowed to have.
fn fill_text(template: Template, text: &str, values: &[(Hole, &str)]) -> Result<String, FillError> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let hole = after
            .find('}')
            .and_then(|close| Hole::from_tag(&after[..close]).map(|hole| (hole, close)));
        if let Some((hole, close)) = hole {
            // A hole in the text the caller was given no value for is a hole
            // the declaration does not know about. Refused here as well as in
            // the holes test, so that a template edited without a run of the
            // tests cannot send its braces out on the wire.
            let Some((_, value)) = values.iter().find(|(it, _)| *it == hole) else {
                return Err(FillError::Unfilled { template, hole });
            };
            out.push_str(value);
            rest = &after[close + 1..];
        } else {
            // A brace that opens no hole is text. The holes test keeps this
            // branch off the pinned templates; it is here so the fill is
            // total rather than a panic on a brace.
            out.push('{');
            rest = after;
        }
    }
    out.push_str(rest);
    Ok(out)
}

impl fmt::Display for Template {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Why a template could not be filled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FillError {
    /// A value was given for a hole the template does not have.
    NotAHole {
        /// The template.
        template: Template,
        /// The hole it does not have.
        hole: Hole,
    },
    /// A hole was given two values.
    FilledTwice {
        /// The template.
        template: Template,
        /// The hole.
        hole: Hole,
    },
    /// A hole was given no value, or the text has a hole the declaration
    /// lacks. Refused rather than sent with the braces in it: an ask with
    /// `{intent}` still in it is an ask nobody wrote.
    Unfilled {
        /// The template.
        template: Template,
        /// The hole.
        hole: Hole,
    },
}

impl fmt::Display for FillError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAHole { template, hole } => {
                write!(f, "{template} has no `{{{}}}` hole", hole.tag())
            }
            Self::FilledTwice { template, hole } => {
                write!(f, "{template}'s `{{{}}}` was filled twice", hole.tag())
            }
            Self::Unfilled { template, hole } => {
                write!(f, "{template}'s `{{{}}}` was left unfilled", hole.tag())
            }
        }
    }
}

impl Error for FillError {}

/// The digest the manifest pins a template by: FNV-1a, 64-bit, as sixteen
/// lowercase hex digits.
///
/// Dependency-free and stable across builds, which `std`'s default hasher is
/// not. The same function the research archive's manifest used, so a line
/// here and a line there pin the same bytes by the same number.
#[must_use]
pub fn digest(text: &str) -> String {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut hash = OFFSET;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(PRIME);
    }
    format!("{hash:016x}")
}

/// The operating points' text does not match the digest it is pinned by.
///
/// The text and the digest are edited together, under a version bump; a
/// mismatch is that edit half-done, or a dogma edit that carried no bump. A
/// value rather than a panic, so that the consumer which would have parsed
/// the text is the one that decides what a run without its dogma does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinDrift {
    /// The digest the text was pinned by.
    pub pinned: &'static str,
    /// The digest the text has.
    pub found: String,
}

impl fmt::Display for PinDrift {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { pinned, found } = self;
        write!(
            f,
            "the operating points' text does not match its pinned digest: \
             pinned {pinned}, found {found}"
        )
    }
}

impl Error for PinDrift {}

/// The operating points, as TOML text, once the digest has vouched for them.
///
/// The only reader of the pinned text. The digest is computed and held
/// against [`OPERATING_POINTS_DIGEST`] before the text is returned, so there
/// is no path on which a consumer holds text the pin has not checked: a
/// digest beside a text that anything can read around it is a comment, not
/// an interface. The consumer that parses the text names its reader; it is
/// handed out as text because this crate has no TOML reader beyond the
/// regimen subset, and the operating points use tables and floats that
/// subset does not admit.
///
/// # Errors
///
/// Returns [`PinDrift`] when the text's digest is not the pinned one: the
/// operating points were edited without their version bump, or the digest
/// was, and either way the dogma this crate carries is not the dogma it
/// declares.
pub fn operating_points() -> Result<&'static str, PinDrift> {
    let found = digest(OPERATING_POINTS_TEXT);
    if found == OPERATING_POINTS_DIGEST {
        Ok(OPERATING_POINTS_TEXT)
    } else {
        Err(PinDrift {
            pinned: OPERATING_POINTS_DIGEST,
            found,
        })
    }
}

/// Where the page's list of pinned fork asks is checked in (#1021).
pub const FORK_ASKS_BINDINGS: &str = "dogma/fork-asks.ts";

/// The pinned fork asks the operator's `fork` may name (#1021), as the
/// page's TypeScript: each template [`Template::operator_may_ask`] admits,
/// by name, with the text it sends, in declaration order -- what
/// `session::operator_firing` admits, generated so the page's picker cannot
/// drift from it.
#[must_use]
pub fn fork_asks_typescript() -> String {
    use std::fmt::Write as _;
    let mut out = String::from(
        "// GENERATED by diet's `dogma::fork_asks_typescript` (#1021): do not edit by hand.\n\
         // Regenerate: cargo test -p discipline-diet --lib dogma::tests::write_the_fork_asks -- --ignored\n\n\
         /** A pinned fork ask the operator's `fork` may name: its template's name, and the text it sends. */\n\
         export interface ForkAsk {\n  readonly name: string;\n  readonly text: string;\n}\n\n\
         /** Every holeless fork-site template, in the dogma's order. */\n\
         export const FORK_ASKS: readonly ForkAsk[] = [\n",
    );
    for template in Template::ALL {
        if !template.operator_may_ask() {
            continue;
        }
        let Ok(text) = template.fill(&[]) else {
            continue;
        };
        let _ = writeln!(
            out,
            "  {{ name: {}, text: {} }},",
            serde_json::to_string(template.name()).unwrap_or_default(),
            serde_json::to_string(&text).unwrap_or_default()
        );
    }
    out.push_str("];\n");
    out
}

#[cfg(test)]
mod tests {
    use super::{
        FORK_LOCAL_SENTENCE, FillError, Hole, MANIFEST, MANIFEST_DIGEST, OPERATING_POINTS_DIGEST,
        PinDrift, Site, Template, digest, fill_text, operating_points,
    };
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    fn manifest() -> Vec<(String, String, usize)> {
        MANIFEST
            .lines()
            .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
            // The self-capture sets' lines, held by `capture`'s own test.
            .filter(|line| !line.starts_with("self-capture/"))
            // The fork ask sets' lines, held by `asks`' own test.
            .filter(|line| !line.starts_with("fork-asks/"))
            // The tools-route audit sets' lines, held by `audits`' own test.
            .filter(|line| !line.starts_with("audit-tools/"))
            // The refutation tool's line, held by `refutation`'s own test.
            .filter(|line| !line.starts_with("refutation/"))
            // The record tools' lines, held by `record`'s own test.
            .filter(|line| !line.starts_with("record/"))
            // The compaction prompt's line, held by `compaction`'s own test.
            .filter(|line| !line.starts_with("compaction/"))
            .map(|line| {
                let mut fields = line.split('\t');
                let name = fields.next().expect("a manifest line starts with a name");
                let hash = fields.next().expect("a manifest line carries a digest");
                let bytes = fields
                    .next()
                    .expect("a manifest line ends with a length")
                    .parse()
                    .expect("the length is a number");
                (name.to_owned(), hash.to_owned(), bytes)
            })
            .collect()
    }

    /// Every `{tag}` in `text`, in order, as the hole it names.
    fn holes_in(text: &str) -> Vec<Hole> {
        let mut found = Vec::new();
        let mut rest = text;
        while let Some(open) = rest.find('{') {
            let after = &rest[open + 1..];
            let close = after
                .find('}')
                .unwrap_or_else(|| panic!("an unclosed brace in a template: {after:?}"));
            let tag = &after[..close];
            let hole = Hole::from_tag(tag)
                .unwrap_or_else(|| panic!("`{{{tag}}}` names no hole this crate knows"));
            if !found.contains(&hole) {
                found.push(hole);
            }
            rest = &after[close + 1..];
        }
        found
    }

    // The byte guard. A single changed byte in any template fails here, with
    // the remedy in the message.
    #[test]
    fn every_template_matches_the_manifest_and_nothing_else_does() {
        let pinned = manifest();
        assert_eq!(
            pinned.len(),
            Template::ALL.len(),
            "the manifest pins {} templates but Template::ALL has {}: a template was \
             added or removed without updating both",
            pinned.len(),
            Template::ALL.len()
        );
        // Both directions, as sets: the length check alone let a manifest
        // drop one template's line and duplicate another's, leaving the first
        // template's bytes pinned by nothing.
        let pinned_names: BTreeSet<&str> =
            pinned.iter().map(|(name, _, _)| name.as_str()).collect();
        let declared: BTreeSet<&str> = Template::ALL
            .iter()
            .map(|template| template.name())
            .collect();
        assert_eq!(
            pinned_names, declared,
            "the manifest and Template::ALL do not name the same templates"
        );
        for (name, hash, bytes) in &pinned {
            let template = Template::from_name(name).unwrap_or_else(|| {
                panic!("the manifest pins {name}, and no Template has that name")
            });
            let text = template.text();
            assert_eq!(
                (digest(text), text.len()),
                (hash.clone(), *bytes),
                "\n\ndiet/dogma/templates/{name}.txt has changed.\n\
                 This is the dogma. Changing it changes what every future fire asks the \
                 model, and makes results before and after non-comparable.\n\
                 If the edit was deliberate: bump dogma::VERSION, regenerate \
                 diet/dogma/MANIFEST.tsv, and say why in the commit message.\n\
                 If it was not: `git checkout diet/dogma/templates/{name}.txt`.\n"
            );
        }
    }

    // A file on disk that no variant embeds is dogma nobody can ask; a
    // variant whose file is missing does not compile, so only one direction
    // needs a test.
    #[test]
    fn every_template_file_on_disk_is_a_variant() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("dogma/templates");
        let mut on_disk = BTreeSet::new();
        for entry in std::fs::read_dir(&dir).expect("the templates directory exists") {
            let path = entry.expect("a readable entry").path();
            assert_eq!(
                path.extension().and_then(|ext| ext.to_str()),
                Some("txt"),
                "{} is not a template file",
                path.display()
            );
            let stem = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .expect("a UTF-8 file stem")
                .to_owned();
            on_disk.insert(stem);
        }
        let declared: BTreeSet<String> = Template::ALL
            .iter()
            .map(|template| template.name().to_owned())
            .collect();
        assert_eq!(
            on_disk, declared,
            "the templates on disk and Template::ALL disagree"
        );
    }

    #[test]
    fn names_round_trip_and_are_distinct() {
        let mut seen = BTreeSet::new();
        for template in Template::ALL {
            assert_eq!(Template::from_name(template.name()), Some(*template));
            assert!(seen.insert(template.name()), "{template} shares its name");
        }
        assert_eq!(Template::from_name("NOT_A_TEMPLATE"), None);
    }

    #[test]
    fn hole_tags_round_trip_and_are_distinct() {
        let mut seen = BTreeSet::new();
        for hole in Hole::ALL {
            assert_eq!(Hole::from_tag(hole.tag()), Some(*hole));
            assert!(seen.insert(hole.tag()), "{hole:?} shares its tag");
        }
        assert_eq!(Hole::from_tag("nope"), None);
    }

    // The declaration and the text agree, both ways: a hole in the text that
    // is not declared would go out as braces; a declared hole not in the text
    // would make fill demand a value nothing consumes.
    #[test]
    fn declared_holes_are_exactly_the_holes_in_the_text() {
        for template in Template::ALL {
            assert_eq!(
                holes_in(template.text()),
                template.holes().to_vec(),
                "{template}'s declared holes disagree with its text"
            );
        }
    }

    // Model-facing text says "the user", never "the operator": the
    // maintainer's rule. A template's name is not model-facing; its text is.
    #[test]
    fn no_template_says_the_operator() {
        for template in Template::ALL {
            assert!(
                !template.text().to_lowercase().contains("operator"),
                "{} says \"operator\" to the model: {}",
                template.name(),
                template.text()
            );
        }
    }

    // The interview a meditation asks before it rebuilds the context, word
    // for word: with no row kept yet, and over the rows kept.
    #[test]
    fn the_meditation_interview_asks_in_these_words() {
        const OPENS: &str = "Pause before your next step. No tool can run in this reply: answer \
                             in text, from what you have already read.\n";
        const ROW: &str = "Write at most five new rows, the ones your later work depends on most \
                           first. A row is three lines:\n\
                           found = what you found or decided, in one sentence, with the exact \
                           names and values\n\
                           see = the command that shows it again, or none if no command shows it\n\
                           then = what you mean to do about it, in a few words\n";
        const PLAN: &str = "Then write PLAN on a line of its own and, under it, your plan for \
                            the work as it stands now where it is not yet in a file: the \
                            decisions you have made, with the values you chose where there are \
                            values, and then the next steps in order. At most twelve lines, one \
                            decision or one step a line.\n";
        const KEPT: &str =
            "1. found = the port is 8080\n   see = cat server.toml\n   then = use it";
        assert_eq!(
            Template::MeditationInterview
                .fill(&[])
                .expect("nothing to fill"),
            format!(
                "{OPENS}First: is there anything you have found out or decided that so far \
                 stands only in your own thinking: not in a file, not in a reply to me? \
                 {ROW}If there is nothing new, write NONE.\n{PLAN}"
            )
        );
        assert_eq!(
            Template::MeditationInterviewKept
                .fill(&[(Hole::Items, KEPT)])
                .expect("its rows given"),
            format!(
                "{OPENS}These are the lines you have kept so far:\n{KEPT}\nFirst: is there \
                 anything you have found out or decided since those lines that so far stands \
                 only in your own thinking: not in a file, not in a reply to me, and not in \
                 those lines? {ROW}If there is nothing new, write NONE. If one of the kept \
                 lines is no longer true or no longer needed, write: drop N\n{PLAN}"
            )
        );
    }

    // The record step a meditation asks before it rebuilds the context, word
    // for word, the record in its place; and what a call to the record tools
    // is shown where no step asked for it.
    #[test]
    fn the_meditation_record_asks_in_these_words() {
        assert_eq!(
            Template::MeditationRecord
                .fill(&[(Hole::Source, "THE RECORD")])
                .expect("its record given"),
            "Pause before your next step. The conversation above is about to be replaced by \
             the record below, and you will go on from that record alone. No tool can run in \
             this pause except revise_record and confirm_record.\n\n\
             <record>\nTHE RECORD\n</record>\n\n\
             If you have found out or decided anything that your later work depends on and that \
             the record does not hold, add it with revise_record, which also drops lines that no \
             longer hold and writes your plan. Then call confirm_record. If nothing is missing, \
             call confirm_record at once."
        );
        assert_eq!(
            Template::MeditationRecordUnasked
                .fill(&[])
                .expect("nothing to fill"),
            "revise_record and confirm_record work only in a pause that asks for them. Nothing \
             was changed."
        );
        // Neither is an ask the operator's `fork` may name.
        assert!(!Template::MeditationRecord.operator_may_ask());
        assert!(!Template::MeditationRecordUnasked.operator_may_ask());
    }

    #[test]
    fn every_hole_is_used_by_some_template() {
        let used: BTreeSet<Hole> = Template::ALL
            .iter()
            .flat_map(|template| template.holes().iter().copied())
            .collect();
        for hole in Hole::ALL {
            assert!(used.contains(hole), "{hole:?} is a hole no template has");
        }
    }

    // A regenerated manifest is a changed dogma, and the change has to be
    // written down at the version site.
    #[test]
    fn the_version_was_declared_against_this_manifest() {
        assert_eq!(
            digest(MANIFEST),
            MANIFEST_DIGEST,
            "diet/dogma/MANIFEST.tsv changed and dogma::VERSION / MANIFEST_DIGEST did not: \
             a dogma version bump edits both, in one commit, with the reason"
        );
    }

    // Through the accessor, which is the pin check: a drift is the Err this
    // test refuses to unwrap, with both digests in it.
    #[test]
    fn the_operating_points_are_pinned() {
        let text = operating_points().expect(
            "the operating points' file changed and dogma::VERSION / \
             OPERATING_POINTS_DIGEST did not: a dogma version bump edits both, the file \
             and the digest, in one commit, with the reason",
        );
        // Every model table carries a sampler and a gate, and every listed
        // no-think operation is one of the three the program runs. Read
        // line by line, so it assumes the arrays stay on one line, which the
        // pinned file's do; the digest is the guard, this is the description.
        let mut models = 0;
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('[') && !line.contains('.') {
                models += 1;
            }
            if let Some(rest) = line.strip_prefix("nothink_ops") {
                for op in rest.split(['[', ']', ',', '"', '=', ' ']) {
                    let op = op.trim();
                    assert!(
                        op.is_empty() || ["extraction", "judgment", "audit"].contains(&op),
                        "`{op}` is not an operation this program runs"
                    );
                }
            }
        }
        assert_eq!(models, 4, "four model families are pinned");
        for table in ["sampler", "gate"] {
            assert_eq!(
                text.matches(&format!(".{table}]")).count(),
                4,
                "every model table carries a `{table}` table"
            );
        }
    }

    /// Every `.rs` file under `dir`, recursively, in a stable order.
    fn rust_sources(dir: &Path, into: &mut Vec<PathBuf>) {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
            .unwrap_or_else(|err| panic!("{}: {err}", dir.display()))
            .map(|entry| entry.expect("a readable entry").path())
            .collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                rust_sources(&path, into);
            } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
                into.push(path);
            }
        }
    }

    // The ruling's condition on text-with-a-digest: it is an interface only
    // while nothing reads the text around the check. The compiler holds that
    // for the constant's name outside this module, since the constant is
    // private; it holds nothing for the file the constant embeds, which a
    // second `include_str!` or a read from disk opens anywhere. So this scan
    // holds both names, the constant's and the file's, over the crate's two
    // source roots, `diet/src` and `diet/tests`: the constant may appear at
    // its declaration and inside the accessor, the file's name at the
    // declaration alone. The file's needle is its hyphenated stem, which no
    // Rust identifier can carry, so every hit is a string, a path or prose,
    // with or without the extension. Both needles are assembled at run time
    // so that this test's own source is not the reader it finds; a name
    // assembled the same way elsewhere is out of the scan's reach, which is
    // its limit.
    #[test]
    fn the_operating_points_have_one_reader() {
        let constant = format!("{}{}", "OPERATING_POINTS", "_TEXT");
        // The needle is the dogma's FILE, path and extension included, not the
        // bare phrase. It was the bare phrase, and the phrase is not the
        // subject: this guard is about the TEXT being embedded once and handed
        // out only after the digest check, and `diet/formats/operating_points/`
        // is a grammar directory that embeds none of it. Under the old needle
        // a `#[grammar]` attribute pointing at that directory failed a gate
        // about digest-checked dogma, and so would a comment mentioning the
        // format by name. Same class of coverage, same acknowledged limit -- a
        // path assembled from pieces still evades both -- and it no longer
        // fires on something it is not about.
        let file = format!("dogma/{}-{}.toml", "operating", "points");
        let declaration = format!("const {constant}:");
        let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let this = Path::new("dogma/mod.rs");
        let mut declarations = 0;
        let mut scanned_this = false;
        for root in ["src", "tests"] {
            let dir = crate_dir.join(root);
            let mut sources = Vec::new();
            rust_sources(&dir, &mut sources);
            assert!(!sources.is_empty(), "no Rust source under diet/{root}");
            for path in &sources {
                let relative = path.strip_prefix(&dir).expect("a path under its root");
                let shown = format!("diet/{root}/{}", relative.display());
                let source =
                    std::fs::read_to_string(path).unwrap_or_else(|err| panic!("{shown}: {err}"));
                let lines: Vec<&str> = source.lines().collect();
                if root != "src" || relative != this {
                    if let Some(index) = lines
                        .iter()
                        .position(|line| line.contains(&constant) || line.contains(&file))
                    {
                        panic!(
                            "{shown}:{}: reads the operating points' text, or names its file; \
                             every reader goes through dogma::operating_points(), which \
                             checks the digest first",
                            index + 1
                        );
                    }
                    continue;
                }
                scanned_this = true;
                // The accessor's span: its header line through the first
                // later line that is exactly a closing brace, which rustfmt
                // keeps at column zero for a top-level fn.
                let start = lines
                    .iter()
                    .position(|line| line.contains("pub fn operating_points("))
                    .expect("the accessor is declared in this file");
                let end = (start + 1..lines.len())
                    .find(|&index| lines[index] == "}")
                    .expect("the accessor closes");
                for (index, line) in lines.iter().enumerate() {
                    if line.trim_start().starts_with(&declaration) {
                        declarations += 1;
                        continue;
                    }
                    assert!(
                        !line.contains(&file),
                        "{shown}:{}: names the operating points' file away from its \
                         declaration; the text is embedded once and read through \
                         operating_points(), which checks the digest first",
                        index + 1
                    );
                    assert!(
                        !line.contains(&constant) || (start..=end).contains(&index),
                        "{shown}:{}: a second reader of the operating points' text; every \
                         reader goes through operating_points(), which checks the digest \
                         first",
                        index + 1
                    );
                }
            }
        }
        assert!(scanned_this, "dogma/mod.rs was not among the files scanned");
        assert_eq!(
            declarations, 1,
            "the operating points' text is declared once"
        );
    }

    // A drift's message carries the remedy's two halves: the number the
    // version was declared against, and the number the text has now.
    #[test]
    fn a_pin_drift_names_both_digests() {
        let drift = PinDrift {
            pinned: OPERATING_POINTS_DIGEST,
            found: digest(""),
        };
        let shown = drift.to_string();
        assert!(
            shown.contains("does not match its pinned digest"),
            "{shown}"
        );
        assert!(shown.contains(OPERATING_POINTS_DIGEST), "{shown}");
        assert!(shown.contains("cbf29ce484222325"), "{shown}");
    }

    // The lane-scoped-sentence rule, as a check. The sentence is a claim that
    // the main session continues in parallel, which the compaction path
    // cannot make.
    #[test]
    fn no_compaction_template_carries_the_fork_local_sentence() {
        let carriers: Vec<Template> = Template::ALL
            .iter()
            .copied()
            .filter(|template| template.text().contains(FORK_LOCAL_SENTENCE))
            .collect();
        assert_eq!(
            carriers,
            vec![Template::ApiSurface, Template::Doctrine, Template::DocRead],
            "the fork-local sentence moved"
        );
        for template in Template::ALL {
            if template.site() == Site::Compaction {
                assert!(
                    !template.text().contains(FORK_LOCAL_SENTENCE),
                    "{template} is sent on the compaction path and claims the main \
                     session continues in parallel"
                );
            }
        }
    }

    #[test]
    fn every_site_is_used_and_named_distinctly() {
        let used: BTreeSet<Site> = Template::ALL.iter().map(|t| t.site()).collect();
        for site in Site::ALL {
            assert!(used.contains(site), "{site} is a site no template uses");
        }
        // And the other direction: a site a template names is in ALL, or the
        // loop above never examines it.
        for template in Template::ALL {
            assert!(
                Site::ALL.contains(&template.site()),
                "{template} is sent to {}, which Site::ALL does not list",
                template.site()
            );
        }
        let names: BTreeSet<&str> = Site::ALL.iter().map(|site| site.name()).collect();
        assert_eq!(names.len(), Site::ALL.len());
        for site in Site::ALL {
            assert_eq!(Site::from_name(site.name()), Some(*site));
        }
        assert_eq!(Site::from_name("meditation"), None);
    }

    #[test]
    fn fill_substitutes_every_hole_once() {
        let filled = Template::ApiSurface
            .fill(&[
                (Hole::Path, "src/lib.rs"),
                (Hole::Depth, "whole file"),
                (Hole::Intent, "read the exports"),
            ])
            .expect("every hole given");
        assert!(filled.starts_with(
            "Pause. You just read src/lib.rs (whole file). Before it you said: 'read the exports'."
        ));
        assert!(!filled.contains('{'), "a brace survived the fill: {filled}");
    }

    #[test]
    fn fill_of_a_template_with_no_holes_is_its_text() {
        assert_eq!(
            Template::TurnBoundary.fill(&[]).expect("nothing to fill"),
            Template::TurnBoundary.text()
        );
    }

    // A value is text, not a template. The prior harness chained one
    // `replace` per hole, so a value carrying `{intent}` was filled by the
    // next replace in the chain.
    #[test]
    fn a_value_containing_a_hole_shape_is_not_filled_in_turn() {
        // Each value carries the OTHER hole's tag, so a chained replace in
        // either order fills one of them a second time; only a single pass
        // leaves both as written.
        let filled = Template::Supersede
            .fill(&[
                (Hole::OldEntry, "see {new_quote}"),
                (Hole::NewQuote, "see {old_entry}"),
            ])
            .expect("every hole given");
        assert!(filled.contains("RECORDED: see {new_quote}\n"));
        assert!(filled.contains("LATEST: \"see {old_entry}\"\n"));
        assert_eq!(filled.matches("{new_quote}").count(), 1);
        assert_eq!(filled.matches("{old_entry}").count(), 1);
    }

    // The wire-side half of the holes rule: a hole the text has and the
    // declaration lacks is refused by fill itself, not only by the test.
    #[test]
    fn fill_refuses_a_hole_the_text_has_but_the_declaration_lacks() {
        // No pinned template has this shape (the holes test forbids it), so
        // the scan is driven on a text of the test's own.
        let result = fill_text(
            Template::Doctrine,
            "read {path} at {depth}",
            &[(Hole::Path, "a")],
        );
        assert_eq!(
            result,
            Err(FillError::Unfilled {
                template: Template::Doctrine,
                hole: Hole::Depth
            })
        );
        assert_eq!(
            fill_text(
                Template::Doctrine,
                "read {path} {not_a_hole}",
                &[(Hole::Path, "a")]
            ),
            Ok("read a {not_a_hole}".to_owned())
        );
    }

    #[test]
    fn fill_refuses_a_hole_left_unfilled() {
        assert_eq!(
            Template::ApiSurface.fill(&[(Hole::Path, "a"), (Hole::Depth, "b")]),
            Err(FillError::Unfilled {
                template: Template::ApiSurface,
                hole: Hole::Intent
            })
        );
    }

    #[test]
    fn fill_refuses_a_hole_the_template_lacks() {
        assert_eq!(
            Template::Doctrine.fill(&[(Hole::Path, "a"), (Hole::Size, "12")]),
            Err(FillError::NotAHole {
                template: Template::Doctrine,
                hole: Hole::Size
            })
        );
        assert_eq!(
            Template::NativeGenerate.fill(&[(Hole::Path, "a")]),
            Err(FillError::NotAHole {
                template: Template::NativeGenerate,
                hole: Hole::Path
            })
        );
    }

    #[test]
    fn fill_refuses_a_hole_filled_twice() {
        assert_eq!(
            Template::Doctrine.fill(&[(Hole::Path, "a"), (Hole::Path, "b")]),
            Err(FillError::FilledTwice {
                template: Template::Doctrine,
                hole: Hole::Path
            })
        );
    }

    #[test]
    fn fill_errors_name_the_template_and_the_hole() {
        let err = Template::Evidence
            .fill(&[(Hole::Source, "notes")])
            .expect_err("size unfilled");
        assert_eq!(err.to_string(), "EVIDENCE's `{size}` was left unfilled");
    }

    #[test]
    fn the_digest_is_fnv1a_64() {
        // The published test vectors for FNV-1a 64.
        assert_eq!(digest(""), "cbf29ce484222325");
        assert_eq!(digest("a"), "af63dc4c8601ec8c");
        assert_eq!(digest("foobar"), "85944171f73967e8");
    }

    /// #1021: the page's pinned fork asks are what this dogma generates.
    #[test]
    fn the_checked_in_fork_asks_are_current() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(super::FORK_ASKS_BINDINGS);
        let checked_in = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{} could not be read: {e}", super::FORK_ASKS_BINDINGS));
        assert!(
            checked_in == super::fork_asks_typescript(),
            "{} is stale against the dogma; regenerate it: cargo test -p discipline-diet --lib \
             dogma::tests::write_the_fork_asks -- --ignored",
            super::FORK_ASKS_BINDINGS
        );
        for name in [
            "GOTCHAS",
            "DECISIONS",
            "CONSTRAINTS",
            "OPEN_NEXT",
            "RATIONALE",
        ] {
            assert!(checked_in.contains(&format!("name: \"{name}\"")), "{name}");
        }
    }

    /// Writes the page's pinned fork asks. Ignored: a test run never writes the tree.
    #[test]
    #[ignore = "writes dogma/fork-asks.ts; run it to regenerate the page's pinned fork asks"]
    fn write_the_fork_asks() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(super::FORK_ASKS_BINDINGS);
        std::fs::write(path, super::fork_asks_typescript()).expect("the fork asks are written");
    }
}
