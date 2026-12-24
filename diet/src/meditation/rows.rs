//! The interview a meditation asks before it rebuilds the context, and what
//! working memory keeps of its answers: rows and a plan.
//!
//! A rebuilt context carries what working memory holds, and what the model
//! had found out or decided only in its own thinking is in neither. So,
//! under `meditation_interview`, a meditation first asks the model for it on
//! the conversation as it stands ([`ask`]), and folds the answer
//! ([`folded`]):
//!
//! * **A row** is three lines -- what was found or decided, the command
//!   that shows it again, what is meant to be done about it -- kept as one
//!   entry, as written. At most [`MAX_ROWS`] are live; past that the oldest
//!   retires. `drop N` retires the row the ask showed as `N`. A row written
//!   again while it is live stays one row; written again after it was
//!   retired, it is kept again. One that only repeats the ask's own example
//!   says nothing, and is not kept (#20).
//! * **The plan** is one entry, and a plan written later replaces it, in
//!   whatever words: an earlier plan's too.
//!
//! The render writes them after the working set ([`section`]), in the lines
//! the ask shows them in ([`numbered`]), and a rebuilt context opens with
//! one sentence saying whose record it is ([`standing`]).
//!
//! The bounds are those of the prototype this reproduces, a recorder that
//! made the same carry for another harness: twelve rows, and the lengths
//! below.

use std::fmt::Write as _;

use crate::dogma::{FillError, Hole, Template};
use crate::formats::rows::{Answer, Part, Row};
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

/// `entry` of `object`, then each entry its supersede links lead back to,
/// the first one written last.
pub(super) fn written_over<'a>(object: &'a WorkingObject, entry: &'a Entry) -> Vec<&'a Entry> {
    // A dump read back could link round; nothing walks a link twice.
    let mut seen = vec![entry];
    while let Some(older) = seen
        .last()
        .and_then(|at| at.supersedes.as_ref())
        .and_then(|id| object.entry(id))
        .filter(|older| !seen.iter().any(|entry| entry.id == older.id))
    {
        seen.push(older);
    }
    seen
}

/// The id `entry` of `object` was first written under: the one at the end
/// of the supersede links that lead back from it, its own when it
/// supersedes nothing.
fn first_written<'a>(object: &'a WorkingObject, entry: &'a Entry) -> &'a EntryId {
    written_over(object, entry)
        .last()
        .map_or(&entry.id, |first| &first.id)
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

/// The live rows of `object` as the ask and the render show them: each
/// under its number, from 1, oldest first.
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

/// The interview over `object`: the pinned ask it puts, its text, and the
/// rows it shows, by entry id, in the order it numbers them -- what `drop N`
/// names.
///
/// # Errors
///
/// [`FillError`] when the pinned text and its declared holes disagree, which
/// the dogma's own tests hold they do not.
pub fn ask(object: &WorkingObject) -> Result<(Template, String, Vec<String>), FillError> {
    let shown: Vec<String> = rows(object).map(|row| row.id.as_str().to_owned()).collect();
    if shown.is_empty() {
        let template = Template::MeditationInterview;
        return Ok((template, template.fill(&[])?, shown));
    }
    let template = Template::MeditationInterviewKept;
    let text = template.fill(&[(Hole::Items, &numbered(object))])?;
    Ok((template, text, shown))
}

/// Why a part of an answer wrote nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unwritten {
    /// Text that is no row, drop or plan.
    Text,
    /// `NONE`.
    None,
    /// A drop naming no row the ask showed, or one no longer live.
    NoSuchRow,
    /// A row that repeats the ask's own example.
    Example,
    /// A row or a plan working memory would not take: a plan in the words
    /// of a live entry that is not the plan.
    Refused,
}

/// An answer, folded: the patches it makes of working memory, in the order
/// they apply, and each part of it that wrote nothing, as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folded {
    /// The patches.
    pub patches: Vec<Patch>,
    /// What wrote nothing, and why.
    pub unwritten: Vec<(Unwritten, String)>,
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

/// Whether `row` found only what the ask's own example of a row says is to be
/// written there: those words, or as many of them from the first on, whatever
/// their case and punctuation. The example is read out of the ask itself,
/// which is the same in both of its templates. A finding that shares some of
/// its words is a finding.
fn repeats_the_example(row: &Row) -> bool {
    use crate::tfidf::tokens;
    let asked = crate::formats::rows::parse(Template::MeditationInterview.text());
    let example = asked
        .iter()
        .flat_map(|asked| &asked.parts)
        .find_map(|part| {
            let Part::Row(example) = part else {
                return None;
            };
            Some(tokens(&example.found))
        });
    let found = tokens(&row.found);
    !found.is_empty() && example.is_some_and(|example| example.starts_with(&found))
}

/// A row as its entry holds it: three lines, a field the row does not say
/// written `none`.
fn lines_of(row: &Row) -> String {
    let said = |field: &Option<String>| {
        field
            .as_deref()
            .map_or_else(|| "none".to_owned(), |value| cut(value, FIELD_CHARS))
    };
    format!(
        "found = {}\nsee = {}\nthen = {}",
        cut(&row.found, FOUND_CHARS),
        said(&row.see),
        said(&row.then)
    )
}

/// The patches `answer` makes of `object`, the answer to the interview fork
/// logged at `fork` in turn `turn`, which showed the rows `shown`
/// ([`ask`]).
///
/// In order: each `drop N` retires the row shown as `N`; each row is added
/// under the next [`ROW_PREFIX`] id; the plan is added under the next
/// [`PLAN_PREFIX`] id, superseding the live plan when there is one and left
/// alone when it says the same; and, with more than [`MAX_ROWS`] rows then
/// live, the oldest retire, a row this answer wrote or said again counting
/// as newer than every row it did not. A row that repeats the ask's own
/// example is left out, and so is a patch working memory would refuse: each
/// is named in [`Folded::unwritten`], and the rest still apply.
#[must_use]
pub fn folded(
    object: &WorkingObject,
    answer: &Answer,
    shown: &[String],
    (turn, fork): (u32, u64),
) -> Folded {
    let mut staged = object.clone();
    let mut patches = Vec::new();
    let mut unwritten = Vec::new();
    let at = |patches: &[Patch]| Provenance {
        turn,
        lane: crate::formats::log::Lane::Interview.tag().to_owned(),
        fork: Some(format!("f/{fork}")),
        tangent: None,
        index: u32::try_from(patches.len()).unwrap_or(u32::MAX),
    };
    let mut dropped = Vec::new();
    for part in &answer.parts {
        match part {
            Part::Drop { number, line } => {
                let target = usize::try_from(*number)
                    .ok()
                    .and_then(|number| shown.get(number.checked_sub(1)?))
                    .filter(|_| !dropped.contains(number))
                    .and_then(|id| EntryId::new(id).ok());
                dropped.push(*number);
                let retired = target.map(|target| Patch::Retire {
                    target,
                    provenance: at(&patches),
                });
                match retired {
                    Some(patch) if staged.apply(&patch).is_ok() => patches.push(patch),
                    _ => unwritten.push((Unwritten::NoSuchRow, line.clone())),
                }
            }
            Part::None { line } => unwritten.push((Unwritten::None, line.clone())),
            Part::Text(passage) => unwritten.push((Unwritten::Text, passage.clone())),
            Part::Row(_) => {}
        }
    }
    let written = answer.parts.iter().filter_map(|part| match part {
        Part::Row(row) => Some(row),
        _ => None,
    });
    // The rows this answer wrote, or said again while they were live, by
    // the entry that holds each, in the order said.
    let mut newest: Vec<EntryId> = Vec::new();
    for row in written {
        if repeats_the_example(row) {
            unwritten.push((Unwritten::Example, row.written.clone()));
            continue;
        }
        let content = lines_of(row);
        let added = next_id(&staged, ROW_PREFIX).map(|id| Patch::Add {
            id,
            content: content.clone(),
            provenance: at(&patches),
        });
        let held = added.as_ref().and_then(|patch| match staged.apply(patch) {
            Ok(Applied::Created(id) | Applied::Deduped(id) | Applied::Unchanged(id)) => Some(id),
            _ => None,
        });
        match (added, held) {
            (Some(patch), Some(id)) => {
                if !newest.contains(&id) {
                    newest.push(id);
                }
                patches.push(patch);
            }
            _ => unwritten.push((Unwritten::Refused, row.written.clone())),
        }
    }
    if let Some(said) = answer.plan.as_deref() {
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
            Some(patch) if staged.apply(&patch).is_ok() => patches.push(patch),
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
    Folded { patches, unwritten }
}

/// The live rows of `object` past [`MAX_ROWS`], the oldest first: what the
/// bound retires. A row in `newest`, one the answer wrote or said again, is
/// newer than every row not in it, so the bound reaches one only when the
/// answer itself holds more rows than the bound. A row the operator wrote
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

/// What a rebuilt context's changed files are, all the model's.
pub const CHANGED_BY_YOU: &str = "the files you changed";

/// The same, where some had changed before the session began.
pub const CHANGED: &str = "the files that changed";

/// The sentence a rebuilt context opens with: whose record the summary is,
/// what it holds, and that nothing has changed since. It names only the
/// parts the summary does hold: the rows `object` holds, its plan, or both;
/// `changed`, what the lines of changed files name ([`CHANGED_BY_YOU`] or
/// [`CHANGED`]); `said`, the user's messages, verbatim. Where the files may have changed since, as in a
/// session that has just gone on from another's end, it does not say that
/// nothing has: `sure` is false.
#[must_use]
pub fn standing(
    object: &WorkingObject,
    changed: Option<&'static str>,
    said: bool,
    sure: bool,
) -> String {
    let kept = match (rows(object).next().is_some(), plan(object).is_some()) {
        (true, true) => Some("the lines and the plan you wrote for yourself at pauses"),
        (true, false) => Some("the lines you wrote for yourself at pauses"),
        (false, true) => Some("the plan you wrote for yourself at pauses"),
        (false, false) => None,
    };
    let parts: Vec<&str> = [
        kept,
        changed,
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
    let mut sentence =
        format!("The lines under <summary> are your own record from a moment ago{holds}.");
    if sure {
        sentence.push_str(
            " Nothing has changed since, so you don't need to re-read files to check what it \
             says.",
        );
    }
    sentence
}

#[cfg(test)]
mod tests {
    use super::{
        CHANGED_BY_YOU, FIELD_CHARS, FOUND_CHARS, Folded, MAX_ROWS, PLAN_CHARS, Unwritten, ask,
        folded, numbered, rows, standing,
    };
    use crate::dogma::Template;
    use crate::meditation::render::{Budget, OverBudget, render, rendered};
    use crate::object::{EntryId, EntryState, Patch, Provenance, WorkingObject};

    fn object() -> WorkingObject {
        let start = r#"{"source":{"kind":"live"},"record":"start","regime":{"arm":"baseline","dogma_version":0,"substrates":[{"id":"local","engine":{"name":"a-runtime","version_or_digest":"1.0"},"weights":{"kind":"digest","sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"},"hardware_fingerprint":"aaa9402664f1a41f40ebbc52c9993eb66aeb366602958fdfaa283b71e64db123","sampler_card":{"seed":0},"reasoning":"on"}]}}"#;
        WorkingObject::open(
            crate::formats::record::parse(start)
                .expect("a record")
                .regime()
                .clone(),
        )
    }

    /// `answer` folded into `object` as the answer to the interview fork at
    /// `fork`, over the rows its ask would have shown.
    fn answered(object: &mut WorkingObject, fork: u64, answer: &str) -> Folded {
        let (_, _, shown) = ask(object).expect("an ask");
        let answer = crate::formats::rows::parse(answer).expect("an answer");
        let folded = folded(object, &answer, &shown, (1, fork));
        object
            .apply_turn(&folded.patches)
            .expect("the patches apply as one turn");
        folded
    }

    fn live(object: &WorkingObject) -> Vec<(&str, &str)> {
        object
            .live()
            .map(|entry| (entry.id.as_str(), entry.content.as_str()))
            .collect()
    }

    fn five_rows(about: &str) -> String {
        use std::fmt::Write as _;
        let mut answer = String::new();
        for n in 1..=5 {
            let _ = write!(answer, "found = {about} {n}\nsee = none\nthen = go on\n\n");
        }
        answer
    }

    /// A row is an entry of its three lines, a field it does not say
    /// written `none`; the plan is an entry as written; each is the
    /// interview lane's, from its fork. The next ask shows the rows
    /// numbered, oldest first, and names them in that order.
    #[test]
    fn rows_and_the_plan_become_entries_as_written() {
        let mut object = object();
        let (template, text, shown) = ask(&object).expect("an ask");
        assert_eq!(template, Template::MeditationInterview);
        assert_eq!(text, Template::MeditationInterview.text());
        assert!(shown.is_empty());
        let folded = answered(
            &mut object,
            42,
            "found = the port is 8080\nsee = cat server.toml\nthen = use it\n\n\
             found = two workers\n\nPLAN\n1. write the client\n2. test it\n",
        );
        assert!(folded.unwritten.is_empty(), "{folded:?}");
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
        let (template, text, shown) = ask(&object).expect("an ask");
        assert_eq!(template, Template::MeditationInterviewKept);
        assert_eq!(shown, ["row-00000001", "row-00000002"]);
        assert!(
            text.contains(
                "These are the lines you have kept so far:\n\
                 1. found = the port is 8080\n   see = cat server.toml\n   then = use it\n\
                 2. found = two workers\n   see = none\n   then = none\n\
                 First: is there anything you have found out or decided since those lines"
            ),
            "{text}"
        );
    }

    /// #20: a row that repeats the ask's own example says nothing: it is left
    /// out, and named as written. One that says something is kept, whatever
    /// words of the example it uses.
    #[test]
    fn a_row_that_repeats_the_asks_example_is_left_out() {
        let example = "found = what you found or decided, in one sentence, with the exact names \
                       and values\nsee = the command that shows it again, or none if no command \
                       shows it\nthen = what you mean to do about it, in a few words";
        for template in [
            Template::MeditationInterview,
            Template::MeditationInterviewKept,
        ] {
            assert!(template.text().contains(example), "{}", template.name());
        }
        let folded = answered(&mut object(), 10, example);
        assert!(folded.patches.is_empty(), "{folded:?}");
        for copied in [
            example,
            "found = What you found or decided, in one sentence, with the exact names and values.",
            "found = <what you found or decided>\nsee = cat server.toml",
        ] {
            let mut object = object();
            let folded = answered(
                &mut object,
                10,
                &format!("{copied}\n\nfound = the port is 8080\n\nPLAN\n1. go on\n"),
            );
            assert_eq!(folded.unwritten, [(Unwritten::Example, copied.to_owned())]);
            let found: Vec<&str> = rows(&object)
                .filter_map(|row| row.content.lines().next())
                .collect();
            assert_eq!(found, ["found = the port is 8080"], "{copied}");
        }
        for said in [
            "what you found or decided is not in the log",
            "in one sentence, the port is 8080",
            "the exact names and values are in server.toml",
        ] {
            let mut object = object();
            let folded = answered(&mut object, 10, &format!("found = {said}\n"));
            assert!(folded.unwritten.is_empty(), "{folded:?}");
            assert_eq!(rows(&object).count(), 1, "{said}");
        }
    }

    /// `drop N` retires the row the ask showed as `N`, and one that names
    /// no such row writes nothing; a plan written later supersedes the
    /// plan, and the same plan said again is left as it is.
    #[test]
    fn a_drop_retires_the_row_shown_and_a_later_plan_replaces_the_plan() {
        let mut object = object();
        answered(
            &mut object,
            10,
            "found = one\n\nfound = two\n\nfound = three\n\nPLAN\nthe first plan\n",
        );
        let folded = answered(
            &mut object,
            20,
            "drop 2\ndrop 2 again\ndrop 7\n\nfound = four\n\nPLAN\nthe second plan\n",
        );
        assert_eq!(
            folded.unwritten,
            [
                (Unwritten::NoSuchRow, "drop 2 again".to_owned()),
                (Unwritten::NoSuchRow, "drop 7".to_owned()),
            ]
        );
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
        // Nothing new, and the plan as it stands: nothing is written.
        let folded = answered(&mut object, 30, "NONE\n\nPLAN\nthe  second plan\n");
        assert!(folded.patches.is_empty(), "{folded:?}");
        assert_eq!(folded.unwritten, [(Unwritten::None, "NONE".to_owned())]);
    }

    /// A drop that names several rows retires each it names that the ask
    /// showed, and names the line for each that it did not.
    #[test]
    fn a_drop_of_several_rows_retires_each() {
        let mut object = object();
        answered(
            &mut object,
            10,
            "found = one\n\nfound = two\n\nfound = three\n\nfound = four\n",
        );
        let folded = answered(&mut object, 20, "drop 1, 3 and 9\n");
        assert_eq!(
            folded.unwritten,
            [(Unwritten::NoSuchRow, "drop 1, 3 and 9".to_owned())]
        );
        let found: Vec<&str> = rows(&object)
            .filter_map(|row| row.content.lines().next())
            .collect();
        assert_eq!(found, ["found = two", "found = four"]);
    }

    /// At most twelve rows are live: past that the oldest retire.
    #[test]
    fn past_twelve_rows_the_oldest_retire() {
        let mut object = object();
        for (fork, about) in [(10, "a"), (20, "b"), (30, "c")] {
            answered(&mut object, fork, &five_rows(about));
        }
        let shown: Vec<&str> = rows(&object).map(|row| row.id.as_str()).collect();
        assert_eq!(shown.len(), MAX_ROWS);
        assert_eq!(shown[0], "row-00000004");
        assert_eq!(shown[11], "row-00000015");
        assert_eq!(numbered(&object).lines().count(), MAX_ROWS * 3);
        assert!(numbered(&object).contains("\n12. found = c 5\n   see = none"));
    }

    /// An answer of more rows than the ask asks for keeps them in the order
    /// written, past the ninth too, and the bound retires the first of them.
    #[test]
    fn an_answer_of_many_rows_keeps_them_in_the_order_written() {
        use std::fmt::Write as _;
        let mut object = object();
        let mut answer = String::new();
        for n in 1..=14 {
            let _ = write!(answer, "found = fact {n}\n\n");
        }
        answered(&mut object, 10, &answer);
        let found: Vec<&str> = rows(&object)
            .filter_map(|row| row.content.lines().next())
            .collect();
        let written: Vec<String> = (3..=14).map(|n| format!("found = fact {n}")).collect();
        assert_eq!(found, written);
    }

    /// An entry that supersedes a row is that row, and one that supersedes
    /// the plan is the plan, whoever wrote it: an audit's `UPDATE`, the
    /// operator's edit. It is shown where the row or the plan is and not in
    /// the working set, `drop N` reaches it, and the next plan supersedes
    /// it, so one plan is carried.
    #[test]
    fn an_entry_that_supersedes_a_row_or_the_plan_is_one() {
        let mut object = object();
        answered(
            &mut object,
            10,
            "found = one\n\nfound = two\n\nPLAN\nthe first plan\n",
        );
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
        let folded = answered(&mut object, 20, "drop 1\n\nPLAN\nthe second plan\n");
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
        answered(&mut object, 10, &five_rows("a"));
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
            answered(&mut object, fork, &five_rows(about));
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
        answered(&mut object, 10, "NONE\n\nPLAN\nplan A\n");
        answered(&mut object, 20, "NONE\n\nPLAN\nplan B\n");
        let folded = answered(&mut object, 30, "NONE\n\nPLAN\nplan A\n");
        assert_eq!(folded.unwritten, [(Unwritten::None, "NONE".to_owned())]);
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

    /// A row said again after it was retired, by `drop N` or by the bound,
    /// is kept again, as the newest row; the answer's other rows are kept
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
        answered(&mut dropped, 10, "found = the port is 8080\n");
        answered(&mut dropped, 20, "drop 1\n");
        let folded = answered(
            &mut dropped,
            30,
            "found = the port is 8080\n\nfound = the host is local\n",
        );
        assert!(folded.unwritten.is_empty(), "{folded:?}");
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
            answered(&mut bounded, fork, &five_rows(about));
        }
        let folded = answered(&mut bounded, 40, "found = a 1\nsee = none\nthen = go on\n");
        assert!(folded.unwritten.is_empty(), "{folded:?}");
        let found = first_lines(&bounded);
        assert_eq!(found.len(), MAX_ROWS);
        assert_eq!(found.last().map(String::as_str), Some("found = a 1"));
    }

    /// A row said again while it is live stays one row, and the bound
    /// does not retire it in the fold that said it: a row the answer wrote
    /// counts as newer than every row it did not.
    #[test]
    fn a_row_said_again_while_live_is_one_row_the_bound_leaves() {
        let mut object = object();
        for (fork, about) in [(10, "a"), (20, "b")] {
            answered(&mut object, fork, &five_rows(about));
        }
        answered(&mut object, 30, "found = c 1\n\nfound = c 2\n");
        let folded = answered(
            &mut object,
            40,
            "found = a 1\nsee = none\nthen = go on\n\nfound = d 1\n",
        );
        assert!(folded.unwritten.is_empty(), "{folded:?}");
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
    /// numbered from what working memory holds, so an answer there is
    /// numbered after the rows it carried, is shown newest last and leaves
    /// the carried rows to the bound, and a `seq` the first session also
    /// used names nothing already held.
    #[test]
    fn rows_and_the_plan_are_numbered_from_working_memory_not_the_fork() {
        let mut first = object();
        for (fork, about) in [(40, "a"), (50, "b")] {
            answered(&mut first, fork, &five_rows(about));
        }
        answered(
            &mut first,
            60,
            "found = c 1\n\nfound = c 2\n\nPLAN\nthe carried plan\n",
        );
        let mut carried =
            WorkingObject::from_dump(first.regime().clone(), &first.dump()).expect("it reads");
        let folded = answered(
            &mut carried,
            3,
            "found = d 1\n\nPLAN\nthe plan after the carry\n",
        );
        assert!(folded.unwritten.is_empty(), "{folded:?}");
        let folded = answered(&mut carried, 60, "found = e 1\n\nPLAN\nthe plan at 60\n");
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
    fn a_long_answer_is_cut_to_its_bounds() {
        let mut object = object();
        let long = |n: usize| "x".repeat(n);
        answered(
            &mut object,
            10,
            &format!(
                "found = {}\nsee = {}\nthen = {}\nPLAN\n{}\n",
                long(FOUND_CHARS + 50),
                long(FIELD_CHARS + 50),
                long(FIELD_CHARS + 50),
                long(PLAN_CHARS + 50)
            ),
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
        answered(&mut object, 10, "NONE\n\nPLAN\nthe first plan\n");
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
        let folded = answered(&mut object, 20, &format!("PLAN\n{written}\n"));
        assert_eq!(folded.unwritten, [(Unwritten::Refused, written)]);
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
        answered(
            &mut object,
            42,
            "found = the port is 8080\nsee = cat server.toml\nthen = use it\n\nPLAN\n1. write the client\n2. test it\n",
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
    /// working-set line: after the entry's text. The ask shows the rows
    /// without them.
    #[test]
    fn the_operators_markers_ride_on_rows_and_the_plan() {
        use crate::meditation::render::{EDITED, Marks, flagged, rendered_marked};
        let mut object = object();
        answered(
            &mut object,
            10,
            "found = one\n\nfound = two\n\nPLAN\n1. first\n2. second\n",
        );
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
        let text = rendered_marked(&object, None, None, &marks, &[]).text;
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
        let (_, asked, _) = ask(&object).expect("an ask");
        assert!(!asked.contains("[flagged"), "{asked}");
    }

    /// The sentence names only the parts the summary holds.
    #[test]
    fn the_sentence_names_only_what_the_summary_holds() {
        const OPENS: &str = "The lines under <summary> are your own record from a moment ago";
        const ENDS: &str = " Nothing has changed since, so you don't need to re-read files to \
                            check what it says.";
        let mut both = object();
        assert_eq!(
            standing(&both, None, false, true),
            format!("{OPENS}.{ENDS}")
        );
        assert_eq!(
            standing(&both, Some(CHANGED_BY_YOU), true, true),
            format!(
                "{OPENS}: the files you changed, and what the user said to you, word for \
                 word.{ENDS}"
            )
        );
        answered(&mut both, 10, "NONE\n\nPLAN\nthe plan\n");
        assert_eq!(
            standing(&both, None, false, true),
            format!("{OPENS}: the plan you wrote for yourself at pauses.{ENDS}")
        );
        answered(&mut both, 20, "found = a\n");
        assert_eq!(
            standing(&both, Some(CHANGED_BY_YOU), true, true),
            format!(
                "{OPENS}: the lines and the plan you wrote for yourself at pauses, the files \
                 you changed, and what the user said to you, word for word.{ENDS}"
            )
        );
        let mut rows_alone = object();
        answered(&mut rows_alone, 10, "found = a\n");
        assert_eq!(
            standing(&rows_alone, None, false, true),
            format!("{OPENS}: the lines you wrote for yourself at pauses.{ENDS}")
        );
    }
}
