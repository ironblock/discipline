//! The operator's pins: facts they wrote in their own words, which hold
//! until they change them.
//!
//! A keep is a span of a line the session logged. A pin is a fact nobody
//! logged, so it is an entry of the operator's whose words are only its own.
//! Three things are true of it that are not true of every entry of theirs:
//!
//! * **The model is told of it at the next ask** ([`notes`]), without waiting
//!   for a rebuild of the context.
//! * **A rebuild carries it word for word** ([`section`]), line breaks and
//!   backslashes as they were written, where a working-set line escapes
//!   both ([`super::render::one_line`]).
//! * **A render budget never reduces it.**
//!
//! An entry that supersedes a pin is the pin: the operator's edit of it, or
//! the model's correction that they accepted. Nothing else can supersede
//! one, since the model's lanes may not change an entry of the operator's
//! (#150).

use std::fmt::Write as _;

use crate::client::shape::Message;
use crate::meditation::render::Marks;
use crate::object::{Entry, EntryId, Origin, WorkingObject};

/// What a pin's entry id starts with: `user-pin-<n>`, `n` the log position
/// it was coined at. The model reads the id, so it says "user", as every id
/// coined for the operator does.
pub const PIN_PREFIX: &str = "user-pin-";

/// The heading of the pins in a rebuilt context.
pub const HEADER: &str = "# pinned by the user\n";

/// What the section says before the pins.
pub const SENTENCE: &str =
    "Facts the user pinned, word for word. Each one holds until the user changes it:";

/// The note that tells the model of a pin.
#[must_use]
pub fn pinned(text: &str) -> String {
    format!("The user pinned a fact: {text}")
}

/// The note that tells the model a pin it was told of no longer holds.
#[must_use]
pub fn unpinned(text: &str) -> String {
    format!("The user no longer pins this: {text}")
}

/// Whether `entry` of `object` is a pin: pinned, or superseding one that
/// was.
#[must_use]
pub fn is_pin(object: &WorkingObject, entry: &Entry) -> bool {
    super::rows::written_over(object, entry)
        .iter()
        .any(|entry| entry.origin == Some(Origin::Pinned))
}

/// The live pins of `object`, in id order.
fn live(object: &WorkingObject) -> impl Iterator<Item = &Entry> {
    object.live().filter(|entry| is_pin(object, entry))
}

/// One pin as the section writes it: its id, then its words.
fn item(id: &EntryId, text: &str) -> String {
    format!("## {}\n{text}", id.as_str())
}

/// What a rebuilt context carries of `object`'s pins: each under a heading
/// with its id, its words as they were written, and the operator's marker
/// from `marks` after them (#150). Empty when there is none. A row or the
/// plan that the operator pinned is not among them: [`super::rows::section`]
/// writes those as they were written, and never reduced. Nor is a pin that
/// a message of `riding`, what stays in the conversation after the rebuild,
/// still tells the model of: it would be said twice, for as long as that
/// message rides. One with a marker is, since the note has none.
#[must_use]
pub fn section(object: &WorkingObject, marks: &Marks, riding: &[Message]) -> String {
    let elsewhere = |entry: &&Entry| {
        super::rows::is_row(object, entry)
            || super::rows::is_plan(object, entry)
            || (!marks.contains_key(&entry.id) && says(riding, entry))
    };
    let mut out = String::new();
    for pin in live(object).filter(|entry| !elsewhere(entry)) {
        if out.is_empty() {
            let _ = writeln!(out, "\n{HEADER}{SENTENCE}");
        }
        let mark = marks.get(&pin.id).map_or("", String::as_str);
        let _ = writeln!(out, "\n{}{mark}", item(&pin.id, &pin.content));
    }
    out
}

/// Whether `sent`, read back from its newest message, last said that the pin
/// `entry` holds: in a note, or in the section of a rebuilt context.
fn says(sent: &[Message], entry: &Entry) -> bool {
    let (holds, over) = (pinned(&entry.content), unpinned(&entry.content));
    let shown = item(&entry.id, &entry.content);
    sent.iter()
        .rev()
        .find_map(|message| {
            message
                .notes
                .iter()
                .rev()
                .find_map(|note| match note {
                    note if *note == holds => Some(true),
                    note if *note == over => Some(false),
                    _ => None,
                })
                .or_else(|| {
                    (message.content.contains(HEADER) && message.content.contains(&shown))
                        .then_some(true)
                })
        })
        .unwrap_or(false)
}

/// What the next message of the operator's tells the model of their pins,
/// given `sent`, the conversation it joins: a note for each pin `sent` last
/// said and that no longer holds, then one for each live pin `sent` does not
/// say.
///
/// Read off the conversation itself, never kept beside it, so a pin is told
/// again when what told of it is gone: an ask whose turn failed before it
/// reached the trunk, or a tangent's close. A rebuild that carried it says
/// it already.
#[must_use]
pub fn notes(object: &WorkingObject, sent: &[Message]) -> Vec<String> {
    let last_said = |entry: &Entry| says(sent, entry);
    let held: Vec<&Entry> = live(object).collect();
    let mut notes: Vec<String> = Vec::new();
    for over in object.entries().filter(|entry| {
        !entry.state.is_live()
            && is_pin(object, entry)
            && !held.iter().any(|pin| pin.content == entry.content)
            && last_said(entry)
    }) {
        // A text pinned and retired twice is two entries, and one note.
        let note = unpinned(&over.content);
        if !notes.contains(&note) {
            notes.push(note);
        }
    }
    notes.extend(
        held.iter()
            .filter(|pin| !last_said(pin))
            .map(|pin| pinned(&pin.content)),
    );
    notes
}

#[cfg(test)]
mod tests {
    use super::{PIN_PREFIX, is_pin, notes, pinned, unpinned};
    use crate::client::shape::{Message, Role};
    use crate::meditation::render::{
        Budget, EDITED, Marks, OverBudget, refill, rendered, rendered_marked,
    };
    use crate::object::{Applied, EntryId, OPERATOR, Origin, Patch, Provenance, WorkingObject};

    fn object() -> WorkingObject {
        let start = r#"{"source":{"kind":"live"},"record":"start","regime":{"arm":"baseline","dogma_version":0,"substrates":[{"id":"local","engine":{"name":"a-runtime","version_or_digest":"1.0"},"weights":{"kind":"digest","sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"},"hardware_fingerprint":"aaa9402664f1a41f40ebbc52c9993eb66aeb366602958fdfaa283b71e64db123","sampler_card":{"seed":0},"reasoning":"on"}]}}"#;
        WorkingObject::open(
            crate::formats::record::parse(start)
                .expect("a record")
                .regime()
                .clone(),
        )
    }

    fn by(lane: &str) -> Provenance {
        Provenance {
            turn: 1,
            lane: lane.to_owned(),
            fork: None,
            tangent: None,
            index: 0,
        }
    }

    fn id(text: &str) -> EntryId {
        EntryId::new(text).expect("an id")
    }

    /// `text` pinned in `object`, as the session pins it: entry
    /// `user-pin-<n>`.
    fn pin(object: &mut WorkingObject, n: u32, text: &str) -> EntryId {
        let entry = id(&format!("{PIN_PREFIX}{n}"));
        let applied = object.apply(&Patch::Add {
            id: entry.clone(),
            content: text.to_owned(),
            provenance: by(OPERATOR),
        });
        assert_eq!(applied, Ok(Applied::Created(entry.clone())));
        object.originate(&entry, Origin::Pinned).expect("held");
        entry
    }

    fn edit(object: &mut WorkingObject, voids: &EntryId, n: u32, text: &str) -> EntryId {
        let entry = id(&format!("{PIN_PREFIX}{n}"));
        object
            .apply(&Patch::Supersede {
                id: entry.clone(),
                content: text.to_owned(),
                voids: voids.clone(),
                provenance: by(OPERATOR),
                refuted: None,
            })
            .expect("an edit");
        entry
    }

    fn retire(object: &mut WorkingObject, target: &EntryId) {
        object
            .apply(&Patch::Retire {
                target: target.clone(),
                provenance: by(OPERATOR),
            })
            .expect("a retire");
    }

    /// An ask carrying `notes`, as the session sends one.
    fn ask(notes: Vec<String>) -> Message {
        let mut message = Message::new(Role::User, "go on");
        message.notes = notes;
        message
    }

    /// A rebuild carries a pin word for word, its line breaks and its
    /// backslashes as they were written, under its id and apart from the
    /// working set, whose lines escape both; the operator's marker follows
    /// its words.
    #[test]
    fn a_rebuild_carries_a_pin_word_for_word() {
        const TEXT: &str = "Match it with \\d+\\s.\n\n\tNever with `.*`.";
        let mut object = object();
        object
            .apply(&Patch::Add {
                id: id("e1"),
                content: "fact: two\nlines".to_owned(),
                provenance: by("interview"),
            })
            .expect("a note");
        assert!(!rendered(&object, None, None).text.contains("pinned"));
        let entry = pin(&mut object, 7, TEXT);
        let text = rendered(&object, None, None).text;
        assert!(
            text.ends_with(&format!(
                "e1\tyou said, when asked\tfact: two\\nlines\n\n\
                 # pinned by the user\n\
                 Facts the user pinned, word for word. Each one holds until the user changes \
                 it:\n\n## user-pin-7\n{TEXT}\n"
            )),
            "{text}"
        );
        let marks = Marks::from([(entry, EDITED.to_owned())]);
        let text = rendered_marked(&object, None, None, &marks, &[]).text;
        assert!(text.ends_with(&format!("{TEXT}{EDITED}\n")), "{text}");
    }

    /// A rebuild leaves a pin to the note that still tells the model of it, in
    /// a message that rides after it. A pin that no riding note tells of is
    /// carried, and so is one whose note was taken back or carries the
    /// operator's marker.
    #[test]
    fn a_rebuild_leaves_a_pin_to_the_note_that_rides() {
        let mut object = object();
        let told = pin(&mut object, 1, "use pnpm");
        pin(&mut object, 2, "the port is 5182");
        let rendered = |marks: &Marks, riding: &[Message]| {
            rendered_marked(&object, None, None, marks, riding).text
        };
        let riding = [ask(vec![pinned("use pnpm")])];
        let text = rendered(&Marks::new(), &riding);
        assert!(!text.contains("use pnpm"), "{text}");
        assert!(text.contains("## user-pin-2\nthe port is 5182\n"), "{text}");
        let marks = Marks::from([(told, EDITED.to_owned())]);
        assert!(rendered(&marks, &riding).contains(&format!("use pnpm{EDITED}\n")));
        let taken_back = [&riding[..], &[ask(vec![unpinned("use pnpm")])]].concat();
        assert!(rendered(&Marks::new(), &taken_back).contains("## user-pin-1\nuse pnpm\n"));
    }

    /// No budget reduces a pin, whatever it does to the entries around it:
    /// it counts toward the budget, and a render that is over it with every
    /// other entry reduced says so.
    #[test]
    fn a_render_budget_never_reduces_a_pin() {
        let long = "the port is 5182 and nothing else may listen on it ".repeat(6);
        for over in [OverBudget::Tier, OverBudget::Elide] {
            let mut object = object();
            // The oldest entry of all: what a budget reduces first.
            pin(&mut object, 1, &long);
            for n in 0..20 {
                object
                    .apply(&Patch::Add {
                        id: id(&format!("note-{n:02}")),
                        content: format!("fact: {n} {}", "filler ".repeat(20)),
                        provenance: Provenance {
                            turn: 9,
                            index: n,
                            ..by("interview")
                        },
                    })
                    .expect("a note");
            }
            for tokens in [900, 1] {
                let rendered = rendered(&object, None, Some(Budget { tokens, over }));
                assert!(rendered.text.contains(&long), "{tokens} {over:?}");
                assert!(rendered.reduced > 0, "{tokens} {over:?}");
                assert_eq!(rendered.fits, tokens == 900, "{over:?}: {rendered:?}");
            }
        }
    }

    /// The operator's edit of a pin is the pin, and so is a correction of
    /// it that they accepted; an entry of theirs that never was one is not.
    #[test]
    fn an_edit_of_a_pin_is_the_pin() {
        let mut object = object();
        let first = pin(&mut object, 1, "the port is 5182");
        let second = edit(&mut object, &first, 2, "the port is 5183");
        object
            .apply(&Patch::Supersede {
                id: id("user-3"),
                content: "the port is 5184".to_owned(),
                voids: second.clone(),
                provenance: by(OPERATOR),
                refuted: None,
            })
            .expect("a correction");
        object
            .originate(&id("user-3"), Origin::Corrected)
            .expect("held");
        object
            .apply(&Patch::Add {
                id: id("user-4"),
                content: "a keep".to_owned(),
                provenance: by(OPERATOR),
            })
            .expect("a keep");
        let pinned: Vec<&str> = object
            .entries()
            .filter(|entry| is_pin(&object, entry))
            .map(|entry| entry.id.as_str())
            .collect();
        assert_eq!(pinned, ["user-3", "user-pin-1", "user-pin-2"]);
        let text = rendered(&object, None, None).text;
        assert!(text.contains("## user-3\nthe port is 5184\n"), "{text}");
        assert!(!text.contains("5182") && !text.contains("5183"), "{text}");
    }

    /// The next ask tells the model of a pin once: not again while the
    /// conversation says it, whether by that note or by a rebuild, and again
    /// when what said it is gone.
    #[test]
    fn a_pin_is_told_once_while_the_conversation_says_it() {
        let mut object = object();
        pin(&mut object, 1, "the port is 5182");
        let told = notes(&object, &[]);
        assert_eq!(told, [pinned("the port is 5182")]);
        assert_eq!(told, ["The user pinned a fact: the port is 5182"]);
        assert_eq!(notes(&object, &[ask(told)]), Vec::<String>::new());
        // The ask that told of it never joined the conversation: its turn
        // failed first.
        assert_eq!(notes(&object, &[ask(Vec::new())]).len(), 1);
        let rebuilt = refill(&[], &rendered(&object, None, None).text);
        assert_eq!(notes(&object, &rebuilt), Vec::<String>::new());
        // One pinned after the rebuild is not in it.
        pin(&mut object, 2, "use pnpm");
        assert_eq!(notes(&object, &rebuilt), [pinned("use pnpm")]);
    }

    /// What the conversation says of a pin is put right at the next ask: an
    /// edit's old words no longer hold and its new ones do, and a retired
    /// pin no longer holds. One pinned again after that holds again.
    #[test]
    fn a_pin_that_changed_is_put_right_at_the_next_ask() {
        let mut object = object();
        let first = pin(&mut object, 1, "the port is 5182");
        let mut sent = vec![ask(notes(&object, &[]))];
        let second = edit(&mut object, &first, 2, "the port is 5183");
        let changed = notes(&object, &sent);
        assert_eq!(
            changed,
            [unpinned("the port is 5182"), pinned("the port is 5183")]
        );
        sent.push(ask(changed));
        assert_eq!(notes(&object, &sent), Vec::<String>::new());
        retire(&mut object, &second);
        let over = notes(&object, &sent);
        assert_eq!(over, [unpinned("the port is 5183")]);
        sent.push(ask(over));
        assert_eq!(notes(&object, &sent), Vec::<String>::new());
        pin(&mut object, 3, "the port is 5183");
        assert_eq!(notes(&object, &sent), [pinned("the port is 5183")]);
        // A pin retired before the model was told of it is told of never.
        let unsaid = pin(&mut object, 4, "use pnpm");
        retire(&mut object, &unsaid);
        assert!(
            !notes(&object, &sent)
                .iter()
                .any(|note| note.contains("pnpm"))
        );
    }

    /// A dump says which entries are pins, so a session carried from one
    /// holds them as pins.
    #[test]
    fn a_pin_crosses_in_the_dump() {
        let mut object = object();
        let first = pin(&mut object, 1, "the port is 5182");
        edit(&mut object, &first, 2, "the port is 5183");
        let read = WorkingObject::from_dump(object.regime().clone(), &object.dump())
            .expect("the dump reads");
        assert_eq!(read, object);
        assert!(read.live().all(|entry| is_pin(&read, entry)));
    }
}
