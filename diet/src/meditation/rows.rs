//! What working memory keeps of a meditation's record step: rows and a plan.
//!
//! A rebuilt context carries what working memory holds, and what the model
//! had found out or decided only in its own thinking is in neither. So,
//! under `meditation_interview`, a meditation first shows the model the
//! record the rebuilt context will carry, and the model changes it through
//! `revise_record`: each call's arguments read ([`Revision::read`]) and
//! folded into working memory ([`folded`]).
//!
//! * **A row** is three lines -- what was found or decided, the command
//!   that shows it again, what is meant to be done about it -- kept as one
//!   entry, as written. At most [`MAX_ROWS`] are live; past that the oldest
//!   retires. A `drop` of `N` retires the row numbered `N`. A row written
//!   again while it is live stays one row; written again after it was
//!   retired, it is kept again.
//! * **The plan** is one entry, and a plan written later replaces it, in
//!   whatever words: an earlier plan's too.
//!
//! The render writes them after the working set ([`section`]), the rows
//! numbered as a `drop` names them ([`numbered`]), and a rebuilt context
//! opens with one sentence saying whose record it is ([`standing`]).
//!
//! The bounds are those of the prototype this reproduces, a recorder that
//! made the same carry for another harness: twelve rows, and the lengths
//! below.

use std::fmt::Write as _;

use crate::meditation::render::Marks;
use crate::object::{Applied, Entry, EntryId, Patch, Provenance, WorkingObject};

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

/// The most rounds a meditation's record step sends.
pub const MAX_ROUNDS: usize = 4;

/// The most characters a row keeps of what was found.
pub const FOUND_CHARS: usize = 900;

/// The most characters a row keeps of its `see`, and of its `then`.
pub const FIELD_CHARS: usize = 300;

/// The most characters the plan keeps.
pub const PLAN_CHARS: usize = 2400;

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
/// first. The number is what a drop names.
#[must_use]
pub fn numbered(object: &WorkingObject) -> String {
    numbered_marked(object, &Marks::new())
}

/// [`numbered`], each row in `marks` carrying its marker after its text, as
/// a working-set line does (#150).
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
    pub keep: Vec<Kept>,
    /// The numbers of the kept lines it drops, in order.
    pub drop: Vec<i64>,
    /// The plan, one line each, in place of the plan shown.
    pub plan: Vec<String>,
}

/// One line `revise_record` keeps: what was found or decided, the command
/// that shows it again, and what is meant to be done about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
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
    /// optional. A key it does not name is passed over.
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
                Ok(Kept {
                    found,
                    see: text("see"),
                    then: text("then"),
                    written: line.to_string(),
                })
            })
            .collect::<Result<Vec<Kept>, String>>()?;
        let drop = list("drop")?
            .iter()
            .map(|number| {
                number.as_i64().ok_or_else(|| {
                    "its `drop` holds something that is not a whole number".to_owned()
                })
            })
            .collect::<Result<Vec<i64>, String>>()?;
        let plan = list("plan")?
            .iter()
            .map(|line| {
                line.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| "its `plan` holds a line that is not text".to_owned())
            })
            .collect::<Result<Vec<String>, String>>()?;
        Ok(Self { keep, drop, plan })
    }
}

/// Why a part of a `revise_record` call wrote nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unwritten {
    /// A drop naming no line the step numbered, or one no longer live.
    NoSuchRow,
    /// A line or a plan working memory would not take: a plan in the words
    /// of a live entry that is not the plan.
    Refused,
}

/// A `revise_record` call, folded: the patches it makes of working memory,
/// in the order they apply; each part of it that wrote nothing, as written;
/// and what it did, as the step tells the model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folded {
    /// The patches.
    pub patches: Vec<Patch>,
    /// What wrote nothing, and why.
    pub unwritten: Vec<(Unwritten, String)>,
    /// The rows it kept that working memory did not hold, by entry id, in
    /// the order kept.
    pub kept: Vec<EntryId>,
    /// The numbers it dropped a live row by, in the order named.
    pub dropped: Vec<i64>,
    /// Whether it wrote the plan.
    pub planned: bool,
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
fn lines_of(kept: &Kept) -> String {
    let said = |field: &Option<String>| {
        field
            .as_deref()
            .map_or_else(|| "none".to_owned(), |value| cut(value, FIELD_CHARS))
    };
    format!(
        "found = {}\nsee = {}\nthen = {}",
        cut(&kept.found, FOUND_CHARS),
        said(&kept.see),
        said(&kept.then)
    )
}

/// The patches `revision` makes of `object`: one `revise_record` call of
/// the record step logged as fork `fork` in turn `turn`, whose rows are
/// numbered by entry id in `numbered` -- those the record showed, then those
/// the step kept since -- its patches indexed from `first`, after the
/// step's earlier calls'.
///
/// In order: each number dropped retires the row numbered so; each line
/// kept is added under the next [`ROW_PREFIX`] id; the plan is added under
/// the next [`PLAN_PREFIX`] id, superseding the live plan when there is one
/// and left alone when it says the same; and, with more than [`MAX_ROWS`]
/// rows then live, the oldest retire, a row this call wrote or said again
/// counting as newer than every row it did not. A patch working memory
/// would refuse is left out and named in [`Folded::unwritten`], so the rest
/// still apply.
#[must_use]
#[allow(clippy::too_many_lines)] // the drops, the lines, the plan, then the bound, in the order they apply
pub fn folded(
    object: &WorkingObject,
    revision: &Revision,
    numbered: &[String],
    (turn, fork, first): (u32, u64, u32),
) -> Folded {
    let mut staged = object.clone();
    let mut patches = Vec::new();
    let mut unwritten = Vec::new();
    let mut kept = Vec::new();
    let mut dropped = Vec::new();
    let mut planned = false;
    let at = |patches: &[Patch]| Provenance {
        turn,
        lane: crate::formats::log::Lane::Interview.tag().to_owned(),
        fork: Some(format!("f/{fork}")),
        tangent: None,
        index: first.saturating_add(u32::try_from(patches.len()).unwrap_or(u32::MAX)),
    };
    let mut named = Vec::new();
    for &number in &revision.drop {
        let target = usize::try_from(number)
            .ok()
            .and_then(|number| numbered.get(number.checked_sub(1)?))
            .filter(|_| !named.contains(&number))
            .and_then(|id| EntryId::new(id).ok());
        named.push(number);
        let retired = target.map(|target| Patch::Retire {
            target,
            provenance: at(&patches),
        });
        match retired {
            Some(patch) if staged.apply(&patch).is_ok() => {
                patches.push(patch);
                dropped.push(number);
            }
            _ => unwritten.push((Unwritten::NoSuchRow, format!("drop {number}"))),
        }
    }
    // The rows this call wrote, or said again while they were live, by the
    // entry that holds each, in the order said.
    let mut newest: Vec<EntryId> = Vec::new();
    for line in &revision.keep {
        let added = next_id(&staged, ROW_PREFIX).map(|id| Patch::Add {
            id,
            content: lines_of(line),
            provenance: at(&patches),
        });
        let held = added.as_ref().and_then(|patch| match staged.apply(patch) {
            Ok(Applied::Created(id)) => Some((id, true)),
            Ok(Applied::Deduped(id) | Applied::Unchanged(id)) => Some((id, false)),
            _ => None,
        });
        match (added, held) {
            (Some(patch), Some((id, created))) => {
                if !newest.contains(&id) {
                    newest.push(id.clone());
                }
                if created {
                    kept.push(id);
                }
                patches.push(patch);
            }
            _ => unwritten.push((Unwritten::Refused, line.written.clone())),
        }
    }
    let said = revision.plan.join("\n");
    let said = said.trim();
    if !said.is_empty() {
        let content = cut(said, PLAN_CHARS);
        let held = plan(&staged).map(|held| (held.id.clone(), held.content.clone()));
        let same = |held: &str| held.split_whitespace().eq(content.split_whitespace());
        let patch = next_id(&staged, PLAN_PREFIX).map(|id| match &held {
            Some((voids, _)) => Patch::Supersede {
                id,
                content: content.clone(),
                voids: voids.clone(),
                provenance: at(&patches),
                refuted: None,
            },
            None => Patch::Add {
                id,
                content: content.clone(),
                provenance: at(&patches),
            },
        });
        match patch {
            // The plan as it stands, said again: nothing to write.
            _ if held.as_ref().is_some_and(|(_, held)| same(held)) => {}
            Some(patch) if staged.apply(&patch).is_ok() => {
                patches.push(patch);
                planned = true;
            }
            _ => unwritten.push((Unwritten::Refused, said.to_owned())),
        }
    }
    for target in past_the_bound(&staged, &newest) {
        let patch = Patch::Retire {
            target,
            provenance: at(&patches),
        };
        if staged.apply(&patch).is_ok() {
            patches.push(patch);
        }
    }
    Folded {
        patches,
        unwritten,
        kept,
        dropped,
        planned,
    }
}

/// The live rows of `object` past [`MAX_ROWS`], the oldest first: what the
/// bound retires. A row in `newest`, one the call wrote or said again, is
/// newer than every row not in it, so the bound reaches one only when the
/// call itself holds more rows than the bound. A row the operator wrote
/// changes only by the operator (#150), so the bound passes over it.
fn past_the_bound(object: &WorkingObject, newest: &[EntryId]) -> Vec<EntryId> {
    let live: Vec<EntryId> = rows(object).map(|row| row.id.clone()).collect();
    let past = live.len().saturating_sub(MAX_ROWS);
    live.iter()
        .filter(|id| !newest.contains(id))
        .chain(newest.iter().filter(|id| live.contains(id)))
        .filter(|id| !object.by_operator(id))
        .take(past)
        .cloned()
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
        FIELD_CHARS, FOUND_CHARS, Folded, MAX_ROWS, PLAN_CHARS, Revision, Unwritten, folded,
        numbered, rows, standing,
    };
    use crate::meditation::render::{Budget, OverBudget, render, rendered};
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

    /// `arguments`, a `revise_record` call's, folded into `object` as the
    /// one call of the record step logged as `fork`, over the rows numbered
    /// as the record shows them.
    fn revised(object: &mut WorkingObject, fork: u64, arguments: &serde_json::Value) -> Folded {
        let numbered: Vec<String> = rows(object).map(|row| row.id.as_str().to_owned()).collect();
        let revision = Revision::read(&arguments.to_string()).expect("a revision");
        let folded = folded(object, &revision, &numbered, (1, fork, 0));
        object
            .apply_turn(&folded.patches)
            .expect("the patches apply as one turn");
        folded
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

    fn five_lines(about: &str) -> serde_json::Value {
        json!({"keep": (1..=5)
            .map(|n| json!({"found": format!("{about} {n}"), "see": "none", "then": "go on"}))
            .collect::<Vec<_>>()})
    }

    /// The arguments are read, each part optional and a key the tool does
    /// not name passed over; arguments the tool does not take are refused,
    /// saying why.
    #[test]
    fn a_revision_is_read_or_refused_saying_why() {
        assert_eq!(Revision::read("{}"), Ok(Revision::default()));
        assert_eq!(
            Revision::read(r#"{"keep":[{"found":"a","see":"cat a","extra":1}],"drop":[2],"plan":["go"],"why":"x"}"#)
                .map(|revision| (revision.keep.len(), revision.drop, revision.plan)),
            Ok((1, vec![2], vec!["go".to_owned()]))
        );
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
    /// first, as a drop names them.
    #[test]
    fn lines_and_the_plan_become_entries_as_written() {
        let mut object = object();
        let folded = revised(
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
        assert!(folded.unwritten.is_empty(), "{folded:?}");
        assert!(folded.planned);
        assert_eq!(
            folded.kept,
            [
                EntryId::new("row-00000001").expect("an id"),
                EntryId::new("row-00000002").expect("an id")
            ]
        );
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
        for patch in &folded.patches {
            let from = patch.provenance();
            assert_eq!(
                (from.turn, from.lane.as_str(), from.fork.as_deref()),
                (1, "interview", Some("f/42"))
            );
        }
        assert_eq!(
            numbered(&object),
            "1. found = the port is 8080\n   see = cat server.toml\n   then = use it\n\
             2. found = two workers\n   see = none\n   then = none"
        );
    }

    /// A drop retires the row numbered so, and one that names no such row
    /// writes nothing; a plan written later supersedes the plan, and the
    /// same plan said again is left as it is.
    #[test]
    fn a_drop_retires_the_row_numbered_and_a_later_plan_replaces_the_plan() {
        let mut object = object();
        let mut first = keeping(&["one", "two", "three"]);
        first["plan"] = json!(["the first plan"]);
        revised(&mut object, 10, &first);
        let folded = revised(
            &mut object,
            20,
            &json!({"drop": [2, 2, 7], "keep": [{"found": "four"}], "plan": ["the second plan"]}),
        );
        assert_eq!(
            folded.unwritten,
            [
                (Unwritten::NoSuchRow, "drop 2".to_owned()),
                (Unwritten::NoSuchRow, "drop 7".to_owned()),
            ]
        );
        assert_eq!(folded.dropped, [2]);
        let shown: Vec<&str> = rows(&object).map(|row| row.id.as_str()).collect();
        assert_eq!(shown, ["row-00000001", "row-00000003", "row-00000004"]);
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
        let folded = revised(&mut object, 30, &json!({"plan": ["the  second plan"]}));
        assert!(folded.patches.is_empty(), "{folded:?}");
        assert!(folded.unwritten.is_empty() && !folded.planned, "{folded:?}");
    }

    /// A drop that names several rows retires each it names that is
    /// numbered, and names each number that is not.
    #[test]
    fn a_drop_of_several_rows_retires_each() {
        let mut object = object();
        revised(&mut object, 10, &keeping(&["one", "two", "three", "four"]));
        let folded = revised(&mut object, 20, &json!({"drop": [1, 3, 9]}));
        assert_eq!(
            folded.unwritten,
            [(Unwritten::NoSuchRow, "drop 9".to_owned())]
        );
        let found: Vec<&str> = rows(&object)
            .filter_map(|row| row.content.lines().next())
            .collect();
        assert_eq!(found, ["found = two", "found = four"]);
    }

    /// The step numbers the rows it keeps after those the record showed,
    /// so a later call drops one an earlier call kept by that number; and
    /// a call's patches are indexed after the step's earlier calls'.
    #[test]
    fn a_later_call_drops_a_line_an_earlier_one_kept() {
        let mut object = object();
        revised(&mut object, 10, &keeping(&["one"]));
        let mut numbered: Vec<String> = rows(&object)
            .map(|row| row.id.as_str().to_owned())
            .collect();
        let first = folded(
            &object,
            &Revision::read(&keeping(&["two", "three"]).to_string()).expect("a revision"),
            &numbered,
            (2, 20, 0),
        );
        object.apply_turn(&first.patches).expect("applied");
        numbered.extend(first.kept.iter().map(|id| id.as_str().to_owned()));
        assert_eq!(numbered.len(), 3);
        let second = folded(
            &object,
            &Revision::read(r#"{"drop":[3]}"#).expect("a revision"),
            &numbered,
            (2, 20, 2),
        );
        assert_eq!(second.dropped, [3]);
        assert_eq!(
            second.patches.first().map(|patch| patch.provenance().index),
            Some(2)
        );
        object.apply_turn(&second.patches).expect("applied");
        let found: Vec<&str> = rows(&object)
            .filter_map(|row| row.content.lines().next())
            .collect();
        assert_eq!(found, ["found = one", "found = two"]);
    }

    /// At most twelve rows are live: past that the oldest retire.
    #[test]
    fn past_twelve_rows_the_oldest_retire() {
        let mut object = object();
        for (fork, about) in [(10, "a"), (20, "b"), (30, "c")] {
            revised(&mut object, fork, &five_lines(about));
        }
        let shown: Vec<&str> = rows(&object).map(|row| row.id.as_str()).collect();
        assert_eq!(shown.len(), MAX_ROWS);
        assert_eq!(shown[0], "row-00000004");
        assert_eq!(shown[11], "row-00000015");
        assert_eq!(numbered(&object).lines().count(), MAX_ROWS * 3);
        assert!(numbered(&object).contains("\n12. found = c 5\n   see = none"));
    }

    /// A call of more lines than the tool asks for keeps them in the order
    /// written, past the ninth too, and the bound retires the first of
    /// them.
    #[test]
    fn a_call_of_many_lines_keeps_them_in_the_order_written() {
        let mut object = object();
        let found: Vec<String> = (1..=14).map(|n| format!("fact {n}")).collect();
        let found: Vec<&str> = found.iter().map(String::as_str).collect();
        revised(&mut object, 10, &keeping(&found));
        let kept: Vec<&str> = rows(&object)
            .filter_map(|row| row.content.lines().next())
            .collect();
        let written: Vec<String> = (3..=14).map(|n| format!("found = fact {n}")).collect();
        assert_eq!(kept, written);
    }

    /// An entry that supersedes a row is that row, and one that supersedes
    /// the plan is the plan, whoever wrote it: an audit's `UPDATE`, the
    /// operator's edit. It is shown where the row or the plan is and not in
    /// the working set, a drop reaches it, and the next plan supersedes it,
    /// so one plan is carried.
    #[test]
    fn an_entry_that_supersedes_a_row_or_the_plan_is_one() {
        let mut object = object();
        let mut first = keeping(&["one", "two"]);
        first["plan"] = json!(["the first plan"]);
        revised(&mut object, 10, &first);
        let corrected = |id: &str, content: &str, voids: &str, lane: &str| Patch::Supersede {
            id: EntryId::new(id).expect("an id"),
            content: content.to_owned(),
            voids: EntryId::new(voids).expect("an id"),
            provenance: Provenance {
                turn: 2,
                lane: lane.to_owned(),
                fork: None,
                tangent: None,
                index: 0,
            },
            refuted: None,
        };
        object
            .apply(&corrected(
                "audit-12-1",
                "found = one, as the audit has it",
                "row-00000001",
                "audit",
            ))
            .expect("the audit's update");
        object
            .apply(&corrected(
                "user-14",
                "the operator's plan",
                "plan-00000001",
                "operator",
            ))
            .expect("the operator's edit");
        let shown: Vec<&str> = rows(&object).map(|row| row.id.as_str()).collect();
        assert_eq!(shown, ["audit-12-1", "row-00000002"]);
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
        let folded = revised(
            &mut object,
            20,
            &json!({"drop": [1], "plan": ["the second plan"]}),
        );
        assert!(folded.unwritten.is_empty(), "{folded:?}");
        let live: Vec<&str> = object.live().map(|entry| entry.id.as_str()).collect();
        assert_eq!(live, ["plan-00000002", "row-00000002"]);
    }

    /// A row the operator wrote, by an edit, changes only by the operator
    /// (#150), so the bound passes over it and retires the oldest row the
    /// model wrote.
    #[test]
    fn the_bound_passes_over_a_row_the_operator_wrote() {
        let mut object = object();
        revised(&mut object, 10, &five_lines("a"));
        object
            .apply(&Patch::Supersede {
                id: EntryId::new("user-14").expect("an id"),
                content: "found = a 1, as the user has it".to_owned(),
                voids: EntryId::new("row-00000001").expect("an id"),
                provenance: Provenance {
                    turn: 2,
                    lane: crate::object::OPERATOR.to_owned(),
                    fork: None,
                    tangent: None,
                    index: 0,
                },
                refuted: None,
            })
            .expect("the operator's edit");
        for (fork, about) in [(20, "b"), (30, "c")] {
            revised(&mut object, fork, &five_lines(about));
        }
        let found: Vec<&str> = rows(&object)
            .filter_map(|row| row.content.lines().next())
            .collect();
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
        let folded = revised(&mut object, 30, &json!({"plan": ["plan A"]}));
        assert!(folded.unwritten.is_empty() && folded.planned, "{folded:?}");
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
        let first_lines = |object: &WorkingObject| -> Vec<String> {
            rows(object)
                .filter_map(|row| row.content.lines().next())
                .map(str::to_owned)
                .collect()
        };
        let mut dropped = object();
        revised(&mut dropped, 10, &keeping(&["the port is 8080"]));
        revised(&mut dropped, 20, &json!({"drop": [1]}));
        let folded = revised(
            &mut dropped,
            30,
            &keeping(&["the port is 8080", "the host is local"]),
        );
        assert!(folded.unwritten.is_empty(), "{folded:?}");
        assert_eq!(folded.kept.len(), 2);
        assert_eq!(
            first_lines(&dropped),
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
        let folded = revised(
            &mut bounded,
            40,
            &json!({"keep": [{"found": "a 1", "see": "none", "then": "go on"}]}),
        );
        assert!(folded.unwritten.is_empty(), "{folded:?}");
        let found = first_lines(&bounded);
        assert_eq!(found.len(), MAX_ROWS);
        assert_eq!(found.last().map(String::as_str), Some("found = a 1"));
    }

    /// A row said again while it is live stays one row, and the bound
    /// does not retire it in the fold that said it: a row the call wrote
    /// counts as newer than every row it did not. It is no row the call
    /// kept.
    #[test]
    fn a_row_said_again_while_live_is_one_row_the_bound_leaves() {
        let mut object = object();
        for (fork, about) in [(10, "a"), (20, "b")] {
            revised(&mut object, fork, &five_lines(about));
        }
        revised(&mut object, 30, &keeping(&["c 1", "c 2"]));
        let folded = revised(
            &mut object,
            40,
            &json!({"keep": [{"found": "a 1", "see": "none", "then": "go on"}, {"found": "d 1"}]}),
        );
        assert!(folded.unwritten.is_empty(), "{folded:?}");
        assert_eq!(folded.kept.len(), 1, "{folded:?}");
        let found: Vec<&str> = rows(&object)
            .filter_map(|row| row.content.lines().next())
            .collect();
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
        let folded = revised(&mut carried, 3, &after);
        assert!(folded.unwritten.is_empty(), "{folded:?}");
        let mut again = keeping(&["e 1"]);
        again["plan"] = json!(["the plan at 60"]);
        let folded = revised(&mut carried, 60, &again);
        assert!(folded.unwritten.is_empty(), "{folded:?}");
        // The two oldest carried rows retired, and the two new ones last.
        let found: Vec<&str> = rows(&carried)
            .filter_map(|row| row.content.lines().next())
            .collect();
        let written: Vec<String> = [
            "a 3", "a 4", "a 5", "b 1", "b 2", "b 3", "b 4", "b 5", "c 1", "c 2", "d 1", "e 1",
        ]
        .map(|about| format!("found = {about}"))
        .into();
        assert_eq!(found, written);
        assert_eq!(
            super::plan(&carried).map(|plan| plan.content.as_str()),
            Some("the plan at 60")
        );
    }

    /// A row and a plan are kept to the recorder's lengths.
    #[test]
    fn a_long_call_is_cut_to_its_bounds() {
        let mut object = object();
        let long = |n: usize| "x".repeat(n);
        revised(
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
    }

    /// A plan working memory would not take -- in the words of a live entry
    /// that is not the plan -- is named as the model wrote it, not as the
    /// entry the fold made of it: whole, not cut to its bound.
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
        let folded = revised(&mut object, 20, &json!({ "plan": [written.clone()] }));
        assert_eq!(folded.unwritten, [(Unwritten::Refused, written)]);
        assert!(!folded.planned);
        assert_eq!(
            super::plan(&object).map(|plan| plan.content.as_str()),
            Some("the first plan")
        );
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
    /// working-set line: after the entry's text. The rows as numbered alone
    /// carry none.
    #[test]
    fn the_operators_markers_ride_on_rows_and_the_plan() {
        use crate::meditation::render::{EDITED, Marks, flagged, rendered_marked};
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
        assert!(!numbered(&object).contains("[flagged"));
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
