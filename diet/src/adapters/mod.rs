//! Reading a foreign harness's session log into this crate's record types.
//!
//! The reference harness is not meant to replace the one you already use. The
//! adoption path is the opposite: point the library at your own harness and
//! see what the discipline would have captured from yesterday's work. That
//! needs adapters, and #28 is where they live.
//!
//! # What an adapter owes, and what it must never do
//!
//! A foreign log is not the record's subset and never will be. The record
//! admits no `null`, no exponents and eleven event kinds; a real Claude Code
//! session log carries `null` in its `parentUuid` and **nine** top-level row
//! kinds, seven of which this schema has no word for. So the interesting
//! question is not what an adapter maps. It is what it does with the rest.
//!
//! The answer this module enforces is a [`Census`], and it counts in four
//! independent registers because a row can be lost in four different ways:
//!
//! * **kind** -- every row is MAPPED or UNMAPPED, with nowhere else to go;
//! * **content** -- a block inside a mapped row with no schema home is
//!   [`Census::dropped`];
//! * **silence** -- a row whose kind was mapped and which produced no event
//!   anyway is [`Census::no_event`];
//! * **assumption** -- a value the record demands and the log never carried
//!   is [`Census::assumed`].
//!
//! The third and fourth registers are here because the first two were not
//! enough, and the way that was found is the point. A fresh-instance review
//! measured this adapter against the log it was written from: an assistant
//! row that made a tool call and said nothing had no text, so it emitted no
//! response, so its `output_tokens` went nowhere -- **three assistant rows in
//! four, and four fifths of every token the model generated**, under a census
//! that read as a clean success. Both halves of "mapped" and "dropped" were
//! true and the total was a lie. A census with a bucket missing is worse than
//! no census, because it is believed.
//!
//! (Proportions, not counts. The absolute figures from that log live in one
//! stamped block in [`claude_code`] and nowhere else -- the log grows, it is
//! not in the tree, and a number repeated in six comments is six claims
//! nothing checks.)
//!
//! # An unknown KIND is news; a missing FIELD is drift
//!
//! These are different failures and they get different answers, which is the
//! whole of [`Drift`]:
//!
//! * A row whose kind the adapter does not know is **counted and carried on
//!   from**. A harness that grew a new row type has not broken anything; the
//!   census says how much went uninterpreted and the operator decides whether
//!   that matters.
//! * A row whose kind the adapter DOES map, missing a field the mapping
//!   reads, is **a refusal**. That is the shape of a renamed field, and the
//!   one thing worse than not reading it is reading the wrong one. An adapter
//!   that shrugged here would map `message` to nothing and emit a turn that
//!   says the operator said nothing at all.
//!
//! So the adapter declares the fields it reads, and reads only the fields it
//! declares.
//!
//! # Lossy by declaration
//!
//! An adapted log is a VIEW of a foreign session, not a transcript of one.
//! The census is the measure of the difference and is meant to be read, not
//! filed away.
//!
//! Where the record wants a number and the harness never said, the field is
//! absent rather than zero, because a zero is a measurement. Where the record
//! gives no way to be absent -- `Turn::prefill_tokens` is a `Count` and not
//! an `Option<Count>` -- the zero goes in and is counted in
//! [`Census::assumed`], which is the only honest handling available without
//! a change to `diet/formats/`, a directory this seat does not own. An
//! assumption that is counted is a known gap; the same assumption uncounted
//! is the fabrication this module exists to refuse.

pub mod claude_code;

use std::collections::BTreeMap;

use crate::formats::record::{Availability, Event, Record, Regime, Source};

/// What a foreign log became, and what it cost to get there.
#[derive(Debug, Clone, PartialEq)]
pub struct Adapted {
    /// The events the log could be read as, in the order they occurred.
    pub events: Vec<Event>,
    /// What was seen, what was mapped, and what was not.
    pub census: Census,
}

impl Adapted {
    /// File this reading under `regime`, and say where it came from.
    ///
    /// The one place an adapted log becomes a record the schema will parse.
    /// `Start` is required first and this crate's `Source::Adapted` names the
    /// adapter, the log's own digest, and whether that log can be read again.
    /// `source_available` is declared by the caller, never guessed here: this
    /// function has no way to know whether the log it was handed lives in a
    /// repository somewhere, so it does not try. `diet replay` takes it as a
    /// required flag for exactly this reason -- see its own module docs.
    ///
    /// No `Event::Summary` is appended. A record needs one only if it claims
    /// a verdict about itself, and a replay reaches none: it reads a log or
    /// refuses it, the same reason [`crate`]'s CLI-wide exit codes never let
    /// `diet replay` return `1`.
    #[must_use]
    pub fn into_record(
        self,
        regime: Regime,
        source_digest: String,
        source_available: Availability,
    ) -> Record {
        let mut events = Vec::with_capacity(self.events.len() + 1);
        events.push(Event::Start {
            regime: Box::new(regime),
            source: Source::Adapted {
                adapter: self.census.adapter.clone(),
                source_digest,
                source_available,
            },
            regimen_sha256: None,
            fork_delivery: None,
            tool_output: None,
            levers: None,
            phase: None,
            // #583: version 1 spells the boundary `seam`; nothing here writes one.
            version: None,
            run: None,
            rehearsing_as: None,
            carried_from: None,
            resumed_from: None,
        });
        events.extend(self.events);
        Record { events }
    }
}

/// Which foreign kinds an adapter saw, and which it could type.
///
/// The census is the adapter's answer to "what did you not tell me". It is
/// counted from the rows themselves rather than declared, so a kind that
/// appears once in a million-row log appears here once.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Census {
    /// The adapter that produced it.
    pub adapter: String,
    /// Foreign kind -> rows of that kind this adapter mapped.
    pub mapped: BTreeMap<String, u64>,
    /// Foreign kind -> rows of that kind this adapter had no word for.
    pub unmapped: BTreeMap<String, u64>,
    /// Content INSIDE a mapped row that the schema has no home for, by a
    /// qualified name such as `assistant/thinking`.
    ///
    /// Rows and content are counted separately on purpose. A row-level census
    /// alone would call an assistant row "mapped" and say nothing about the
    /// reasoning block inside it that went nowhere -- and in this repository's
    /// first real log that is five hundred and fifty-two blocks of the
    /// model's own thinking. Mapped is not the same as lossless, and a census
    /// that conflated them would be the reassuring kind.
    pub dropped: BTreeMap<String, u64>,
    /// Tool calls whose name this adapter rewrote into the vocabulary the
    /// capture lanes read, as `foreign -> native`.
    ///
    /// Declared in the census because a translation is an interpretation.
    /// A reader who disagrees with one can see it was made; a silent rename
    /// is a claim about a foreign contract with nothing standing behind it.
    pub translated: BTreeMap<String, u64>,
    /// Rows this adapter mapped that produced no event anyway, by reason.
    ///
    /// **`mapped` is a count of kinds understood, not of rows carried**, and
    /// the difference is where this adapter lost four fifths of the session's
    /// output tokens before a review measured it. A `user` row that carries
    /// only tool output legitimately produces no event of its own -- its
    /// content joins the call it answers -- and that is a different fact from
    /// a row that produced nothing because the mapping had a hole in it. Both
    /// are here, each under its own reason, so the two can be told apart by
    /// reading rather than by trusting.
    pub no_event: BTreeMap<String, u64>,
    /// Values the record demanded that the log did not carry, by what was
    /// assumed.
    ///
    /// The record has required fields with no way to spell "the harness did
    /// not say". Where one is reached, the assumption is made once and
    /// counted here rather than made silently. A reader who finds a session
    /// whose prefill totals look wrong can see how many of its turns had no
    /// prefill to read.
    pub assumed: BTreeMap<String, u64>,
    /// Rows this adapter mapped whose OWN content the record's value space
    /// could not hold, downgraded to [`Event::Unknown`] rather than refusing
    /// the whole log, keyed by what would not fit.
    ///
    /// Ruled on #76's known defect 4: distinct from [`Census::dropped`],
    /// which is content with no schema HOME (a `thinking` block, still
    /// perfectly representable if there were somewhere to put it). This is
    /// content that has a home -- a tool call's arguments, a token count --
    /// and still could not be spelled there: a `null` argument, a number
    /// past what [`crate::formats::record::Count`] holds. Both are counted
    /// so the two can be told apart by reading rather than by trusting.
    pub unrepresentable: BTreeMap<String, u64>,
    /// The models the log names as having answered, by the rows that name
    /// each (#501). One session may mix several.
    pub models: BTreeMap<String, u64>,
    /// Answering rows that name no model, by why (#501): `synthetic`, the
    /// harness's placeholder for a message no model wrote, or `no model
    /// named`, a log from before the harness recorded one.
    pub unattributed: BTreeMap<String, u64>,
    /// The harness's delegated runs, joined from their own transcripts as
    /// side lanes (#708): joined by kind (`joined/agent`, `joined/workflow
    /// agent`) and by their metadata's type (`type/<agentType>`), their
    /// `rows` and `turns`, and what did not join -- `spawning calls with no
    /// transcript`, `transcripts naming no call`, `journals not replayed`.
    pub sidechains: BTreeMap<String, u64>,
    /// Rows dropped as repeats of a row already read under the same row id
    /// (#500), by what the repeat rewrote: `exact`, `envelope-rewritten`
    /// (the session's bookkeeping -- `slug`, `promptId`, `cwd`,
    /// `gitBranch`), `side-copy-rewritten` (the harness's copy of what the
    /// model saw -- `toolUseResult`, `message.usage`,
    /// `attachment.displayPath`, #736), or `parent-rewritten` (its
    /// `parentUuid`, which moves it in the tree, counted first). Not counted in [`Census::rows`]: a repeat is not a row
    /// of the session, it is the session written down twice.
    pub repeated: BTreeMap<String, u64>,
}

impl Census {
    /// Every row the log held, mapped or not.
    #[must_use]
    pub fn rows(&self) -> u64 {
        self.mapped_rows() + self.unmapped_rows()
    }

    /// Rows whose KIND this adapter had a mapping for.
    ///
    /// Not "rows turned into events", which is what this used to claim and
    /// what a reader judging coverage will assume unless told otherwise.
    /// Subtract [`Census::silent_rows`] for that number.
    #[must_use]
    pub fn mapped_rows(&self) -> u64 {
        self.mapped.values().sum()
    }

    /// Mapped rows that produced no event.
    #[must_use]
    pub fn silent_rows(&self) -> u64 {
        self.no_event.values().sum()
    }

    /// Values assumed because the record required them and the log had none.
    #[must_use]
    pub fn assumptions(&self) -> u64 {
        self.assumed.values().sum()
    }

    /// Rows this adapter had no word for.
    #[must_use]
    pub fn unmapped_rows(&self) -> u64 {
        self.unmapped.values().sum()
    }

    /// Count one row of `kind` as mapped.
    pub fn mapped_one(&mut self, kind: &str) {
        *self.mapped.entry(kind.to_owned()).or_default() += 1;
    }

    /// Count one row of `kind` as having no mapping.
    pub fn unmapped_one(&mut self, kind: &str) {
        *self.unmapped.entry(kind.to_owned()).or_default() += 1;
    }

    /// Count one tool call whose name was translated into the lanes' vocabulary.
    pub fn translated_one(&mut self, foreign: &str, native: &str) {
        *self
            .translated
            .entry(format!("{foreign} -> {native}"))
            .or_default() += 1;
    }

    /// Count one piece of content inside a mapped row that has no schema home.
    pub fn dropped_one(&mut self, what: &str) {
        *self.dropped.entry(what.to_owned()).or_default() += 1;
    }

    /// Count one mapped row that produced no event, and say why.
    pub fn no_event_one(&mut self, why: &str) {
        *self.no_event.entry(why.to_owned()).or_default() += 1;
    }

    /// Count one value the record demanded that the log did not carry.
    pub fn assumed_one(&mut self, what: &str) {
        *self.assumed.entry(what.to_owned()).or_default() += 1;
    }

    /// Count one row downgraded to [`Event::Unknown`] because its own
    /// content did not fit the record's value space.
    pub fn unrepresentable_one(&mut self, what: &str) {
        *self.unrepresentable.entry(what.to_owned()).or_default() += 1;
    }

    /// Count one answering row naming `model` (#501).
    pub fn model_one(&mut self, model: &str) {
        *self.models.entry(model.to_owned()).or_default() += 1;
    }

    /// Add `count` to the sidechain register's `what` (#708).
    pub fn sidechains_add(&mut self, what: &str, count: u64) {
        if count > 0 {
            *self.sidechains.entry(what.to_owned()).or_default() += count;
        }
    }

    /// Count one answering row naming no model, and say why (#501).
    pub fn unattributed_one(&mut self, why: &str) {
        *self.unattributed.entry(why.to_owned()).or_default() += 1;
    }

    /// Count one row dropped as a repeat, by what it rewrote (#500).
    pub fn repeated_one(&mut self, what: &str) {
        *self.repeated.entry(what.to_owned()).or_default() += 1;
    }

    /// Rows dropped as repeats (#500).
    #[must_use]
    pub fn repeated_rows(&self) -> u64 {
        self.repeated.values().sum()
    }

    /// Rows downgraded to [`Event::Unknown`] for content that did not fit.
    #[must_use]
    pub fn unrepresentable_rows(&self) -> u64 {
        self.unrepresentable.values().sum()
    }

    /// Content inside mapped rows that went nowhere.
    #[must_use]
    pub fn dropped_content(&self) -> u64 {
        self.dropped.values().sum()
    }

    /// The census as one line of the record's JSON subset.
    ///
    /// Rendered here rather than through `serde_json` because this is output
    /// the gym reads back: no `null`, no exponents, keys in sorted order. The
    /// same discipline the record itself is held to.
    #[must_use]
    pub fn render(&self) -> String {
        let mut out = String::from("{\"adapter\":");
        push_string(&mut out, &self.adapter);
        out.push_str(",\"assumed\":");
        push_counts(&mut out, &self.assumed);
        out.push_str(",\"assumptions\":");
        out.push_str(&self.assumptions().to_string());
        out.push_str(",\"dropped\":");
        push_counts(&mut out, &self.dropped);
        out.push_str(",\"dropped_content\":");
        out.push_str(&self.dropped_content().to_string());
        out.push_str(",\"mapped\":");
        push_counts(&mut out, &self.mapped);
        out.push_str(",\"mapped_rows\":");
        out.push_str(&self.mapped_rows().to_string());
        out.push_str(",\"models\":");
        push_counts(&mut out, &self.models);
        out.push_str(",\"no_event\":");
        push_counts(&mut out, &self.no_event);
        out.push_str(",\"repeated\":");
        push_counts(&mut out, &self.repeated);
        out.push_str(",\"repeated_rows\":");
        out.push_str(&self.repeated_rows().to_string());
        out.push_str(",\"rows\":");
        out.push_str(&self.rows().to_string());
        out.push_str(",\"translated\":");
        push_counts(&mut out, &self.translated);
        out.push_str(",\"unattributed\":");
        push_counts(&mut out, &self.unattributed);
        out.push_str(",\"sidechains\":");
        push_counts(&mut out, &self.sidechains);
        out.push_str(",\"silent_rows\":");
        out.push_str(&self.silent_rows().to_string());
        out.push_str(",\"unmapped\":");
        push_counts(&mut out, &self.unmapped);
        out.push_str(",\"unmapped_rows\":");
        out.push_str(&self.unmapped_rows().to_string());
        out.push_str(",\"unrepresentable\":");
        push_counts(&mut out, &self.unrepresentable);
        out.push_str(",\"unrepresentable_rows\":");
        out.push_str(&self.unrepresentable_rows().to_string());
        out.push('}');
        out
    }
}

/// A JSON object of `kind -> count`, keys sorted because the map is.
fn push_counts(out: &mut String, counts: &BTreeMap<String, u64>) {
    out.push('{');
    for (at, (kind, count)) in counts.iter().enumerate() {
        if at > 0 {
            out.push(',');
        }
        push_string(out, kind);
        out.push(':');
        out.push_str(&count.to_string());
    }
    out.push('}');
}

/// One JSON string, escaped the way the record's own writer escapes.
fn push_string(out: &mut String, text: &str) {
    use std::fmt::Write as _;
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Why an adapter refused a log rather than reading it wrong.
///
/// Every variant names the row it happened at, one-based, because the first
/// question of a refusal is always "where".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Drift {
    /// A line is not the JSON the adapter's format is made of.
    NotJson {
        /// One-based row number.
        at_row: usize,
        /// What the reader said.
        why: String,
    },
    /// A line is JSON but not an object, so it has no kind to dispatch on.
    NotAnObject {
        /// One-based row number.
        at_row: usize,
    },
    /// A row carries no kind at all, so nothing can be said about it --
    /// counted as unmapped would be a lie, since there is no kind to count.
    NoKind {
        /// One-based row number.
        at_row: usize,
    },
    /// A row of a kind this adapter maps is missing a field the mapping
    /// reads. **This is the renamed-field case**, and refusing is the point:
    /// the alternative is an event built from whatever was there instead.
    MissingField {
        /// One-based row number.
        at_row: usize,
        /// The foreign kind whose mapping wanted it.
        kind: String,
        /// The field, by the path the mapping reads.
        field: String,
    },
    /// A row repeats the id of one already read, and its content differs
    /// (#500): two different rows under one id, and nothing says which is
    /// the session's.
    RepeatDiffers {
        /// One-based row number of the repeat.
        at_row: usize,
        /// One-based row number of the row it repeats.
        first_row: usize,
        /// The content field that differs.
        field: String,
    },
    /// A value the record's value space cannot hold, in a field the mapping
    /// carries across. The record admits no `null` and no exponents.
    Unrepresentable {
        /// One-based row number.
        at_row: usize,
        /// The field that held it.
        field: String,
        /// Why it will not fit.
        why: String,
    },
}

impl std::fmt::Display for Drift {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotJson { at_row, why } => {
                write!(f, "row {at_row} is not JSON: {why}")
            }
            Self::NotAnObject { at_row } => {
                write!(
                    f,
                    "row {at_row} is JSON but not an object, so it names no kind"
                )
            }
            Self::NoKind { at_row } => {
                write!(
                    f,
                    "row {at_row} carries no kind, so nothing can be counted for it"
                )
            }
            Self::MissingField {
                at_row,
                kind,
                field,
            } => write!(
                f,
                "row {at_row} is of kind `{kind}`, which this adapter maps, and it has no \
                 `{field}`. \
                 The format has moved: refusing rather than reading a different field into \
                 the one this mapping wanted."
            ),
            Self::RepeatDiffers {
                at_row,
                first_row,
                field,
            } => write!(
                f,
                "row {at_row} repeats the id of row {first_row} and its `{field}` differs: two \
                 different rows under one id"
            ),
            Self::Unrepresentable { at_row, field, why } => write!(
                f,
                "row {at_row}: `{field}` holds {why}, which the record's value space cannot spell"
            ),
        }
    }
}

impl std::error::Error for Drift {}

/// Reading one harness's session log into this crate's events.
pub trait Adapter {
    /// The name the census and the command line know it by.
    fn name(&self) -> &'static str;

    /// The foreign kinds this adapter maps, for the coverage test to read.
    ///
    /// Declared rather than derived so that a mapping quietly deleted is a
    /// difference between this list and what the census reports, rather than
    /// a silence nobody notices.
    fn maps(&self) -> &'static [&'static str];

    /// Read `log` into events and a census.
    ///
    /// # Errors
    ///
    /// [`Drift`] where the log is not the format this adapter reads, or where
    /// a row it maps is missing a field the mapping needs.
    /// Read `log`, filing every request against the declared `substrate`.
    ///
    /// The substrate is NOT read out of the log -- a foreign harness records
    /// what answered only by accident: Claude Code names a model per
    /// response (carried on each response, #501) and nothing about how it
    /// was served. It is the id the operator declared in the regimen, passed in here so
    /// that the rows name a substrate somebody stated rather than one this
    /// adapter guessed. Required since #68 item 3: a row that may omit it is a
    /// row whose substrate was decided somewhere else.
    fn adapt(&self, log: &str, substrate: &str) -> Result<Adapted, Drift>;
}

#[cfg(test)]
mod tests {

    /// The substrate id these tests file rows against.
    ///
    /// Any declared id would do: what is being tested is that the row names
    /// the one it was GIVEN, never one read out of the log.
    const A_SUBSTRATE: &str = "claude-code";

    use super::{Adapter, Census, Drift, claude_code::ClaudeCode};

    #[test]
    fn a_census_counts_every_row_once_and_into_exactly_one_bucket() {
        // Asserted against a LOG, not against the census's own arithmetic.
        // This test used to read `rows() == mapped_rows() + unmapped_rows()`,
        // which is how `rows()` is defined: it could not fail for any input
        // ever, and a fresh-instance review said so. The invariant worth
        // holding is that each row of the file reaches exactly one bucket,
        // and only walking a file can show that.
        let log = [
            r#"{"type":"user","message":{"role":"user","content":"go"}}"#,
            r#"{"type":"mode","mode":"default"}"#,
            "",
            r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"ok"}],"usage":{"output_tokens":1}}}"#,
            r#"{"type":"mode","mode":"plan"}"#,
            r#"{"type":"a-kind-nobody-has-seen"}"#,
            "   ",
        ]
        .join("\n");
        let lines = log.lines().filter(|line| !line.trim().is_empty()).count() as u64;

        let census = ClaudeCode
            .adapt(&log, A_SUBSTRATE)
            .expect("it adapts")
            .census;
        assert_eq!(
            census.rows(),
            lines,
            "every non-blank line of the file is a row of the census"
        );
        assert_eq!(census.mapped_rows(), 2, "the two kinds it has a word for");
        assert_eq!(census.unmapped_rows(), 3, "and the three it does not");
        assert_eq!(
            census.mapped.values().sum::<u64>() + census.unmapped.values().sum::<u64>(),
            lines,
            "counted once each: a row in both buckets or in neither would \
             leave these unequal"
        );

        // And a blank line is not a row. `rows` is not `wc -l`, which is the
        // kind of thing a reader assumes unless a test says otherwise.
        assert_eq!(
            census.rows(),
            5,
            "the two blank lines are not rows of anything"
        );
    }

    #[test]
    fn a_census_renders_as_one_line_of_the_records_own_subset() {
        let mut census = Census {
            adapter: "claude-code".to_owned(),
            ..Census::default()
        };
        census.mapped_one("assistant");
        census.unmapped_one("mode");
        census.no_event_one("user/carried no text of its own");
        census.assumed_one("turn.prefill_tokens = 0");
        census.unrepresentable_one("assistant: content[].tool_use.input (an exponent)");
        census.model_one("a-model");
        census.unattributed_one("synthetic");
        census.sidechains_add("joined/agent", 1);
        census.repeated_one("exact");

        // Every register renders, keys sorted, and the byte string is written
        // out rather than recomputed: a test that built the expectation the
        // same way the code does would pass on any ordering at all, and the
        // ordering is the property the gym depends on.
        let rendered = census.render();
        assert_eq!(
            rendered,
            "{\"adapter\":\"claude-code\",\
             \"assumed\":{\"turn.prefill_tokens = 0\":1},\"assumptions\":1,\
             \"dropped\":{},\"dropped_content\":0,\
             \"mapped\":{\"assistant\":1},\"mapped_rows\":1,\
             \"models\":{\"a-model\":1},\
             \"no_event\":{\"user/carried no text of its own\":1},\
             \"repeated\":{\"exact\":1},\"repeated_rows\":1,\
             \"rows\":2,\"translated\":{},\"unattributed\":{\"synthetic\":1},\
             \"sidechains\":{\"joined/agent\":1},\"silent_rows\":1,\
             \"unmapped\":{\"mode\":1},\"unmapped_rows\":1,\
             \"unrepresentable\":{\"assistant: content[].tool_use.input (an exponent)\":1},\
             \"unrepresentable_rows\":1}"
        );
        // The census is read back by the gym, so it is held to the record's
        // own rules rather than to whatever a JSON writer happens to emit.
        assert!(
            !rendered.contains("null"),
            "the record's subset has no null"
        );
        assert!(!rendered.contains('\n'), "one line");
    }

    #[test]
    fn a_control_character_in_a_kind_is_escaped_rather_than_written_raw() {
        let mut census = Census::default();
        census.unmapped_one("a\u{1}b");
        assert!(
            census.render().contains("\"a\\u0001b\""),
            "a raw control character would make the census unparseable: {}",
            census.render()
        );
    }

    #[test]
    fn every_drift_says_which_row_it_happened_at() {
        let drifts = [
            Drift::NotJson {
                at_row: 1,
                why: "x".to_owned(),
            },
            Drift::NotAnObject { at_row: 2 },
            Drift::NoKind { at_row: 3 },
            Drift::MissingField {
                at_row: 4,
                kind: "user".to_owned(),
                field: "message".to_owned(),
            },
            Drift::Unrepresentable {
                at_row: 5,
                field: "f".to_owned(),
                why: "null".to_owned(),
            },
        ];
        for (at, drift) in drifts.iter().enumerate() {
            let said = drift.to_string();
            let row = at + 1;
            assert!(
                said.contains(&format!("row {row}")),
                "the first question of a refusal is where: {said}"
            );
        }
    }

    #[test]
    /// Named for what it checks, which is less than it used to claim.
    ///
    /// It was `the_adapter_declares_the_kinds_it_maps`, and the seeded fault
    /// `adapters.the-declared-kinds-disagree-with-the-mapped-ones` -- which
    /// cuts `MAPS` down to one kind -- walked straight past it: `!is_empty()`
    /// is true of one element. The kinds themselves are pinned in
    /// `claude_code::tests::the_two_foreign_vocabularies_have_one_definition_each`,
    /// where the vocabulary lives. This is the trait's contract only.
    fn an_adapter_declares_a_name_and_at_least_one_kind() {
        let adapter = ClaudeCode;
        assert!(
            !adapter.maps().is_empty(),
            "an adapter that maps nothing is not an adapter"
        );
        assert_eq!(adapter.name(), "claude-code");
    }
}
