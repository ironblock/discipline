//! What working memory keeps of a meditation's record step: rows and a plan.
//!
//! A rebuilt context carries what working memory holds, and what the model
//! had found out or decided only in its own thinking is in neither. So,
//! under `meditation_interview`, a meditation first shows the model the
//! record the rebuilt context will carry, and the model changes it through
//! `revise_record`: each call's arguments read ([`Revision::read`]) and
//! folded into the step's change ([`NetChange::fold`]), which is applied to
//! working memory as it stands when the step settles
//! ([`NetChange::settled`]).
//!
//! * **A row** is three lines -- what was found or decided, the command
//!   that shows it again, what is meant to be done about it -- kept as one
//!   entry, as written. At most [`MAX_ROWS`] are live; past that the oldest
//!   retires. A `drop` of `N` retires the row numbered `N`. A row written
//!   again while it is live stays one row; written again after it was
//!   retired, it is kept again.
//! * **The plan** is one entry, and a plan written later replaces it, in an
//!   earlier plan's words too, but for one its round does not take: in the
//!   words of another live entry, or in place of a plan the operator
//!   wrote.
//!
//! The render writes them after the working set ([`section`]), the rows
//! numbered as a `drop` names them, and a rebuilt context opens with one
//! sentence saying whose record it is ([`standing`]).
//!
//! The bounds are those of the prototype this reproduces, a recorder that
//! made the same carry for another harness: twelve rows, and the lengths
//! below.

use std::fmt::Write as _;

use crate::meditation::render::Marks;
use crate::object::{
    Applied, Entry, EntryId, EntryState, ObjectError, Patch, Provenance, WorkingObject,
};

// Rows and the plan are told from every other entry by the prefix of the id
// they were first written under, and by nothing else: an entry has no kind
// of its own to say it by. Accepted for now (the maintainer's ruling,
// 2026-12-15). An entry another lane writes under one of these prefixes
// would be read as a row or a plan. An entry that supersedes one -- an
// audit's `UPDATE`, the operator's edit -- is told by the id at the end of
// its supersede links ([`first_written`]), so it stays a row or the plan.

/// What a row's entry id starts with: `row-<n>`, `n` one more than the
/// highest number a row's id in working memory holds, live or not, padded
/// so that the ids' order is the order the rows were written in. Numbered
/// from working memory and not from the fork, whose `seq` starts again in
/// a session carried from another.
pub const ROW_PREFIX: &str = "row-";

/// What the plan's entry id starts with: `plan-<n>`, numbered as a row's
/// is.
pub const PLAN_PREFIX: &str = "plan-";

/// The most rows live at once: past it the oldest retires.
pub const MAX_ROWS: usize = 12;

/// The most lines a plan may hold, counted as sent, at each newline,
/// whether it came as a list or as one string: a call whose plan holds more
/// is refused whole, told how many it holds.
pub const MAX_PLAN_LINES: usize = 12;

/// The most rounds a meditation's record step sends.
pub const MAX_ROUNDS: usize = 4;

/// The most characters a row keeps of what was found.
pub const FOUND_CHARS: usize = 900;

/// The most characters a row keeps of its `see`, and of its `then`.
pub const FIELD_CHARS: usize = 300;

/// The most characters the plan keeps.
pub const PLAN_CHARS: usize = 2400;

/// What a round is told of a plan longer than [`PLAN_CHARS`]: that its
/// entry holds it cut.
pub const PLAN_CUT: &str = "cut to its first 2,400 characters";

/// The most characters of a kept line's `found` a round is shown where it
/// names the line by its words ([`the_line`]).
const QUOTED_CHARS: usize = 60;

/// What the render says before the rows.
pub const ROWS_SENTENCE: &str = "Your own lines, kept at pauses, newest last:";

/// What the render says before the plan.
pub const PLAN_SENTENCE: &str = "Your plan as you last wrote it:";

/// The id `entry` of `object` was first written under: the one at the end
/// of the supersede links that lead back from it, its own when it
/// supersedes nothing.
fn first_written<'a>(object: &'a WorkingObject, entry: &'a Entry) -> &'a EntryId {
    let mut at = entry;
    // A dump read back could link round; nothing walks a link twice.
    let mut seen = vec![&entry.id];
    while let Some(older) = at
        .supersedes
        .as_ref()
        .and_then(|id| object.entry(id))
        .filter(|older| !seen.contains(&&older.id))
    {
        seen.push(&older.id);
        at = older;
    }
    &at.id
}

/// The live entry of `object` that stands for the entry `id` names: that
/// entry while it is live; once it was superseded, the entry that
/// superseded it, followed to the live one; none once it, or the entry that
/// took its place, stopped being live another way.
fn standing_entry<'a>(object: &'a WorkingObject, id: &EntryId) -> Option<&'a Entry> {
    let mut at = object.entry(id)?;
    // A dump read back could link round; nothing walks a link twice.
    let mut seen = vec![at.id.clone()];
    loop {
        match &at.state {
            EntryState::Live => return Some(at),
            EntryState::Voided { by } => {
                let next = object.entry(by).filter(|next| !seen.contains(&next.id))?;
                seen.push(next.id.clone());
                at = next;
            }
            _ => return None,
        }
    }
}

/// Whether `entry` of `object` is a row: written as one, or superseding
/// one.
#[must_use]
pub fn is_row(object: &WorkingObject, entry: &Entry) -> bool {
    first_written(object, entry)
        .as_str()
        .starts_with(ROW_PREFIX)
}

/// Whether `entry` of `object` is a plan: written as one, or superseding
/// one.
#[must_use]
pub fn is_plan(object: &WorkingObject, entry: &Entry) -> bool {
    first_written(object, entry)
        .as_str()
        .starts_with(PLAN_PREFIX)
}

/// The live rows of `object`, oldest first: in the order of the ids they
/// were first written under.
pub fn rows(object: &WorkingObject) -> impl Iterator<Item = &Entry> {
    let mut rows: Vec<(&EntryId, &Entry)> = object
        .live()
        .map(|entry| (first_written(object, entry), entry))
        .filter(|(first, _)| first.as_str().starts_with(ROW_PREFIX))
        .collect();
    rows.sort_by_key(|(first, _)| *first);
    rows.into_iter().map(|(_, entry)| entry)
}

/// The live plan of `object`, when it holds one.
#[must_use]
pub fn plan(object: &WorkingObject) -> Option<&Entry> {
    object.live().filter(|entry| is_plan(object, entry)).last()
}

/// The live rows of `object` as the record a meditation's step shows them
/// and the render writes them: each under its number, from 1, oldest
/// first, the number a drop names; each row in `marks` carrying its marker
/// after its text, as a working-set line does (#150).
fn numbered_marked(object: &WorkingObject, marks: &Marks) -> String {
    let mut out = String::new();
    for (n, row) in (1..).zip(rows(object)) {
        for (at, line) in row.content.split('\n').enumerate() {
            if !out.is_empty() {
                out.push('\n');
            }
            let _ = if at == 0 {
                write!(out, "{n}. {line}")
            } else {
                write!(out, "   {line}")
            };
        }
        out.push_str(marks.get(&row.id).map_or("", String::as_str));
    }
    out
}

/// `revise_record`'s arguments, read: the lines it keeps, the numbers it
/// drops and the plan it writes, each part empty when left out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Revision {
    /// The new lines it keeps, in order.
    pub keep: Vec<Finding>,
    /// The numbers of the kept lines it drops, in order.
    pub drop: Vec<i64>,
    /// The plan, in place of the plan shown: the list's items, or the one
    /// string it came as, each as written.
    pub plan: Vec<String>,
    /// Whether the plan came as one string and not a list: kept whole, as
    /// written.
    pub plan_as_text: bool,
}

/// One line `revise_record` keeps: what was found or decided, the command
/// that shows it again, and what is meant to be done about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// What was found or decided. Never empty.
    pub found: String,
    /// The command that shows it again, when the line says one.
    pub see: Option<String>,
    /// What is meant to be done about it, when the line says.
    pub then: Option<String>,
    /// The line as the call wrote it, as JSON.
    pub written: String,
}

impl Revision {
    /// `arguments`, a call's JSON text, read with `serde_json`: an object
    /// whose `keep` is a list of objects each with text under `found` (and
    /// under `see` and `then` when it says them), whose `drop` is a list of
    /// whole numbers and whose `plan` is a list of text, each part
    /// optional. A plan given as one string is kept whole, as written. A
    /// plan's lines are counted as sent, at each newline, whether it came
    /// as a list or as one string: at most [`MAX_PLAN_LINES`]. A key it does
    /// not name is passed over.
    ///
    /// # Errors
    ///
    /// Why the arguments are not what the tool takes, in the words the
    /// model is shown.
    pub fn read(arguments: &str) -> Result<Self, String> {
        use serde_json::Value;
        let Ok(Value::Object(given)) = serde_json::from_str::<Value>(arguments) else {
            return Err("its arguments are not a JSON object".to_owned());
        };
        let list = |key: &str| match given.get(key) {
            None | Some(Value::Null) => Ok(Vec::new()),
            Some(Value::Array(items)) => Ok(items.clone()),
            Some(_) => Err(format!("its `{key}` is not a list")),
        };
        let keep = list("keep")?
            .into_iter()
            .enumerate()
            .map(|(at, line)| {
                let text = |key: &str| line.get(key).and_then(Value::as_str).map(str::to_owned);
                let found = text("found")
                    .filter(|found| !found.trim().is_empty())
                    .ok_or_else(|| format!("line {} of its `keep` has no `found`", at + 1))?;
                Ok(Finding {
                    found,
                    see: text("see"),
                    then: text("then"),
                    written: line.to_string(),
                })
            })
            .collect::<Result<Vec<Finding>, String>>()?;
        let drop = list("drop")?
            .iter()
            .map(|number| {
                number.as_i64().ok_or_else(|| {
                    "its `drop` holds something that is not a whole number".to_owned()
                })
            })
            .collect::<Result<Vec<i64>, String>>()?;
        let (plan, plan_as_text) = match given.get("plan") {
            Some(Value::String(text)) => (vec![text.clone()], true),
            _ => (
                list("plan")?
                    .iter()
                    .map(|line| {
                        line.as_str()
                            .map(str::to_owned)
                            .ok_or_else(|| "its `plan` holds a line that is not text".to_owned())
                    })
                    .collect::<Result<Vec<String>, String>>()?,
                false,
            ),
        };
        // Counted as sent, at each newline. The text is kept as written,
        // and the step cuts it to [`PLAN_CHARS`] ([`NetChange::fold`]).
        let lines = plan.join("\n").trim().lines().count();
        if lines > MAX_PLAN_LINES {
            return Err(format!(
                "its `plan` holds {lines} lines, and a plan holds at most {MAX_PLAN_LINES}"
            ));
        }
        Ok(Self {
            keep,
            drop,
            plan,
            plan_as_text,
        })
    }
}

/// A record step's change to working memory: the parts its rounds took,
/// net of one another -- a line kept and then dropped is never written, a
/// plan written again replaces the step's earlier one -- kept until the
/// step settles, and then applied to working memory as it stands
/// ([`NetChange::settled`]), part by part. Each round decides its parts
/// against working memory as it stands then, the parts the step took
/// before applied ([`NetChange::fold`]): a part its round does not take
/// changes nothing, and is never written.
///
/// Its lines are numbered as the step numbers them, from 1: the rows the
/// record showed, then the lines its rounds took, in order. Each call is
/// named by its place among the step's calls, from 0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetChange {
    /// The step's lines, in number order.
    lines: Vec<StepLine>,
    /// The drops its rounds took, each by the index of its line and its
    /// call, in the order taken: a line once.
    drops: Vec<(usize, usize)>,
    /// The plan the step last wrote and its round took: one in the words
    /// working memory holds too, which writes nothing unless another hand
    /// changes the plan.
    plan: Option<Planned>,
    /// Each part its rounds did not take, in order, and why.
    dismissed: Vec<NotTaken>,
    /// Those of them that would change an entry the operator wrote (#150),
    /// by their place in `dismissed`, and the change each asked: offered to
    /// the operator as the step settles.
    offered: Vec<(usize, Offered)>,
    /// The calls that asked for something, and whose round took none of
    /// it.
    took_none: Vec<usize>,
    /// The lines the last call kept or said again, by index, in the order
    /// it wrote them: as the step settles, the bound counts their rows as
    /// newer than every other, as that call's fold did.
    newest: Vec<usize>,
}

/// One of a record step's lines.
#[derive(Debug, Clone, PartialEq, Eq)]
struct StepLine {
    /// What it is.
    is: LineIs,
    /// How it left the record during the step, when it did.
    left: Option<Left>,
}

/// What a record step's line is.
#[derive(Debug, Clone, PartialEq, Eq)]
enum LineIs {
    /// A row the record showed, by the id the record showed it under.
    Shown(EntryId),
    /// A line a round took: its row's text and the line as written.
    Kept {
        /// The row's text ([`lines_of`]).
        content: String,
        /// The line as the call wrote it.
        written: String,
        /// The call that kept it.
        call: usize,
    },
}

/// How a record step's line left the record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Left {
    /// A drop took it off.
    Dropped,
    /// The bound took it off, after the call named.
    Bounded(usize),
}

/// The plan a record step last wrote, and its round took.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Planned {
    /// As its entry holds it: cut to [`PLAN_CHARS`].
    content: String,
    /// As the call wrote it.
    written: String,
    /// The call that wrote it.
    call: usize,
}

/// What a part its round did not take asked of an entry the operator wrote
/// (#150): offered to the operator as the step settles.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Offered {
    /// A drop of the line at this index.
    Drop(usize),
    /// The plan, as its entry would hold it.
    Plan(String),
}

/// What one `revise_record` call did to a record step's change, as the
/// step tells the model ([`NetChange::fold`]): the parts its round took.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Told {
    /// The lines it dropped, by number.
    pub dropped: Vec<i64>,
    /// The lines it kept, by the numbers the step gave them.
    pub kept: Vec<i64>,
    /// Whether the plan stands as it wrote it.
    pub planned: bool,
    /// Whether that plan is cut to [`PLAN_CHARS`], as its entry holds it.
    pub plan_cut: bool,
    /// Each field of the lines it kept that the line's row holds cut
    /// ([`lines_of`]).
    pub cut: Vec<Cut>,
    /// The lines the bound took off the record after it, by number,
    /// oldest first.
    pub left: Vec<i64>,
}

/// A field of a line a round kept, cut to its bound as the line's row
/// holds it ([`lines_of`]), as the round is told it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cut {
    /// The line, by the number the step gave it.
    pub line: i64,
    /// The field, by its name in the tool: `found`, `see` or `then`.
    pub field: &'static str,
    /// The characters the row keeps of it.
    pub most: usize,
}

/// A part of a `revise_record` call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clause {
    /// A drop of the line numbered so.
    Drop(i64),
    /// A line kept, by the number the step gave it: none for a line its
    /// round did not take, which the step gave no number.
    Keep(Option<i64>),
    /// The plan.
    Plan,
    /// A line the bound took off the record after the call, by number.
    Left(i64),
}

/// A part of a record step's call that is not taken, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotTaken {
    /// The call it is a part of.
    pub call: usize,
    /// Which part.
    pub clause: Clause,
    /// The part as the call wrote it: `drop <n>`, a kept line as JSON, the
    /// plan's text; for a line the bound took off, what the round was told.
    pub written: String,
    /// Why, in the words the model is shown.
    pub why: String,
    /// Why in working memory's own words, where it would not take the
    /// part: for the log, beside `why`.
    pub error: Option<String>,
    /// The change offered to the operator (#150), where the part would
    /// change an entry the operator wrote: made as the step settles,
    /// against working memory as it stands then. None for a line the bound
    /// took off that the operator edited after that round, which stays on
    /// the record and is not offered.
    pub guarded: Option<Patch>,
}

/// A patch a record step's change makes as it settles
/// ([`NetChange::settled`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    /// The patch.
    pub patch: Patch,
    /// The call whose part made it, or whose fold's bound took its line off
    /// the record; none for a row the bound took off as the step settled,
    /// which no round was told of: the step's own.
    pub call: Option<usize>,
    /// What the log says of it, where the bound made it: on its call's
    /// `capture` line, that its line left the record, which holds twelve
    /// lines; for the step's own, on its `patch` line, why the row went.
    pub said: Option<String>,
}

/// A part of a record step's call that its round took and that writes
/// nothing as the step settles, though it is not refused: what it asked
/// holds already. What the log says of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Noted {
    /// The call it is a part of.
    pub call: usize,
    /// What the log says of it.
    pub said: String,
}

/// A record step's change, applied to working memory as it stood when the
/// step settled ([`NetChange::settled`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settled {
    /// The patches, in the order they apply, as one turn.
    pub patches: Vec<Made>,
    /// Each part not taken: those their rounds did not take, in order, then
    /// those the step refused as it settled, since another hand changed
    /// working memory under them after their round.
    pub not_taken: Vec<NotTaken>,
    /// Each part that writes nothing and is not refused, in order: a drop
    /// whose line was off the record already, a line the bound took off
    /// that another hand took off before, a line kept whose words a live
    /// row holds.
    pub noted: Vec<Noted>,
}

/// Why a drop names nothing: no line has its number.
fn no_such_line(number: i64) -> String {
    format!("there is no line {number}")
}

/// Why a drop names nothing: its line left the record.
fn line_gone(number: i64) -> String {
    format!("line {number} is no longer on the record")
}

/// Why a drop is not taken: its line is the operator's (#150).
fn users_line(number: i64) -> String {
    format!("line {number} is the user's, and only the user changes it")
}

/// Why a plan is not taken: the plan is the operator's (#150).
const USERS_PLAN: &str = "the plan is the user's, and only the user changes it";

/// Why the bound took a row off the record: what the log says of it.
const LEFT_THE_RECORD: &str = "left the record, which holds twelve lines";

/// What the log says of `line`, a line by its number, when the bound took
/// it off the record.
fn left_the_record(line: &str) -> String {
    format!("{line} {LEFT_THE_RECORD}")
}

/// Why a line the bound took off the record stays on it: the operator
/// edited it after the round that was told it left (#150).
fn stayed(number: i64) -> String {
    format!("line {number} stayed on the record because the user edited it")
}

/// A line a call kept, named by its words, as the model is shown it where
/// the step gave the line no number: its `found`, cut to
/// [`QUOTED_CHARS`] characters, `…` where it was cut.
fn the_line(found: &str) -> String {
    let quoted = if found.chars().count() > QUOTED_CHARS {
        format!("{}…", cut(found, QUOTED_CHARS))
    } else {
        found.to_owned()
    };
    format!("the line “{quoted}”")
}

/// A part of a call, named as the model is shown it: a line by its number,
/// the plan as the plan.
fn named(clause: Clause) -> String {
    match clause {
        Clause::Drop(number) | Clause::Keep(Some(number)) | Clause::Left(number) => {
            format!("line {number}")
        }
        Clause::Keep(None) => "the line".to_owned(),
        Clause::Plan => "the plan".to_owned(),
    }
}

/// Whether two texts say the same, whatever the spacing.
fn same_words(one: &str, other: &str) -> bool {
    one.split_whitespace().eq(other.split_whitespace())
}

/// The provenance of a record step's patch: the interview lane's, in turn
/// `turn` and fork `fork`, the patch at `index` among the step's.
fn provenance_at((turn, fork, index): (u32, u64, u32)) -> Provenance {
    Provenance {
        turn,
        lane: crate::formats::log::Lane::Interview.tag().to_owned(),
        fork: Some(format!("f/{fork}")),
        tangent: None,
        index,
    }
}

/// How a line a call kept stands against the record its round sees after
/// the call's drops ([`NetChange::fold_rest`]).
#[derive(Debug, Clone, Copy)]
enum Keeping {
    /// It says what the line at this index says: that line, said again.
    Again(usize),
    /// The step's next line, unless working memory would not take it: the
    /// call's n-th such line.
    New(usize),
    /// It says what the call's n-th line that may be new says: that line,
    /// said again, where it is taken.
    Same(usize),
}

/// What a round does with its call's plan ([`NetChange::fold_rest`]).
#[derive(Debug, Clone)]
enum Planning {
    /// It is the plan as it stands: nothing to write.
    Holds,
    /// The plan is the operator's: not taken, and offered to the operator.
    Users,
    /// Working memory would not take it: why, in plain words and in its
    /// own.
    Not(String, String),
    /// The step's plan.
    Taken,
}

/// The lines the bound takes off `record` -- the lines on the record
/// after a call's drops, then its new lines, each by index with whether it
/// is the operator's -- to make room for the call's `new` lines and no
/// more, with more than [`MAX_ROWS`] on it: the oldest, the lines `newest`,
/// those the call keeps or says again, last, and the operator's passed
/// over ([`NetChange::fold`]).
fn bound_of(record: &[(usize, bool)], newest: &[usize], new: usize) -> Vec<usize> {
    let past = record.len().saturating_sub(MAX_ROWS).min(new);
    record
        .iter()
        .filter(|(at, _)| !newest.contains(at))
        .chain(
            newest
                .iter()
                .filter_map(|at| record.iter().find(|(line, _)| line == at)),
        )
        .filter(|(_, users)| !users)
        .take(past)
        .map(|(at, _)| *at)
        .collect()
}

/// What one pass of a call's fold decides ([`NetChange::fold_rest`]).
struct Pass {
    /// The lines the bound takes off, by index.
    bounded: Vec<usize>,
    /// The lines the call keeps or says again, by index, in the order it
    /// wrote them.
    newest: Vec<usize>,
    /// What the round does with the plan, where the call wrote one.
    planning: Option<Planning>,
    /// For each line the call kept, why working memory would not take it,
    /// in plain words and in its own; none where it would, or where the
    /// line is said again.
    unkept: Vec<Option<(String, String)>>,
}

impl NetChange {
    /// A record step's change before any call: nothing, over the rows its
    /// record numbered, by entry id in that order.
    #[must_use]
    pub fn over(shown: &[String]) -> Self {
        Self {
            lines: shown
                .iter()
                .filter_map(|id| EntryId::new(id).ok())
                .map(|id| StepLine {
                    is: LineIs::Shown(id),
                    left: None,
                })
                .collect(),
            drops: Vec::new(),
            plan: None,
            dismissed: Vec::new(),
            offered: Vec::new(),
            took_none: Vec::new(),
            newest: Vec::new(),
        }
    }

    /// The number the step gives the line at `at`.
    fn number(at: usize) -> i64 {
        i64::try_from(at).map_or(i64::MAX, |at| at.saturating_add(1))
    }

    /// The live entry of `object` that stands for the line at `at`: none
    /// for a line a call kept, which no entry holds yet.
    fn entry_of<'a>(&self, object: &'a WorkingObject, at: usize) -> Option<&'a Entry> {
        match &self.lines[at].is {
            LineIs::Shown(id) => standing_entry(object, id),
            LineIs::Kept { .. } => None,
        }
    }

    /// A part of call `call` its round does not take, and why: `error`, why
    /// in working memory's own words, where it would not take the part.
    fn dismiss(
        &mut self,
        call: usize,
        (clause, written): (Clause, String),
        why: String,
        error: Option<String>,
    ) {
        self.dismissed.push(NotTaken {
            call,
            clause,
            written,
            why,
            error,
            guarded: None,
        });
    }

    /// The change, every part taken so far made against `object`, as the
    /// patches of the step logged as fork `fork` in turn `turn`: what a
    /// round decides its parts against, and what the step writes as it
    /// settles.
    fn settling(&self, object: &WorkingObject, (turn, fork): (u32, u64)) -> Settling<'_> {
        let mut settling = Settling {
            change: self,
            staged: object.clone(),
            settled: Settled {
                patches: Vec::new(),
                not_taken: self.dismissed.clone(),
                noted: Vec::new(),
            },
            kept_as: Vec::new(),
            at: (turn, fork, 0),
        };
        // In the order each round saw the parts the step took before its
        // own: drops, the lines the bound took off, the plan, then the
        // lines kept.
        settling.drops();
        settling.bounded();
        settling.the_plan();
        settling.kept();
        settling
    }

    /// `revision`, the step's call `call`, folded into the change: each of
    /// its parts taken or not against `object`, working memory as it
    /// stands, the parts the step took before applied -- the record as the
    /// round sees it -- and its own parts in the order the step settles
    /// them. What it did, as the step tells the model; each part not taken
    /// is named, with why, by [`NetChange::not_taken`].
    ///
    /// In order: each number dropped takes the line numbered so off the
    /// record. A number that names no line, or one no longer on the record,
    /// is not taken, nor a drop of a line that is the operator's, which
    /// stays, and whose drop is offered to the operator as the step settles;
    /// a number the call named already is that drop again. Then, with more
    /// than [`MAX_ROWS`] lines on the record, the oldest leave it, as many
    /// as make room for the new lines this call keeps and no more: the
    /// lines it keeps or says again count as newer than every line it does
    /// not, and a line that is the operator's is passed over. Then the
    /// plan, where it is not the plan as it stands, is the step's plan,
    /// replacing the step's earlier one; but where the plan is the
    /// operator's, or working memory would fold it into a live entry that
    /// holds its words, writing no plan, it is not taken, and the plan the
    /// step wrote before stands. Then each line kept that says what a line
    /// on the record after the drops says is that line said again; one
    /// working memory would fold into a live entry that is not a row,
    /// writing no row, is not taken, and is named by its words; any other
    /// is the step's next line, and each of its fields that its row holds
    /// cut is named. How the bound knows the new lines before the lines
    /// are decided is said at [`NetChange::fold_rest`].
    pub fn fold(&mut self, object: &WorkingObject, revision: &Revision, call: usize) -> Told {
        let mut folded = Told::default();
        let before = self.dismissed.len();
        let mut asked = self.fold_drops(object, &revision.drop, call, &mut folded);
        asked += revision.keep.len();
        let said = revision.plan.join("\n");
        let said = said.trim();
        if !said.is_empty() {
            asked += 1;
        }
        self.fold_rest(object, (&revision.keep, said), call, &mut folded);
        if asked > 0 && self.dismissed.len() - before == asked {
            self.took_none.push(call);
        }
        folded
    }

    /// The numbers `drop`, call `call`'s, folded into the change against
    /// `object` ([`NetChange::fold`]), what they did in `folded`. Returns
    /// how many numbers it named, each once.
    fn fold_drops(
        &mut self,
        object: &WorkingObject,
        drop: &[i64],
        call: usize,
        folded: &mut Told,
    ) -> usize {
        // The record as this round sees it.
        let seen = self.clone();
        let staged = seen.settling(object, (0, 0));
        let mut numbers = Vec::new();
        for &number in drop {
            if numbers.contains(&number) {
                continue;
            }
            numbers.push(number);
            let part = (Clause::Drop(number), format!("drop {number}"));
            let at = usize::try_from(number)
                .ok()
                .and_then(|number| number.checked_sub(1))
                .filter(|at| *at < self.lines.len());
            let Some(at) = at else {
                self.dismiss(call, part, no_such_line(number), None);
                continue;
            };
            let Some(entry) = staged.entry_of(at) else {
                self.dismiss(call, part, line_gone(number), None);
                continue;
            };
            if staged.staged.by_operator(&entry.id) {
                self.offered.push((self.dismissed.len(), Offered::Drop(at)));
                self.dismiss(call, part, users_line(number), None);
                continue;
            }
            self.drops.push((at, call));
            self.lines[at].left = Some(Left::Dropped);
            folded.dropped.push(number);
        }
        numbers.len()
    }

    /// The lines `keep` and the plan `said`, its text trimmed and empty
    /// where the call wrote none, of call `call`, folded into the change
    /// against `object` after the call's drops ([`NetChange::fold`]): what
    /// they did, and the lines the bound took off for them, in `folded`.
    ///
    /// The step settles the bound, then the plan, then the lines kept, and
    /// the round decides them in that order: the plan against the record
    /// after the bound, each line against the record after the plan. But
    /// the bound makes room for the new lines, which are known only once
    /// the lines are decided. So it is decided first as though each line
    /// not said again were new; then the plan and the lines against what it
    /// leaves; and again, with only the lines taken, until a pass takes the
    /// lines the pass before it took. A pass takes no line the pass before
    /// it did not. Its new lines are among that pass's, so its bound takes
    /// no more lines off the record. A line is turned away for the words
    /// of a live entry that is not a row, and the bound takes off rows
    /// alone, so the two passes decide each line alike but for the words of
    /// the plan that stands after them: the call's own, an earlier call's,
    /// or working memory's. Where those words differ, the plan that stands
    /// after that pass stands only because its bound took off a line on the
    /// record that held its words -- the call's plan, or an earlier call's
    /// that another hand's change kept from standing -- and no new line
    /// holds them, as it would be that line said again: that pass's plan
    /// turned away no line this pass takes. So each pass but the last takes
    /// fewer lines than the one before it, and this ends. A line said again
    /// is decided before the bound, which counts it among the newest: it
    /// writes nothing, and its line leaves the record only where the bound
    /// takes it off, as the round is told.
    fn fold_rest(
        &mut self,
        object: &WorkingObject,
        (keep, said): (&[Finding], &str),
        call: usize,
        folded: &mut Told,
    ) {
        let on = self.record_seen(object);
        let contents: Vec<String> = keep.iter().map(lines_of).collect();
        let mut keeping: Vec<Keeping> = Vec::new();
        // The index in `keep` of each line that may be new.
        let mut fresh: Vec<usize> = Vec::new();
        for (index, content) in contents.iter().enumerate() {
            let again = on.iter().find(|(_, text, _)| same_words(text, content));
            let same = fresh
                .iter()
                .position(|&at| same_words(&contents[at], content));
            keeping.push(match (again, same) {
                (Some((at, _, _)), _) => Keeping::Again(*at),
                (None, Some(n)) => Keeping::Same(n),
                (None, None) => {
                    fresh.push(index);
                    Keeping::New(fresh.len() - 1)
                }
            });
        }
        let content = cut(said, PLAN_CHARS).trim().to_owned();
        let mut taken = vec![true; fresh.len()];
        let Pass {
            bounded,
            newest,
            planning,
            unkept,
        } = loop {
            let pass = self.pass(
                object,
                call,
                (keep, &contents, &keeping),
                (&on, &taken),
                (said, &content),
            );
            let now: Vec<bool> = fresh.iter().map(|&at| pass.unkept[at].is_none()).collect();
            if now == taken {
                break pass;
            }
            taken = now;
        };
        for ((finding, content), (keeping, unkept)) in
            keep.iter().zip(contents).zip(keeping.iter().zip(unkept))
        {
            match *keeping {
                Keeping::New(n) if taken[n] => {
                    self.lines.push(StepLine {
                        is: LineIs::Kept {
                            content,
                            written: finding.written.clone(),
                            call,
                        },
                        left: None,
                    });
                    let line = Self::number(self.lines.len() - 1);
                    folded.kept.push(line);
                    folded
                        .cut
                        .extend(cuts_of(finding).into_iter().map(|(field, most)| Cut {
                            line,
                            field,
                            most,
                        }));
                }
                Keeping::Again(_) | Keeping::Same(_) | Keeping::New(_) => {
                    if let Some((why, error)) = unkept {
                        let part = (Clause::Keep(None), finding.written.clone());
                        self.dismiss(call, part, why, Some(error));
                    }
                }
            }
        }
        let part = (Clause::Plan, said.to_owned());
        match planning {
            Some(Planning::Taken) => {
                folded.plan_cut = said.chars().count() > PLAN_CHARS;
                self.plan = Some(Planned {
                    content,
                    written: said.to_owned(),
                    call,
                });
                folded.planned = true;
            }
            Some(Planning::Users) => {
                self.offered
                    .push((self.dismissed.len(), Offered::Plan(content)));
                self.dismiss(call, part, USERS_PLAN.to_owned(), None);
            }
            Some(Planning::Not(why, error)) => self.dismiss(call, part, why, Some(error)),
            Some(Planning::Holds) | None => {}
        }
        for at in bounded {
            self.lines[at].left = Some(Left::Bounded(call));
            folded.left.push(Self::number(at));
        }
        folded.left.sort_unstable();
        self.newest = newest;
    }

    /// One pass of call `call`'s fold ([`NetChange::fold_rest`]), against
    /// `object`, the lines `taken` new: of `on`, the record after the
    /// call's drops, and those new lines, the lines the bound takes off;
    /// the plan, `said` and kept as `content`, against the record after
    /// them; and each of the lines `keep`, their texts `contents`, standing
    /// as `keeping` says, against the record after the plan.
    fn pass(
        &self,
        object: &WorkingObject,
        call: usize,
        (keep, contents, keeping): (&[Finding], &[String], &[Keeping]),
        (on, taken): (&[(usize, String, bool)], &[bool]),
        (said, content): (&str, &str),
    ) -> Pass {
        // The new lines, numbered after the step's lines in the order the
        // call wrote them, and the lines it keeps or says again.
        let first = self.lines.len();
        let mut next = first;
        let mut numbered: Vec<Option<usize>> = Vec::new();
        for &new in taken {
            numbered.push(new.then_some(next));
            next += usize::from(new);
        }
        let mut newest: Vec<usize> = Vec::new();
        for keeping in keeping {
            let line = match *keeping {
                Keeping::Again(at) => Some(at),
                Keeping::New(n) | Keeping::Same(n) => numbered[n],
            };
            if let Some(line) = line.filter(|line| !newest.contains(line)) {
                newest.push(line);
            }
        }
        let mut record: Vec<(usize, bool)> =
            on.iter().map(|(at, _, users)| (*at, *users)).collect();
        record.extend(numbered.iter().flatten().map(|&at| (at, false)));
        let bounded = bound_of(&record, &newest, next - first);
        // The plan, against the record after the bound.
        let mut trial = self.clone();
        for &at in bounded.iter().filter(|&&at| at < first) {
            trial.lines[at].left = Some(Left::Bounded(call));
        }
        let planning = (!said.is_empty()).then(|| trial.planning(object, content));
        if let Some(Planning::Taken) = planning {
            trial.plan = Some(Planned {
                content: content.to_owned(),
                written: said.to_owned(),
                call,
            });
        }
        // Each line, against the record after the plan.
        let seen = trial.settling(object, (0, 0));
        let unkept = keep
            .iter()
            .zip(contents)
            .zip(keeping)
            .map(|((finding, content), keeping)| match keeping {
                Keeping::Again(_) => None,
                Keeping::New(_) | Keeping::Same(_) => seen.unkept(finding, content),
            })
            .collect();
        Pass {
            bounded,
            newest,
            planning,
            unkept,
        }
    }

    /// The record as a round sees it, against `object`, the parts the step
    /// took before applied: each line on it once, oldest first, by index,
    /// with its text and whether it is the operator's.
    fn record_seen(&self, object: &WorkingObject) -> Vec<(usize, String, bool)> {
        let staged = self.settling(object, (0, 0));
        let mut ids: Vec<&EntryId> = Vec::new();
        let mut on = Vec::new();
        for at in 0..self.lines.len() {
            let Some(entry) = staged.entry_of(at) else {
                continue;
            };
            if !ids.contains(&&entry.id) {
                ids.push(&entry.id);
                let users = staged.staged.by_operator(&entry.id);
                on.push((at, entry.content.clone(), users));
            }
        }
        on
    }

    /// What a round does with `content`, a call's plan as its entry would
    /// hold it, against `object` as the round sees it, the parts the step
    /// took before applied ([`NetChange::fold`]).
    fn planning(&self, object: &WorkingObject, content: &str) -> Planning {
        let staged = self.settling(object, (0, 0));
        let held = plan(&staged.staged);
        if held.is_some_and(|held| same_words(&held.content, content)) {
            return Planning::Holds;
        }
        if held.is_some_and(|held| staged.staged.by_operator(&held.id)) {
            return Planning::Users;
        }
        match staged.unplanned(content) {
            Some((why, error)) => Planning::Not(why, error),
            None => Planning::Taken,
        }
    }

    /// The parts of call `call` its round did not take, and why
    /// ([`NetChange::fold`]).
    #[must_use]
    pub fn not_taken(&self, call: usize) -> Vec<NotTaken> {
        self.dismissed
            .iter()
            .filter(|part| part.call == call)
            .cloned()
            .collect()
    }

    /// Whether call `call` asked for something, and its round took none of
    /// it.
    #[must_use]
    pub fn took_none(&self, call: usize) -> bool {
        self.took_none.contains(&call)
    }

    /// The change, applied part by part to `object` -- working memory as
    /// it stands when the step settles -- as the patches of the step logged
    /// as fork `fork` in turn `turn`: the parts the rounds took, net of the
    /// step's later parts. No part depends on another the step staged: each
    /// is made against `object` and the parts made before it.
    ///
    /// In order: each drop retires the entry that now stands for its line,
    /// or, where that line is off the record already, writes nothing and is
    /// noted; each line the bound took off retires the entry that now
    /// stands for it, or, where another hand took it off the record since,
    /// writes nothing and is noted, and one the operator wrote since stays
    /// on the record, refused and named with why, and is not offered; the
    /// plan is added under the next [`PLAN_PREFIX`] id, superseding the live
    /// plan when there is one and left alone when it says the same; each
    /// line kept is added under the next [`ROW_PREFIX`] id, but for one
    /// whose words a live row holds, which is that row, noted, and writes
    /// nothing. A part another hand changed working memory under
    /// since its round is refused and named, with why: a drop or a plan
    /// that would now change an entry the operator wrote (#150), named with
    /// the change, for the operator; a part working memory would not take,
    /// why in plain words and in working memory's own. The rest apply. Each
    /// part a round did not take for an entry the operator wrote is offered
    /// to the operator, the change made against working memory as it
    /// stands, where it still would change the operator's entry. Then, with
    /// more than [`MAX_ROWS`] rows live, the oldest retire in the order the
    /// last call's fold took lines off in ([`NetChange::fold`]): the rows of
    /// the lines that call kept or said again count as newer than every
    /// other, and the operator's are passed over. A row the bound took off
    /// after a call is named, with why, on that call; one it takes as the
    /// step settles, which no round was told of, is the step's own. A line
    /// one call kept and a later call dropped is never written, but a line
    /// the bound took off the record for it stays off, as the rounds were
    /// told.
    #[must_use]
    pub fn settled(&self, object: &WorkingObject, (turn, fork): (u32, u64)) -> Settled {
        let mut settling = self.settling(object, (turn, fork));
        settling.offered();
        settling.bound();
        settling.settled
    }
}

/// A record step's change as it settles ([`NetChange::settled`]), or as a
/// round sees it ([`NetChange::fold`]): working memory as the parts made so
/// far leave it, and what each part came to.
struct Settling<'a> {
    /// The change.
    change: &'a NetChange,
    /// Working memory, as the parts made so far leave it.
    staged: WorkingObject,
    /// What the parts came to so far.
    settled: Settled,
    /// The entry each line a call kept is, by the line's index: the row
    /// written for it, or the live row that holds its words.
    kept_as: Vec<(usize, EntryId)>,
    /// The turn and the fork the patches are the interview lane's in, and
    /// the next patch's index among them.
    at: (u32, u64, u32),
}

impl Settling<'_> {
    /// The next patch's provenance ([`provenance_at`]).
    fn provenance(&mut self) -> Provenance {
        let at = self.at;
        self.at.2 = at.2.saturating_add(1);
        provenance_at(at)
    }

    /// The live entry that stands for the line at `at`, as the parts made
    /// so far leave working memory; for a line a call kept, the row it is.
    fn entry_of(&self, at: usize) -> Option<&Entry> {
        match &self.change.lines[at].is {
            LineIs::Shown(_) => self.change.entry_of(&self.staged, at),
            LineIs::Kept { .. } => self
                .kept_as
                .iter()
                .find(|(line, _)| *line == at)
                .and_then(|(_, id)| standing_entry(&self.staged, id)),
        }
    }

    /// The number of the line on the record the entry `id` stands for,
    /// when it stands for one.
    fn line_of(&self, id: &EntryId) -> Option<i64> {
        (0..self.change.lines.len())
            .filter(|&at| self.change.lines[at].left.is_none())
            .find(|&at| self.entry_of(at).is_some_and(|entry| entry.id == *id))
            .map(NetChange::number)
    }

    /// That `part` says what the live entry `held` says, in the words the
    /// model is shown: by the line's number, where `held` stands for a line
    /// on the record.
    fn says_what(&self, part: &str, held: &EntryId) -> String {
        self.line_of(held).map_or_else(
            || format!("{part} says what another part of the record already says"),
            |number| format!("{part} says what line {number} says"),
        )
    }

    /// Why working memory would not take part `clause`, named `part`,
    /// `error`, in the words the model is shown: plain, a line named by its
    /// number on the record.
    fn plainly(&self, (clause, part): (Clause, &str), error: &ObjectError) -> String {
        match (error, clause) {
            (ObjectError::SupersedeRestates { held, .. }, _) => self.says_what(part, held),
            (ObjectError::RestatesInactive { .. }, _) => {
                format!("{part} says what was taken off the record before")
            }
            (ObjectError::EmptyContent(_), _) => format!("{part} says nothing"),
            (
                ObjectError::UnknownTarget(_)
                | ObjectError::TargetNotLive { .. }
                | ObjectError::AlreadyVoided { .. },
                Clause::Drop(number) | Clause::Left(number),
            ) => line_gone(number),
            (
                ObjectError::UnknownTarget(_)
                | ObjectError::TargetNotLive { .. }
                | ObjectError::AlreadyVoided { .. },
                Clause::Plan,
            ) => "the plan it would replace is no longer on the record".to_owned(),
            (_, Clause::Drop(number) | Clause::Left(number)) => {
                format!("line {number} could not be taken off the record")
            }
            (_, Clause::Keep(_) | Clause::Plan) => format!("{part} could not be written"),
        }
    }

    /// Part `part` of call `call`, not taken, and why: `error`, why in
    /// working memory's own words, for the log; `guarded`, the change the
    /// operator-entry guard refused, when it was that.
    fn refuse(
        &mut self,
        call: usize,
        (clause, written): (Clause, String),
        why: String,
        (error, guarded): (Option<String>, Option<Patch>),
    ) {
        self.settled.not_taken.push(NotTaken {
            call,
            clause,
            written,
            why,
            error,
            guarded,
        });
    }

    /// A part of call `call` that writes nothing and is not refused, and
    /// what the log says of it.
    fn note(&mut self, call: usize, said: String) {
        self.settled.noted.push(Noted { call, said });
    }

    /// `patch`, part `part` of call `call`, made, and kept where it writes
    /// working memory; where working memory would fold it into an entry
    /// that holds its words, neither, since that would only mark the entry;
    /// where working memory refuses it, not taken, why in plain words. What
    /// working memory did, or would do, with it; none where it refused it.
    fn make(&mut self, patch: Patch, (call, part): (usize, (Clause, String))) -> Option<Applied> {
        let mut made = self.staged.clone();
        match made.apply(&patch) {
            Ok(applied @ (Applied::Deduped(_) | Applied::Unchanged(_))) => Some(applied),
            Ok(applied) => {
                self.staged = made;
                self.settled.patches.push(Made {
                    patch,
                    call: Some(call),
                    said: None,
                });
                Some(applied)
            }
            Err(error) => {
                let why = self.plainly((part.0, &named(part.0)), &error);
                self.refuse(call, part, why, (Some(error.to_string()), None));
                None
            }
        }
    }

    /// The entry `target` retired by the bound, as the patch of call
    /// `call`, or of the step itself where none, and what the log says of
    /// it. Nothing where working memory would not retire it.
    fn bound_off(&mut self, target: EntryId, call: Option<usize>, said: String) {
        let patch = Patch::Retire {
            target,
            provenance: self.provenance(),
        };
        if self.staged.apply(&patch).is_ok() {
            self.settled.patches.push(Made {
                patch,
                call,
                said: Some(said),
            });
        }
    }

    /// Each drop: the entry that now stands for its line retired; where
    /// that line is off the record already, nothing, noted; where another
    /// hand made it a line the operator wrote since its round, refused and
    /// offered to the operator (#150).
    fn drops(&mut self) {
        let change = self.change;
        for &(line, call) in &change.drops {
            if let LineIs::Kept { .. } = change.lines[line].is {
                // A line the step kept and dropped: never written.
                continue;
            }
            let number = NetChange::number(line);
            let Some(target) = self.entry_of(line).map(|entry| entry.id.clone()) else {
                self.note(call, format!("line {number} was off the record already"));
                continue;
            };
            let part = (Clause::Drop(number), format!("drop {number}"));
            let patch = Patch::Retire {
                target: target.clone(),
                provenance: self.provenance(),
            };
            if self.staged.by_operator(&target) {
                self.refuse(call, part, users_line(number), (None, Some(patch)));
                continue;
            }
            self.make(patch, (call, part));
        }
    }

    /// Each line the bound took off during the step: its entry retired,
    /// and named on the call whose fold took it off. One another hand took
    /// off the record since its round writes nothing, and is named on that
    /// call; one the step kept is never written. One the operator wrote
    /// since its round stays on the record, as the bound passes over the
    /// operator's lines: not taken, as its round was told it, and why
    /// (#150).
    fn bounded(&mut self) {
        let change = self.change;
        for (line, step_line) in change.lines.iter().enumerate() {
            let Some(Left::Bounded(call)) = step_line.left else {
                continue;
            };
            let number = NetChange::number(line);
            let Some(target) = self.entry_of(line).map(|entry| entry.id.clone()) else {
                if let LineIs::Shown(_) = step_line.is {
                    self.note(
                        call,
                        format!("line {number} left the record before the step settled"),
                    );
                }
                continue;
            };
            let said = left_the_record(&format!("line {number}"));
            if self.staged.by_operator(&target) {
                let part = (Clause::Left(number), said);
                self.refuse(call, part, stayed(number), (None, None));
                continue;
            }
            self.bound_off(target, Some(call), said);
        }
    }

    /// Each line kept, but for one the bound took off: added under the next
    /// [`ROW_PREFIX`] id. Where a live row holds its words, that row, noted,
    /// and nothing written; where a live entry that is not a row holds
    /// them, not taken, since working memory would fold it into that entry
    /// and write no row.
    fn kept(&mut self) {
        let change = self.change;
        for (line, step_line) in change.lines.iter().enumerate() {
            let LineIs::Kept {
                content,
                written,
                call,
            } = &step_line.is
            else {
                continue;
            };
            if step_line.left.is_some() {
                continue;
            }
            let Some(id) = next_id(&self.staged, ROW_PREFIX) else {
                continue;
            };
            let number = NetChange::number(line);
            let part = (Clause::Keep(Some(number)), written.clone());
            let patch = Patch::Add {
                id,
                content: content.clone(),
                provenance: self.provenance(),
            };
            match self.make(patch, (*call, part.clone())) {
                Some(Applied::Created(id)) => self.kept_as.push((line, id)),
                Some(Applied::Deduped(held) | Applied::Unchanged(held)) => {
                    let row = self
                        .staged
                        .entry(&held)
                        .is_some_and(|entry| is_row(&self.staged, entry));
                    if row {
                        self.note(
                            *call,
                            format!("line {number} folded into `{held}`, which holds its words"),
                        );
                        self.kept_as.push((line, held));
                    } else {
                        let why = self.says_what(&format!("line {number}"), &held);
                        let error = format!(
                            "working memory would fold it into `{held}`, which holds its \
                             words, and write no row"
                        );
                        self.refuse(*call, part, why, (Some(error), None));
                    }
                }
                _ => {}
            }
        }
    }

    /// The plan the step last wrote, where it does not say what the plan
    /// as it stands says: under the next [`PLAN_PREFIX`] id, superseding
    /// the live plan when there is one. Refused, and offered to the
    /// operator, where the live plan is the operator's (#150); not taken
    /// where a live entry holds its words, since working memory would fold
    /// it into that entry and write no plan.
    fn the_plan(&mut self) {
        let change = self.change;
        let Some(planned) = &change.plan else {
            return;
        };
        let held = plan(&self.staged).map(|held| (held.id.clone(), held.content.clone()));
        if held
            .as_ref()
            .is_some_and(|(_, words)| same_words(words, &planned.content))
        {
            return;
        }
        let Some(id) = next_id(&self.staged, PLAN_PREFIX) else {
            return;
        };
        let part = (Clause::Plan, planned.written.clone());
        let users = held
            .as_ref()
            .is_some_and(|(voids, _)| self.staged.by_operator(voids));
        let patch = if let Some((voids, _)) = held {
            Patch::Supersede {
                id,
                content: planned.content.clone(),
                voids,
                provenance: self.provenance(),
                refuted: None,
            }
        } else {
            Patch::Add {
                id,
                content: planned.content.clone(),
                provenance: self.provenance(),
            }
        };
        if users {
            self.refuse(
                planned.call,
                part,
                USERS_PLAN.to_owned(),
                (None, Some(patch)),
            );
            return;
        }
        if let Some(Applied::Deduped(held) | Applied::Unchanged(held)) =
            self.make(patch, (planned.call, part.clone()))
        {
            let why = self.says_what("the plan", &held);
            let error = format!(
                "working memory would fold it into `{held}`, which holds its words, and write \
                 no plan"
            );
            self.refuse(planned.call, part, why, (Some(error), None));
        }
    }

    /// Each part a round did not take for an entry the operator wrote: the
    /// change it asked, offered to the operator (#150), made against
    /// working memory as it stands; none where it would change no entry of
    /// the operator's now.
    fn offered(&mut self) {
        let change = self.change;
        for (index, offered) in &change.offered {
            let guarded = match offered {
                Offered::Drop(line) => self
                    .entry_of(*line)
                    .map(|entry| entry.id.clone())
                    .filter(|target| self.staged.by_operator(target))
                    .map(|target| Patch::Retire {
                        target,
                        provenance: self.provenance(),
                    }),
                Offered::Plan(content) => {
                    let voids = plan(&self.staged)
                        .map(|held| held.id.clone())
                        .filter(|voids| self.staged.by_operator(voids));
                    match (voids, next_id(&self.staged, PLAN_PREFIX)) {
                        (Some(voids), Some(id)) => Some(Patch::Supersede {
                            id,
                            content: content.clone(),
                            voids,
                            provenance: self.provenance(),
                            refuted: None,
                        }),
                        _ => None,
                    }
                }
            };
            if let Some(part) = self.settled.not_taken.get_mut(*index) {
                part.guarded = guarded;
            }
        }
    }

    /// With more than [`MAX_ROWS`] rows live, the oldest retired, the
    /// step's own, in the order the last call's fold took lines off in:
    /// the rows of the lines it kept or said again newest, in the order it
    /// wrote them, every other row before them, oldest first; the
    /// operator's passed over.
    fn bound(&mut self) {
        let live: Vec<EntryId> = rows(&self.staged).map(|row| row.id.clone()).collect();
        let past = live.len().saturating_sub(MAX_ROWS);
        if past == 0 {
            return;
        }
        let mut placed: Vec<(Option<usize>, usize, EntryId)> = live
            .into_iter()
            .enumerate()
            .map(|(oldest, id)| {
                let newest = self
                    .change
                    .newest
                    .iter()
                    .position(|&at| self.entry_of(at).is_some_and(|entry| entry.id == id));
                (newest, oldest, id)
            })
            .collect();
        // A row the call neither kept nor said again has no place among
        // the newest, and sorts first.
        placed.sort_by_key(|(newest, oldest, _)| (*newest, *oldest));
        let oldest: Vec<EntryId> = placed
            .into_iter()
            .map(|(_, _, id)| id)
            .filter(|id| !self.staged.by_operator(id))
            .take(past)
            .collect();
        for target in oldest {
            self.bound_off(target, None, LEFT_THE_RECORD.to_owned());
        }
    }

    /// Why working memory, as the parts made so far leave it, would not
    /// take a line kept as `finding` wrote it, its row's text `content`:
    /// in the words the model is shown, the line named by its words, and in
    /// working memory's own. Where a live entry that is not a row holds its
    /// words, since working memory would fold the line into it and write no
    /// row; none where it would take the line.
    fn unkept(&self, finding: &Finding, content: &str) -> Option<(String, String)> {
        let patch = Patch::Add {
            id: next_id(&self.staged, ROW_PREFIX)?,
            content: content.to_owned(),
            provenance: provenance_at(self.at),
        };
        let line = the_line(&finding.found);
        let mut trial = self.staged.clone();
        match trial.apply(&patch) {
            Ok(Applied::Deduped(held) | Applied::Unchanged(held))
                if !trial
                    .entry(&held)
                    .is_some_and(|entry| is_row(&trial, entry)) =>
            {
                Some((
                    self.says_what(&line, &held),
                    format!(
                        "working memory would fold it into `{held}`, which holds its words, and \
                         write no row"
                    ),
                ))
            }
            Err(error) => Some((
                self.plainly((Clause::Keep(None), &line), &error),
                error.to_string(),
            )),
            Ok(_) => None,
        }
    }

    /// Why working memory, as the parts made so far leave it, would not
    /// take `content`, a plan in place of the live plan: in the words the
    /// model is shown and in working memory's own. Where a live entry holds
    /// its words, since working memory would fold the plan into it and
    /// write no plan; none where it would take the plan.
    fn unplanned(&self, content: &str) -> Option<(String, String)> {
        let id = next_id(&self.staged, PLAN_PREFIX)?;
        let provenance = provenance_at(self.at);
        let patch = match plan(&self.staged) {
            Some(held) => Patch::Supersede {
                id,
                content: content.to_owned(),
                voids: held.id.clone(),
                provenance,
                refuted: None,
            },
            None => Patch::Add {
                id,
                content: content.to_owned(),
                provenance,
            },
        };
        let mut trial = self.staged.clone();
        match trial.apply(&patch) {
            Ok(Applied::Deduped(held) | Applied::Unchanged(held)) => Some((
                self.says_what("the plan", &held),
                format!(
                    "working memory would fold it into `{held}`, which holds its words, and \
                     write no plan"
                ),
            )),
            Err(error) => Some((
                self.plainly((Clause::Plan, "the plan"), &error),
                error.to_string(),
            )),
            Ok(_) => None,
        }
    }
}

/// `text` cut to its first `most` characters.
fn cut(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

/// The id the next entry under `prefix` takes in `object`: one more than
/// the highest number an id under it holds, live or not, an alias's too, so
/// that it names nothing already held.
fn next_id(object: &WorkingObject, prefix: &str) -> Option<EntryId> {
    let highest = object
        .entries()
        .map(|entry| &entry.id)
        .chain(object.aliases().map(|(alias, _)| alias))
        .filter_map(|id| {
            let digits: String = id
                .as_str()
                .strip_prefix(prefix)?
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            digits.parse::<u64>().ok()
        })
        .max()
        .unwrap_or(0);
    EntryId::new(&format!("{prefix}{:08}", highest.saturating_add(1))).ok()
}

/// A kept line as its row's entry holds it: three lines, a field the line
/// does not say written `none`.
fn lines_of(finding: &Finding) -> String {
    let said = |field: &Option<String>| {
        field
            .as_deref()
            .map_or_else(|| "none".to_owned(), |value| cut(value, FIELD_CHARS))
    };
    format!(
        "found = {}\nsee = {}\nthen = {}",
        cut(&finding.found, FOUND_CHARS),
        said(&finding.see),
        said(&finding.then)
    )
}

/// Each field of `finding` that its row holds cut ([`lines_of`]): by its
/// name in the tool, with the characters the row keeps of it.
fn cuts_of(finding: &Finding) -> Vec<(&'static str, usize)> {
    [
        ("found", Some(finding.found.as_str()), FOUND_CHARS),
        ("see", finding.see.as_deref(), FIELD_CHARS),
        ("then", finding.then.as_deref(), FIELD_CHARS),
    ]
    .into_iter()
    .filter(|(_, field, most)| field.is_some_and(|value| value.chars().count() > *most))
    .map(|(name, _, most)| (name, most))
    .collect()
}

/// What the render writes after the working set: the live rows of `object`
/// under [`ROWS_SENTENCE`], then its plan under [`PLAN_SENTENCE`], each as
/// written and each after a blank line, a row or the plan in `marks`
/// carrying the operator's marker after its text (#150). Empty when it
/// holds neither.
#[must_use]
pub fn section(object: &WorkingObject, marks: &Marks) -> String {
    let mut out = String::new();
    let rows = numbered_marked(object, marks);
    if !rows.is_empty() {
        let _ = write!(out, "\n{ROWS_SENTENCE}\n{rows}\n");
    }
    if let Some(plan) = plan(object) {
        let mark = marks.get(&plan.id).map_or("", String::as_str);
        let _ = write!(out, "\n{PLAN_SENTENCE}\n{}{mark}\n", plan.content);
    }
    out
}

/// The sentence a rebuilt context opens with: whose record the summary is,
/// what it holds, and that nothing has changed since. It names only the
/// parts the summary does hold: the rows `object` holds, its plan, or both;
/// `changed`, the line of the files the model changed; `said`, the user's
/// messages, verbatim.
#[must_use]
pub fn standing(object: &WorkingObject, changed: bool, said: bool) -> String {
    let kept = match (rows(object).next().is_some(), plan(object).is_some()) {
        (true, true) => Some("the lines and the plan you wrote for yourself at pauses"),
        (true, false) => Some("the lines you wrote for yourself at pauses"),
        (false, true) => Some("the plan you wrote for yourself at pauses"),
        (false, false) => None,
    };
    let parts: Vec<&str> = [
        kept,
        changed.then_some("the files you changed"),
        said.then_some("what the user said to you, word for word"),
    ]
    .into_iter()
    .flatten()
    .collect();
    let holds = match parts.as_slice() {
        [] => String::new(),
        [only] => format!(": {only}"),
        [first @ .., last] => format!(": {}, and {last}", first.join(", ")),
    };
    format!(
        "The lines under <summary> are your own record from a moment ago{holds}. Nothing has \
         changed since, so you don't need to re-read files to check what it says."
    )
}

#[cfg(test)]
mod tests {
    use super::{
        Clause, FIELD_CHARS, FOUND_CHARS, MAX_ROWS, NetChange, NotTaken, PLAN_CHARS, PLAN_CUT,
        Revision, Settled, Told, numbered_marked, rows, standing,
    };
    use crate::meditation::render::{Budget, Marks, OverBudget, render, rendered};
    use crate::object::{EntryId, EntryState, Patch, Provenance, WorkingObject};
    use serde_json::json;

    fn object() -> WorkingObject {
        let start = r#"{"source":{"kind":"live"},"record":"start","regime":{"arm":"baseline","dogma_version":0,"substrates":[{"id":"local","engine":{"name":"a-runtime","version_or_digest":"1.0"},"weights":{"kind":"digest","sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"},"hardware_fingerprint":"aaa9402664f1a41f40ebbc52c9993eb66aeb366602958fdfaa283b71e64db123","sampler_card":{"seed":0},"reasoning":"on"}]}}"#;
        WorkingObject::open(
            crate::formats::record::parse(start)
                .expect("a record")
                .regime()
                .clone(),
        )
    }

    /// `arguments`, a `revise_record` call's, read.
    fn read(arguments: &serde_json::Value) -> Revision {
        Revision::read(&arguments.to_string()).expect("a revision")
    }

    /// The live rows of `object` by entry id, oldest first, as a record
    /// numbers them.
    fn shown(object: &WorkingObject) -> Vec<String> {
        rows(object).map(|row| row.id.as_str().to_owned()).collect()
    }

    /// `change`, settled on `object` as the step logged as `fork` in turn 1,
    /// and its patches applied as one turn.
    fn settled(object: &mut WorkingObject, change: &NetChange, fork: u64) -> Settled {
        let settled = change.settled(object, (1, fork));
        let patches: Vec<Patch> = settled
            .patches
            .iter()
            .map(|made| made.patch.clone())
            .collect();
        object
            .apply_turn(&patches)
            .expect("the patches apply as one turn");
        settled
    }

    /// `arguments`, a `revise_record` call's, as the one call of the record
    /// step logged as `fork` over the rows the record shows: folded, then
    /// settled on `object`.
    fn revised(
        object: &mut WorkingObject,
        fork: u64,
        arguments: &serde_json::Value,
    ) -> (Told, Settled) {
        let mut change = NetChange::over(&shown(object));
        let told = change.fold(object, &read(arguments), 0);
        (told, settled(object, &change, fork))
    }

    /// Lines kept, each written with what was found and nothing else.
    fn keeping(found: &[&str]) -> serde_json::Value {
        json!({"keep": found.iter().map(|found| json!({"found": found})).collect::<Vec<_>>()})
    }

    fn live(object: &WorkingObject) -> Vec<(&str, &str)> {
        object
            .live()
            .map(|entry| (entry.id.as_str(), entry.content.as_str()))
            .collect()
    }

    /// The first line of each live row, oldest first.
    fn found(object: &WorkingObject) -> Vec<&str> {
        rows(object)
            .filter_map(|row| row.content.lines().next())
            .collect()
    }

    fn five_lines(about: &str) -> serde_json::Value {
        json!({"keep": (1..=5)
            .map(|n| json!({"found": format!("{about} {n}"), "see": "none", "then": "go on"}))
            .collect::<Vec<_>>()})
    }

    /// The operator's edit of `voids`: `id` in its place, saying `content`.
    fn edited(id: &str, content: &str, voids: &str) -> Patch {
        Patch::Supersede {
            id: EntryId::new(id).expect("an id"),
            content: content.to_owned(),
            voids: EntryId::new(voids).expect("an id"),
            provenance: Provenance {
                turn: 2,
                lane: crate::object::OPERATOR.to_owned(),
                fork: None,
                tangent: None,
                index: 0,
            },
            refuted: None,
        }
    }

    /// The parts not taken, each by its call, its part and why.
    fn why_not(not_taken: &[NotTaken]) -> Vec<(usize, Clause, &str)> {
        not_taken
            .iter()
            .map(|part| (part.call, part.clause, part.why.as_str()))
            .collect()
    }

    /// The arguments are read, each part optional and a key the tool does
    /// not name passed over; a plan given as one string is kept whole;
    /// arguments the tool does not take are refused, saying why, a plan of
    /// more than twelve lines among them, its lines counted as sent, at
    /// each newline, whether it came as a list or as one string.
    #[test]
    fn a_revision_is_read_or_refused_saying_why() {
        assert_eq!(Revision::read("{}"), Ok(Revision::default()));
        assert_eq!(
            Revision::read(r#"{"keep":[{"found":"a","see":"cat a","extra":1}],"drop":[2],"plan":["go"],"why":"x"}"#)
                .map(|revision| (revision.keep.len(), revision.drop, revision.plan, revision.plan_as_text)),
            Ok((1, vec![2], vec!["go".to_owned()], false))
        );
        assert_eq!(
            Revision::read(r#"{"plan":"1. read it\n2. fix it"}"#)
                .map(|revision| (revision.plan, revision.plan_as_text)),
            Ok((vec!["1. read it\n2. fix it".to_owned()], true))
        );
        let twelve: Vec<String> = (1..=12).map(|n| format!("{n}. a step")).collect();
        assert_eq!(
            Revision::read(&json!({ "plan": twelve }).to_string())
                .map(|revision| revision.plan.len()),
            Ok(12)
        );
        let lines = |n: usize| -> Vec<String> { (1..=n).map(|n| format!("{n}. a step")).collect() };
        assert_eq!(
            Revision::read(&json!({ "plan": lines(12).join("\n") }).to_string())
                .map(|revision| (revision.plan.len(), revision.plan_as_text)),
            Ok((1, true))
        );
        let thirteen = json!({ "plan": lines(13) }).to_string();
        let thirteen_as_text = json!({ "plan": lines(13).join("\n") }).to_string();
        let two_each: Vec<String> = lines(12)
            .iter()
            .map(|step| format!("{step}\nthen check it"))
            .collect();
        let two_each = json!({ "plan": two_each }).to_string();
        // Counted as sent, though the plan is kept cut: forty long lines are
        // forty, and so is a thirteenth line past the cut.
        let long_lines = |n: usize| -> Vec<String> {
            (1..=n)
                .map(|n| format!("{n:02}. {}", "x".repeat(196)))
                .collect()
        };
        let forty = json!({ "plan": long_lines(40) }).to_string();
        let thirteen_long = json!({ "plan": long_lines(13).join("\n") }).to_string();
        for (arguments, why) in [
            ("not json", "its arguments are not a JSON object"),
            ("[1]", "its arguments are not a JSON object"),
            (r#"{"keep":"a"}"#, "its `keep` is not a list"),
            (
                r#"{"keep":[{"see":"cat a"}]}"#,
                "line 1 of its `keep` has no `found`",
            ),
            (
                r#"{"keep":[{"found":"a"},{"found":" "}]}"#,
                "line 2 of its `keep` has no `found`",
            ),
            (
                r#"{"drop":["2"]}"#,
                "its `drop` holds something that is not a whole number",
            ),
            (
                r#"{"plan":[1]}"#,
                "its `plan` holds a line that is not text",
            ),
            (r#"{"plan":7}"#, "its `plan` is not a list"),
            (
                thirteen.as_str(),
                "its `plan` holds 13 lines, and a plan holds at most 12",
            ),
            (
                thirteen_as_text.as_str(),
                "its `plan` holds 13 lines, and a plan holds at most 12",
            ),
            (
                two_each.as_str(),
                "its `plan` holds 24 lines, and a plan holds at most 12",
            ),
            (
                forty.as_str(),
                "its `plan` holds 40 lines, and a plan holds at most 12",
            ),
            (
                thirteen_long.as_str(),
                "its `plan` holds 13 lines, and a plan holds at most 12",
            ),
        ] {
            assert_eq!(
                Revision::read(arguments),
                Err(why.to_owned()),
                "{arguments}"
            );
        }
    }

    /// A kept line is an entry of its three lines, a field it does not say
    /// written `none`; the plan is an entry, its lines as written; each is
    /// the interview lane's, from its fork. The rows are numbered oldest
    /// first, as a drop names them. A plan given as one string is kept as
    /// written.
    #[test]
    fn lines_and_the_plan_become_entries_as_written() {
        let mut object = object();
        let (told, settled) = revised(
            &mut object,
            42,
            &json!({
                "keep": [
                    {"found": "the port is 8080", "see": "cat server.toml", "then": "use it"},
                    {"found": "two workers"}
                ],
                "plan": ["1. write the client", "2. test it"]
            }),
        );
        assert!(settled.not_taken.is_empty(), "{settled:?}");
        assert!(told.planned);
        assert_eq!(told.kept, [1, 2]);
        assert_eq!(
            live(&object),
            [
                ("plan-00000001", "1. write the client\n2. test it"),
                (
                    "row-00000001",
                    "found = the port is 8080\nsee = cat server.toml\nthen = use it"
                ),
                (
                    "row-00000002",
                    "found = two workers\nsee = none\nthen = none"
                ),
            ]
        );
        for made in &settled.patches {
            let from = made.patch.provenance();
            assert_eq!(
                (
                    from.turn,
                    from.lane.as_str(),
                    from.fork.as_deref(),
                    made.call
                ),
                (1, "interview", Some("f/42"), Some(0))
            );
        }
        assert_eq!(
            numbered_marked(&object, &Marks::new()),
            "1. found = the port is 8080\n   see = cat server.toml\n   then = use it\n\
             2. found = two workers\n   see = none\n   then = none"
        );
        let (told, _) = revised(&mut object, 43, &json!({"plan": "read it; then fix it"}));
        assert!(told.planned);
        assert_eq!(
            super::plan(&object).map(|plan| plan.content.as_str()),
            Some("read it; then fix it")
        );
    }

    /// A drop takes the row numbered so off the record, a number named
    /// twice is one drop, and one that names no such line writes nothing and
    /// says so; a plan written later supersedes the plan, and the same plan
    /// said again is left as it is.
    #[test]
    fn a_drop_retires_the_row_numbered_and_a_later_plan_replaces_the_plan() {
        let mut object = object();
        let mut first = keeping(&["one", "two", "three"]);
        first["plan"] = json!(["the first plan"]);
        revised(&mut object, 10, &first);
        let (told, settled) = revised(
            &mut object,
            20,
            &json!({"drop": [2, 2, 7], "keep": [{"found": "four"}], "plan": ["the second plan"]}),
        );
        assert_eq!(
            why_not(&settled.not_taken),
            [(0, Clause::Drop(7), "there is no line 7")]
        );
        assert_eq!(settled.not_taken[0].written, "drop 7");
        assert_eq!((told.dropped, told.kept), (vec![2], vec![4]));
        assert_eq!(
            shown(&object),
            ["row-00000001", "row-00000003", "row-00000004"]
        );
        let state = |id: &str| {
            object
                .entry(&EntryId::new(id).expect("an id"))
                .map(|entry| entry.state.clone())
        };
        assert_eq!(state("row-00000002"), Some(EntryState::Retired));
        assert_eq!(
            state("plan-00000001"),
            Some(EntryState::Voided {
                by: EntryId::new("plan-00000002").expect("an id")
            })
        );
        assert_eq!(
            super::plan(&object).map(|plan| plan.content.as_str()),
            Some("the second plan")
        );
        // The plan as it stands, said again: nothing is written.
        let (told, settled) = revised(&mut object, 30, &json!({"plan": ["the  second plan"]}));
        assert!(settled.patches.is_empty(), "{settled:?}");
        assert!(settled.not_taken.is_empty() && !told.planned, "{told:?}");
    }

    /// A drop that names several rows retires each it names that is
    /// numbered, and names each number that is not.
    #[test]
    fn a_drop_of_several_rows_retires_each() {
        let mut object = object();
        revised(&mut object, 10, &keeping(&["one", "two", "three", "four"]));
        let (_, settled) = revised(&mut object, 20, &json!({"drop": [1, 3, 9]}));
        assert_eq!(
            why_not(&settled.not_taken),
            [(0, Clause::Drop(9), "there is no line 9")]
        );
        assert_eq!(found(&object), ["found = two", "found = four"]);
    }

    /// The step numbers the lines it keeps after those the record showed,
    /// so a later call drops one an earlier call kept by that number; a
    /// line kept and then dropped in one step is never written, and each
    /// patch names the call whose part made it.
    #[test]
    fn a_later_call_drops_a_line_an_earlier_one_kept() {
        let mut object = object();
        revised(&mut object, 10, &keeping(&["one"]));
        let mut change = NetChange::over(&shown(&object));
        let first = change.fold(&object, &read(&keeping(&["two", "three"])), 0);
        assert_eq!(first.kept, [2, 3]);
        let second = change.fold(&object, &read(&json!({"drop": [3]})), 1);
        assert_eq!(second.dropped, [3]);
        let settled = settled(&mut object, &change, 20);
        let made: Vec<(&str, Option<usize>)> = settled
            .patches
            .iter()
            .map(|made| match &made.patch {
                Patch::Add { id, .. } => (id.as_str(), made.call),
                _ => ("", made.call),
            })
            .collect();
        assert_eq!(made, [("row-00000002", Some(0))]);
        assert_eq!(found(&object), ["found = one", "found = two"]);
    }

    /// At most twelve rows are live: past that the oldest leave the record,
    /// the call that took them past the bound is told which, and the log
    /// names each.
    #[test]
    fn past_twelve_rows_the_oldest_retire() {
        let mut object = object();
        let mut told = Vec::new();
        let mut named = Vec::new();
        for (fork, about) in [(10, "a"), (20, "b"), (30, "c")] {
            let (folded, settled) = revised(&mut object, fork, &five_lines(about));
            told.push(folded.left);
            named = settled
                .patches
                .into_iter()
                .filter_map(|made| made.said)
                .collect();
        }
        assert_eq!(told, [vec![], vec![], vec![1, 2, 3]]);
        assert_eq!(
            named,
            [1, 2, 3].map(|line| format!("line {line} left the record, which holds twelve lines"))
        );
        let shown = shown(&object);
        assert_eq!(shown.len(), MAX_ROWS);
        assert_eq!(shown[0], "row-00000004");
        assert_eq!(shown[11], "row-00000015");
        let numbered = numbered_marked(&object, &Marks::new());
        assert_eq!(numbered.lines().count(), MAX_ROWS * 3);
        assert!(numbered.contains("\n12. found = c 5\n   see = none"));
    }

    /// A line the bound took off the record is no longer on it: a later
    /// call that drops it is told so, and writes nothing.
    #[test]
    fn a_drop_of_a_line_the_bound_took_off_says_so() {
        let mut object = object();
        revised(&mut object, 10, &five_lines("a"));
        revised(&mut object, 20, &five_lines("b"));
        revised(&mut object, 30, &keeping(&["c 1", "c 2"]));
        let mut change = NetChange::over(&shown(&object));
        let first = change.fold(&object, &read(&keeping(&["d 1"])), 0);
        assert_eq!((first.kept, first.left), (vec![13], vec![1]));
        let second = change.fold(&object, &read(&json!({"drop": [1, 2]})), 1);
        assert_eq!(second.dropped, [2]);
        let settled = settled(&mut object, &change, 40);
        assert_eq!(
            why_not(&settled.not_taken),
            [(1, Clause::Drop(1), "line 1 is no longer on the record")]
        );
        let found = found(&object);
        assert_eq!(found.len(), 11);
        assert_eq!(found[0], "found = a 3");
        assert_eq!(found.last(), Some(&"found = d 1"));
    }

    /// A call of more lines than the tool asks for keeps them in the order
    /// written, past the ninth too, and the bound takes the first of them
    /// off the record: they are never written.
    #[test]
    fn a_call_of_many_lines_keeps_them_in_the_order_written() {
        let mut object = object();
        let lines: Vec<String> = (1..=14).map(|n| format!("fact {n}")).collect();
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        let (told, settled) = revised(&mut object, 10, &keeping(&lines));
        assert_eq!(told.left, [1, 2]);
        assert_eq!(settled.patches.len(), 12);
        let written: Vec<String> = (3..=14).map(|n| format!("found = fact {n}")).collect();
        assert_eq!(found(&object), written);
    }

    /// An entry that supersedes a row is that row, and one that supersedes
    /// the plan is the plan, whoever wrote it: an audit's `UPDATE`, the
    /// operator's edit. It is shown where the row or the plan is and not in
    /// the working set, and a drop reaches it. The plan the operator wrote
    /// changes only by the operator (#150): a plan the model writes in its
    /// place is not taken, and is offered to the operator.
    #[test]
    fn an_entry_that_supersedes_a_row_or_the_plan_is_one() {
        let mut object = object();
        let mut first = keeping(&["one", "two"]);
        first["plan"] = json!(["the first plan"]);
        revised(&mut object, 10, &first);
        object
            .apply(&Patch::Supersede {
                id: EntryId::new("audit-12-1").expect("an id"),
                content: "found = one, as the audit has it".to_owned(),
                voids: EntryId::new("row-00000001").expect("an id"),
                provenance: Provenance {
                    turn: 2,
                    lane: "audit".to_owned(),
                    fork: None,
                    tangent: None,
                    index: 0,
                },
                refuted: None,
            })
            .expect("the audit's update");
        object
            .apply(&edited("user-14", "the operator's plan", "plan-00000001"))
            .expect("the operator's edit");
        assert_eq!(shown(&object), ["audit-12-1", "row-00000002"]);
        assert_eq!(
            super::plan(&object).map(|plan| plan.id.as_str()),
            Some("user-14")
        );
        let text = render(&object, None);
        let (working_set, kept) = text
            .split_once("\nYour own lines, kept at pauses, newest last:\n")
            .expect("the rows are shown");
        assert!(
            !working_set.contains("audit-12-1") && !working_set.contains("user-14"),
            "{text}"
        );
        assert!(
            kept.starts_with("1. found = one, as the audit has it\n2. found = two\n")
                && kept.ends_with("\nYour plan as you last wrote it:\nthe operator's plan\n"),
            "{text}"
        );
        let (_, settled) = revised(
            &mut object,
            20,
            &json!({"drop": [1], "plan": ["the second plan"]}),
        );
        assert_eq!(
            why_not(&settled.not_taken),
            [(
                0,
                Clause::Plan,
                "the plan is the user's, and only the user changes it"
            )]
        );
        assert!(matches!(
            settled.not_taken[0].guarded,
            Some(Patch::Supersede { ref voids, .. }) if voids.as_str() == "user-14"
        ));
        let live: Vec<&str> = object.live().map(|entry| entry.id.as_str()).collect();
        assert_eq!(live, ["row-00000002", "user-14"]);
    }

    /// The step's change is applied to working memory as it stands when the
    /// step settles, part by part: a line the operator edited while the
    /// step ran is the operator's, so its drop is not taken but offered to
    /// the operator, and the rest of the change is written. A plan the
    /// step wrote twice is written once, the last.
    #[test]
    fn a_change_is_applied_to_working_memory_as_it_stands_when_the_step_settles() {
        let mut object = object();
        revised(&mut object, 10, &keeping(&["one", "two"]));
        let mut change = NetChange::over(&shown(&object));
        let mut first = keeping(&["three"]);
        first["drop"] = json!([1]);
        first["plan"] = json!(["plan A"]);
        change.fold(&object, &read(&first), 0);
        change.fold(&object, &read(&json!({"plan": ["plan B"]})), 1);
        object
            .apply(&edited(
                "user-9",
                "found = one, as the user has it",
                "row-00000001",
            ))
            .expect("the operator's edit");
        let settled = settled(&mut object, &change, 20);
        assert_eq!(
            why_not(&settled.not_taken),
            [(
                0,
                Clause::Drop(1),
                "line 1 is the user's, and only the user changes it"
            )]
        );
        assert!(matches!(
            settled.not_taken[0].guarded,
            Some(Patch::Retire { ref target, .. }) if target.as_str() == "user-9"
        ));
        assert_eq!(
            found(&object),
            [
                "found = one, as the user has it",
                "found = two",
                "found = three"
            ]
        );
        let plans: Vec<&str> = object
            .entries()
            .filter(|entry| super::is_plan(&object, entry))
            .map(|entry| entry.content.as_str())
            .collect();
        assert_eq!(plans, ["plan B"]);
        // The plan before the lines kept, as each round saw them.
        let calls: Vec<Option<usize>> = settled.patches.iter().map(|made| made.call).collect();
        assert_eq!(calls, [Some(1), Some(0)]);
    }

    /// A drop of a line the operator wrote is not taken, while the step
    /// runs as when it settles: the call is told why, and the line stays.
    /// Each call that drops it is told so, and each drop is offered to the
    /// operator.
    #[test]
    fn a_drop_of_the_users_line_is_not_taken() {
        let mut object = object();
        revised(&mut object, 10, &keeping(&["one", "two"]));
        object
            .apply(&edited(
                "user-9",
                "found = one, as the user has it",
                "row-00000001",
            ))
            .expect("the operator's edit");
        let mut change = NetChange::over(&shown(&object));
        let told = change.fold(&object, &read(&json!({"drop": [1, 2]})), 0);
        assert_eq!(told.dropped, [2]);
        assert_eq!(
            why_not(&change.not_taken(0)),
            [(
                0,
                Clause::Drop(1),
                "line 1 is the user's, and only the user changes it"
            )]
        );
        change.fold(&object, &read(&json!({"drop": [1]})), 1);
        let users = "line 1 is the user's, and only the user changes it";
        assert_eq!(why_not(&change.not_taken(1)), [(1, Clause::Drop(1), users)]);
        let settled = settled(&mut object, &change, 20);
        assert_eq!(
            why_not(&settled.not_taken),
            [(0, Clause::Drop(1), users), (1, Clause::Drop(1), users)]
        );
        assert!(
            settled.not_taken.iter().all(|part| matches!(
                part.guarded,
                Some(Patch::Retire { ref target, .. }) if target.as_str() == "user-9"
            )),
            "{settled:?}"
        );
        assert_eq!(found(&object), ["found = one, as the user has it"]);
    }

    /// A row the operator wrote, by an edit, changes only by the operator
    /// (#150), so the bound passes over it and retires the oldest row the
    /// model wrote.
    #[test]
    fn the_bound_passes_over_a_row_the_operator_wrote() {
        let mut object = object();
        revised(&mut object, 10, &five_lines("a"));
        object
            .apply(&edited(
                "user-14",
                "found = a 1, as the user has it",
                "row-00000001",
            ))
            .expect("the operator's edit");
        let mut left = Vec::new();
        for (fork, about) in [(20, "b"), (30, "c")] {
            left.push(revised(&mut object, fork, &five_lines(about)).0.left);
        }
        assert_eq!(left, [vec![], vec![2, 3, 4]]);
        let found = found(&object);
        assert_eq!(found.len(), MAX_ROWS);
        assert_eq!(found[0], "found = a 1, as the user has it");
        assert_eq!(found[1], "found = a 5");
    }

    /// A plan written again in the words of an earlier one is the plan
    /// last written: it is shown, and the plan it replaced is not.
    #[test]
    fn a_plan_said_again_after_another_is_the_plan() {
        let mut object = object();
        revised(&mut object, 10, &json!({"plan": ["plan A"]}));
        revised(&mut object, 20, &json!({"plan": ["plan B"]}));
        let (told, settled) = revised(&mut object, 30, &json!({"plan": ["plan A"]}));
        assert!(settled.not_taken.is_empty() && told.planned, "{told:?}");
        assert_eq!(
            super::plan(&object).map(|plan| plan.content.as_str()),
            Some("plan A")
        );
        let plans: Vec<&str> = object
            .live()
            .filter(|entry| super::is_plan(&object, entry))
            .map(|entry| entry.content.as_str())
            .collect();
        assert_eq!(plans, ["plan A"]);
        // Two entries now hold its words, and a dump carries both.
        let read =
            WorkingObject::from_dump(object.regime().clone(), &object.dump()).expect("it reads");
        assert_eq!(read, object);
    }

    /// A row said again after it was retired, by a drop or by the bound, is
    /// kept again, as the newest row; the call's other lines are kept
    /// beside it.
    #[test]
    fn a_row_said_again_after_it_was_retired_is_kept_again() {
        let mut dropped = object();
        revised(&mut dropped, 10, &keeping(&["the port is 8080"]));
        revised(&mut dropped, 20, &json!({"drop": [1]}));
        let (told, settled) = revised(
            &mut dropped,
            30,
            &keeping(&["the port is 8080", "the host is local"]),
        );
        assert!(settled.not_taken.is_empty(), "{settled:?}");
        assert_eq!(told.kept.len(), 2);
        assert_eq!(
            found(&dropped),
            ["found = the port is 8080", "found = the host is local"]
        );
        let read =
            WorkingObject::from_dump(dropped.regime().clone(), &dropped.dump()).expect("it reads");
        assert_eq!(read, dropped);
        // Retired by the bound, then said again.
        let mut bounded = object();
        for (fork, about) in [(10, "a"), (20, "b"), (30, "c")] {
            revised(&mut bounded, fork, &five_lines(about));
        }
        let (_, settled) = revised(
            &mut bounded,
            40,
            &json!({"keep": [{"found": "a 1", "see": "none", "then": "go on"}]}),
        );
        assert!(settled.not_taken.is_empty(), "{settled:?}");
        let found = found(&bounded);
        assert_eq!(found.len(), MAX_ROWS);
        assert_eq!(found.last(), Some(&"found = a 1"));
    }

    /// A row said again while it is live stays one row, and the bound
    /// does not take it off in the call that said it: a row the call wrote
    /// counts as newer than every row it did not. It is no row the call
    /// kept.
    #[test]
    fn a_row_said_again_while_live_is_one_row_the_bound_leaves() {
        let mut object = object();
        for (fork, about) in [(10, "a"), (20, "b")] {
            revised(&mut object, fork, &five_lines(about));
        }
        revised(&mut object, 30, &keeping(&["c 1", "c 2"]));
        let (told, settled) = revised(
            &mut object,
            40,
            &json!({"keep": [{"found": "a 1", "see": "none", "then": "go on"}, {"found": "d 1"}]}),
        );
        assert!(settled.not_taken.is_empty(), "{settled:?}");
        assert_eq!((told.kept, told.left), (vec![13], vec![2]));
        let found = found(&object);
        assert_eq!(found.len(), MAX_ROWS);
        assert_eq!(
            found.iter().filter(|line| **line == "found = a 1").count(),
            1,
            "{found:?}"
        );
        assert!(!found.contains(&"found = a 2"), "{found:?}");
        assert_eq!(found.last(), Some(&"found = d 1"));
    }

    /// A session carried from another (`serve --carry`) starts its log
    /// again, so its forks' `seq` start low again. Rows and the plan are
    /// numbered from what working memory holds, so a call there is
    /// numbered after the rows it carried, is shown newest last and leaves
    /// the carried rows to the bound, and a `seq` the first session also
    /// used names nothing already held.
    #[test]
    fn rows_and_the_plan_are_numbered_from_working_memory_not_the_fork() {
        let mut first = object();
        for (fork, about) in [(40, "a"), (50, "b")] {
            revised(&mut first, fork, &five_lines(about));
        }
        let mut last = keeping(&["c 1", "c 2"]);
        last["plan"] = json!(["the carried plan"]);
        revised(&mut first, 60, &last);
        let mut carried =
            WorkingObject::from_dump(first.regime().clone(), &first.dump()).expect("it reads");
        let mut after = keeping(&["d 1"]);
        after["plan"] = json!(["the plan after the carry"]);
        let (_, settled) = revised(&mut carried, 3, &after);
        assert!(settled.not_taken.is_empty(), "{settled:?}");
        let mut again = keeping(&["e 1"]);
        again["plan"] = json!(["the plan at 60"]);
        let (_, settled) = revised(&mut carried, 60, &again);
        assert!(settled.not_taken.is_empty(), "{settled:?}");
        // The two oldest carried rows retired, and the two new ones last.
        let written: Vec<String> = [
            "a 3", "a 4", "a 5", "b 1", "b 2", "b 3", "b 4", "b 5", "c 1", "c 2", "d 1", "e 1",
        ]
        .map(|about| format!("found = {about}"))
        .into();
        assert_eq!(found(&carried), written);
        assert_eq!(
            super::plan(&carried).map(|plan| plan.content.as_str()),
            Some("the plan at 60")
        );
    }

    /// A row and a plan are kept to the recorder's lengths, and the round
    /// is told the plan is cut, in words that name its bound.
    #[test]
    fn a_long_call_is_cut_to_its_bounds() {
        let mut object = object();
        let long = |n: usize| "x".repeat(n);
        let (told, _) = revised(
            &mut object,
            10,
            &json!({
                "keep": [{
                    "found": long(FOUND_CHARS + 50),
                    "see": long(FIELD_CHARS + 50),
                    "then": long(FIELD_CHARS + 50)
                }],
                "plan": [long(PLAN_CHARS + 50)]
            }),
        );
        let row = rows(&object).next().expect("a row");
        assert_eq!(
            row.content,
            format!(
                "found = {}\nsee = {}\nthen = {}",
                long(FOUND_CHARS),
                long(FIELD_CHARS),
                long(FIELD_CHARS)
            )
        );
        assert_eq!(
            super::plan(&object).map(|plan| plan.content.len()),
            Some(PLAN_CHARS)
        );
        assert!(told.planned && told.plan_cut, "{told:?}");
        assert_eq!(
            PLAN_CUT.replace(',', ""),
            format!("cut to its first {PLAN_CHARS} characters")
        );
    }

    /// A plan cut where one of its lines ends is kept without that line's
    /// end, trimmed after the cut as before it: the render shows no blank
    /// line, and the user's marker stays on the plan's last line.
    #[test]
    fn a_plan_cut_where_a_line_ends_keeps_no_blank_line() {
        let mut object = object();
        let (told, _) = revised(
            &mut object,
            10,
            &json!({"plan": ["x".repeat(PLAN_CHARS - 1), "and then the rest"]}),
        );
        assert!(told.planned && told.plan_cut, "{told:?}");
        assert_eq!(
            super::plan(&object).map(|plan| plan.content.clone()),
            Some("x".repeat(PLAN_CHARS - 1))
        );
    }

    /// A plan working memory would not take -- in the words of a live entry
    /// that is not the plan -- is named as the model wrote it, not as the
    /// entry the fold made of it: whole, not cut to its bound. Why says so
    /// in plain words, and working memory's own are kept beside them.
    #[test]
    fn a_refused_plan_is_named_as_written() {
        let mut object = object();
        revised(&mut object, 10, &json!({"plan": ["the first plan"]}));
        let words = "x".repeat(PLAN_CHARS);
        object
            .apply(&Patch::Add {
                id: EntryId::new("a-note").expect("an id"),
                content: words.clone(),
                provenance: Provenance {
                    turn: 2,
                    lane: "self-capture".to_owned(),
                    fork: None,
                    tangent: None,
                    index: 0,
                },
            })
            .expect("a note");
        let written = format!("{words} and more");
        let (_, settled) = revised(&mut object, 20, &json!({ "plan": [written.clone()] }));
        assert_eq!(settled.not_taken.len(), 1, "{settled:?}");
        let part = &settled.not_taken[0];
        assert_eq!((part.clause, &part.written), (Clause::Plan, &written));
        assert_eq!(
            part.why,
            "the plan says what another part of the record already says"
        );
        assert!(
            part.error.as_deref().is_some_and(
                |error| error.starts_with("entry `plan-00000002` would restate `a-note`")
            ),
            "{part:?}"
        );
        assert_eq!(
            super::plan(&object).map(|plan| plan.content.as_str()),
            Some("the first plan")
        );
    }

    /// A note of `content`, written by self-capture in turn 2.
    fn a_note(id: &str, content: &str) -> Patch {
        Patch::Add {
            id: EntryId::new(id).expect("an id"),
            content: content.to_owned(),
            provenance: Provenance {
                turn: 2,
                lane: "self-capture".to_owned(),
                fork: None,
                tangent: None,
                index: 0,
            },
        }
    }

    /// A plan in the words of a live entry that is not a plan is not taken,
    /// since working memory would fold it into that entry and write no
    /// plan: the call is told why, by the line's number where the entry is
    /// a line on the record, and nothing is written.
    #[test]
    fn a_plan_in_the_words_of_a_live_entry_is_not_taken() {
        let mut object = object();
        object
            .apply(&a_note("a-note", "run the tests"))
            .expect("a note");
        let (told, settled) = revised(&mut object, 10, &json!({"plan": ["run the tests"]}));
        assert!(!told.planned);
        assert_eq!(
            why_not(&settled.not_taken),
            [(
                0,
                Clause::Plan,
                "the plan says what another part of the record already says"
            )]
        );
        assert!(settled.patches.is_empty(), "{settled:?}");
        assert_eq!(super::plan(&object), None);
        assert_eq!(object.aliases().count(), 0);
        revised(&mut object, 20, &keeping(&["x"]));
        let (_, settled) = revised(
            &mut object,
            30,
            &json!({"plan": ["found = x", "see = none", "then = none"]}),
        );
        assert_eq!(
            why_not(&settled.not_taken),
            [(0, Clause::Plan, "the plan says what line 1 says")]
        );
    }

    /// A line kept in the words of a live row, one the operator wrote while
    /// the step ran, is that row: nothing is written for it, and it is
    /// noted, with the row. In the words of a live entry that is not a row,
    /// its round does not take it, since working memory would write no row,
    /// and names it by its words, cut, since it gave it no number.
    #[test]
    fn a_line_in_the_words_of_a_live_row_is_that_row() {
        let mut object = object();
        revised(&mut object, 10, &keeping(&["one", "two"]));
        let mut change = NetChange::over(&shown(&object));
        let told = change.fold(&object, &read(&keeping(&["three"])), 0);
        assert_eq!(told.kept, [3]);
        object
            .apply(&edited(
                "user-9",
                "found = three\nsee = none\nthen = none",
                "row-00000001",
            ))
            .expect("the operator's edit");
        let settled = settled(&mut object, &change, 20);
        assert!(
            settled.not_taken.is_empty() && settled.patches.is_empty(),
            "{settled:?}"
        );
        assert_eq!(
            settled.noted,
            [super::Noted {
                call: 0,
                said: "line 3 folded into `user-9`, which holds its words".to_owned(),
            }]
        );
        assert_eq!(found(&object), ["found = three", "found = two"]);
        let long = format!("{} and on", "a fact ".repeat(9));
        for (id, found) in [("a-note", "four"), ("b-note", long.as_str())] {
            object
                .apply(&a_note(
                    id,
                    &format!("found = {found}\nsee = none\nthen = none"),
                ))
                .expect("a note");
        }
        let (told, settled) = revised(&mut object, 30, &keeping(&["four", &long, "five"]));
        assert_eq!(told.kept, [3]);
        let says = "says what another part of the record already says";
        assert_eq!(
            why_not(&settled.not_taken),
            [
                (
                    0,
                    Clause::Keep(None),
                    format!("the line “four” {says}").as_str()
                ),
                (
                    0,
                    Clause::Keep(None),
                    format!("the line “{}…” {says}", &long[..60]).as_str()
                ),
            ]
        );
        assert_eq!(
            found(&object),
            ["found = three", "found = two", "found = five"]
        );
    }

    /// A drop of a line that left the record by another hand before the
    /// step settled writes nothing, and is noted, not refused: the line is
    /// off the record, as the drop asked.
    #[test]
    fn a_drop_of_a_line_already_off_the_record_is_noted() {
        let mut object = object();
        revised(&mut object, 10, &keeping(&["one", "two"]));
        let mut change = NetChange::over(&shown(&object));
        let told = change.fold(&object, &read(&json!({"drop": [2]})), 0);
        assert_eq!(told.dropped, [2]);
        object
            .apply(&Patch::Retire {
                target: EntryId::new("row-00000002").expect("an id"),
                provenance: Provenance {
                    turn: 2,
                    lane: "audit".to_owned(),
                    fork: None,
                    tangent: None,
                    index: 0,
                },
            })
            .expect("another lane's retire");
        let settled = settled(&mut object, &change, 20);
        assert!(
            settled.not_taken.is_empty() && settled.patches.is_empty(),
            "{settled:?}"
        );
        assert_eq!(
            settled.noted,
            [super::Noted {
                call: 0,
                said: "line 2 was off the record already".to_owned(),
            }]
        );
    }

    /// Past twelve rows as the step settles -- here since the operator
    /// edited the line the call's bound took off, which the bound then
    /// passes over -- the oldest retire in the order the last call's fold
    /// took lines off in, a line it said again counting as newer than
    /// every line it did not. No round was told of them: each is the
    /// step's own, saying why it went.
    #[test]
    fn the_bound_as_the_step_settles_keeps_the_folds_order_and_names_each_row() {
        let mut object = object();
        for (fork, about) in [(10, "a"), (20, "b")] {
            revised(&mut object, fork, &five_lines(about));
        }
        revised(&mut object, 30, &keeping(&["c 1", "c 2"]));
        let mut change = NetChange::over(&shown(&object));
        let told = change.fold(
            &object,
            &read(&json!({"keep": [{"found": "a 2", "see": "none", "then": "go on"}, {"found": "d 1"}]})),
            0,
        );
        assert_eq!((told.kept, told.left), (vec![13], vec![1]));
        object
            .apply(&edited(
                "user-9",
                "found = a 1, as the user has it",
                "row-00000001",
            ))
            .expect("the operator's edit");
        let settled = settled(&mut object, &change, 40);
        let named: Vec<(Option<usize>, Option<&str>)> = settled
            .patches
            .iter()
            .map(|made| (made.call, made.said.as_deref()))
            .collect();
        assert_eq!(
            named,
            [
                (Some(0), None),
                (None, Some("left the record, which holds twelve lines"))
            ]
        );
        let found = found(&object);
        assert_eq!(found.len(), MAX_ROWS);
        assert_eq!(
            found[..3],
            [
                "found = a 1, as the user has it",
                "found = a 2",
                "found = a 4"
            ]
        );
        assert_eq!(found.last(), Some(&"found = d 1"));
    }

    /// The render writes the rows and the plan after the working set, as
    /// written, and its budget never reduces them; an entry that is neither
    /// stays in the working set.
    #[test]
    fn the_render_writes_rows_and_the_plan_after_the_working_set() {
        const KEPT: &str = "\nYour own lines, kept at pauses, newest last:\n\
                            1. found = the port is 8080\n   see = cat server.toml\n   then = use it\n\
                            \nYour plan as you last wrote it:\n1. write the client\n2. test it\n";
        let mut object = object();
        object
            .apply(&Patch::Add {
                id: EntryId::new("mechanical-t1-0").expect("an id"),
                content: format!("files: {}", "src/a_long_path.rs ".repeat(12)),
                provenance: Provenance {
                    turn: 1,
                    lane: "mechanical".to_owned(),
                    fork: None,
                    tangent: None,
                    index: 0,
                },
            })
            .expect("an entry");
        let before = render(&object, None);
        revised(
            &mut object,
            42,
            &json!({
                "keep": [{"found": "the port is 8080", "see": "cat server.toml", "then": "use it"}],
                "plan": ["1. write the client", "2. test it"]
            }),
        );
        assert_eq!(render(&object, None), format!("{before}{KEPT}"));
        let tight = rendered(
            &object,
            None,
            Some(Budget {
                tokens: 1,
                over: OverBudget::Elide,
            }),
        );
        assert!(
            tight
                .text
                .ends_with(&format!("mechanical-t1-0\n1 older entries elided\n{KEPT}")),
            "{}",
            tight.text
        );
        assert_eq!(tight.reduced, 1);
        assert!(!tight.fits);
    }

    /// The operator's markers (#150) ride on a row and on the plan as on a
    /// working-set line: after the entry's text. The rows as numbered with
    /// no marks carry none.
    #[test]
    fn the_operators_markers_ride_on_rows_and_the_plan() {
        use crate::meditation::render::{EDITED, flagged, rendered_marked};
        let mut object = object();
        let mut first = keeping(&["one", "two"]);
        first["plan"] = json!(["1. first", "2. second"]);
        revised(&mut object, 10, &first);
        let marks: Marks = [
            (
                EntryId::new("row-00000002").expect("an id"),
                flagged("check it"),
            ),
            (
                EntryId::new("plan-00000001").expect("an id"),
                EDITED.to_owned(),
            ),
        ]
        .into_iter()
        .collect();
        let text = rendered_marked(&object, None, None, &marks).text;
        assert!(
            text.contains(
                "1. found = one\n   see = none\n   then = none\n\
                 2. found = two\n   see = none\n   then = none [flagged: check it]\n"
            ),
            "{text}"
        );
        assert!(
            text.ends_with(
                "Your plan as you last wrote it:\n1. first\n2. second [edited by the user]\n"
            ),
            "{text}"
        );
        assert!(!numbered_marked(&object, &Marks::new()).contains("[flagged"));
    }

    /// The sentence names only the parts the summary holds.
    #[test]
    fn the_sentence_names_only_what_the_summary_holds() {
        const OPENS: &str = "The lines under <summary> are your own record from a moment ago";
        const ENDS: &str = " Nothing has changed since, so you don't need to re-read files to \
                            check what it says.";
        let mut both = object();
        assert_eq!(standing(&both, false, false), format!("{OPENS}.{ENDS}"));
        assert_eq!(
            standing(&both, true, true),
            format!(
                "{OPENS}: the files you changed, and what the user said to you, word for \
                 word.{ENDS}"
            )
        );
        revised(&mut both, 10, &json!({"plan": ["the plan"]}));
        assert_eq!(
            standing(&both, false, false),
            format!("{OPENS}: the plan you wrote for yourself at pauses.{ENDS}")
        );
        revised(&mut both, 20, &keeping(&["a"]));
        assert_eq!(
            standing(&both, true, true),
            format!(
                "{OPENS}: the lines and the plan you wrote for yourself at pauses, the files \
                 you changed, and what the user said to you, word for word.{ENDS}"
            )
        );
        let mut rows_alone = object();
        revised(&mut rows_alone, 10, &keeping(&["a"]));
        assert_eq!(
            standing(&rows_alone, false, false),
            format!("{OPENS}: the lines you wrote for yourself at pauses.{ENDS}")
        );
    }
}
