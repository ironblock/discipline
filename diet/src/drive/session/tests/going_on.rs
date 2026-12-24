//! A session that goes on from another's end ([`Session::going_on_from`]):
//! what it sends, and what its own log then holds.
//!
//! The first session's log is written beside what its recording keeps, and
//! read back by [`resume::read`], as `serve --resume` reads it.

use super::*;
use crate::drive::attach::{self, Attached, Attaching};
use crate::drive::resume::{self, Resume};

/// What tells the model that the session goes on from another's end.
const GOES_ON: &str =
    "This session goes on from an earlier one. Files may have changed since then.";

/// The same, where a turn of the earlier one was cut short.
const CUT_SHORT: &str = "This session goes on from an earlier one, whose last turn was cut short. \
                         Files may have changed since then.";

/// What a rebuilt context says of the time since its record was made.
const NOTHING_CHANGED: &str = " Nothing has changed since, so you don't need to re-read files to \
                               check what it says.";

/// `log` as its session wrote it, a line for each event.
pub(super) fn text_of(log: &[Logged]) -> String {
    log.iter().map(|logged| render(logged) + "\n").collect()
}

/// `text` as the log in `dir`, read by a session that would go on from it.
pub(super) fn read_as(text: &str, dir: &Path) -> Result<Resume, String> {
    let path = dir.join("session.log");
    std::fs::write(&path, text).expect("the log");
    resume::read(&path, Some(&regime()))
}

/// What `session` leaves, its recording in `dir`.
pub(super) fn left_by<S: Streaming>(session: &Session<S>, dir: &Path) -> Resume {
    read_as(&text_of(&session.events_from(0)), dir).expect("it can be gone on from")
}

/// A session as the built-in regimen has it, over a 100,000-token window: the
/// standard tools over `tree` with approvals off, and a question to the model
/// before each rebuild, which keeps three of [`one_reading_turn`]'s steps
/// whole and six collapsed. Its phases are the starter library's, from
/// `plan`. It goes on from `from` when there is one, and its recording is in
/// `dir`.
fn at_work(tree: &Path, dir: &Path, acts: Vec<Vec<Step>>, from: Option<Resume>) -> Session<Canned> {
    at_work_over(100_000, tree, dir, acts, from)
}

/// [`at_work`], over a window of `window` tokens.
fn at_work_over(
    window: u64,
    tree: &Path,
    dir: &Path,
    acts: Vec<Vec<Step>>,
    from: Option<Resume>,
) -> Session<Canned> {
    at_work_as(
        |shape, _| shape.limits.context_window = Some(window),
        (tree, dir),
        acts,
        from,
    )
}

/// [`at_work`], with what `set` sets of its requests and its tools.
fn at_work_as(
    set: impl FnOnce(&mut RequestShape, &mut Tools),
    (tree, dir): (&Path, &Path),
    acts: Vec<Vec<Step>>,
    from: Option<Resume>,
) -> Session<Canned> {
    let (mut shape, mut tools, interview) = fitted((tree, dir));
    set(&mut shape, &mut tools);
    let session = Session::open_with(
        Canned::new(acts),
        shape,
        None,
        Some(tools),
        None,
        Some(interview),
    );
    let session = match from {
        Some(from) => session.going_on_from(from).expect("it goes on"),
        None => session,
    };
    session.keep_recording_in(dir.to_path_buf());
    session
}

/// What [`at_work`] opens a session with.
pub(super) fn fitted((tree, dir): (&Path, &Path)) -> (RequestShape, Tools, Interview) {
    let (mut shape, mut tools) = counting(tree, tool_loop::ToolSurface::Standard, false);
    shape.limits.context_window = Some(100_000);
    tools.recording = Some(dir.to_path_buf());
    let mut interview = in_the_starter_library_at("plan");
    interview.meditations.interview = true;
    interview.meditations.tail_tokens = 3_000;
    interview.meditations.collapsed_tokens = SIX_COLLAPSED;
    (shape, tools, interview)
}

/// Every message of the conversation is whole: each call has its one result,
/// right after the message that made it, and no result stands without its
/// call.
fn is_whole(messages: &[Message]) {
    let mut open: Vec<&str> = Vec::new();
    for message in messages {
        if message.role == Role::Tool {
            let id = message.tool_call_id.as_deref().expect("a result's call");
            let at = open.iter().position(|call| *call == id);
            open.remove(at.unwrap_or_else(|| panic!("no call `{id}`: {messages:#?}")));
            continue;
        }
        assert!(open.is_empty(), "{open:?} have no result: {messages:#?}");
        open.extend(message.tool_calls.iter().map(|call| call.id.as_str()));
    }
    assert!(open.is_empty(), "{open:?} have no result: {messages:#?}");
}

/// Every head of `log`, whose recording is `dir`, rebuilds from the two alone,
/// and the record of it reads.
pub(super) fn projects(log: &[Logged], dir: &Path) {
    assert_eq!(unrebuilt_heads(log, dir), Vec::<u64>::new());
    let lines: Vec<log::Line> = log.iter().map(line_of).collect();
    let projected = crate::drive::projection::project_in(&lines, &regime(), None, Some(dir));
    let events = projected.expect("the log projects").events;
    let record = crate::formats::record::render(&crate::formats::record::Record { events });
    crate::formats::record::parse(&record)
        .unwrap_or_else(|why| panic!("the record does not read: {why:?}\n{record}"));
}

/// `text` with the number of each id coined for the operator, which is its
/// place in a log, left out.
pub(super) fn unnumbered(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("user-") {
        let (before, after) = rest.split_at(at + "user-".len());
        out.push_str(before);
        let after = after.strip_prefix("pin-").map_or(after, |after| {
            out.push_str("pin-");
            after
        });
        rest = after.trim_start_matches(|c: char| c.is_ascii_digit());
    }
    out + rest
}

/// `text` with the files that it says changed in one line and in order. A
/// session that goes on from another's end says apart which had changed before
/// it began.
fn changed_in_one_line(text: &str) -> String {
    use crate::meditation::{changed, rows};
    let lines = [changed::SENTENCE, changed::EARLIER];
    let mut names = std::collections::BTreeSet::new();
    let mut out: Vec<String> = Vec::new();
    for paragraph in text.split("\n\n") {
        let listed = lines
            .iter()
            .find_map(|line| paragraph.trim().strip_prefix(line)?.strip_suffix('.'));
        match listed {
            Some(listed) => names.extend(listed.split(',').map(|name| name.trim().to_owned())),
            None => out.push(paragraph.replace(rows::CHANGED, rows::CHANGED_BY_YOU)),
        }
    }
    out.push(format!("{names:?}"));
    out.join("\n\n")
}

/// What `sent` sent, message by message, but for the one note that a session
/// going on from another's end adds, the operator's ids' numbers, and when a
/// file that changed had changed.
fn sent_but_for_the_note(sent: &RequestShape) -> Vec<Message> {
    sent.messages
        .iter()
        .cloned()
        .map(|mut message| {
            message.content = changed_in_one_line(&unnumbered(&message.content));
            message.notes.retain(|note| note != GOES_ON);
            message
        })
        .collect()
}

/// A step that reads the log `n` of `tree`, after some thought, its prompt
/// measured at `prompt` tokens: about 840 tokens of the conversation.
fn reads(tree: &Path, n: usize, prompt: u64) -> Vec<Step> {
    let file = format!("log-{n}.txt");
    std::fs::write(tree.join(&file), log_of(n)).expect("written");
    vec![
        Step::Reasoning(thought_of(n)),
        Step::call(
            0,
            &format!("call-{n}"),
            "read",
            &serde_json::json!({ "path": file }).to_string(),
        ),
        measured(prompt),
    ]
}

/// The model's answer `text`, its prompt measured at `prompt` tokens.
fn says(text: &str, prompt: u64) -> Vec<Step> {
    vec![Step::Delta(text.to_owned()), measured(prompt)]
}

/// A conversation of some turns.
struct Script {
    /// What the model answers in each turn, and in what is asked of it before
    /// that turn.
    acts: Vec<Vec<Vec<Step>>>,
    /// What the operator asks in each turn.
    asks: &'static [&'static str],
    /// What they do before the message of a turn, by its number.
    before: fn(&Session<Canned>, usize),
    /// A turn that a tangent's close took off the conversation.
    rolled_back: Option<u32>,
}

/// Five turns. The model reads files, a rebuild of the context comes in the
/// middle of the first and the third and before the first request of the
/// fifth, and the model is asked before each. It changes a file, and edits
/// one that it read in the turn before. The operator runs a command before the
/// second turn, pins a fact before the third, and edits one of the model's
/// lines before the fourth.
fn five_turns(tree: &Path) -> Script {
    let edits = Step::call(
        0,
        "call-edit",
        "edit",
        r#"{"file_path":"log-9.txt","old_string":"marker_of_log_9 ","new_string":"marked ","replace_all":true}"#,
    );
    let mut first: Vec<Vec<Step>> = (1..=6).map(|n| reads(tree, n, 1_000)).collect();
    first.push(vec![bash("call-made", "touch made.txt"), measured(90_000)]);
    first.push(deltas(&[ROWS]));
    first.push(says("The cache is in.", 4_000));
    let third = vec![
        vec![edits, measured(6_000)],
        reads(tree, 10, 88_000),
        deltas(&["found = a file is read twice\nsee = none\nthen = read it once\n"]),
        says("Done.", 7_000),
    ];
    let fourth = vec![
        reads(tree, 11, 8_000),
        reads(tree, 12, 9_000),
        reads(tree, 13, 10_000),
        says("Nearly full.", 90_000),
    ];
    Script {
        acts: vec![
            first,
            vec![reads(tree, 9, 5_000), says("By path.", 5_500)],
            third,
            fourth,
            vec![deltas(&["NONE"]), says("All of it.", 9_000)],
        ],
        asks: &[
            "build the cache",
            "how is it keyed?",
            "read it once",
            "is it full?",
            "what is left?",
        ],
        before: |session, turn| match turn {
            2 => {
                let _ = shelled(session, "echo printed by hand");
            }
            3 => {
                session.pin("The port is 5182.").expect("pinned");
            }
            4 => session
                .edit_entry("row-00000001", "found = the loader reads app.toml")
                .expect("edited"),
            _ => {}
        },
        rolled_back: None,
    }
}

/// Five turns with a tangent around the second, a move to another phase
/// through a rebuild before the fourth, and one that keeps the conversation
/// before the fifth.
fn a_tangent_and_two_moves(tree: &Path) -> Script {
    Script {
        acts: vec![
            vec![reads(tree, 1, 2_000), says("It is the loader.", 2_500)],
            vec![reads(tree, 2, 3_000), says("Not this one.", 3_500)],
            vec![says("Back to the loader.", 2_600)],
            vec![deltas(&[ROWS]), says("Built.", 2_700)],
            vec![says("It passes.", 2_800)],
        ],
        asks: &["find it", "is it that?", "so?", "build it", "check it"],
        before: |session, turn| match turn {
            2 => session.open_tangent("t/1").expect("opened"),
            3 => session.close_tangent(&BTreeMap::new()).expect("closed"),
            4 => {
                session
                    .declare_meditation_to(None, Some("build"))
                    .expect("admitted");
                wait_until(session, "the rebuild", meditated);
            }
            5 => session.move_phase("test", false).expect("moved"),
            _ => {}
        },
        rolled_back: Some(2),
    }
}

/// What the script's sessions send, message by message: one session, or one
/// more at each of `cuts`, the number of a turn after which the next one goes
/// on from the log. What the operator does before the next turn is done
/// before the cut when `late`.
fn sent_by(script: &Script, tree: &Path, cuts: &[usize], late: bool) -> Vec<Vec<Message>> {
    let (acts, turns) = (script.acts.concat(), script.acts.len());
    let mut sent: Vec<Vec<Message>> = Vec::new();
    let mut kept: Vec<PathBuf> = Vec::new();
    let (mut from, mut first) = (None, 1);
    for last in cuts.iter().copied().chain([turns]) {
        let dir = scratch(&format!("goes-on-{}", kept.len()));
        let resumed = from.is_some();
        let session = at_work(tree, &dir, acts[sent.len()..].to_vec(), from.take());
        for turn in first..=last {
            if turn > first || !(late && resumed) {
                (script.before)(&session, turn);
            }
            session.ask(script.asks[turn - 1], None).expect("accepted");
            wait_until(&session, "the turn", settled);
        }
        if late && last < turns {
            (script.before)(&session, last + 1);
        }
        reads_whole(&session);
        let log = session.events_from(0);
        projects(&log, &dir);
        // Its first message tells the model that it goes on from another,
        // and no other does, unless the conversation went back to before it.
        let told: Vec<u32> = log
            .iter()
            .filter_map(|logged| match &logged.event {
                Event::Notified { turn, text } if text == GOES_ON => Some(*turn),
                _ => None,
            })
            .collect();
        let begins = resumed.then(|| u32::try_from(first).expect("small"));
        let again = begins.filter(|begins| script.rolled_back == Some(*begins));
        let due: Vec<u32> = begins
            .into_iter()
            .chain(again.map(|turn| turn + 1))
            .collect();
        assert_eq!(told, due);
        let requests = session.shared.transport.sent();
        sent.extend(requests.iter().map(sent_but_for_the_note));
        if last < turns {
            from = Some(left_by(&session, &dir));
        }
        kept.push(dir);
        first = last + 1;
    }
    tidy(&kept.iter().collect::<Vec<_>>());
    sent
}

/// `tree`, empty.
pub(super) fn emptied(tree: &Path) {
    let _ = std::fs::remove_dir_all(tree);
    std::fs::create_dir_all(tree).expect("the worktree");
}

/// A session of five turns with rebuilds of its context in it, run once in
/// one piece, and once cut and gone on with at each turn, and twice: every
/// request of the sessions is the request that the one piece sent, but for
/// the one note, and for which files had changed before. So the turns count on, a rebuild lists what the person said
/// in every session, once each and in order, their edit carries its mark, a
/// pin and a command of theirs are told once, and the model edits a file that
/// it read before the cut.
/// And every head of each session's log rebuilds from it and from what is
/// kept beside it.
#[test]
fn a_session_gone_on_with_sends_what_the_first_would_have_sent() {
    let tree = scratch("goes-on-tree");
    let run = |cuts: &[usize], late: bool| {
        emptied(&tree);
        let script = five_turns(&tree);
        sent_by(&script, &tree, cuts, late)
    };
    let whole = run(&[], false);
    let acts = five_turns(&tree).acts;
    assert_eq!(whole.len(), acts.concat().len(), "each act was asked for");
    let last = whole.last().and_then(|sent| sent.get(1)).expect("a refill");
    for (turn, text) in [(1, "build the cache"), (2, "how is it keyed?")] {
        let listed = format!("\n## turn {turn}\n{text}\n");
        assert_eq!(last.content.matches(&listed).count(), 1, "{}", last.content);
    }
    assert!(last.content.contains("made.txt (new)"), "{}", last.content);
    assert!(last.content.contains(" [edited by the user]"), "{last:?}");
    let cuts: [&[usize]; 6] = [&[1], &[2], &[3], &[4], &[1, 2], &[1, 3]];
    for (cuts, late) in cuts.iter().flat_map(|cuts| [(*cuts, false), (cuts, true)]) {
        let mut sent = run(cuts, late);
        // The context is rebuilt here before the model has been told that
        // files may have changed, so the sentence it opens with does not say
        // that none did.
        if cuts == [4] {
            let refill = &mut sent.last_mut().expect("a request")[1].content;
            assert!(!refill.contains(NOTHING_CHANGED), "{refill}");
            let opening = "word for word.";
            *refill = refill.replacen(opening, &format!("{opening}{NOTHING_CHANGED}"), 1);
        }
        the_same(&whole, &sent, &format!("cut after {cuts:?}, late: {late}"));
    }
    tidy(&[&tree]);
}

/// The same of a session with a tangent in it and two moves to another phase:
/// cut while the tangent is open, its close goes back to where it began; cut
/// after a move, the phase's rules are told once.
#[test]
fn an_open_tangent_and_a_phase_go_on() {
    let tree = scratch("goes-on-tangent");
    let run = |cuts: &[usize], late: bool| {
        emptied(&tree);
        let script = a_tangent_and_two_moves(&tree);
        sent_by(&script, &tree, cuts, late)
    };
    let whole = run(&[], false);
    let acts = a_tangent_and_two_moves(&tree).acts;
    assert_eq!(whole.len(), acts.concat().len(), "each act was asked for");
    // A rebuild that is asked for before the first message asks the model
    // nothing, so the third cut is made after it.
    let cuts = [(1, false), (1, true), (2, false), (2, true), (3, true)];
    for (cut, late) in cuts.into_iter().chain([(4, false), (4, true)]) {
        let sent = run(&[cut], late);
        the_same(&whole, &sent, &format!("cut after {cut}, late: {late}"));
    }
    tidy(&[&tree]);
}

/// The requests `whole` and `sent` are the same, message by message.
fn the_same(whole: &[Vec<Message>], sent: &[Vec<Message>], cut: &str) {
    for (at, (one, two)) in whole.iter().zip(sent).enumerate() {
        for (one, two) in one.iter().zip(two) {
            assert_eq!(one, two, "request {at}, {cut}");
        }
        assert_eq!(one.len(), two.len(), "request {at}, {cut}");
    }
    assert_eq!(whole.len(), sent.len(), "{cut}");
}

/// `log`, whose recording is in `dir`, stopped after each of its lines and in
/// the middle of each: how many of the places can be gone on from. Each leaves
/// a conversation in which every call has its result, which `left` is shown,
/// or says that nothing was asked in it; and a session goes on from it whose
/// own log reads.
fn stopped_anywhere(log: &[Logged], tree: &Path, dir: &Path, left: impl Fn(&Resume)) -> usize {
    let text = text_of(log);
    let mut stops: Vec<usize> = text.match_indices('\n').map(|(at, _)| at + 1).collect();
    let halves: Vec<usize> = stops
        .windows(2)
        .map(|lines| usize::midpoint(lines[0], lines[1]))
        .filter(|at| text.is_char_boundary(*at))
        .collect();
    stops.extend(halves);
    let mut gone_on = 0;
    for stop in stops {
        let read = match read_as(&text[..stop], dir) {
            Ok(read) => read,
            Err(why) => {
                assert!(why.contains("nothing was asked in it"), "at {stop}: {why}");
                continue;
            }
        };
        is_whole(&read.standing.messages);
        left(&read);
        let kept = scratch("stops-second");
        let next = at_work(tree, &kept, vec![deltas(&["ok"])], Some(read));
        reads_whole(&next);
        next.ask("go on", None).expect("accepted");
        let log = wait_until(&next, "the next turn", settled);
        reads_whole(&next);
        projects(&log, &kept);
        is_whole(&next.shared.transport.sent()[0].messages);
        tidy(&[&kept]);
        gone_on += 1;
    }
    gone_on
}

/// A log stopped anywhere leaves a whole conversation. This one stops in a
/// step of two calls, in the question before a rebuild, right after the
/// rebuild, and in a tangent.
#[test]
fn a_log_that_stops_anywhere_leaves_a_whole_conversation() {
    let (tree, dir) = (scratch("stops-tree"), scratch("stops-recording"));
    std::fs::write(tree.join("notes.md"), "a note\n").expect("a file");
    let two_calls = vec![
        Step::Reasoning("Both at once.".to_owned()),
        bash("call-1", "cat notes.md"),
        Step::call(1, "call-2", "bash", r#"{"command":"touch made.txt"}"#),
        measured(1_000),
    ];
    let mut acts = vec![two_calls];
    acts.extend((3..=6).map(|n| reads(&tree, n, 1_000)));
    acts.push(vec![bash("call-7", "cat notes.md"), measured(90_000)]);
    acts.extend([ROWS, "done", "an answer"].map(|text| deltas(&[text])));
    let session = at_work(&tree, &dir, acts, None);
    session.ask("build it", None).expect("accepted");
    wait_until(&session, "the first turn", settled);
    session.pin("The port is 5182.").expect("pinned");
    session.open_tangent("t/1").expect("opened");
    session.ask("and this?", None).expect("accepted");
    let log = wait_until(&session, "the second turn", settled);
    assert_eq!(rebuilds(&log).len(), 1);
    let gone_on = stopped_anywhere(&log, &tree, &dir, |_| {});
    assert!(gone_on > 40, "only {gone_on} places were gone on from");
    tidy(&[&tree, &dir]);
}

/// A call as a server streams it that numbers it `index` and names it `id`,
/// or gives it no id: `echo word`.
fn echoes(index: u64, id: Option<&str>, word: &str) -> Step {
    Step::ToolCall {
        index,
        id: id.map(str::to_owned),
        name: Some("bash".to_owned()),
        arguments: serde_json::json!({"command": format!("echo {word}")}).to_string(),
    }
}

/// The calls of `messages`, by id.
fn calls_in(messages: &[Message]) -> Vec<String> {
    let calls = messages.iter().flat_map(|message| &message.tool_calls);
    calls.map(|call| call.id.clone()).collect()
}

/// An answer that the output cap ends inside a `write`, whose call is `id`.
fn cut_off(id: &str) -> Vec<Step> {
    vec![
        Step::call(0, id, "write", HALF),
        Step::FinishReason("length".to_owned()),
    ]
}

/// The arguments of a `write` as far as they came.
const HALF: &str = r#"{"path":"long.txt","content":"half"#;

/// The same for a turn of calls that came with no id, or with one that a call
/// has already, and of answers that the output cap ended inside their calls.
/// A call that was running where the log stops goes on under the id that the
/// drive had given it. The turn goes on from the first cut answers (#1205):
/// their calls have their results, but for one that was cut off before its
/// name, which goes back to no server. A step that ran starts the count again.
/// The third in a row ends the turn, which leaves all of them out, and so does
/// a log that stops in it.
#[test]
fn calls_with_no_id_and_an_answer_that_was_cut_off_go_on_from_anywhere() {
    let (tree, dir) = (scratch("cut-off-tree"), scratch("cut-off-recording"));
    let nameless = Step::ToolCall {
        index: 2,
        id: Some("c".to_owned()),
        name: None,
        arguments: String::new(),
    };
    let acts = vec![
        vec![echoes(0, None, "one"), echoes(1, Some(""), "two")],
        vec![echoes(0, Some("a"), "three"), echoes(1, Some("a"), "four")],
        vec![
            echoes(0, Some("a"), "five"),
            Step::call(1, "b", "write", HALF),
            nameless,
            Step::FinishReason("length".to_owned()),
        ],
        cut_off("b"),
        vec![echoes(0, None, "six")],
        cut_off("b"),
        cut_off("b"),
        cut_off("b"),
    ];
    let session = at_work(&tree, &dir, acts, None);
    session.ask("count", None).expect("accepted");
    let log = wait_until(&session, "the turn", settled);
    reads_whole(&session);
    projects(&log, &dir);
    let sent = session.shared.transport.sent();
    let last = &sent.last().expect("a request").messages;
    is_whole(last);
    let all = calls_in(last);
    assert_eq!(all.len(), 4 + 2 + 1 + 1 + 2, "{all:?}");
    let told = tool_loop::cut_off_text(&session.shared.template.tools);
    let not_run = last.iter().filter(|message| message.content == told);
    assert_eq!(not_run.count(), 2 + 1 + 2);
    let made = calls_in(&session.trunk());
    assert_eq!(made, [&all[..4], &all[7..8]].concat(), "what ran");
    let lines = log.iter().filter_map(|logged| match &logged.event {
        Event::ToolCalled(line) => Some((line.outcome, line.shown.is_some())),
        _ => None,
    });
    let untold = lines.filter(|line| *line == (log::ToolOutcome::Cancelled, false));
    assert_eq!(untold.count(), 1 + 1, "the nameless call, and the last");
    assert!(!tree.join("long.txt").exists());
    let gone_on = stopped_anywhere(&log, &tree, &dir, |read| {
        let calls = calls_in(&read.standing.messages);
        assert_eq!(calls, made[..calls.len()], "as the session had them");
    });
    assert!(gone_on > 60, "only {gone_on} places were gone on from");
    tidy(&[&tree, &dir]);
}

/// A turn whose answers the output cap ended inside their calls, all of them:
/// no call ran. So nothing of it stands in the conversation, whether the log
/// stops in the turn or after it, and the message comes back.
#[test]
fn a_message_whose_answers_were_all_cut_off_inside_a_call_comes_back() {
    let (tree, dir) = (scratch("first-cut-tree"), scratch("first-cut-recording"));
    let acts = ["a", "b", "c"].map(cut_off).to_vec();
    let session = at_work(&tree, &dir, acts, None);
    session.ask("write it", None).expect("accepted");
    let log = wait_until(&session, "the turn", settled);
    reads_whole(&session);
    projects(&log, &dir);
    let over = seq_of(&log, |event| matches!(event, Event::TurnSettled { .. }));
    let first = seq_of(&log, |event| matches!(event, Event::Capped { .. }));
    for stop in first..=over {
        let lines: Vec<Logged> = log.iter().filter(|l| l.seq <= stop).cloned().collect();
        let read = read_as(&text_of(&lines), &dir).expect("it goes on");
        let standing = &read.standing;
        assert_eq!((standing.gone, standing.cut_short), (Some(1), false));
        assert_eq!(standing.messages, []);
        let back: Vec<&str> = read.returned.iter().map(|said| &*said.text).collect();
        assert_eq!(back, ["write it"], "at {stop}");
    }
    tidy(&[&tree, &dir]);
}

/// What the operator said while a cut answer came stays in the conversation,
/// after the last step that ran, where the turn fails and leaves the answer
/// out.
#[test]
fn what_was_said_after_a_cut_answer_stays_when_the_turn_fails() {
    let (tree, dir) = (scratch("cut-said-tree"), scratch("cut-said-recording"));
    let gate = Gate::new();
    let first = vec![echoes(0, Some("ran"), "one"), measured(1_000)];
    let mut second = cut_off("a");
    second.insert(0, Step::Hold(gate.clone()));
    second.push(measured(20_000));
    let gone = Step::Fail(TransportFailure::Connect("nobody answered".to_owned()));
    let acts = vec![first, second, vec![gone]];
    let session = at_work(&tree, &dir, acts, None);
    session.ask("write it", None).expect("accepted");
    assert!(gate.wait_for_a_waiter(), "no step");
    session.steer(Attached::plain("in parts")).expect("held");
    gate.open();
    let log = wait_until(&session, "the turn", settled);
    let said: Vec<String> = session.trunk()[1..]
        .iter()
        .map(|message| message.content.clone())
        .collect();
    assert_eq!(said, ["write it", "", "one\n", "in parts"]);
    let tokens = session.shared.lock().trunk_tokens;
    assert_eq!(tokens, None, "they were counted with the cut answer");
    reads_whole(&session);
    projects(&log, &dir);
    tidy(&[&tree, &dir]);
}

/// What the server refuses came since its last answer (#1200), also where that
/// answer was cut off and is left out. What the operator said after it goes: in
/// the turn that is refused, or, after a busy server, with the next message that
/// is. The answer had followed all the rest, which stays, whatever is refused
/// after that: the last step's output, and what they had said before. So does
/// a turn that leaves nothing, whatever was said in it.
#[test]
fn what_no_answer_but_a_cut_one_followed_may_be_refused_by_the_server() {
    let (tree, dir) = (
        scratch("cut-refused-tree"),
        scratch("cut-refused-recording"),
    );
    for busy in [false, true] {
        let gates = [Gate::new(), Gate::new(), Gate::new()];
        let [first, second, third] = [0, 1, 2].map(|nth: usize| {
            let answer = cut_off(["a", "b", "c"][nth]);
            [vec![Step::Hold(gates[nth].clone())], answer].concat()
        });
        let say = |session: &Session<Canned>, nth: usize, text: &str| {
            let gate = &gates[nth];
            assert!(gate.wait_for_a_waiter(), "no answer");
            let _ = held(session, text);
            gate.open();
        };
        let failure = refuses(if busy { 503 } else { 413 });
        let refused = || refuses(413);
        let acts = vec![
            vec![echoes(0, Some("ran"), "one")],
            first,
            second,
            failure,
            refused(),
            third,
            refused(),
            deltas(&["All right."]),
        ];
        let session = at_work(&tree, &dir, acts, None);
        session.ask("write it", None).expect("accepted");
        say(&session, 0, "in parts");
        say(&session, 1, "a very long text");
        let holds = || -> Vec<String> {
            let trunk = session.trunk();
            trunk[1..].iter().map(|said| said.content.clone()).collect()
        };
        let stays = ["write it", "", "one\n", "in parts"];
        let log = wait_until(&session, "the turn", settled);
        let too_long = ["a very long text"];
        let said = [&stays[..], &too_long[..usize::from(busy)]].concat();
        assert_eq!(holds(), said, "after the turn, busy: {busy}");
        let read = read_as(&text_of(&log), &dir).expect("it reads");
        let both = (vec!["write it", "in parts"], too_long.to_vec());
        assert_eq!(said_and_returned(&read), both, "busy: {busy}");
        for turn in 2..=4 {
            session.ask("go on", None).expect("accepted");
            if turn == 3 {
                say(&session, 2, "and shorter");
            }
            wait_until(&session, "the next turn", |log| {
                turns_settled(log) == turn && settled(log)
            });
            reads_whole(&session);
            let answered = ["go on", "All right."];
            let said = [&stays[..], &answered[..2 * (turn / 4)]].concat();
            assert_eq!(holds(), said, "after turn {turn}, busy: {busy}");
        }
        projects(&session.events_from(0), &dir);
    }
    tidy(&[&tree, &dir]);
}

/// What was said at the end of a turn before a tangent went out with the
/// tangent's first message, and an answer followed. The tangent's close brings
/// it back, and it stays, though the server refuses the next message: what was
/// said last of all left with the tangent.
#[test]
fn what_a_tangent_had_answered_after_a_cut_answer_stays_when_the_server_refuses() {
    let (tree, dir) = (scratch("cut-aside-tree"), scratch("cut-aside-recording"));
    let gates = [Gate::new(), Gate::new()];
    let hold = |nth: usize| vec![Step::Hold(gates[nth].clone())];
    let acts = vec![
        vec![echoes(0, Some("ran"), "one")],
        [hold(0), cut_off("a")].concat(),
        refuses(503),
        [hold(1), vec![echoes(0, Some("aside"), "two")]].concat(),
        refuses(503),
        refuses(413),
    ];
    let session = at_work(&tree, &dir, acts, None);
    let asks = |turn: usize, text: &str, meanwhile: Option<(usize, &str)>| {
        session.ask(text, None).expect("accepted");
        if let Some((nth, said)) = meanwhile {
            let gate = &gates[nth];
            assert!(gate.wait_for_a_waiter(), "no answer");
            let _ = held(&session, said);
            gate.open();
        }
        wait_until(&session, "the turn", |log| {
            turns_settled(log) == turn && settled(log)
        });
    };
    asks(1, "write it", Some((0, "in parts")));
    session.open_tangent("t/1").expect("opened");
    asks(2, "an aside", Some((1, "see that?")));
    session.close_tangent(&BTreeMap::new()).expect("closed");
    asks(3, "go on", None);
    let trunk = session.trunk();
    let holds: Vec<&str> = trunk[1..].iter().map(|said| &*said.content).collect();
    assert_eq!(holds, ["write it", "", "one\n", "in parts"]);
    reads_whole(&session);
    projects(&session.events_from(0), &dir);
    tidy(&[&tree, &dir]);
}

/// A turn that the operator cancels leaves its cut answers out as well: before
/// the next answer has begun, where nothing of the turn is left, in the middle
/// of it, or while its call runs.
#[test]
fn a_cancelled_turn_leaves_out_its_answers_that_were_cut_off() {
    let (tree, dir) = (
        scratch("cut-stopped-tree"),
        scratch("cut-stopped-recording"),
    );
    let waits = || Step::Hold(Gate::new());
    let stopped = [CANCELLED_CALL, "All right."];
    for (then, stays) in [
        (vec![waits()], vec![]),
        (
            vec![Step::Delta("Well".to_owned()), waits()],
            vec!["write it", "Well"],
        ),
        (
            vec![bash("ran", "touch begun; sleep 600")],
            vec!["write it", "", stopped[0]],
        ),
    ] {
        let _ = std::fs::remove_file(tree.join("begun"));
        let runs = matches!(then[0], Step::ToolCall { .. });
        let acts = vec![cut_off("a"), then, deltas(&[stopped[1]])];
        let session = at_work(&tree, &dir, acts, None);
        session.ask("write it", None).expect("accepted");
        wait_until(&session, "the second answer", |log| {
            let requested = |logged: &&Logged| matches!(logged.event, Event::Requested { .. });
            let begun =
                matches!(log.last(), Some(last) if matches!(last.event, Event::Delta { .. }));
            log.iter().filter(requested).count() == 2
                && (stays.is_empty() || begun || runs && tree.join("begun").exists())
        });
        session.cancel(1, None).expect("it is cancelled");
        wait_until(&session, "the turn", settled);
        session.ask("go on", None).expect("accepted");
        wait_until(&session, "the next turn", |log| {
            turns_settled(log) == 2 && settled(log)
        });
        let trunk = session.trunk();
        let holds: Vec<&str> = trunk[1..].iter().map(|said| &*said.content).collect();
        assert_eq!(holds, [stays, vec!["go on", stopped[1]]].concat());
        reads_whole(&session);
        projects(&session.events_from(0), &dir);
    }
    tidy(&[&tree, &dir]);
}

/// Where a cut answer has filled the window, the summary for the rebuild may be
/// refused as well. The turn then settles `summary_failed`, and leaves that
/// answer out too: the next message goes without it.
#[test]
fn a_cut_answer_leaves_a_turn_whose_summary_failed() {
    let tree = scratch("cut-summary-failed");
    let too_long = r#"{"error":{"code":400,"type":"exceed_context_size_error"}}"#;
    let acts = vec![
        deltas(&["One."]),
        cut_off("a"),
        vec![Step::Reject(400, too_long.to_owned())],
        vec![Step::Reject(400, too_long.to_owned())],
        deltas(&["Three."]),
    ];
    let served = crate::meditation::policy::Served {
        carry: log::MeditationCarry::NativeSummary,
        ..crate::meditation::policy::Served::default()
    };
    let session = windowed_tools(&tree, acts, served);
    for (turn, text) in (1..).zip(["one", "write it", "go on"]) {
        session.ask(text, None).expect("accepted");
        let log = wait_until(&session, "the turn", |log| {
            turns_settled(log) == turn && settled(log)
        });
        let failed = settled_as(&log) == Some(SettleReason::SummaryFailed);
        assert_eq!(failed, turn == 2, "{text}");
    }
    let trunk = session.trunk();
    let holds: Vec<&str> = trunk[1..].iter().map(|said| &*said.content).collect();
    assert_eq!(holds, ["one", "One.", "go on", "Three."]);
    reads_whole(&session);
    projects(&session.events_from(0), &tree);
    tidy(&[&tree]);
}

/// A rebuild may drop a cut answer, and the id of its call may then come again,
/// on one that runs. That one stays in the conversation where the turn fails.
#[test]
fn a_call_that_ran_under_the_id_of_a_cut_one_stays_when_the_turn_fails() {
    let (tree, dir) = (scratch("cut-again-tree"), scratch("cut-again-recording"));
    let mut acts = vec![cut_off("a")];
    acts.extend((1..=10).map(|n| reads(&tree, n, 1_000)));
    acts.push(vec![bash("call-made", "touch made.txt"), measured(90_000)]);
    acts.push(deltas(&[ROWS]));
    acts.push(vec![echoes(0, Some("a"), "again"), measured(5_000)]);
    let gone = TransportFailure::Connect("nobody answered".to_owned());
    acts.push(vec![Step::Fail(gone)]);
    let session = at_work(&tree, &dir, acts, None);
    session.ask("write it", None).expect("accepted");
    let log = wait_until(&session, "the turn", settled);
    assert_eq!(rebuilds(&log).len(), 1);
    let calls = calls_in(&session.trunk());
    assert_eq!(calls.last().map(String::as_str), Some("a"), "{calls:?}");
    reads_whole(&session);
    projects(&log, &dir);
    tidy(&[&tree, &dir]);
}

/// A rebuild may compact the steps of a turn that ran, and keep a cut answer
/// alone. Where the turn then fails or is cancelled, its message stays in the
/// conversation, as the rebuild tells of what came of it. Where no step of the
/// turn ran, it goes.
#[test]
fn a_message_stays_whose_steps_that_ran_were_compacted_before_a_cut_answer() {
    let tree = scratch("cut-compacted");
    let fact = "The tree holds logs.";
    let whole = |id: &str| [cut_off(id), vec![measured(70_000)]].concat();
    for (ran, cancelled) in [(true, false), (false, false), (true, true)] {
        let gate = Gate::new();
        let mut acts = vec![
            vec![Step::Delta(fact.to_owned()), record("note", "fact", fact)],
            deltas(&["One."]),
        ];
        acts.extend(ran.then(|| vec![bash("ran", "touch made.txt")]));
        let last = if cancelled {
            vec![Step::Hold(gate.clone())]
        } else {
            cut_off("c")
        };
        acts.extend([whole("a"), whole("b"), last, deltas(&["Three."])]);
        let served = crate::meditation::policy::Served {
            tail_tokens: 0,
            collapsed_tokens: 0,
            ..crate::meditation::policy::Served::default()
        };
        let session = windowed_tools(&tree, acts, served);
        for (turn, text) in (1..).zip(["look", "write it", "go on"]) {
            session.ask(text, None).expect("accepted");
            if cancelled && turn == 2 {
                assert!(gate.wait_for_a_waiter(), "no answer");
                session.cancel(2, None).expect("it is cancelled");
            }
            let log = wait_until(&session, "the turn", |log| {
                turns_settled(log) == turn && settled(log)
            });
            reads_whole(&session);
            projects(&log, &tree);
        }
        let log = session.events_from(0);
        assert!(!mid_turn_refills(&log).is_empty(), "{log:#?}");
        let trunk = session.trunk();
        let holds: Vec<&str> = trunk[2..].iter().map(|said| &*said.content).collect();
        let stays: &[&str] = if ran { &["write it"] } else { &[] };
        let said = [stays, &["go on", "Three."]].concat();
        assert_eq!(holds, said, "ran: {ran}, cancelled: {cancelled}");
    }
    tidy(&[&tree]);
}

/// A rebuild of the context keeps such a step as it keeps any other. What the
/// model was told of its call stays as it is where the step is collapsed: the
/// line that takes the place of a long result would say that the call had run.
/// Both steps ride into a session that is carried from the rebuild as well.
#[test]
fn a_step_that_was_cut_off_rides_through_a_rebuild() {
    let (tree, dir) = (scratch("cut-rides-tree"), scratch("cut-rides-recording"));
    let mut acts: Vec<Vec<Step>> = (1..=5).map(|n| reads(&tree, n, 1_000)).collect();
    acts.push(cut_off("cut-1"));
    acts.extend((6..=9).map(|n| reads(&tree, n, 1_000)));
    acts.push(cut_off("cut-2"));
    acts.push(vec![bash("call-made", "touch made.txt"), measured(90_000)]);
    acts.extend([deltas(&[ROWS]), says("Done.", 4_000)]);
    let session = at_work(&tree, &dir, acts, None);
    session.ask("write it", None).expect("accepted");
    let log = wait_until(&session, "the turn", settled);
    assert_eq!(rebuilds(&log).len(), 1);
    reads_whole(&session);
    projects(&log, &dir);
    let sent = session.shared.transport.sent();
    let after = &sent.last().expect("a request").messages;
    let shown = |id: &str| {
        let result = |message: &&Message| message.tool_call_id.as_deref() == Some(id);
        after.iter().find(result).map(|message| &*message.content)
    };
    for around in ["call-5", "call-6"] {
        let collapsed = shown(around).expect("an older step");
        assert!(collapsed.starts_with("(You have read"), "{collapsed}");
    }
    let told = tool_loop::cut_off_text(&session.shared.template.tools);
    for id in ["cut-1", "cut-2"] {
        assert_eq!(shown(id), Some(&*told), "{id}");
    }
    let path = dir.join("session.log");
    std::fs::write(&path, text_of(&log)).expect("the log");
    let at = rebuilds(&log)[0].0;
    let carry = crate::drive::carry::read_at(&path, &[], Some(at)).expect("it carries");
    let rode = carry.riding.iter().filter(|rode| rode.content == told);
    assert_eq!(rode.count(), 2);
    tidy(&[&tree, &dir]);
}

/// The operator asks about such a step as about any other, at its answer or
/// at its call.
#[test]
fn a_question_is_asked_at_a_step_that_was_cut_off() {
    let (tree, dir) = (scratch("asked-cut-tree"), scratch("asked-cut-recording"));
    let acts = vec![cut_off("a"), deltas(&["done"])];
    let answers = [deltas(&["It was too long."]), deltas(&["The same."])];
    let session = at_work(&tree, &dir, acts, None).forking_through(Canned::new(answers));
    session.ask("write it", None).expect("accepted");
    let log = wait_until(&session, "the turn", settled);
    let answer = seq_of(&log, |event| matches!(event, Event::Capped { .. }));
    let call = seq_of(&log, |event| matches!(event, Event::ToolCalled(_)));
    for (asked, at) in [answer, call].into_iter().enumerate() {
        let why = OperatorAsk::Text("why?".to_owned());
        session.fork(Some(at), &why).expect("asked");
        wait_until(&session, "the question", |log| {
            settled(log) && fork_outcomes(log).len() == asked + 1
        });
    }
    reads_whole(&session);
    projects(&session.events_from(0), &dir);
    tidy(&[&tree, &dir]);
}

/// A log from before #1205 has digests of requests that held a call as the
/// model wrote it, also where its arguments are no JSON. One from before #1228
/// has them of a call's name as it was written. Each is gone on from all the
/// same, and each of its heads rebuilds.
#[test]
fn a_log_of_calls_that_went_back_as_they_were_written_goes_on() {
    use crate::client::{head::Head, wire, wire::Calls};
    let (tree, dir) = (scratch("as-written-tree"), scratch("as-written-recording"));
    let no_json = "{\"command\":\"echo one\n\"}";
    let acts = vec![
        vec![
            Step::call(0, "call-1", "bash", no_json),
            Step::call(1, "call-2", "functions.bash", "{}"),
        ],
        deltas(&["done"]),
    ];
    let session = at_work(&tree, &dir, acts, None);
    session.ask("count", None).expect("accepted");
    let log = wait_until(&session, "the turn", settled);
    let now = text_of(&log);
    let earlier = [Calls::NamesAsWritten, Calls::AsWritten].map(|calls| {
        let sent = session.shared.transport.sent();
        sent.iter().fold(now.clone(), |text, sent| {
            let head = wire::head_with_calls(
                calls,
                (&sent.model, &sent.tools),
                &sent.template_kwargs,
                &sent.messages[..sent.messages.len() - 1],
            );
            let digest = crate::digest::sha256_hex(head.as_bytes());
            text.replace(Head::of(sent).digest(), &digest)
        })
    });
    assert!(earlier[0] != now && earlier[1] != now && earlier[0] != earlier[1]);
    for text in [now].into_iter().chain(earlier) {
        let lines = log::parse(&text).expect("the log reads");
        let projected = crate::drive::projection::project_in(&lines, &regime(), None, Some(&dir));
        let named = format!("{:?}", projected.expect("it projects").unspellable);
        assert!(!named.contains("could not be rebuilt"), "{named}");
        let read = read_as(&text, &dir).expect("it goes on");
        assert_eq!(read.standing.messages, session.trunk()[1..]);
    }
    tidy(&[&tree, &dir]);
}

/// A turn that the log stopped in the middle of, after a step had finished:
/// its ask and what it ran go on, a call that was running answered as one
/// whose result was not recorded. The ask does not come back, and the note
/// says that the turn was cut short.
#[test]
fn a_turn_cut_short_goes_on_with_what_it_ran() {
    let (tree, dir) = (scratch("cut-tree"), scratch("cut-recording"));
    let second = scratch("cut-second");
    std::fs::write(tree.join("notes.md"), "a note\n").expect("a file");
    let gate = Gate::new();
    let acts = vec![
        vec![bash("call-1", "cat notes.md")],
        vec![Step::Hold(gate.clone()), bash("call-2", "touch made.txt")],
        deltas(&["never"]),
    ];
    let session = at_work(&tree, &dir, acts, None);
    session.ask("read the note", None).expect("accepted");
    assert!(gate.wait_for_a_waiter(), "no step");
    session.steer(Attached::plain("use pnpm")).expect("held");
    let in_flight = text_of(&session.events_from(0));
    gate.open();
    let log = wait_until(&session, "the turn", settled);
    let second_call = log
        .iter()
        .rposition(|logged| matches!(logged.event, Event::ToolCalled(_)))
        .expect("the second call's line");
    let running = text_of(&log[..second_call]);

    // Stopped while the second request was in flight: the first step alone.
    let read = read_as(&in_flight, &dir).expect("it goes on");
    assert_eq!((read.standing.gone, read.standing.cut_short), (None, true));
    assert_eq!(
        read.standing.messages.len(),
        3,
        "the ask, the call, its result"
    );
    assert_eq!(read.turns, 1);
    // What they said meanwhile was never sent, so it comes back; the ask does
    // not.
    let back: Vec<&str> = read.returned.iter().map(|said| &*said.text).collect();
    assert_eq!(back, ["use pnpm"]);

    // Stopped while the second call ran.
    let read = read_as(&running, &dir).expect("it goes on");
    let messages = &read.standing.messages;
    is_whole(messages);
    assert_eq!(messages[3].tool_calls[0].id, "call-2");
    assert_eq!(messages[4].content, UNRECORDED_CALL);
    let next = at_work(&tree, &second, vec![deltas(&["ok"])], Some(read));
    next.ask("go on", None).expect("accepted");
    let log = wait_until(&next, "the next turn", settled);
    let sent = &next.shared.transport.sent()[0].messages;
    let asked = sent.last().expect("the ask");
    assert_eq!(
        (&*asked.content, &*asked.notes),
        ("go on", &[CUT_SHORT.to_owned()][..])
    );
    assert!(
        log.iter()
            .any(|logged| matches!(logged.event, Event::Asked { turn: 2, .. }))
    );
    reads_whole(&next);
    tidy(&[&tree, &dir, &second]);
}

/// What the operator's own commands printed, and no message told of, is told
/// with the first message of the session that goes on, once. A message that
/// met a busy server told nothing, and neither did two of them, or one that was
/// too long before a rebuild. What the server refused is not told again, or
/// this session could send nothing either. A command that still ran where the
/// log stops is not told of, since its end is not known.
#[test]
fn a_command_that_was_not_told_of_is_told_by_the_session_that_goes_on() {
    const TYPED: &str = r#"{"error":{"code":400,"type":"exceed_context_size_error"}}"#;
    // How each request of each turn after the first ends.
    for (failures, told) in [
        (&[][..], 1),
        (&[&[503][..]], 1),
        (&[&[503], &[503]], 1),
        (&[&[400, 503]], 1),
        (&[&[403]], 0),
        (&[&[403], &[503]], 0),
        (&[&[503], &[403]], 0),
    ] {
        let (tree, dir) = (scratch("untold-tree"), scratch("untold-recording"));
        let second = scratch("untold-second");
        let fails = |status: &u16| {
            let body = if *status == 400 { TYPED } else { "not this" };
            vec![Step::Reject(*status, body.to_owned())]
        };
        let mut acts = vec![deltas(&["hello"])];
        acts.extend(failures.iter().flat_map(|turn| turn.iter().map(fails)));
        let session = at_work(&tree, &dir, acts, None);
        session.pin("use pnpm").expect("pinned");
        session.ask("hello", None).expect("accepted");
        wait_until(&session, "the first turn", settled);
        let _ = shelled(&session, "echo printed by hand");
        for turn in 2..failures.len() + 2 {
            session.ask("what is it?", None).expect("accepted");
            wait_until(&session, "the failure", |log| turns_settled(log) == turn);
        }
        let runs = session.shell("sleep 60; echo not over").expect("it runs");
        let read = left_by(&session, &dir);
        session.stop_shell(runs).expect("it stops");
        assert_eq!(read.beside.notices.len(), told, "{failures:?}");
        assert_eq!(read.returned.len(), failures.len().min(1));
        let acts = vec![deltas(&["ok"]), deltas(&["ok"])];
        let next = at_work(&tree, &second, acts, Some(read));
        for (turn, text) in [(1, "go on"), (2, "and?")] {
            next.ask(text, None).expect("accepted");
            wait_until(&next, "the turn", |log| turns_settled(log) == turn);
        }
        for sent in next.shared.transport.sent() {
            let notes = sent.messages.iter().flat_map(|message| &message.notes);
            let printed = notes.filter(|note| note.contains("printed by hand"));
            assert_eq!(printed.count(), told, "{failures:?}");
        }
        reads_whole(&next);
        projects(&next.events_from(0), &second);
        tidy(&[&tree, &dir, &second]);
    }
}

/// The answer to a request that the server refuses with `status`.
fn refuses(status: u16) -> Vec<Step> {
    vec![Step::Reject(status, "not this, or not now".to_owned())]
}

/// A session whose first turn took a step, `meanwhile` what the operator did as
/// it ran. The requests after it go as `then` says, and the turn is over.
fn stepped(
    (tree, dir): (&Path, &Path),
    then: Vec<Vec<Step>>,
    meanwhile: impl FnOnce(&Session<Canned>),
) -> Session<Canned> {
    let gate = Gate::new();
    let mut step = reads(tree, 1, 2_000);
    step.insert(0, Step::Hold(gate.clone()));
    let session = at_work(tree, dir, [vec![step], then].concat(), None);
    session.ask("look", None).expect("accepted");
    assert!(gate.wait_for_a_waiter(), "a step");
    meanwhile(&session);
    gate.open();
    wait_until(&session, "the turn", settled);
    session
}

/// The log of a session whose turn's second request went as `failure` says,
/// `meanwhile` what the operator did as the first step ran. It stops right
/// after a refusal, before the turn was over; or `after` that, once the session
/// had gone on.
fn failed_after_a_step(
    at: (&Path, &Path),
    failure: Vec<Step>,
    meanwhile: impl FnOnce(&Session<Canned>),
    after: &[&str],
) -> String {
    let mut then = vec![failure];
    then.extend(after.iter().map(|_| deltas(&["All right."])));
    let session = stepped(at, then, meanwhile);
    let log = session.events_from(0);
    if after.is_empty() {
        let refused = |logged: &Logged| matches!(logged.event, Event::Rejected { .. });
        let end = log.iter().position(refused).map_or(log.len(), |at| at + 1);
        return text_of(&log[..end]);
    }
    for (text, turn) in after.iter().zip(2..) {
        session.ask(text, None).expect("accepted");
        wait_until(&session, "the turn", |log| {
            turns_settled(log) == turn && settled(log)
        });
    }
    text_of(&session.events_from(0))
}

/// The words of what `read` lists of what the operator said, and of what comes
/// back to them.
fn said_and_returned(read: &Resume) -> (Vec<&str>, Vec<&str>) {
    let said = read.beside.said.iter().map(|(_, text)| &**text);
    let returned = read.returned.iter().map(|back| &*back.text);
    (said.collect(), returned.collect())
}

/// What the server refused in a turn does not go on: the conversation holds
/// the turn's finished step with a line in place of its result, and not what
/// was said since. No rebuild lists that (#1200), and an output that went with
/// it is not told again. The words come back to the operator, unless they said
/// something since.
#[test]
fn what_was_refused_by_the_server_does_not_go_on() {
    let (tree, dir) = (scratch("refused-tree"), scratch("refused-recording"));
    for after in [&[][..], &["go on"]] {
        let meanwhile = |session: &Session<Canned>| {
            let _ = shelled(session, "echo flagged");
            let _ = held(session, "see that?");
        };
        let text = failed_after_a_step((&tree, &dir), refuses(403), meanwhile, after);
        let read = read_as(&text, &dir).expect("it reads");
        let cut_short = after.is_empty();
        assert_eq!(
            (read.standing.gone, read.standing.cut_short),
            (None, cut_short)
        );
        let messages = &read.standing.messages;
        let result = result_in(messages, "call-1").expect("the step");
        assert_eq!(result, crate::drive::refused::LEFT_OUT);
        assert!(
            messages
                .iter()
                .all(|message| message.content != "see that?")
        );
        assert_eq!(read.beside.notices, Vec::<String>::new());
        let expected: &[&str] = if cut_short { &["see that?"] } else { &[] };
        let (said, returned) = said_and_returned(&read);
        assert_eq!((said, &*returned), ([&["look"], after].concat(), expected));
    }
    tidy(&[&tree, &dir]);
}

/// A session from before log v56 kept what the server had refused in a turn,
/// and sent it with the next message. Where that was answered, the log goes on
/// with it. Where the log ends, the server would refuse it again: it is left
/// out, and what was said comes back.
#[test]
fn an_older_log_keeps_what_was_refused_by_the_server_where_an_answer_followed() {
    let (tree, dir) = (scratch("kept-tree"), scratch("kept-recording"));
    // This build keeps so what met a busy server. With another status, and an
    // older version, its log is that of such a session.
    let older = |after: &[&str], version: i64| {
        let meanwhile = |session: &Session<Canned>| {
            let _ = held(session, "see that?");
        };
        let text = failed_after_a_step((&tree, &dir), refuses(503), meanwhile, after);
        let refused = text.replacen("\"status\":503", "\"status\":403", 1);
        let [newest, declared] =
            [log::VERSION, version].map(|version| format!("\"version\":{version}"));
        let older = refused.replacen(&newest, &declared, 1);
        assert!(refused != text && older.contains(&declared));
        read_as(&older, &dir)
    };
    let kept = |read: &Resume| {
        let result = result_in(&read.standing.messages, "call-1").expect("a result");
        result.contains("marker_of_log_1")
    };
    let read = older(&["go on"], 55).expect("it reads");
    assert!(kept(&read));
    let both = (vec!["look", "see that?", "go on"], Vec::new());
    assert_eq!(said_and_returned(&read), both);
    // Of a session that left it out, the next request says otherwise.
    older(&["go on"], 56).expect_err("it held what it had left out");

    let read = older(&[], 55).expect("it reads");
    assert!(!kept(&read));
    assert_eq!(said_and_returned(&read), (vec!["look"], vec!["see that?"]));
    tidy(&[&tree, &dir]);
}

/// Where a log stops before an answer to a turn's last request, the server may
/// refuse what only that request held. The step's output goes on: it gives way
/// to a line with the first message that is refused, and the next message is
/// answered. What was said with it comes back to the operator, and what it told
/// of a command is told again (#1200).
#[test]
fn what_no_answer_followed_may_be_refused_by_the_server_once_its_log_goes_on() {
    let (tree, dir) = (scratch("unheard-tree"), scratch("unheard-recording"));
    let second = scratch("unheard-second");
    let meanwhile = |session: &Session<Canned>| {
        let _ = shelled(session, "echo printed by hand");
        let _ = held(session, "see that?");
    };
    for after_a_kill in [true, false] {
        let mut text = failed_after_a_step((&tree, &dir), refuses(503), meanwhile, &[]);
        if after_a_kill {
            // Killed while that request was out.
            text.truncate(text.trim_end().rfind('\n').expect("a line") + 1);
        }
        let read = read_as(&text, &dir).expect("it reads");
        assert_eq!((read.standing.gone, read.standing.cut_short), (None, true));
        let output = result_in(&read.standing.messages, "call-1").expect("the step");
        assert!(output.contains("marker_of_log_1"), "{output}");
        assert_eq!(said_and_returned(&read), (vec!["look"], vec!["see that?"]));
        let [note] = &read.beside.notices[..] else {
            panic!("one note: {:?}", read.beside.notices);
        };
        assert!(note.contains("printed by hand"), "{note}");

        let acts = vec![refuses(400), deltas(&["All right."])];
        let next = at_work(&tree, &second, acts, Some(read));
        for turn in 1..=2 {
            next.ask("go on", None).expect("accepted");
            wait_until(&next, "the turn", |log| {
                turns_settled(log) == turn && settled(log)
            });
        }
        let sent = next.shared.transport.sent();
        let outputs = [0, 1].map(|nth: usize| result_in(&sent[nth].messages, "call-1"));
        let left_out = crate::drive::refused::LEFT_OUT.to_owned();
        assert_eq!(outputs, [Some(output), Some(left_out)]);
        reads_whole(&next);
        projects(&next.events_from(0), &second);
    }
    tidy(&[&tree, &dir, &second]);
}

/// What the server took goes on, whatever it refuses next (#1200). An answer
/// that the output cap cut off is one: its turn fails there and ends on the
/// step that the answer followed. It came in the session before, where what was
/// said with the step stays too, or in this one.
#[test]
fn what_the_server_took_goes_on_when_the_next_message_is_refused_by_the_server() {
    let (tree, dir) = (scratch("taken-tree"), scratch("taken-recording"));
    let second = scratch("taken-second");
    let cut_off = || vec![Step::FinishReason("length".to_owned())];
    let answer = || deltas(&["All right."]);
    let meanwhile = |session: &Session<Canned>| {
        let _ = held(session, "see that?");
    };
    for (end, both, acts) in [
        (cut_off(), true, vec![refuses(400), answer()]),
        (refuses(503), false, vec![cut_off(), refuses(400), answer()]),
    ] {
        let text = failed_after_a_step((&tree, &dir), end, meanwhile, &[]);
        let read = read_as(&text, &dir).expect("it reads");
        let words = ["look", "see that?"];
        let expected = if both {
            (&words[..], &[][..])
        } else {
            words.split_at(1)
        };
        let (said, returned) = said_and_returned(&read);
        assert_eq!((&*said, &*returned), expected);
        let next = at_work(&tree, &second, acts.clone(), Some(read));
        for turn in 1..=acts.len() {
            next.ask("go on", None).expect("accepted");
            wait_until(&next, "the turn", |log| {
                turns_settled(log) == turn && settled(log)
            });
        }
        let sent = next.shared.transport.sent();
        let messages = &sent.last().expect("a request").messages;
        let output = result_in(messages, "call-1").expect("the step");
        assert!(output.contains("marker_of_log_1"), "{both}: {output}");
        assert_eq!(
            messages.iter().any(|said| said.content == "see that?"),
            both
        );
        reads_whole(&next);
        projects(&next.events_from(0), &second);
    }
    tidy(&[&tree, &dir, &second]);
}

/// An answer that a cancel cut short is one too (#1200): what its request held
/// is still what they said, though the server refused the message after it. That
/// one alone comes back.
#[test]
fn what_a_cut_short_answer_followed_goes_on_after_a_message_refused_by_the_server() {
    let (tree, dir) = (scratch("words-tree"), scratch("words-recording"));
    let begun = vec![Step::Delta("Well".to_owned()), Step::Hold(Gate::new())];
    let then = vec![refuses(503), begun, refuses(400)];
    let session = stepped((&tree, &dir), then, |session| {
        let _ = held(session, "see that?");
    });
    session.ask("go on", None).expect("accepted");
    wait_until(
        &session,
        "its first words",
        |log| matches!(log.last(), Some(last) if matches!(last.event, Event::Delta { .. })),
    );
    session.cancel(2, None).expect("it is cancelled");
    wait_until(&session, "the turn", settled);
    session.ask("and that?", None).expect("accepted");
    let log = wait_until(&session, "the refusal", |log| turns_settled(log) == 3);
    let read = read_as(&text_of(&log), &dir).expect("it reads");
    let both = (vec!["look", "see that?", "go on"], vec!["and that?"]);
    assert_eq!(said_and_returned(&read), both);
    tidy(&[&tree, &dir]);
}

/// Where a tangent is open, what comes back leaves the conversation that its
/// close goes back to as well (#1200).
#[test]
fn what_may_be_refused_by_the_server_leaves_an_open_tangents_beginning_too() {
    let (tree, dir) = (scratch("fork-tree"), scratch("fork-recording"));
    let session = stepped((&tree, &dir), vec![refuses(503)], |session| {
        let _ = held(session, "see that?");
    });
    session.open_tangent("t/1").expect("opened");
    let read = read_as(&text_of(&session.events_from(0)), &dir).expect("it reads");
    assert_eq!(said_and_returned(&read), (vec!["look"], vec!["see that?"]));
    let standing = &read.standing;
    assert_eq!(standing.tangent, Some(standing.messages.len()));
    tidy(&[&tree, &dir]);
}

/// What was said in a tangent leaves the conversation with its close (#1200).
/// No rebuild lists it: neither where the session that opened the tangent
/// closed it, nor where the one that goes on from there does, nor in the
/// session after that. Nor does it come back with a message that the server
/// refuses later.
#[test]
fn a_closed_tangent_is_in_no_list_that_may_be_refused_by_the_server() {
    let (tree, dir) = (scratch("closed-tree"), scratch("closed-recording"));
    let second = scratch("closed-second");
    let settles = |session: &Session<Canned>, turn: usize| {
        wait_until(session, "the turn", |log| {
            turns_settled(log) == turn && settled(log)
        });
    };
    for closed_before in [true, false] {
        let gate = Gate::new();
        let mut step = reads(&tree, 1, 2_000);
        step.insert(0, Step::Hold(gate.clone()));
        let acts = vec![deltas(&["One."]), step, refuses(503), refuses(400)];
        let session = at_work(&tree, &dir, acts, None);
        session.ask("look", None).expect("accepted");
        settles(&session, 1);
        session.open_tangent("t/1").expect("opened");
        session.ask("an aside", None).expect("accepted");
        assert!(gate.wait_for_a_waiter(), "a step");
        let _ = held(&session, "see that?");
        gate.open();
        settles(&session, 2);
        let expected = if closed_before {
            session.close_tangent(&BTreeMap::new()).expect("closed");
            session.ask("not that", None).expect("accepted");
            settles(&session, 3);
            (vec!["look"], vec!["not that"])
        } else {
            (vec!["look", "an aside"], vec!["see that?"])
        };
        let read = read_as(&text_of(&session.events_from(0)), &dir).expect("it reads");
        assert_eq!(said_and_returned(&read), expected);

        let next = at_work(&tree, &second, vec![deltas(&["Yes."])], Some(read));
        if !closed_before {
            next.close_tangent(&BTreeMap::new()).expect("closed");
        }
        next.ask("go on", None).expect("accepted");
        settles(&next, 1);
        assert_eq!(listed(&next), ["look", "go on"]);
        let read = read_as(&text_of(&next.events_from(0)), &second).expect("it reads");
        assert_eq!(
            said_and_returned(&read),
            (vec!["look", "go on"], Vec::new())
        );
        projects(&next.events_from(0), &second);
    }
    tidy(&[&tree, &dir, &second]);
}

/// A message that the server refused is nothing that the person said in the
/// conversation (#1200). A session that goes on from there does not list it
/// at a rebuild either, where the server would refuse it again with every
/// message after it.
#[test]
fn a_message_that_the_server_refused_is_not_listed_by_the_next_session() {
    let (tree, dir) = (scratch("refused-tree"), scratch("refused-recording"));
    let second = scratch("refused-second");
    // Each answer is more than a rebuild keeps whole of the last turns.
    let at_length = |word: &str| says(&format!("{word} ").repeat(12_000), 1_000);
    let acts = vec![
        at_length("hello"),
        vec![Step::Reject(413, "Request Entity Too Large".to_owned())],
        at_length("yes"),
    ];
    let session = at_work(&tree, &dir, acts, None);
    session.pin("use pnpm").expect("pinned");
    for (turn, ask) in (1..).zip(["hello", "a very long text", "is it there?"]) {
        session.ask(ask, None).expect("accepted");
        wait_until(&session, "the turn", |log| {
            turns_settled(log) == turn && settled(log)
        });
    }
    reads_whole(&session);
    let from = left_by(&session, &dir);
    let next = at_work(&tree, &second, vec![deltas(&[ROWS])], Some(from));
    next.declare_meditation(None).expect("admitted");
    let log = wait_until(&next, "the rebuild", meditated);
    let refill = next.trunk()[1].content.clone();
    assert!(refill.contains("\n## turn 1\nhello\n"), "{refill}");
    assert!(!refill.contains("a very long text"), "{refill}");
    projects(&log, &second);
    reads_whole(&next);
    tidy(&[&tree, &dir, &second]);
}

/// A resumed turn (#1151) whose request is too long for the server, before a
/// rebuild and after it. An answer had followed all of it, in the session that
/// it was carried from, so nothing of it is left out: not of the conversation,
/// and not of what the operator said (#1200).
#[test]
fn a_resumed_turn_refused_by_the_server_is_still_among_what_was_said() {
    const TYPED: &str = r#"{"error":{"code":400,"type":"exceed_context_size_error"}}"#;
    let dir = scratch("refused-resumed");
    let mut riding = vec![Message::new(Role::User, "look")];
    riding.extend(ridden_step("call-0"));
    riding.push(Message {
        steered: true,
        ..Message::new(Role::User, "use pnpm")
    });
    let summary = Message::new(Role::User, "what the summary holds");
    let trunk = vec![Message::new(Role::System, HEAD), summary];
    let kept = crate::client::shape::messages_json(&trunk);
    let mut carry = carrying(trunk, riding);
    carry.from.trunk_sha256 = crate::digest::sha256_hex(kept.as_bytes());
    carry.beside.answered = Some(true);
    let mut shape = template();
    shape.limits.context_window = Some(100_000);
    let too_long = || vec![Step::Reject(400, TYPED.to_owned())];
    let acts = Canned::new([too_long(), too_long(), deltas(&["done"])]);
    let interview = Some(interviewing(&[]));
    let session = Session::open_with(acts, shape, None, None, None, interview)
        .with_carry(carry)
        .expect("it carries");
    session.keep_recording_in(dir.clone());
    session.pin("the port is 5182").expect("pinned");
    session.resume().expect("the cut turn resumes");
    let log = wait_until(&session, "the refusal", settled);
    assert_eq!(window_meditations(&log).len(), 1, "it was sent again");
    session.ask("go on", None).expect("accepted");
    wait_until(&session, "turn two", |log| turns_settled(log) == 2);
    let left = left_by(&session, &dir);
    let messages = &left.standing.messages;
    assert_eq!(result_in(messages, "call-0").as_deref(), Some("ran"));
    assert!(messages.iter().any(|message| message.content == "use pnpm"));
    let said: Vec<&str> = left.beside.said.iter().map(|(_, text)| &**text).collect();
    assert_eq!(said, ["look", "use pnpm", "go on"]);
    reads_whole(&session);
    tidy(&[&dir]);
}

/// A server may send a call's later pieces under an empty id and name, or
/// under others: the call is the one that the first pieces name, as the
/// session ran it. So where the log stops in the request after it, it goes on
/// once, with its result.
#[test]
fn a_call_goes_on_once_whatever_its_later_pieces_name() {
    let (tree, dir) = (scratch("pieces-tree"), scratch("pieces-recording"));
    std::fs::write(tree.join("notes.md"), "a note\n").expect("a file");
    let piece = |name: &str, tool: &str, arguments: &str| Step::ToolCall {
        index: 0,
        id: Some(name.to_owned()),
        name: Some(tool.to_owned()),
        arguments: arguments.to_owned(),
    };
    for (id, tool) in [("", ""), ("call-2", "read")] {
        let gate = Gate::new();
        let whole = vec![
            piece("call-1", "bash", r#"{"command":"#),
            piece(id, tool, r#""cat notes.md"}"#),
        ];
        let acts = vec![whole, vec![Step::Hold(gate.clone())]];
        let session = at_work(&tree, &dir, acts, None);
        session.ask("read the note", None).expect("accepted");
        assert!(gate.wait_for_a_waiter(), "no step");
        let read = left_by(&session, &dir);
        gate.open();
        wait_until(&session, "the turn", settled);
        let messages = &read.standing.messages;
        is_whole(messages);
        let calls: Vec<(&str, &str)> = messages
            .iter()
            .flat_map(|message| &message.tool_calls)
            .map(|call| (&*call.id, &*call.name))
            .collect();
        assert_eq!(calls, [("call-1", "bash")], "{id:?}");
        assert_eq!(messages[2].content, "a note\n", "{id:?}");
    }
    tidy(&[&tree, &dir]);
}

/// Where no command asks first, one runs as soon as the model has asked for
/// it. So a log that stops while a turn's first command runs leaves the
/// message and the command in the conversation, with no result recorded: the
/// command may have done its work, as this one has, and a message that came
/// back would have it done again.
#[test]
fn a_first_command_that_was_running_goes_on() {
    let (tree, dir) = (scratch("running-tree"), scratch("running-recording"));
    let acts = vec![vec![bash("call-1", "touch made.txt")], deltas(&["Made."])];
    let session = at_work(&tree, &dir, acts, None);
    session.ask("make it", None).expect("accepted");
    let log = wait_until(&session, "the turn", settled);
    let over = log
        .iter()
        .position(|logged| matches!(logged.event, Event::ToolCalled(_)))
        .expect("the command's line");
    assert!(tree.join("made.txt").exists());
    let read = read_as(&text_of(&log[..over]), &dir).expect("it goes on");
    assert_eq!((read.standing.gone, read.standing.cut_short), (None, true));
    assert_eq!(read.returned, []);
    let messages = &read.standing.messages;
    is_whole(messages);
    assert_eq!(messages[0].content, "make it");
    assert_eq!(messages[1].tool_calls[0].id, "call-1");
    assert_eq!(messages[2].content, UNRECORDED_CALL);
    // Before the model had asked for it whole, nothing had run.
    let answered = log
        .iter()
        .position(|logged| matches!(logged.event, Event::Called { .. }))
        .expect("the answer that asked for it");
    let read = read_as(&text_of(&log[..answered]), &dir).expect("it goes on");
    assert_eq!((read.standing.gone, read.returned.len()), (Some(1), 1));
    tidy(&[&tree, &dir]);
}

/// A turn that had run nothing where the log stops comes back whole and
/// unsent, its picture with it: a call of it waited for the operator, and what
/// they said meanwhile comes back behind it. None of it is in the
/// conversation, and the next ask is that turn again.
#[test]
fn a_turn_that_had_run_nothing_comes_back_unsent() {
    let (tree, dir) = (
        scratch("nothing-ran-tree"),
        scratch("nothing-ran-recording"),
    );
    let png = attach::tests::png("a picture");
    let picture = attach::uploaded(png.clone(), Some(&dir)).expect("kept");
    let session = Session::open_with(
        Canned::new([
            deltas(&["hello"]),
            vec![bash("call-1", "rm -r build")],
            deltas(&["never"]),
        ]),
        looping(),
        None,
        Some(tools(
            Confinement::Unconfined,
            &tree,
            &["true"],
            None,
            Decider::Operator,
        )),
        None,
        Some(interviewing(&[])),
    );
    session.keep_recording_in(dir.clone());
    session.ask("hello", None).expect("accepted");
    wait_until(&session, "the first turn", settled);
    let attached = attach::attached_with(
        "make it look like this",
        std::slice::from_ref(&picture),
        &Attaching {
            recording: Some(dir.clone()),
            ..Attaching::default()
        },
    )
    .expect("attached");
    session
        .ask_attached(attached, None, false)
        .expect("accepted");
    waiting_on(&session);
    session
        .steer(Attached::plain("and use pnpm"))
        .expect("held");
    let read = left_by(&session, &dir);
    assert_eq!(read.standing.messages.len(), 2, "turn one alone");
    assert_eq!(read.turns, 1);
    let back: Vec<(&str, usize)> = read
        .returned
        .iter()
        .map(|said| (&*said.text, said.files.len()))
        .collect();
    assert_eq!(back, [("make it look like this", 1), ("and use pnpm", 0)]);
    assert_eq!(read.returned[0].files[0], (picture.file.clone(), Some(png)));
    session
        .approve("call-1", Decision::Decline)
        .expect("answered");
    wait_until(&session, "the turn", settled);

    let second = scratch("nothing-ran-second");
    let next = Session::open(Canned::new([deltas(&["ok"])]), looping())
        .going_on_from(Resume {
            object: None,
            ..read
        })
        .expect("it goes on");
    next.keep_recording_in(second.clone());
    let kept = std::fs::read(second.join(&picture.file.path)).expect("kept beside the new log");
    assert_eq!(kept, *picture.bytes);
    let lines = next.events_from(0);
    assert!(matches!(&lines[1].event, Event::AskReturned { text, files }
        if text == "make it look like this" && files == std::slice::from_ref(&picture.file)));
    let Value::Object(status) = next.status() else {
        unreachable!("a status is an object");
    };
    assert_eq!(status.get("turn"), None, "no turn of this session's yet");
    next.ask("make it look like this", None).expect("accepted");
    let log = wait_until(&next, "the turn", settled);
    assert!(
        log.iter()
            .any(|logged| matches!(logged.event, Event::Asked { turn: 2, .. }))
    );
    assert_eq!(next.shared.transport.sent()[0].messages.len(), 4);
    reads_whole(&next);
    tidy(&[&tree, &dir, &second]);
}

/// A last turn that was cancelled before the model said a word, as when the
/// app quits, or whose server never answered, left nothing in the
/// conversation: its message comes back too, and the next one is that turn
/// again. One that said something stands there, and the note says that it was
/// cut short.
#[test]
fn a_last_turn_that_left_nothing_comes_back() {
    let (tree, dir) = (scratch("left-tree"), scratch("left-recording"));
    let held = |gate: &Gate, before: &[&str]| {
        let mut act = deltas(before);
        act.extend([Step::Hold(gate.clone()), Step::Delta("never".to_owned())]);
        act
    };
    let unanswered = TransportFailure::Connect("nobody answered".to_owned());
    let gates = [Gate::new(), Gate::new()];
    for (act, gate, back) in [
        (held(&gates[0], &[]), Some(&gates[0]), &["build it"][..]),
        (held(&gates[1], &["Well,"]), Some(&gates[1]), &[]),
        (vec![Step::Fail(unanswered)], None, &["build it"]),
    ] {
        let session = at_work(&tree, &dir, vec![deltas(&["hello"]), act], None);
        session.ask("hello", None).expect("accepted");
        wait_until(&session, "the first turn", settled);
        session.ask("build it", None).expect("accepted");
        if let Some(gate) = gate {
            assert!(gate.wait_for_a_waiter(), "no answer");
            session.cancel(2, None).expect("stop asked");
            gate.open();
        }
        wait_until(&session, "the turn", settled);
        session.end(None).expect("ended");
        reads_whole(&session);
        let read = left_by(&session, &dir);
        let returned: Vec<&str> = read.returned.iter().map(|said| &*said.text).collect();
        assert_eq!(returned, back);
        assert_eq!(read.standing.messages.len(), 4 - 2 * back.len());
        assert_eq!(read.turns as usize, 2 - back.len());
        assert_eq!(read.standing.cut_short, back.is_empty());
    }
    tidy(&[&tree, &dir]);
}

/// A background command that was still running where the log stops may have
/// stopped, and the note says so. One that had ended since the last message
/// is told of with the first one here, its output where the earlier session
/// kept it, and is told of once.
#[test]
fn what_ran_in_the_background_is_told_with_the_first_message() {
    let (tree, dir) = (scratch("background-tree"), scratch("background-recording"));
    let acts = vec![
        vec![in_the_background("call-1", "echo built")],
        vec![in_the_background("call-2", "sleep 600")],
        deltas(&["Both are started."]),
    ];
    let session = backgrounding(&tree, Some(&dir), acts);
    session.keep_recording_in(dir.clone());
    session.ask("start them", None).expect("accepted");
    let log = wait_until(&session, "the turn and the first command", |log| {
        turns_settled(log) == 1 && ended_jobs(log).len() == 1
    });
    let read = left_by(&session, &dir);
    assert!(read.beside.left_running);
    let second = scratch("background-second");
    let next = Session::open(
        Canned::new([deltas(&["ok"]), deltas(&["ok again"])]),
        looping(),
    )
    .going_on_from(read)
    .expect("it goes on");
    next.keep_recording_in(second.clone());
    next.ask("and now?", None).expect("accepted");
    wait_until(&next, "the turn", settled);
    next.ask("and then?", None).expect("accepted");
    wait_until(&next, "the next turn", two_settled);
    let sent = next.shared.transport.sent();
    let ask = sent[0].messages.last().expect("the ask");
    assert_eq!(
        ask.notes[0],
        "This session goes on from an earlier one. Files may have changed since then, and \
         commands that ran in the background may have stopped."
    );
    let ended = &ask.notes.last().expect("the end of a command");
    let output = log
        .iter()
        .find_map(|logged| match &logged.event {
            Event::BackgroundEnded { files, .. } => files.first().map(|file| dir.join(&file.path)),
            _ => None,
        })
        .expect("its output is kept");
    let output = std::fs::canonicalize(output).expect("it is there");
    assert!(ended.contains(&*output.to_string_lossy()), "{ended}");
    assert!(ended.contains("built"), "{ended}");
    let last = sent[1].messages.last().expect("the next ask");
    assert!(last.notes.is_empty(), "each is told once: {last:?}");
    reads_whole(&next);
    session.end(None).expect("ended");
    tidy(&[&tree, &dir, &second]);
}

/// A background command that was stopped for the size of its output is told of
/// so in the next session too: the log names its file, which is as large.
#[test]
fn a_command_that_outgrew_its_file_is_told_of_so_in_the_next_session() {
    let (tree, dir) = (scratch("outgrown-tree"), scratch("outgrown-recording"));
    let acts = vec![
        vec![in_the_background("call-1", "echo built")],
        deltas(&["It is started."]),
    ];
    let session = backgrounding(&tree, Some(&dir), acts);
    session.ask("start it", None).expect("accepted");
    let mut log = wait_until(&session, "the turn and the command", |log| {
        turns_settled(log) == 1 && ended_jobs(log).len() == 1
    });
    for logged in &mut log {
        if let Event::BackgroundEnded {
            status,
            exit,
            files,
            ..
        } = &mut logged.event
        {
            (*status, *exit) = (log::BackgroundStatus::Cancelled, None);
            files[0].bytes = log::BACKGROUND_OUTPUT_MOST + 1;
        }
    }
    let read = read_as(&text_of(&log), &dir).expect("it can be gone on from");
    let next = Session::open(Canned::new([deltas(&["ok"])]), looping())
        .going_on_from(read)
        .expect("it goes on");
    let second = scratch("outgrown-second");
    next.keep_recording_in(second.clone());
    next.ask("and now?", None).expect("accepted");
    wait_until(&next, "the turn", settled);
    let sent = next.shared.transport.sent();
    let ask = sent[0].messages.last().expect("the ask");
    let note = ask.notes.last().expect("the end of a command");
    assert!(
        note.contains("was stopped, because its output had passed 1 GB.</summary>"),
        "{note}"
    );
    assert!(note.contains("built"), "{note}");
    session.end(None).expect("ended");
    tidy(&[&tree, &dir, &second]);
}

/// What is to be told of the earlier session's end is told by the first
/// session after it that takes a message: one that was started and asked
/// nothing, or whose only message never joined the conversation, hands it on.
/// Once it was told, no later session tells it again.
#[test]
fn what_no_session_has_told_yet_is_handed_on() {
    let (tree, dir) = (scratch("handed-tree"), scratch("handed-recording"));
    let gate = Gate::new();
    let acts = vec![
        vec![in_the_background("call-1", "sleep 600")],
        vec![Step::Hold(gate.clone())],
    ];
    let session = backgrounding(&tree, Some(&dir), acts);
    session.keep_recording_in(dir.clone());
    session.ask("start it", None).expect("accepted");
    assert!(gate.wait_for_a_waiter(), "no step");
    let mut from = left_by(&session, &dir);
    gate.open();
    wait_until(&session, "the turn", settled);
    session.end(None).expect("ended");

    let mut kept = Vec::new();
    let mut go_on = |from: Resume, acts: Vec<Vec<Step>>| -> (Vec<String>, Resume) {
        let dir = scratch(&format!("handed-{}", kept.len()));
        let asks = acts.len();
        let next = Session::open(Canned::new(acts), looping())
            .going_on_from(from)
            .expect("it goes on");
        next.keep_recording_in(dir.clone());
        for asked in 1..=asks {
            next.ask("go on", None).expect("accepted");
            wait_until(&next, "the turn", |log| {
                turns_settled(log) == asked && settled(log)
            });
        }
        reads_whole(&next);
        let told = next.shared.transport.sent().last().map(|sent| {
            let asked = sent.messages.last().expect("the ask");
            asked.notes.clone()
        });
        let left = left_by(&next, &dir);
        kept.push(dir);
        (told.unwrap_or_default(), left)
    };
    let note = "This session goes on from an earlier one, whose last turn was cut short. Files may \
                have changed since then, and commands that ran in the background may have stopped.";
    let unanswered = TransportFailure::Connect("nobody answered".to_owned());
    let fails = || vec![Step::Fail(unanswered.clone())];
    // Asked nothing; then a message that nobody answered, and two of them;
    // then one that was answered.
    for acts in [
        Vec::new(),
        vec![fails()],
        vec![fails(), fails()],
        vec![deltas(&["ok"])],
    ] {
        let due = if acts.is_empty() { &[][..] } else { &[note] };
        let (told, left) = go_on(from, acts);
        assert_eq!(told, due);
        from = left;
    }
    let (told, _) = go_on(from, vec![deltas(&["ok"])]);
    assert_eq!(told, [GOES_ON]);
    tidy(&[&tree, &dir]);
    tidy(&kept.iter().collect::<Vec<_>>());
}

/// A command's end that was told with a message which nobody answered was told
/// to nobody, whatever was said after it: the next session tells it, and so
/// does the one after that.
#[test]
fn a_commands_end_that_was_told_to_nobody_is_told_by_the_next_session() {
    let (tree, dir) = (scratch("ended-tree"), scratch("ended-recording"));
    let (second, third) = (scratch("ended-second"), scratch("ended-third"));
    let unanswered = TransportFailure::Connect("nobody answered".to_owned());
    let fails = || vec![Step::Fail(unanswered.clone())];
    let mut acts = vec![vec![in_the_background("call-1", "echo built")]];
    acts.extend([deltas(&["It is started."]), fails(), fails()]);
    let session = backgrounding(&tree, Some(&dir), acts);
    session.keep_recording_in(dir.clone());
    session.ask("start it", None).expect("accepted");
    wait_until(&session, "the turn and the command", |log| {
        turns_settled(log) == 1 && ended_jobs(log).len() == 1
    });
    let said_twice = |session: &Session<Canned>, before: usize| {
        for more in 1..=2 {
            session.ask("and now?", None).expect("accepted");
            wait_until(session, "the turn", |log| {
                turns_settled(log) == before + more && settled(log)
            });
        }
    };
    said_twice(&session, 1);
    let next = Session::open(Canned::new([fails(), fails()]), looping())
        .going_on_from(left_by(&session, &dir))
        .expect("it goes on");
    next.keep_recording_in(second.clone());
    said_twice(&next, 0);
    let last = Session::open(Canned::new([deltas(&["ok"])]), looping())
        .going_on_from(left_by(&next, &second))
        .expect("it goes on");
    last.keep_recording_in(third.clone());
    last.ask("and now?", None).expect("accepted");
    wait_until(&last, "the turn", settled);
    let sent = last.shared.transport.sent();
    let notes = &sent[0].messages.last().expect("the ask").notes;
    let ended = notes.iter().filter(|note| note.contains("built")).count();
    assert_eq!(ended, 1, "{notes:?}");
    tidy(&[&tree, &dir, &second, &third]);
}

/// Told in a tangent, it is told again once the tangent is closed, by that
/// session or by the next: the conversation went back to before it was told.
#[test]
fn what_was_told_in_a_tangent_that_was_closed_is_told_again() {
    let tree = scratch("untold-tree");
    let dirs = ["1", "2", "3"].map(|name| scratch(&format!("untold-{name}")));
    let gate = Gate::new();
    let acts = vec![vec![bash("call-1", "true")], vec![Step::Hold(gate.clone())]];
    let session = at_work(&tree, &dirs[0], acts, None);
    session.ask("find it", None).expect("accepted");
    assert!(gate.wait_for_a_waiter(), "no step");
    let from = left_by(&session, &dirs[0]);
    gate.open();
    wait_until(&session, "the turn", settled);

    let next = at_work(&tree, &dirs[1], vec![says("No.", 1_000)], Some(from));
    next.open_tangent("t/1").expect("opened");
    next.ask("is it that?", None).expect("accepted");
    wait_until(&next, "the turn", settled);
    assert!(!left_by(&next, &dirs[1]).beside.cut_short, "it was told");
    next.close_tangent(&BTreeMap::new()).expect("closed");
    reads_whole(&next);
    let from = left_by(&next, &dirs[1]);
    let last = at_work(&tree, &dirs[2], vec![says("Found.", 1_000)], Some(from));
    last.ask("go on", None).expect("accepted");
    wait_until(&last, "the turn", settled);
    let sent = last.shared.transport.sent();
    let asked = sent[0].messages.last().expect("the ask");
    assert_eq!(asked.notes, [CUT_SHORT]);
    tidy(&[&tree]);
    tidy(&dirs.iter().collect::<Vec<_>>());
}

/// A rebuild lists the files that changed. The ones that had changed before
/// this session began are not said to be the model's: the person may have
/// changed them, or anybody else.
#[test]
fn files_that_changed_before_the_session_are_not_said_to_be_the_models() {
    let (tree, dir) = (scratch("changed-tree"), scratch("changed-recording"));
    let (second, third) = (scratch("changed-second"), scratch("changed-third"));
    std::fs::write(tree.join("notes.md"), "a note\n").expect("a file");
    let makes = |name: &str| {
        let touched = vec![bash("call-1", &format!("touch {name}")), measured(1_000)];
        vec![touched, says("Made.", 1_100)]
    };
    let session = at_work(&tree, &dir, makes("first.txt"), None);
    session.ask("make it", None).expect("accepted");
    wait_until(&session, "the turn", settled);
    std::fs::write(tree.join("notes.md"), "another note\n").expect("the person's change");
    let mut acts = makes("second.txt");
    acts.push(deltas(&[ROWS]));
    let next = at_work(&tree, &second, acts, Some(left_by(&session, &dir)));
    next.ask("and another", None).expect("accepted");
    wait_until(&next, "the turn", settled);
    next.declare_meditation(None).expect("admitted");
    let log = wait_until(&next, "the rebuild", meditated);
    let refill = next.trunk()[1].content.clone();
    assert!(
        refill.contains(
            "\n\nYou changed these files since the session started: second.txt (new).\n\n\
             These files had changed before the session started: first.txt (new), notes.md.\n\n"
        ),
        "{refill}"
    );
    assert!(refill.contains("the files that changed"), "{refill}");
    assert!(!refill.contains("the files you changed"), "{refill}");
    projects(&log, &second);
    // One that changes nothing itself says nothing of the model's changes.
    let from = left_by(&next, &second);
    let last = at_work(&tree, &third, vec![deltas(&["NONE"])], Some(from));
    last.declare_meditation(None).expect("admitted");
    wait_until(&last, "the rebuild", meditated);
    let refill = last.trunk()[1].content.clone();
    assert!(!refill.contains("You changed these files"), "{refill}");
    assert!(
        refill.contains("started: first.txt (new), notes.md, second.txt (new)."),
        "{refill}"
    );
    tidy(&[&tree, &dir, &second, &third]);
}

/// A carried session's rebuild takes the place of the one that it started from,
/// which named the files that had changed by then. So it names them itself
/// (#1209), and so does a session that goes on from there.
#[test]
fn a_carried_session_lists_the_files_that_had_changed_before_the_carry() {
    let tree = scratch("files-tree");
    let dirs = ["1", "2", "3"].map(|name| scratch(&format!("files-{name}")));
    std::fs::write(tree.join("notes.md"), "a note\n").expect("a file");
    let makes = |name: &str| {
        let touched = vec![bash("call-1", &format!("touch {name}")), measured(1_000)];
        vec![touched, says("Made.", 1_100), deltas(&[ROWS])]
    };
    let refill = |session: &Session<Canned>| {
        session.declare_meditation(None).expect("declared");
        wait_until(session, "the rebuild", meditated);
        session.trunk()[1].content.clone()
    };
    let first = at_work(&tree, &dirs[0], makes("first.txt"), None);
    asked(&first, "make it");
    assert!(refill(&first).contains("started: first.txt (new).\n"));
    let carry = carry_from(&first, &dirs[0], None);
    let next = carried_at_work((&tree, &dirs[1]), makes("second.txt"), carry);
    asked(&next, "and another");
    let refilled = refill(&next);
    assert!(
        refilled.contains(
            "\n\nYou changed these files since the session started: second.txt (new).\n\n\
             These files had changed before the session started: first.txt (new).\n\n"
        ),
        "{refilled}"
    );
    projects(&next.events_from(0), &dirs[1]);
    let from = left_by(&next, &dirs[1]);
    let last = at_work(&tree, &dirs[2], vec![deltas(&["NONE"])], Some(from));
    let refilled = refill(&last);
    assert!(
        refilled.contains("before the session started: first.txt (new), second.txt (new)."),
        "{refilled}"
    );
    tidy(&[&tree]);
    tidy(&dirs.iter().collect::<Vec<_>>());
}

/// A session that was started in another folder meanwhile, and asked nothing,
/// has that folder's files on its start. They are nothing that this one's
/// folder had, so a rebuild here does not say that they are gone.
#[test]
fn the_files_of_another_folder_are_not_said_to_have_changed_here() {
    let (here, there) = (scratch("here-tree"), scratch("there-tree"));
    let dirs = ["1", "2", "3"].map(|name| scratch(&format!("here-{name}")));
    std::fs::write(there.join("theirs.txt"), "a note\n").expect("a file");
    let in_folder = |tree: &Path, dir: &Path, acts: Vec<Vec<Step>>, from: Option<Resume>| {
        let cwd = tree.to_string_lossy().into_owned();
        at_work_as(|_, tools| tools.cwd = cwd, (tree, dir), acts, from)
    };
    let acts = vec![vec![bash("call-1", "touch made.txt")], deltas(&["Made."])];
    let session = in_folder(&here, &dirs[0], acts, None);
    session.ask("make it", None).expect("accepted");
    wait_until(&session, "the turn", settled);
    session.pin("use pnpm").expect("pinned");
    let from = left_by(&session, &dirs[0]);
    let elsewhere = in_folder(&there, &dirs[1], Vec::new(), Some(from));
    let from = left_by(&elsewhere, &dirs[1]);
    let next = in_folder(&here, &dirs[2], vec![deltas(&[ROWS])], Some(from));
    next.declare_meditation(None).expect("admitted");
    wait_until(&next, "the rebuild", meditated);
    let refill = next.trunk()[1].content.clone();
    assert!(!refill.contains("theirs.txt"), "{refill}");
    tidy(&[&here, &there]);
    tidy(&dirs.iter().collect::<Vec<_>>());
}

/// The model's own note is kept in a session that goes on, though its server
/// gives a call the id that it gave one before, in a request that has the
/// number of the earlier one: each log counts its lines from 0.
#[test]
fn a_note_under_an_id_that_came_along_is_kept() {
    let dir = scratch("noted-recording");
    let note = |text: &str| {
        let noted = vec![Step::Delta(text.to_owned()), record("call_0", "fact", text)];
        vec![noted, deltas(&["Noted."])]
    };
    let asked_at = |log: &[Logged]| seq_of(log, |event| matches!(event, Event::Requested { .. }));
    let notes = |log: &[Logged]| -> Vec<String> {
        log.iter()
            .filter_map(|logged| match &logged.event {
                Event::Captured { outcome, .. } => Some(outcome.clone()),
                _ => None,
            })
            .collect()
    };
    let first = "The parser drops blank lines before it tokenizes.";
    let session = self_capturing(note(first), 3);
    let pinned = ["use pnpm", "The port is 5182."].map(|text| session.pin(text).expect("pinned"));
    session.retire_entry(&pinned[0]).expect("retired");
    session.ask("how does it parse?", None).expect("accepted");
    let earlier = wait_until(&session, "the turn", settled);
    assert_eq!(notes(&earlier), ["recorded"]);

    let second = "The tokenizer reads one line at a time.";
    let mut interview = interviewing(&[]);
    interview.self_capture = Some(crate::capture::tools::Cadence::DEFAULT);
    let mut shape = template();
    declare_self_capture(&mut shape, Some(&interview));
    let next = Session::open_with(
        Canned::new(note(second)),
        shape,
        None,
        None,
        None,
        Some(interview),
    )
    .going_on_from(left_by(&session, &dir))
    .expect("it goes on");
    // A line more, a refused one, and the requests have the same number.
    let _ = next.refuse_another_model();
    next.ask("and then?", None).expect("accepted");
    let log = wait_until(&next, "the turn", settled);
    assert_eq!(asked_at(&log), asked_at(&earlier), "the same number");
    assert_eq!(notes(&log), ["recorded"], "{log:#?}");
    let held: Vec<String> = live_entries(&next)
        .into_iter()
        .map(|(_, text)| text)
        .collect();
    for text in [first, second] {
        assert!(held.iter().any(|held| held.contains(text)), "{held:?}");
    }
    reads_whole(&next);
    tidy(&[&dir]);
}

/// A model with a smaller window goes on with a conversation that is too long
/// for it: the context is rebuilt before the first request, which is well
/// formed and shorter. The model is asked before that, as with any message
/// that arrives over a full context, where the question itself still fits.
#[test]
fn a_conversation_too_long_for_the_new_window_is_rebuilt_first() {
    let (tree, dir) = (scratch("window-tree"), scratch("window-recording"));
    let mut acts: Vec<Vec<Step>> = (1..=40).map(|n| reads(&tree, n, 32_000)).collect();
    acts.push(says("Every log is read.", 32_000));
    let session = at_work(&tree, &dir, acts, None);
    session.ask("read them", None).expect("accepted");
    wait_until(&session, "the turn", settled);
    for (window, asked) in [(40_000, true), (30_000, false)] {
        let second = scratch("window-second");
        let mut acts = vec![says("Built.", 5_000)];
        if asked {
            acts.insert(0, deltas(&[ROWS]));
        }
        let read = left_by(&session, &dir);
        let next = at_work_over(window, &tree, &second, acts, Some(read));
        next.ask("build it", None).expect("accepted");
        let log = wait_until(&next, "the turn", settled);
        assert_eq!(rebuilds(&log).len(), 1, "{window}");
        let sent = next.shared.transport.sent();
        assert_eq!(sent.len(), 1 + usize::from(asked), "{window}");
        let first = &sent[usize::from(asked)].messages;
        is_whole(first);
        assert_eq!(first.len(), 3, "the head, the refill and the message");
        let refill = &first[1].content;
        assert_eq!(refill.contains(ROWS_KEPT), asked, "{refill}");
        assert!(refill.contains("\n## turn 1\nread them\n"), "{refill}");
        assert!(!refill.contains(NOTHING_CHANGED), "{refill}");
        assert!(first[2].notes.iter().any(|note| note == GOES_ON));
        projects(&log, &second);
        reads_whole(&next);
        tidy(&[&second]);
    }
    tidy(&[&tree, &dir]);
}

/// The operator changed the model in the earlier session (#1182), so it is the
/// last one that the new session goes on with: every head of either log
/// rebuilds, and the length that the server measured is trusted. A start that
/// asks the model of the log's first line asks another than the one that
/// measured it, and trusts nothing.
#[test]
fn the_model_that_was_asked_last_is_the_one_that_goes_on() {
    let (tree, dir) = (scratch("model-tree"), scratch("model-recording"));
    let acts = vec![says("It is the loader.", 2_000), says("Built.", 31_000)];
    let session = at_work(&tree, &dir, acts, None);
    session.ask("find it", None).expect("accepted");
    wait_until(&session, "the first turn", settled);
    change(&session, "another-model", Some(100_000)).expect("changed");
    session.ask("build it", None).expect("accepted");
    wait_until(&session, "the second turn", settled);
    let sent = session.shared.transport.sent();
    let estimate = estimate_of(sent.last().expect("a request"));
    for (model, measured) in [
        ("another-model", Some((31_000, estimate))),
        ("a-model", None),
    ] {
        let second = scratch("model-second");
        let read = left_by(&session, &dir);
        assert_eq!(read.model, "another-model");
        let (mut shape, tools) = counting(&tree, tool_loop::ToolSurface::Standard, false);
        shape.model = model.to_owned();
        let next = Session::open_with(
            Canned::new([says("Yes.", 32_000)]),
            shape,
            None,
            Some(tools),
            None,
            Some(in_the_starter_library_at("plan")),
        )
        .going_on_from(read)
        .expect("it goes on");
        next.keep_recording_in(second.clone());
        assert_eq!(next.shared.lock().measured_prompt, measured, "{model}");
        next.ask("is it so?", None).expect("accepted");
        let log = wait_until(&next, "the turn", settled);
        assert_eq!(asked_models(&next), [model]);
        projects(&log, &second);
        reads_whole(&next);
        tidy(&[&second]);
    }
    tidy(&[&tree, &dir]);
}

/// A rebuild asked for before the first message, and a question to the side:
/// neither has a request of this log to be cut at. The rebuild is made with
/// what working memory holds, and the note is told with the message after it.
#[test]
fn a_rebuild_asked_for_before_the_first_message_is_made() {
    let (tree, dir) = (scratch("first-tree"), scratch("first-recording"));
    let second = scratch("first-second");
    let session = at_work(&tree, &dir, vec![says("It is the loader.", 2_000)], None);
    session.ask("find it", None).expect("accepted");
    wait_until(&session, "the turn", settled);
    session.pin("The port is 5182.").expect("pinned");
    let read = left_by(&session, &dir);
    let next = at_work(&tree, &second, vec![says("Built.", 2_000)], Some(read));
    assert!(
        next.fork(None, &OperatorAsk::Text("why?".to_owned()))
            .is_err()
    );
    assert!(next.refill_preview().is_some());
    next.declare_meditation(None).expect("admitted");
    wait_until(&next, "the rebuild", meditated);
    next.ask("build it", None).expect("accepted");
    let log = wait_until(&next, "the turn", |log| {
        turns_settled(log) == 1 && settled(log)
    });
    let sent = next.shared.transport.sent();
    let [sent] = sent.as_slice() else {
        panic!("the one request: {sent:#?}");
    };
    let refill = &sent.messages[1].content;
    assert!(refill.contains("The port is 5182."), "{refill}");
    assert!(!refill.contains(NOTHING_CHANGED), "{refill}");
    assert_eq!(sent.messages[2].content, "find it", "a short turn is kept");
    let ask = sent.messages.last().expect("the ask");
    assert!(ask.notes.iter().any(|note| note == GOES_ON), "{ask:?}");
    projects(&log, &second);
    reads_whole(&next);
    tidy(&[&tree, &dir, &second]);
}

/// The first message says that the session goes on from another one, and the
/// model is told so as long as that message stays. Where every answer to it was
/// cut off, the message leaves with its turn, and the next one says it again. So
/// a rebuild among those answers does not count it as told, nor say that nothing
/// has changed. Where a step ran, the message stays and is not said again.
#[test]
fn what_the_first_message_told_is_told_again_when_its_answers_were_all_cut_off() {
    let (tree, dir) = (scratch("note-cut-tree"), scratch("note-cut-recording"));
    // More than a rebuild keeps whole of the last turns.
    let at_length = says(&"the loader ".repeat(6_000), 2_000);
    let session = at_work(&tree, &dir, vec![at_length], None);
    session.ask("find it", None).expect("accepted");
    wait_until(&session, "the turn", settled);
    for ran in [false, true] {
        let second = scratch("note-cut-second");
        let mut acts = vec![[cut_off("a"), vec![measured(90_000)]].concat()];
        acts.extend([deltas(&[ROWS]), cut_off("b"), cut_off("c")]);
        acts.push(says("Written.", 5_000));
        if ran {
            acts.insert(0, vec![echoes(0, Some("ran"), "one")]);
        }
        let read = left_by(&session, &dir);
        let next = at_work(&tree, &second, acts, Some(read));
        for (turn, text) in [(1, "write it"), (2, "go on")] {
            next.ask(text, None).expect("accepted");
            let log = wait_until(&next, "the turn", |log| {
                turns_settled(log) == turn && settled(log)
            });
            assert_eq!(rebuilds(&log).len(), 1, "{ran}");
            reads_whole(&next);
            projects(&log, &second);
        }
        let sent = next.shared.transport.sent();
        let messages = &sent.last().expect("a request").messages;
        let refill = &messages[1].content;
        assert_eq!(refill.contains(NOTHING_CHANGED), ran, "{refill}");
        let says_it = |message: &&Message| message.notes.iter().any(|note| note == GOES_ON);
        let told = messages.iter().filter(says_it);
        let told: Vec<&str> = told.map(|message| &*message.content).collect();
        assert_eq!(told, [if ran { "write it" } else { "go on" }]);
        tidy(&[&second]);
    }
    tidy(&[&tree, &dir]);
}

/// A rebuild that was held for the operator, since the model had not
/// addressed what they flagged, holds nothing in the next session: it takes
/// a message, and the flag still waits for a rebuild to carry it.
#[test]
fn a_held_rebuild_does_not_hold_the_session_that_goes_on() {
    let dir = scratch("held-recording");
    let session = three_decisions_then(
        |meditations| {
            meditations.audit = true;
            meditations.reconcile_gate = crate::meditation::policy::ReconcileGate::Refuse;
        },
        vec![deltas(&["1. KEEP\n2. KEEP\n"]), deltas(&["nothing to say"])],
    );
    let flagged = live_entries(&session)[0].0.clone();
    session.flag_entry(&flagged, "still so?").expect("a flag");
    session.declare_meditation(None).expect("admitted");
    wait_until(&session, "the hold", |log| {
        log.iter()
            .any(|logged| matches!(logged.event, Event::MeditationHeld { .. }))
    });
    let read = left_by(&session, &dir);
    let next = Session::open_with(
        Canned::new([deltas(&["ok"])]),
        template(),
        None,
        None,
        None,
        Some(interviewing(&[])),
    )
    .going_on_from(read)
    .expect("it goes on");
    next.ask("go on", None).expect("nothing is held");
    wait_until(&next, "the turn", settled);
    is_whole(&next.shared.transport.sent()[0].messages);
    next.declare_meditation(None).expect("admitted");
    let log = wait_until(&next, "the rebuild", meditated);
    let change = log::OperatorChange {
        entry: flagged.clone(),
        kind: "flag".to_owned(),
    };
    assert_eq!(
        every_carried(&log),
        [(Some(vec![change]), Some(vec![flagged]))]
    );
    reads_whole(&next);
    tidy(&[&dir]);
}

/// A log that an older version wrote goes on like this one's. One whose
/// conversation does not come out as its requests carried it is refused in a
/// sentence. It names no flag, also when the log kept a rebuild that `--carry`
/// starts from: the desktop app shows the sentence, and has no flags.
#[test]
fn an_older_log_goes_on_and_one_that_does_not_rebuild_says_so() {
    let (tree, dir) = (scratch("older-tree"), scratch("older-recording"));
    let script = five_turns(&tree);
    let session = at_work(&tree, &dir, script.acts.concat(), None);
    for turn in 1..=4 {
        // No session of that version ran a command of the operator's.
        if turn != 2 {
            (script.before)(&session, turn);
        }
        session.ask(script.asks[turn - 1], None).expect("accepted");
        wait_until(&session, "the turn", settled);
    }
    let text = text_of(&session.events_from(0));
    let now = read_as(&text, &dir).expect("it goes on");
    let (first, rest) = text.split_once('\n').expect("lines");
    let mut start: serde_json::Value = serde_json::from_str(first).expect("JSON");
    start["version"] = serde_json::json!(53);
    let keys = start.as_object_mut().expect("an object");
    keys.remove("cwd");
    keys.remove("worktree_start_sha256");
    let older = read_as(&format!("{start}\n{rest}"), &dir).expect("it goes on");
    assert_eq!(older.standing, now.standing);
    assert_eq!(older.beside, now.beside);
    assert_eq!(older.worktree_at_start, None);

    // The last request carried this result, and not as its last message.
    let (before, after) = rest.rsplit_once("marker_of_log_12").expect("a result");
    let other = format!("{first}\n{before}marker_of_log_7{after}");
    let why = read_as(&other, &dir).expect_err("it does not rebuild");
    let log = dir.join("session.log");
    let log = log.display();
    assert!(
        why.starts_with(&format!(
            "This session cannot go on from where {log} stops: "
        )),
        "{why}"
    );
    assert!(crate::drive::carry::read(&dir.join("session.log"), &[]).is_ok());
    assert!(!why.contains("--"), "{why}");
    tidy(&[&tree, &dir]);
}

/// `session` rebuilds its context, and is asked `text` after it: the request
/// that this sends.
fn rebuilt_and_asked(session: &Session<Canned>, text: &str) -> RequestShape {
    let refills = |log: &[Logged]| {
        let made = |logged: &&Logged| matches!(logged.event, Event::Meditated { .. });
        log.iter().filter(made).count()
    };
    let before = refills(&session.events_from(0));
    session.declare_meditation(None).expect("declared");
    wait_until(session, "the rebuild", |log| {
        refills(log) > before && meditated(log)
    });
    asked(session, text)
}

/// `session` is asked `text`, and that turn ends: the last request it sent.
fn asked(session: &Session<Canned>, text: &str) -> RequestShape {
    let before = turns_settled(&session.events_from(0));
    session.ask(text, None).expect("accepted");
    wait_until(session, "the turn", |log| {
        turns_settled(log) > before && settled(log)
    });
    let sent = session.shared.transport.sent();
    sent.last().expect("a request").clone()
}

/// How many messages of `sent` hold `text`.
fn holding(sent: &RequestShape, text: &str) -> usize {
    let messages = sent.messages.iter();
    messages
        .filter(|message| message.content.contains(text))
        .count()
}

/// What `session` gives back to the operator, as its log says it.
fn given_back(session: &Session<Canned>) -> Vec<String> {
    let log = session.events_from(0).into_iter();
    let back = log.filter_map(|logged| match logged.event {
        Event::AskReturned { text, .. } => Some(text),
        _ => None,
    });
    back.collect()
}

/// What `session` had from the one before and left out here, as its log says
/// it: with which turn, how many outputs, and what the operator had said.
fn left_out_here(session: &Session<Canned>) -> Vec<(u32, u64, Vec<String>)> {
    let log = session.events_from(0).into_iter();
    let left = log.filter_map(|logged| match logged.event {
        Event::EarlierLeftOut {
            turn,
            outputs,
            said,
            ..
        } => Some((turn, outputs, said)),
        _ => None,
    });
    left.collect()
}

/// A small picture in `shade`, kept in `dir` as one that is posted.
fn picture_in(dir: &Path, shade: u8) -> attach::Upload {
    let picture = image::RgbImage::from_pixel(8, 8, image::Rgb([shade; 3]));
    let mut png = std::io::Cursor::new(Vec::new());
    let encoded = picture.write_to(&mut png, image::ImageFormat::Png);
    encoded.expect("a PNG");
    attach::uploaded(png.into_inner(), Some(dir)).expect("kept")
}

/// The operator says `text` with `picture` while a turn of `session` runs.
fn held_with(session: &Session<Canned>, text: &str, picture: &attach::Upload) {
    let pictures = std::slice::from_ref(picture);
    let attached = attach::attached_with(text, pictures, &Attaching::default());
    let said = session.steer(attached.expect("attached")).expect("taken");
    assert!(matches!(said, Said::Held { .. }), "{said:?}");
}

/// What comes back to the operator: `text`, with `picture`.
fn with_picture(text: &str, picture: &attach::Upload) -> resume::Returned {
    resume::Returned {
        text: text.to_owned(),
        files: vec![(picture.file.clone(), Some(picture.bytes.to_vec()))],
    }
}

/// Of each rebuild of `session`, whether it left out all that the session had
/// from the one before but the notes, as its log says it.
fn notes_alone(session: &Session<Canned>) -> Vec<bool> {
    let log = session.events_from(0).into_iter();
    let rebuilds = log.filter_map(|logged| match logged.event {
        Event::Meditated {
            earlier_left_out, ..
        } => Some(earlier_left_out == Some(true)),
        _ => None,
    });
    rebuilds.collect()
}

/// What `session` lists at a rebuild of what the operator said.
fn listed(session: &Session<Canned>) -> Vec<String> {
    let state = session.shared.lock();
    let said = state.said().into_iter();
    said.map(|(_, text)| text.to_owned()).collect()
}

/// The carry from the rebuild at `at` in `from`'s log, or from the last; that
/// session's recording is in `dir`.
fn carry_from(from: &Session<Canned>, dir: &Path, at: Option<u64>) -> Carry {
    let log = dir.join("session.log");
    std::fs::write(&log, text_of(&from.events_from(0))).expect("the log");
    crate::drive::carry::read_at(&log, &[], at).expect("a carry")
}

/// [`at_work`], carried by `carry`.
fn carried_at_work(
    (tree, dir): (&Path, &Path),
    acts: Vec<Vec<Step>>,
    carry: Carry,
) -> Session<Canned> {
    let session = at_work(tree, dir, acts, None).with_carry(carry);
    let session = session.expect("it is carried");
    // What it started with, which it had not when it was opened.
    session.keep_recording_in(dir.to_path_buf());
    session
}

/// `log` as a build from before log v58 wrote it, each request's head as
/// `sent_then` has it by its place among the trunk's; and what stood beside
/// its conversation, kept in `dir`, as such a build kept it.
fn as_before_v58(
    (session, dir): (&Session<Canned>, &Path),
    sent_then: impl Fn(usize, &mut RequestShape),
) -> String {
    let digest = |sent: &RequestShape| {
        let head = crate::client::head::Head::of(sent);
        head.digest().to_owned()
    };
    let mut text = text_of(&session.events_from(0));
    for (at, sent) in session.shared.transport.sent().iter().enumerate() {
        let mut then = sent.clone();
        sent_then(at, &mut then);
        text = text.replace(&digest(sent), &digest(&then));
    }
    let start: serde_json::Value =
        serde_json::from_str(text.lines().next().expect("a line")).expect("JSON");
    let [newest, older] = [log::VERSION, 57].map(|version| format!("\"version\":{version}"));
    let text = text.replacen(&newest, &older, 1);
    // Such a build said nothing of what left. A line of no weight stands there.
    let lines = text.lines().map(|line| {
        let read: serde_json::Value = serde_json::from_str(line).expect("JSON");
        if read["kind"] != "earlier.left_out" {
            return format!("{line}\n");
        }
        let (seq, t, turn) = (&read["seq"], &read["t"], &read["turn"]);
        format!("{{\"kind\":\"stop.asked\",\"seq\":{seq},\"t\":{t},\"turn\":{turn}}}\n")
    });
    let mut text: String = lines.collect();
    if let Some(sha256) = start["resumed_from"]["beside_sha256"].as_str() {
        let kept = std::fs::read(dir.join("files").join(sha256)).expect("it is kept");
        let mut beside: serde_json::Value = serde_json::from_slice(&kept).expect("JSON");
        beside
            .as_object_mut()
            .expect("an object")
            .remove("answered");
        let bytes = beside.to_string().into_bytes();
        let kept = attach::kept_whole(dir, &bytes, "application/json").expect("kept");
        text = text.replace(sha256, &kept.sha256);
    }
    if let Some(sha256) = start["carried_from"]["beside_sha256"].as_str() {
        text = text.replace(&format!("\"beside_sha256\":\"{sha256}\","), "");
    }
    text
}

/// The requests of the log `text` whose conversation does not rebuild from it
/// and its recording in `dir`.
fn unrebuilt(text: &str, dir: &Path) -> Vec<u64> {
    let lines = log::parse(text).expect("it reads");
    let projected = crate::drive::projection::project_in(&lines, &regime(), None, Some(dir));
    let named = projected.expect("it projects").unspellable.into_iter();
    let unrebuilt =
        named.filter(|line| line.kind == "request" && line.why.contains("could not be rebuilt"));
    unrebuilt.map(|line| line.seq).collect()
}

/// The model's answer, which the output cap cut off at once.
fn cut_short() -> Vec<Step> {
    vec![Step::FinishReason("length".to_owned())]
}

/// A session that is carried from another's rebuild lists at its own what the
/// operator had said before (#1209), and not what they said after the first
/// one. Its rebuild takes the place of the one that it started from. So it goes
/// on through a session that goes on from its end, and through a second carry.
#[test]
fn a_carried_session_lists_what_was_said_before_the_carry_at_its_next_rebuild() {
    let tree = scratch("said-tree");
    let dirs = ["1", "2", "3"].map(|name| scratch(&format!("said-{name}")));
    let long = || says(&"hello ".repeat(12_000), 1_000);
    let rebuild = || deltas(&[ROWS]);
    let first = at_work(&tree, &dirs[0], vec![long(), rebuild(), long()], None);
    asked(&first, "look");
    rebuilt_and_asked(&first, "after the rebuild");

    let acts = vec![long(), rebuild(), long()];
    let carry = carry_from(&first, &dirs[0], None);
    let next = carried_at_work((&tree, &dirs[1]), acts, carry);
    assert_eq!(given_back(&next), Vec::<String>::new());
    asked(&next, "go on");
    let sent = rebuilt_and_asked(&next, "and now?");
    let said = "\n## before turn 1\nlook\n\n## turn 1\ngo on\n";
    assert_eq!(holding(&sent, said), 1, "{:?}", sent.messages[1]);
    assert_eq!(holding(&sent, "<summary>"), 1, "one rebuild");
    assert_eq!(holding(&sent, "after the rebuild"), 0);
    projects(&next.events_from(0), &dirs[1]);
    reads_whole(&next);

    let words = ["look", "go on", "and now?", "the last"];
    let third = at_work(
        &tree,
        &dirs[2],
        vec![long()],
        Some(left_by(&next, &dirs[1])),
    );
    asked(&third, "the last");
    assert_eq!(listed(&third), words);
    let carry = carry_from(&next, &dirs[1], None);
    let third = carried_at_work((&tree, &dirs[2]), vec![long()], carry);
    asked(&third, "the last");
    assert_eq!(listed(&third), [words[0], words[1], words[3]]);
    tidy(&[&tree]);
    tidy(&dirs.iter().collect::<Vec<_>>());
}

/// What waits to be told with the next message waits on through a carried
/// session whose one message met a busy server (#1209): the command that the
/// operator ran before the first rebuild is told of, once, in the session
/// after that.
#[test]
fn a_carried_session_hands_on_what_waits_to_be_told() {
    let tree = scratch("waits-tree");
    let dirs = ["1", "2", "3"].map(|name| scratch(&format!("waits-{name}")));
    let rebuilds = |session: &Session<Canned>| {
        session.declare_meditation(None).expect("declared");
        wait_until(session, "the rebuild", meditated);
    };
    let acts = vec![deltas(&["Yes."]), deltas(&[ROWS])];
    let first = at_work(&tree, &dirs[0], acts, None);
    asked(&first, "look");
    let _ = shelled(&first, "echo printed by hand");
    rebuilds(&first);
    let carry = carry_from(&first, &dirs[0], None);
    let next = carried_at_work((&tree, &dirs[1]), vec![refuses(503)], carry);
    asked(&next, "busy");
    rebuilds(&next);
    let carry = carry_from(&next, &dirs[1], None);
    let third = carried_at_work((&tree, &dirs[2]), vec![deltas(&["Yes."]); 2], carry);
    for told in [1, 0] {
        let sent = asked(&third, "go on");
        let notes = sent.messages.last().expect("the message").notes.iter();
        let told_of = notes.filter(|note| note.contains("printed by hand"));
        assert_eq!(told_of.count(), told);
    }
    tidy(&[&tree]);
    tidy(&dirs.iter().collect::<Vec<_>>());
}

/// A step ran, the next answer was cut off inside a call (#1205), and the
/// server was busy after that. It had taken the step's output, which stays when
/// it refuses the first message of the next session. What the operator said
/// after the cut answer had none, so it comes back to them. That holds where
/// that session goes on from the end (#1214), and from a rebuild (#1209).
#[test]
fn an_output_before_a_cut_call_stays_when_the_server_refuses_the_first_message() {
    let tree = scratch("cut-call-tree");
    let dirs = ["1", "2"].map(|name| scratch(&format!("cut-call-{name}")));
    for carries in [false, true] {
        let gate = Gate::new();
        let mut cut = cut_off("a");
        cut.insert(0, Step::Hold(gate.clone()));
        let acts = vec![reads(&tree, 1, 2_000), cut, refuses(503)];
        let first = at_work(&tree, &dirs[0], acts, None);
        first.ask("look", None).expect("accepted");
        assert!(gate.wait_for_a_waiter(), "an answer");
        let _ = held(&first, "see that?");
        gate.open();
        wait_until(&first, "the turn", settled);
        let acts = vec![refuses(400), deltas(&["Yes."])];
        let next = if carries {
            first.pin("the port is 5182").expect("pinned");
            first.declare_meditation(None).expect("declared");
            wait_until(&first, "the rebuild", meditated);
            carried_at_work((&tree, &dirs[1]), acts, carry_from(&first, &dirs[0], None))
        } else {
            at_work(&tree, &dirs[1], acts, Some(left_by(&first, &dirs[0])))
        };
        assert_eq!(given_back(&next), ["see that?"]);
        asked(&next, "not this");
        let sent = asked(&next, "go on");
        let output = result_in(&sent.messages, "call-1").expect("the step");
        assert!(output.contains("marker_of_log_1"), "{output}");
        assert_eq!(holding(&sent, "see that?"), 0);
        reads_whole(&next);
        projects(&next.events_from(0), &dirs[1]);
    }
    tidy(&[&tree]);
    tidy(&dirs.iter().collect::<Vec<_>>());
}

/// Carried from a rebuild in the middle of a turn, a session does not hold that
/// turn's message, which rode on after the rebuild. It comes back to the
/// operator (#1209). Where the turn is carried too, it does not.
#[test]
fn a_carried_session_gives_back_the_message_of_a_turn_that_its_rebuild_cut() {
    let (dir, second) = (scratch("cut-1"), scratch("cut-2"));
    let served = crate::meditation::policy::Served::default;
    let first = windowed(one_long_turn(24), 100_000, served());
    first.keep_recording_in(dir.clone());
    first.ask("build it", None).expect("accepted");
    let log = wait_until(&first, "the long turn", settled);
    let at = log[*mid_turn_refills(&log).last().expect("a refill")].seq;
    let rides = carry_from(&first, &dir, Some(at));
    assert!(!rides.riding.is_empty() && rides.returned.is_empty());
    assert_eq!(rides.beside.said, Vec::new());

    let carry = carry_from(&first, &dir, None);
    let next = windowed(vec![deltas(&["Yes."])], 100_000, served()).with_carry(carry);
    let next = next.expect("it is carried");
    next.keep_recording_in(second.clone());
    assert_eq!(given_back(&next), ["build it"]);
    asked(&next, "build it");
    assert_eq!(listed(&next), ["build it"]);
    projects(&next.events_from(0), &second);
    reads_whole(&next);
    tidy(&[&dir, &second]);
}

/// The steps of a turn that a rebuild had cut stay where the first request of
/// the session that goes on with it fails (#1209), as the steps of any turn do:
/// they ran in the session before. Its log says the same, so another session
/// goes on from there. A turn that had taken no step leaves nothing, and no
/// rebuild lists it. What was said in it comes back to the operator.
#[test]
fn a_carried_session_keeps_the_steps_of_a_cut_turn_whose_first_request_fails() {
    for steps in [true, false] {
        let (dir, before) = (scratch("cut-turn"), scratch("cut-turn-before"));
        let picture = picture_in(&before, 90);
        let mut riding = vec![Message::new(Role::User, "look")];
        if steps {
            riding.extend(ridden_step("call-0"));
        } else {
            let attaching = Attaching::default();
            let pictures = std::slice::from_ref(&picture);
            let said = attach::attached_with("and here", pictures, &attaching);
            riding.push(Message {
                steered: true,
                ..said.expect("attached").message
            });
        }
        let summary = Message::new(Role::User, "what the summary holds");
        let trunk = vec![Message::new(Role::System, HEAD), summary];
        let kept = crate::client::shape::messages_json(&trunk);
        let mut carry = carrying(trunk, riding);
        carry.from.trunk_sha256 = crate::digest::sha256_hex(kept.as_bytes());
        let acts = Canned::new([refuses(503), deltas(&["done"])]);
        let session = Session::open_with(acts, template(), None, None, None, None)
            .with_carry(carry)
            .expect("it carries");
        session.keep_recording_in(dir.clone());
        session.resume().expect("the cut turn resumes");
        wait_until(&session, "the failure", settled);
        // The page has the ask, and what was said after it comes back.
        let said = (!steps).then(|| (1, 0, vec!["and here".to_owned()]));
        assert_eq!(left_out_here(&session), Vec::from_iter(said));
        let kept = attach::recorded(&dir, &picture.file.sha256);
        assert_eq!(kept, (!steps).then(|| picture.bytes.to_vec()));
        let sent = asked(&session, "go on");
        assert_eq!(holding(&sent, "and here"), 0);
        assert_eq!(holding(&sent, "look"), usize::from(steps));
        let ran = result_in(&sent.messages, "call-0");
        assert_eq!(ran.as_deref(), steps.then_some("ran"));
        let said = if steps {
            &["look", "go on"][..]
        } else {
            &["go on"]
        };
        assert_eq!(listed(&session), said);
        projects(&session.events_from(0), &dir);
        let read = left_by(&session, &dir);
        assert_eq!(said_and_returned(&read).0, said);
        tidy(&[&dir, &before]);
    }
}

/// A cut turn goes on in a carried session, which rebuilds its context too. The
/// step that rode is compacted, and an answer that was cut off (#1205) is kept
/// alone. Where the turn then fails, its message stays (#1209), as it does where
/// that step ran in the same session: the rebuild tells of what came of it.
#[test]
fn a_carried_session_keeps_the_message_of_a_cut_turn_whose_steps_it_compacted() {
    let tree = scratch("rode-tree");
    let dirs = ["1", "2"].map(|name| scratch(&format!("rode-{name}")));
    let fact = "The tree holds logs.";
    let build = |acts: Vec<Vec<Step>>| {
        let served = crate::meditation::policy::Served {
            tail_tokens: 0,
            collapsed_tokens: 0,
            ..crate::meditation::policy::Served::default()
        };
        windowed_tools(&tree, acts, served)
    };
    let full = |step: Vec<Step>| [step, vec![measured(70_000)]].concat();
    let first = build(vec![
        vec![Step::Delta(fact.to_owned()), record("note", "fact", fact)],
        deltas(&["One."]),
        full(vec![bash("ran", "touch made.txt")]),
        refuses(503),
    ]);
    first.keep_recording_in(dirs[0].clone());
    asked(&first, "look");
    asked(&first, "write it");
    let at = rebuilds(&first.events_from(0))[0].0;
    let carry = carry_from(&first, &dirs[0], Some(at));
    assert_eq!(steps_in(&carry.riding), 1);
    let acts = vec![full(cut_off("cut")), refuses(503), deltas(&["Two."])];
    let next = build(acts).with_carry(carry).expect("it is carried");
    next.keep_recording_in(dirs[1].clone());
    next.resume().expect("the cut turn resumes");
    wait_until(&next, "the turn", settled);
    assert_eq!(rebuilds(&next.events_from(0)).len(), 1);
    let sent = asked(&next, "go on");
    assert_eq!(calls_in(&sent.messages), Vec::<String>::new());
    assert_eq!(holding(&sent, "write it"), 1);
    assert_eq!(listed(&next), ["look", "write it", "go on"]);
    reads_whole(&next);
    projects(&next.events_from(0), &dirs[1]);
    // A build from before log v58 left it out, and its log reads so.
    let last = next.shared.transport.sent().len() - 1;
    let older = as_before_v58((&next, &dirs[1]), |at, sent| {
        if at == last {
            sent.messages.retain(|said| said.content != "write it");
        }
    });
    assert_eq!(unrebuilt(&older, &dirs[1]), Vec::<u64>::new());
    tidy(&[&tree]);
    tidy(&dirs.iter().collect::<Vec<_>>());
}

/// A long turn over a small window, whose step before its first rebuild waits
/// on `gate`; the request after that rebuild meets a busy server when `busy`.
/// Its log, with the rebuild's place in it. The operator says `see that?` while
/// that step runs, and it is kept in `dir`.
fn cut_with_words(dir: &Path, busy: bool) -> (Vec<Logged>, usize) {
    let build = |acts: Vec<Vec<Step>>| {
        let served = crate::meditation::policy::Served::default();
        windowed(acts, 100_000, served)
    };
    let refill = |log: &[Logged]| *mid_turn_refills(log).first().expect("a refill");
    let session = build(one_long_turn(24));
    session.ask("build it", None).expect("accepted");
    let log = wait_until(&session, "the long turn", settled);
    let after = sent_before(&log, refill(&log));

    let gate = Gate::new();
    let mut acts = one_long_turn(24);
    acts[after - 1].insert(0, Step::Hold(gate.clone()));
    if busy {
        acts[after] = refuses(503);
    }
    let session = build(acts);
    session.keep_recording_in(dir.to_path_buf());
    session.ask("build it", None).expect("accepted");
    assert!(gate.wait_for_a_waiter(), "the step");
    let _ = held(&session, "see that?");
    gate.open();
    let log = wait_until(&session, "the long turn", settled);
    let at = refill(&log);
    (log, at)
}

/// The end of a turn that a rebuild had cut may be what the server refuses,
/// where the session before had no answer to the request after that rebuild
/// (#1209): it met a busy server, or the log stops there. So the output of the
/// turn's last step goes with the first request that is refused, and the next
/// message is answered. What was said with that step comes back to the
/// operator. Where there was an answer, all of it stays.
#[test]
fn a_carried_session_goes_on_without_the_end_of_a_cut_turn_that_had_no_answer() {
    let (dir, second) = (scratch("end-1"), scratch("end-2"));
    let (log, at) = cut_with_words(&dir, false);
    let (busy, busy_at) = cut_with_words(&dir, true);
    for (lines, at, followed) in [
        (&log[..], at, true),
        (&log[..=at], at, false),
        (&busy[..], busy_at, false),
    ] {
        let path = dir.join("session.log");
        std::fs::write(&path, text_of(lines)).expect("the log");
        let carry = crate::drive::carry::read_at(&path, &[], Some(lines[at].seq)).expect("a carry");
        let served = crate::meditation::policy::Served::default();
        let acts = vec![refuses(400), deltas(&["Yes."])];
        let next = windowed(acts, 100_000, served).with_carry(carry);
        let next = next.expect("it is carried");
        next.keep_recording_in(second.clone());
        let back = given_back(&next);
        assert_eq!(back, if followed { &[][..] } else { &["see that?"] });
        next.resume().expect("the cut turn resumes");
        wait_until(&next, "the refusal", settled);
        let sent = asked(&next, "go on");
        let left_out = holding(&sent, crate::drive::refused::LEFT_OUT);
        assert_eq!(left_out, usize::from(!followed));
        assert_eq!(holding(&sent, "see that?"), usize::from(followed));
        let said = ["build it", "see that?", "go on"];
        let said = said.iter().filter(|text| followed || **text != said[1]);
        let said: Vec<&str> = said.copied().collect();
        assert_eq!(listed(&next), said);
        assert_eq!(said_and_returned(&left_by(&next, &second)).0, said);
        projects(&next.events_from(0), &second);
        reads_whole(&next);
    }
    tidy(&[&dir, &second]);
}

/// A rebuild may keep nothing but what the operator had said last. Where a
/// server had taken that, it goes at the second refusal in a row all the same,
/// and comes back to them (#1214). The rebuild may be one of the session that
/// goes on. Its server has taken nothing yet, so the words stand behind the
/// summary and not in it, where nothing could take them out.
#[test]
fn words_alone_behind_a_rebuild_go_at_the_second_refusal_in_a_row() {
    let tree = scratch("alone-tree");
    let dirs = ["1", "2"].map(|name| scratch(&format!("alone-{name}")));
    let build = |acts: Vec<Vec<Step>>| {
        let served = crate::meditation::policy::Served {
            tail_tokens: 0,
            collapsed_tokens: 0,
            ..crate::meditation::policy::Served::default()
        };
        windowed_tools(&tree, acts, served)
    };
    let refill = |session: &Session<Canned>| {
        session.declare_meditation(None).expect("declared");
        wait_until(session, "the rebuild", meditated);
        let trunk = session.trunk();
        let words: Vec<&str> = trunk[2..].iter().map(|said| &*said.content).collect();
        assert_eq!(words, ["see that?"]);
    };
    for here in [false, true] {
        let gate = Gate::new();
        let step = vec![Step::Hold(gate.clone()), bash("ran", "touch made.txt")];
        let end = if here { cut_short() } else { refuses(503) };
        let first = build(vec![step, end, cut_short()]);
        first.keep_recording_in(dirs[0].clone());
        first.pin("the port is 5182").expect("pinned");
        first.ask("look", None).expect("accepted");
        assert!(gate.wait_for_a_waiter(), "a step");
        let _ = held(&first, "see that?");
        gate.open();
        wait_until(&first, "the turn", settled);
        if !here {
            refill(&first);
            asked(&first, "go on");
        }
        let acts = vec![refuses(400), refuses(400), deltas(&["Yes."])];
        let next = build(acts).going_on_from(left_by(&first, &dirs[0]));
        let next = next.expect("it goes on");
        next.keep_recording_in(dirs[1].clone());
        if here {
            refill(&next);
        }
        for (said, holds) in [("one", 1), ("two", 1), ("three", 0)] {
            assert_eq!(holding(&asked(&next, said), "see that?"), holds, "{said}");
            reads_whole(&next);
        }
        let said = vec!["see that?".to_owned()];
        assert_eq!(left_out_here(&next), [(3, 0, said)]);
        projects(&next.events_from(0), &dirs[1]);
    }
    tidy(&[&tree]);
    tidy(&dirs.iter().collect::<Vec<_>>());
}

/// Where there was an answer, that end goes at the second refusal in a row, as
/// the one of a conversation does (#1214), with what was said there.
#[test]
fn the_end_of_a_cut_turn_goes_at_the_second_refusal_in_a_row() {
    let (dir, second) = (scratch("second-1"), scratch("second-2"));
    let (log, at) = cut_with_words(&dir, false);
    let path = dir.join("session.log");
    std::fs::write(&path, text_of(&log)).expect("the log");
    let carry = crate::drive::carry::read_at(&path, &[], Some(log[at].seq)).expect("a carry");
    let acts = vec![refuses(400), refuses(400), deltas(&["Yes."])];
    let served = crate::meditation::policy::Served::default();
    let next = windowed(acts, 100_000, served).with_carry(carry);
    let next = next.expect("it is carried");
    next.keep_recording_in(second.clone());
    next.resume().expect("the cut turn resumes");
    wait_until(&next, "the refusal", settled);
    assert_eq!(left_out_here(&next), []);
    assert_eq!(holding(&asked(&next, "not this"), "see that?"), 1);
    let said = vec!["see that?".to_owned()];
    assert_eq!(left_out_here(&next), [(2, 1, said)]);
    let sent = asked(&next, "go on");
    assert_eq!(holding(&sent, "see that?"), 0);
    assert_eq!(holding(&sent, crate::drive::refused::LEFT_OUT), 1);
    assert_eq!(listed(&next), ["build it", "go on"]);
    reads_whole(&next);
    projects(&next.events_from(0), &second);
    tidy(&[&dir, &second]);
}

/// A request is too long, and the rebuild for it is where the session is told to
/// stop, so the request does not go again. The steps that the rebuild compacted
/// are not in the conversation any more, and the log says the same.
#[test]
fn a_stop_at_the_rebuild_for_a_too_long_request_keeps_what_that_kept() {
    const TYPED: &str = r#"{"error":{"code":400,"type":"exceed_context_size_error"}}"#;
    // The server refuses it as too long, or the connection drops at the window's edge.
    let dropped = TransportFailure::Connect("reset".to_owned());
    for (window, end) in [
        (100_000, Step::Reject(400, TYPED.to_owned())),
        (30_000, Step::Fail(dropped)),
    ] {
        let (tree, dir) = (scratch("stopped-tree"), scratch("stopped-1"));
        let acts = vec![reads(&tree, 1, 18_000), reads(&tree, 2, 19_500), vec![end]];
        let session = at_work_over(window, &tree, &dir, acts, None);
        session.pin("the port is 5182").expect("pinned");
        session.stop_after(100);
        session.ask("look", None).expect("accepted");
        let log = wait_until(&session, "the stop", ended);
        let settles = log.iter().filter_map(|logged| match logged.event {
            Event::TurnSettled { reason, .. } => Some(reason),
            _ => None,
        });
        assert_eq!(settles.collect::<Vec<_>>(), [SettleReason::Stopped]);
        assert_eq!(rebuilds(&log).len(), 1);
        assert_eq!(calls_in(&session.trunk()), ["call-2"]);
        reads_whole(&session);
        projects(&log, &dir);
        tidy(&[&tree, &dir]);
    }
}

/// What was said in a cut turn rides into the session that goes on with it. A
/// third one, carried from a rebuild in that turn, holds neither the turn's
/// message nor that. Both come back to the operator (#1209), though the log of
/// the second one has no line of the words.
#[test]
fn what_was_said_in_a_cut_turn_comes_back_with_its_message() {
    let tree = scratch("both-tree");
    let dirs = ["1", "2"].map(|name| scratch(&format!("both-{name}")));
    let fact = "The tree holds logs.";
    let build = |acts: Vec<Vec<Step>>| {
        let served = crate::meditation::policy::Served {
            tail_tokens: 0,
            collapsed_tokens: 0,
            ..crate::meditation::policy::Served::default()
        };
        windowed_tools(&tree, acts, served)
    };
    let full = |id: &str| vec![bash(id, "touch made.txt"), measured(70_000)];
    let gate = Gate::new();
    let mut step = full("ran");
    step.insert(0, Step::Hold(gate.clone()));
    let first = build(vec![
        vec![Step::Delta(fact.to_owned()), record("note", "fact", fact)],
        deltas(&["One."]),
        step,
        deltas(&["Two."]),
    ]);
    first.keep_recording_in(dirs[0].clone());
    asked(&first, "look");
    first.ask("write it", None).expect("accepted");
    assert!(gate.wait_for_a_waiter(), "a step");
    let picture = picture_in(&dirs[0], 90);
    held_with(&first, "see that?", &picture);
    gate.open();
    wait_until(&first, "the turn", |log| {
        turns_settled(log) == 2 && settled(log)
    });
    let at = rebuilds(&first.events_from(0))[0].0;
    let carry = carry_from(&first, &dirs[0], Some(at));
    assert_eq!(steps_in(&carry.riding), 1);
    let acts = vec![full("more"), deltas(&["Two."])];
    let next = build(acts).with_carry(carry).expect("it is carried");
    next.keep_recording_in(dirs[1].clone());
    next.resume().expect("the cut turn resumes");
    wait_until(&next, "the turn", settled);
    let carry = carry_from(&next, &dirs[1], None);
    let given: Vec<&str> = carry.returned.iter().map(|back| &*back.text).collect();
    assert_eq!(given, ["write it", "see that?"]);
    assert_eq!(carry.returned[1], with_picture("see that?", &picture));
    tidy(&[&tree]);
    tidy(&dirs.iter().collect::<Vec<_>>());
}

/// So do words that had joined the cut turn before its rebuild: the request
/// with them was longer than the window, and the one after the rebuild met a
/// busy server. The command that they told of is told of again.
#[test]
fn a_carried_session_gives_back_what_had_joined_a_cut_turn_with_no_answer() {
    const TYPED: &str = r#"{"error":{"code":400,"type":"exceed_context_size_error"}}"#;
    let (tree, dir) = (scratch("joined-tree"), scratch("joined-1"));
    let second = scratch("joined-2");
    let gate = Gate::new();
    let mut step = reads(&tree, 1, 2_000);
    step.insert(0, Step::Hold(gate.clone()));
    let too_long = vec![Step::Reject(400, TYPED.to_owned())];
    let answer = || deltas(&["Yes."]);
    // A request that is too long is asked nothing before its rebuild.
    let acts = vec![answer(), step, too_long, refuses(503)];
    let first = at_work(&tree, &dir, acts, None);
    first.pin("the port is 5182").expect("pinned");
    asked(&first, "hello");
    first.ask("look", None).expect("accepted");
    assert!(gate.wait_for_a_waiter(), "a step");
    let _ = shelled(&first, "echo printed by hand");
    let _ = held(&first, "see that?");
    gate.open();
    wait_until(&first, "the turn", |log| {
        turns_settled(log) == 2 && settled(log)
    });
    let log = first.events_from(0);
    let at = log[*mid_turn_refills(&log).first().expect("a refill")].seq;
    let carry = carry_from(&first, &dir, Some(at));
    assert_eq!(steps_in(&carry.riding), 1);
    let next = carried_at_work((&tree, &second), vec![deltas(&["Yes."]); 2], carry);
    assert_eq!(given_back(&next), ["see that?"]);
    next.resume().expect("the cut turn resumes");
    wait_until(&next, "the turn", settled);
    // The operator has said nothing yet, so a third session gives it back too.
    let returns = |next: &Session<Canned>| left_by(next, &second).returned;
    let texts: Vec<String> = returns(&next).into_iter().map(|back| back.text).collect();
    assert_eq!(texts, ["see that?"]);
    let sent = asked(&next, "go on");
    assert_eq!(returns(&next), Vec::new());
    assert_eq!(holding(&sent, "see that?"), 0);
    let mut notes = sent.messages.last().expect("the message").notes.iter();
    assert!(notes.any(|note| note.contains("printed by hand")));
    projects(&next.events_from(0), &second);
    tidy(&[&tree, &dir, &second]);
}

/// Two pictures were sent alone in a cut turn. The first had joined it before its
/// rebuild, and the second was held still. Neither has any words to tell it by.
/// Where no answer followed, both come back (#1209). Where one did, the first
/// rides on, and the second comes back.
#[test]
fn pictures_that_were_sent_alone_in_a_cut_turn_each_come_back() {
    const TYPED: &str = r#"{"error":{"code":400,"type":"exceed_context_size_error"}}"#;
    let (tree, dir) = (scratch("wordless-tree"), scratch("wordless-1"));
    let pictures = [90, 180].map(|shade| picture_in(&dir, shade));
    for answered in [false, true] {
        let gates = [Gate::new(), Gate::new()];
        let mut step = reads(&tree, 1, 2_000);
        step.insert(0, Step::Hold(gates[0].clone()));
        let too_long = Step::Reject(400, TYPED.to_owned());
        let too_long = vec![Step::Hold(gates[1].clone()), too_long];
        let then = if answered {
            deltas(&["Yes."])
        } else {
            refuses(503)
        };
        // What is held still is the next message, where the turn is answered.
        let acts = vec![deltas(&["Yes."]), step, too_long, then, deltas(&["Yes."])];
        let first = at_work(&tree, &dir, acts, None);
        first.pin("the port is 5182").expect("pinned");
        asked(&first, "hello");
        first.ask("look", None).expect("accepted");
        for (gate, picture) in gates.iter().zip(&pictures) {
            let waits = gate.wait_for_a_waiter();
            assert!(waits, "a request");
            held_with(&first, "", picture);
            gate.open();
        }
        let log = wait_until(&first, "the turn", |log| turns_settled(log) > 1);
        let at = *mid_turn_refills(&log).first().expect("a refill");
        // The log may stop there too.
        for (log, followed) in [(&log[..=at], false), (&log[..], answered)] {
            let path = dir.join("session.log");
            std::fs::write(&path, text_of(log)).expect("the log");
            let carry = crate::drive::carry::read_at(&path, &[], Some(log[at].seq));
            let carry = carry.expect("a carry");
            let rode = carry.riding.iter().flat_map(|message| &message.images);
            assert_eq!(rode.count(), usize::from(followed));
            let back = pictures.iter().skip(usize::from(followed));
            let back: Vec<_> = back.map(|picture| with_picture("", picture)).collect();
            assert_eq!(carry.returned, back);
        }
    }
    tidy(&[&tree, &dir]);
}

/// The last step of a cut turn read an image, and the server of the session that
/// goes on with it refuses that. A rebuild there keeps the step collapsed, and does
/// not say that the model has seen the image. The log has the same words.
#[test]
fn a_cut_turn_goes_on_without_an_image_that_the_server_refuses() {
    const TYPED: &str = r#"{"error":{"code":400,"type":"exceed_context_size_error"}}"#;
    let (tree, dir) = (scratch("unseen-ride-tree"), scratch("unseen-ride-1"));
    let second = scratch("unseen-ride-2");
    let picture = picture_in(&dir, 90);
    std::fs::write(tree.join("shot.png"), &*picture.bytes).expect("written");
    let look = Step::call(0, "call-0", "read", r#"{"path":"shot.png"}"#);
    let too_long = vec![Step::Reject(400, TYPED.to_owned())];
    let acts = vec![deltas(&["Yes."]), vec![look], too_long, refuses(503)];
    let first = at_work(&tree, &dir, acts, None);
    first.pin("the port is 5182").expect("pinned");
    asked(&first, "hello");
    asked(&first, "look");
    let log = first.events_from(0);
    let at = log[*mid_turn_refills(&log).first().expect("a refill")].seq;
    let carry = carry_from(&first, &dir, Some(at));
    assert_eq!(steps_in(&carry.riding), 1);
    // It reads five files, and a rebuild follows the last.
    let prompt = |n| if n == 5 { 90_000 } else { 2_000 };
    let mut acts: Vec<Vec<Step>> = (1..6).map(|n| reads(&tree, n, prompt(n))).collect();
    acts[0].insert(0, Step::RefuseImages("no image here".to_owned()));
    acts.extend([
        deltas(&["found = none\nsee = none\nthen = none\n"]),
        deltas(&["Done."]),
    ]);
    let next = carried_at_work((&tree, &second), acts, carry);
    next.resume().expect("the cut turn resumes");
    let log = wait_until(&next, "the turn", settled);
    assert_eq!(mid_turn_refills(&log).len(), 1, "{log:#?}");
    let sent = next.shared.transport.sent();
    let shown = |sent: &RequestShape| result_in(&sent.messages, "call-0").expect("its result");
    assert_eq!(shown(&sent[0]), "");
    let last = sent.last().expect("a request");
    assert_eq!(shown(last), crate::client::compatible::UNSEEN);
    projects(&log, &second);
    reads_whole(&next);
    tidy(&[&tree, &dir, &second]);
}

/// What a carried session starts with stays when the server refuses its first
/// message, where the session before had an answer to it (#1209): an answer
/// that the output cap cut off is one too. What had none, as before a busy
/// server, may be what the server refuses. So its words come back to the
/// operator, and the step's output goes with the refusal.
#[test]
fn a_carried_session_keeps_what_the_server_had_taken_when_it_refuses_the_first_message() {
    let (tree, dir) = (scratch("had-tree"), scratch("had-1"));
    let second = scratch("had-2");
    for (end, taken) in [(cut_short(), true), (refuses(503), false)] {
        let first = stepped((&tree, &dir), vec![end], |session| {
            let _ = shelled(session, "echo printed by hand");
            let _ = held(session, "see that?");
        });
        first.pin("the port is 5182").expect("pinned");
        first.declare_meditation(None).expect("declared");
        wait_until(&first, "the rebuild", meditated);
        let acts = vec![refuses(400), deltas(&["Yes."])];
        let next = carried_at_work((&tree, &second), acts, carry_from(&first, &dir, None));
        let back = given_back(&next);
        assert_eq!(back.iter().any(|text| text == "see that?"), !taken);
        // A session that goes on from here, before a message, knows as much.
        let read = left_by(&next, &second);
        assert_eq!(read.beside.notices.len(), usize::from(!taken));
        let mut shown = read.beside.calls.iter().map(|call| &*call.file);
        assert_eq!((shown.next(), shown.next()), (Some("log-1.txt"), None));
        // The command that those words told of is told of again.
        let sent = asked(&next, "not this");
        let last = sent.messages.last().expect("the message");
        let told = |message: &Message| {
            let mut notes = message.notes.iter();
            notes.any(|note| note.contains("printed by hand"))
        };
        assert_eq!(told(last), !taken);
        let sent = asked(&next, "go on");
        let output = result_in(&sent.messages, "call-1").expect("the step");
        assert_eq!(output.contains("marker_of_log_1"), taken, "{output}");
        assert_eq!(holding(&sent, "see that?"), usize::from(taken));
        let words = if taken {
            &["look", "see that?", "go on"][..]
        } else {
            &["look", "go on"]
        };
        assert_eq!(listed(&next), words);
        projects(&next.events_from(0), &second);
        reads_whole(&next);
    }
    tidy(&[&tree, &dir, &second]);
}

/// The operator may clear or wrap an output right before a rebuild that keeps
/// it, so that no request has carried that yet. It holds in the session that is
/// carried from there (#1209), whose start names the conversation as sent.
#[test]
fn a_carried_session_holds_a_clear_that_no_request_had_carried() {
    let (tree, dir) = (scratch("clear-tree"), scratch("clear-1"));
    let second = scratch("clear-2");
    for span in [None, Some("marker_of_log_1")] {
        let acts = vec![reads(&tree, 1, 2_000), deltas(&["Yes."]), deltas(&[ROWS])];
        let first = at_work(&tree, &dir, acts, None);
        asked(&first, "look");
        let call = call_seq(&first.events_from(0), "call-1");
        match span {
            None => first.wrap_without_span(call).expect("cleared"),
            Some(span) => drop(first.wrap(call, call, span).expect("wrapped")),
        }
        first.declare_meditation(None).expect("declared");
        wait_until(&first, "the rebuild", meditated);
        let carry = carry_from(&first, &dir, None);
        let next = carried_at_work((&tree, &second), vec![deltas(&["Yes."])], carry);
        let output = result_in(&asked(&next, "go on").messages, "call-1");
        let text = span.unwrap_or(crate::dogma::compaction::QWEN_CODE_CLEARED);
        assert_eq!(output.as_deref(), Some(text));
        projects(&next.events_from(0), &second);
    }
    tidy(&[&tree, &dir, &second]);
}

/// A session that a build from before log v58 carried may have begun with words
/// that no answer had followed. Its log holds no line of them, and they come
/// back all the same where another session goes on from its end (#1209).
#[test]
fn what_an_older_carried_session_began_with_comes_back_too() {
    let dir = scratch("began-with");
    let mut trunk = vec![Message::new(Role::System, HEAD)];
    trunk.push(Message::new(Role::User, "look"));
    trunk.extend(ridden_step("call-0"));
    trunk.push(Message {
        steered: true,
        ..Message::new(Role::User, "see that?")
    });
    let kept = crate::client::shape::messages_json(&trunk);
    let mut carry = carrying(trunk, Vec::new());
    carry.from.trunk_sha256 = crate::digest::sha256_hex(kept.as_bytes());
    let session = Session::open_with(Canned::new([]), template(), None, None, None, None)
        .with_carry(carry)
        .expect("it carries");
    session.keep_recording_in(dir.clone());
    let read = left_by(&session, &dir);
    assert_eq!(said_and_returned(&read), (Vec::new(), vec!["see that?"]));
    assert_eq!(read.standing.messages.len(), 3);
    tidy(&[&dir]);
}

/// A clear or a wrap holds after the close of a tangent that was open when a
/// request first carried it (#1214), made before the tangent or inside it: the
/// close goes back to the conversation as the operator had it. Before log v58 it brought the output back. Such a log
/// reads as it was sent, and the session that goes on from it holds the wrap
/// again.
#[test]
fn a_wrap_before_a_tangent_stays_after_its_close() {
    let (tree, dir) = (scratch("wrap-tree"), scratch("wrap-recording"));
    for (span, inside) in [
        (None, false),
        (Some("marker_of_log_1"), false),
        (None, true),
    ] {
        let mut acts = vec![reads(&tree, 1, 2_000)];
        acts.extend((0..3).map(|_| deltas(&["Yes."])));
        let session = at_work(&tree, &dir, acts, None);
        asked(&session, "look");
        let call = call_seq(&session.events_from(0), "call-1");
        let whole = session.shared.transport.sent()[1].clone();
        let whole = result_in(&whole.messages, "call-1").expect("the output");
        if inside {
            session.open_tangent("t/1").expect("opened");
        }
        match span {
            None => session.wrap_without_span(call).expect("cleared"),
            Some(span) => drop(session.wrap(call, call, span).expect("wrapped")),
        }
        let text = span.unwrap_or(crate::dogma::compaction::QWEN_CODE_CLEARED);
        let output = |sent: &RequestShape| result_in(&sent.messages, "call-1");
        if !inside {
            session.open_tangent("t/1").expect("opened");
        }
        assert_eq!(output(&asked(&session, "an aside")).as_deref(), Some(text));
        session.close_tangent(&BTreeMap::new()).expect("closed");
        let sent = asked(&session, "go on");
        assert_eq!(output(&sent).as_deref(), Some(text));
        projects(&session.events_from(0), &dir);

        let last = session.shared.transport.sent().len() - 1;
        let older = as_before_v58((&session, &dir), |at, sent| {
            let results = sent.messages.iter_mut();
            let mut results = results.filter(|message| message.role == Role::Tool);
            if let Some(result) = results.next().filter(|_| at == last) {
                result.content.clone_from(&whole);
            }
        });
        let read = read_as(&older, &dir).expect("it reads");
        let held = result_in(&read.standing.messages, "call-1");
        assert_eq!(held.as_deref(), Some(text));
    }
    tidy(&[&tree, &dir]);
}

/// A clear holds for its own call alone (#1214). The step of a cut answer leaves
/// the conversation with a turn that fails (#1205), and the server may then give
/// its id to a later call, whose output reads the same.
#[test]
fn a_clear_does_not_reach_a_later_call_under_the_same_id() {
    let (tree, dir) = (scratch("later-tree"), scratch("later-1"));
    for carried in [true, false] {
        let gate = Gate::new();
        let end = if carried { cut_off("b") } else { refuses(503) };
        let end = [vec![Step::Hold(gate.clone())], end].concat();
        let mut acts = vec![cut_off("a"), end];
        acts.extend(carried.then(|| refuses(503)));
        acts.extend([cut_off("a"), deltas(&["Yes."]), deltas(&["Yes."])]);
        let session = at_work(&tree, &dir, acts, None);
        session.ask("write it", None).expect("accepted");
        assert!(gate.wait_for_a_waiter(), "an answer");
        let call = call_seq(&session.events_from(0), "a");
        session.wrap_without_span(call).expect("cleared");
        gate.open();
        wait_until(&session, "the turn", settled);
        asked(&session, "again");
        let sent = asked(&session, "go on");
        let read = left_by(&session, &dir).standing.messages;
        for messages in [&sent.messages, &read] {
            let told = tool_loop::cut_off_text(&session.shared.template.tools);
            assert_eq!(result_in(messages, "a"), Some(told), "{carried}");
        }
        reads_whole(&session);
        projects(&session.events_from(0), &dir);
    }
    tidy(&[&tree, &dir]);
}

/// A log from before log v58 reads as its session sent it. What was said at the
/// end that a session went on from counted as answered, and an output there did
/// not. And the next refill of a carried session kept the one that it had
/// started from, as if that were a turn.
#[test]
fn an_older_log_rebuilds_as_its_session_went_on() {
    let tree = scratch("older-tree");
    let dirs = ["1", "2"].map(|name| scratch(&format!("older-{name}")));
    for (end, words) in [(cut_short(), true), (refuses(503), false)] {
        let first = stepped((&tree, &dirs[0]), vec![end], |session| {
            if words {
                let _ = held(session, "see that?");
            }
        });
        let acts = vec![refuses(400), refuses(400), deltas(&["Yes."])];
        let from = left_by(&first, &dirs[0]);
        let next = at_work(&tree, &dirs[1], acts, Some(from));
        let began_with = asked(&next, "not this").messages;
        asked(&next, "nor this");
        asked(&next, "go on");
        // It kept such words, and the output before them, at every refusal.
        let older = as_before_v58((&next, &dirs[1]), |at, sent| {
            if words && at == 2 {
                let ask = sent.messages.pop().expect("the message");
                sent.messages = began_with[..began_with.len() - 1].to_vec();
                sent.messages.push(ask);
            }
        });
        assert_eq!(unrebuilt(&older, &dirs[1]), Vec::<u64>::new(), "{words}");
    }
    let short = || vec![deltas(&["Yes."]), deltas(&[ROWS]), deltas(&["Yes."])];
    let first = at_work(&tree, &dirs[0], short(), None);
    asked(&first, "look");
    rebuilt_and_asked(&first, "go on");
    let carry = carry_from(&first, &dirs[0], None);
    let began_with = carry.trunk[1].clone();
    let next = carried_at_work((&tree, &dirs[1]), short(), carry);
    asked(&next, "go on");
    rebuilt_and_asked(&next, "and now?");
    let last = next.shared.transport.sent().len() - 1;
    let older = as_before_v58((&next, &dirs[1]), |at, sent| {
        if at == last {
            sent.messages.insert(2, began_with.clone());
        }
    });
    assert_eq!(unrebuilt(&older, &dirs[1]), Vec::<u64>::new());
    tidy(&[&tree]);
    tidy(&dirs.iter().collect::<Vec<_>>());
}

/// The output of a step stays where a server had taken it (#1214), though
/// nothing was said after it, and the server of the session that goes on
/// refuses its first message. At the second refusal in a row it goes, and the
/// log says so. This server may refuse it for good, and no text may block a
/// session. The two may come in two sessions. Where this server answers in
/// between, it has taken the output too.
#[test]
fn an_output_that_the_server_had_taken_goes_at_the_second_refusal_in_a_row() {
    let tree = scratch("output-tree");
    let dirs = ["1", "2", "3"].map(|name| scratch(&format!("output-{name}")));
    let (no, yes) = (|| refuses(400), || deltas(&["Yes."]));
    let nothing = Vec::<String>::new;
    let first = stepped((&tree, &dirs[0]), vec![cut_short()], |_| {});
    let goes_on = |acts: Vec<Vec<Step>>, holds: &[bool], (from, dir): (&Session<Canned>, usize)| {
        let next = at_work(&tree, &dirs[dir], acts, Some(left_by(from, &dirs[dir - 1])));
        for (at, holds) in holds.iter().enumerate() {
            let sent = asked(&next, "go on");
            let output = result_in(&sent.messages, "call-1").expect("the step");
            assert_eq!(output.contains("marker_of_log_1"), *holds, "{at}: {output}");
            reads_whole(&next);
        }
        projects(&next.events_from(0), &dirs[dir]);
        next
    };
    let acts = vec![no(), no(), no(), yes()];
    let next = goes_on(acts, &[true, true, false, false], (&first, 1));
    assert_eq!(left_out_here(&next), [(3, 1, nothing())]);
    let acts = vec![no(), yes(), no(), no(), yes()];
    let next = goes_on(acts, &[true; 5], (&first, 1));
    assert_eq!(left_out_here(&next), []);
    let next = goes_on(vec![no()], &[true], (&first, 1));
    assert_eq!(left_out_here(&next), []);
    let last = goes_on(vec![no(), yes()], &[true, false], (&next, 2));
    assert_eq!(left_out_here(&last), [(2, 1, nothing())]);
    tidy(&[&tree]);
    tidy(&dirs.iter().collect::<Vec<_>>());
}

/// What the operator had said after such an output goes with it, and comes back
/// to them (#1214): the log of this session holds no other line of it, and its
/// page nothing. No rebuild lists it any more. A session that goes on from here
/// gives it back as well, after the first refusal already. That holds where
/// this one goes on from an end, and from a rebuild.
#[test]
fn what_was_said_after_an_output_that_goes_comes_back_to_the_operator() {
    let tree = scratch("behind-tree");
    let dirs = ["1", "2"].map(|name| scratch(&format!("behind-{name}")));
    for carries in [false, true] {
        let first = stepped((&tree, &dirs[0]), vec![cut_short()], |session| {
            let _ = held(session, "see that?");
        });
        let acts = vec![refuses(400), refuses(400), deltas(&["Yes."])];
        let next = if carries {
            first.pin("the port is 5182").expect("pinned");
            first.declare_meditation(None).expect("declared");
            wait_until(&first, "the rebuild", meditated);
            carried_at_work((&tree, &dirs[1]), acts, carry_from(&first, &dirs[0], None))
        } else {
            at_work(&tree, &dirs[1], acts, Some(left_by(&first, &dirs[0])))
        };
        assert_eq!(given_back(&next), Vec::<String>::new());
        let back = |last: &'static str| (vec!["look"], vec!["see that?", last]);
        for said in ["not this", "nor this"] {
            assert_eq!(left_out_here(&next), []);
            assert_eq!(holding(&asked(&next, said), "see that?"), 1);
            reads_whole(&next);
            assert_eq!(said_and_returned(&left_by(&next, &dirs[1])), back(said));
        }
        let turn = if carries { 2 } else { 3 };
        let said = vec!["see that?".to_owned()];
        assert_eq!(left_out_here(&next), [(turn, 1, said)]);
        // A log that stops right before it says so gives the same back.
        let log = next.events_from(0);
        let left = |logged: &Logged| matches!(logged.event, Event::EarlierLeftOut { .. });
        let at = log.iter().position(left).expect("its line");
        let read = read_as(&text_of(&log[..at]), &dirs[1]).expect("it reads");
        assert_eq!(said_and_returned(&read), back("nor this"));
        let sent = asked(&next, "go on");
        assert_eq!(holding(&sent, "see that?"), 0);
        let output = result_in(&sent.messages, "call-1");
        assert_eq!(output.as_deref(), Some(crate::drive::refused::LEFT_OUT));
        assert_eq!(listed(&next), ["look", "go on"]);
        reads_whole(&next);
        projects(&next.events_from(0), &dirs[1]);
    }
    tidy(&[&tree]);
    tidy(&dirs.iter().collect::<Vec<_>>());
}

/// A picture that goes so comes back with its words, or alone where it was sent
/// without any. Its line names it and its copy stands beside the log, so the
/// next message can attach it again, and another session gives it back too.
/// Where that copy is gone, the picture is still named, for the page to say so.
#[test]
fn a_picture_comes_back_with_the_words_that_it_was_sent_with() {
    let tree = scratch("shown-tree");
    let dirs = ["1", "2", "3"].map(|name| scratch(&format!("shown-{name}")));
    let alone = |text: &&str| resume::Returned {
        text: (*text).to_owned(),
        files: Vec::new(),
    };
    // It was sent with the last of these, which may have no words.
    let all_said = [&["like this"][..], &[""], &["use pnpm", ""]];
    for (said, carries) in all_said
        .iter()
        .flat_map(|said| [(said, false), (said, true)])
    {
        let picture = picture_in(&dirs[0], 90);
        let (last, before) = said.split_last().expect("a message");
        let first = stepped((&tree, &dirs[0]), vec![cut_short()], |session| {
            for text in before {
                let _ = held(session, text);
            }
            held_with(session, last, &picture);
        });
        let acts = vec![refuses(400), refuses(400)];
        let next = if carries {
            first.pin("the port is 5182").expect("pinned");
            first.declare_meditation(None).expect("declared");
            wait_until(&first, "the rebuild", meditated);
            carried_at_work((&tree, &dirs[1]), acts, carry_from(&first, &dirs[0], None))
        } else {
            at_work(&tree, &dirs[1], acts, Some(left_by(&first, &dirs[0])))
        };
        asked(&next, "not this");
        let kept = |dir: &Path| attach::recorded(dir, &picture.file.sha256);
        assert_eq!(kept(&dirs[1]), None);
        asked(&next, "nor this");
        let log = next.events_from(0);
        let mut lines = log.iter().enumerate();
        let left = lines.find_map(|(at, logged)| match &logged.event {
            Event::EarlierLeftOut { said, files, .. } => Some((at, said, files)),
            _ => None,
        });
        let (at, texts, files) = left.expect("its line");
        assert_eq!(texts, said);
        assert_eq!(files, std::slice::from_ref(&picture.file));
        assert_eq!(kept(&dirs[1]).as_deref(), Some(&**picture.bytes));
        reads_whole(&next);
        projects(&log, &dirs[1]);
        // A log that stops right before that line still has each by itself. The
        // line does not say which message had the picture.
        let own = before
            .iter()
            .map(alone)
            .chain([with_picture(last, &picture)]);
        let own = own.chain([alone(&"nor this")]).collect();
        let by_the_line = vec![with_picture(said[0], &picture), alone(&"nor this")];
        for (log, back) in [(&log[..at], own), (&log[..], by_the_line)] {
            let read = read_as(&text_of(log), &dirs[1]).expect("it reads");
            assert_eq!(read.returned, back);
        }
        for gone in [false, true] {
            if gone {
                std::fs::remove_file(dirs[1].join(&picture.file.path)).expect("removed");
            }
            let read = left_by(&next, &dirs[1]);
            let bytes = (!gone).then(|| picture.bytes.to_vec());
            assert_eq!(read.returned[0].files, [(picture.file.clone(), bytes)]);
            let third = at_work(&tree, &dirs[2], Vec::new(), Some(read));
            let mut log = third.events_from(0).into_iter();
            let back = log.find_map(|logged| match logged.event {
                Event::AskReturned { text, files } => Some((text, files)),
                _ => None,
            });
            assert_eq!(back, Some((said[0].to_owned(), vec![picture.file.clone()])));
            assert_eq!(kept(&dirs[2]).as_deref(), Some(&**picture.bytes));
        }
    }
    tidy(&[&tree]);
    tidy(&dirs.iter().collect::<Vec<_>>());
}

/// Another server may refuse for good a text that the first one had answered, and
/// that stands further back (#1223): the output of a command, or a message. The
/// server does not say which it is. So once it has refused two messages, a rebuild
/// that the operator asks for carries the notes alone, and the next message is
/// answered. The preview shows them that before. No later rebuild lists what was
/// said before, nor does one of the session that goes on from here.
#[test]
fn a_session_goes_on_when_a_new_server_refuses_a_text_further_back() {
    let tree = scratch("further-tree");
    let dirs = ["1", "2", "3"].map(|name| scratch(&format!("further-{name}")));
    let answer = || deltas(&["Yes."]);
    let text_in = |sent: &RequestShape, at: usize| sent.messages[at].content.clone();
    // It goes on from that session's end, from its rebuild, or from a session
    // that was carried from there and whose only message had no answer.
    for (carries, between) in [(false, false), (true, false), (true, true)] {
        let acts = vec![reads(&tree, 1, 2_000), says("One.", 2_500), deltas(&[ROWS])];
        let first = at_work(&tree, &dirs[0], acts, None);
        first.pin("the port is 5182").expect("pinned");
        asked(&first, "look");
        // The rebuild asks for the model's own notes first.
        let acts = vec![
            refuses(400),
            refuses(403),
            answer(),
            deltas(&[ROWS]),
            answer(),
        ];
        let next = if carries {
            first.declare_meditation(None).expect("declared");
            wait_until(&first, "the rebuild", meditated);
            let carry = carry_from(&first, &dirs[0], None);
            if between {
                let busy = vec![refuses(503)];
                let carried = carried_at_work((&tree, &dirs[2]), busy, carry);
                asked(&carried, "busy");
                let from = left_by(&carried, &dirs[2]);
                assert_eq!(from.turns, 0, "it counts its own turns");
                at_work(&tree, &dirs[1], acts, Some(from))
            } else {
                carried_at_work((&tree, &dirs[1]), acts, carry)
            }
        } else {
            at_work(&tree, &dirs[1], acts, Some(left_by(&first, &dirs[0])))
        };
        for said in ["not this", "nor this"] {
            let sent = asked(&next, said);
            assert_eq!(holding(&sent, "marker_of_log_1"), 1);
            assert_eq!(left_out_here(&next), []);
        }
        let Some(Value::Object(preview)) = next.refill_preview() else {
            panic!("there is a preview");
        };
        let sent = rebuilt_and_asked(&next, "go on");
        assert_eq!(
            preview.get("refill"),
            Some(&Value::String(text_in(&sent, 1)))
        );
        assert_eq!(
            sent.messages.len(),
            3,
            "the head, the notes and the message"
        );
        for (text, there) in [("marker_of_log_1", 0), ("look", 0), ("the port is 5182", 1)] {
            assert_eq!(holding(&sent, text), there, "{text}");
        }
        assert_eq!(notes_alone(&next), [true]);
        // Its line says that no tail was to be kept: it is the total refill.
        let total =
            |logged: &Logged| matches!(logged.event, Event::Meditated { tail_tokens: 0, .. });
        let alone = next.events_from(0).into_iter().rfind(total);
        rebuilt_and_asked(&next, "and here?");
        assert_eq!(notes_alone(&next), [true, false]);
        let said = ["go on", "and here?"];
        assert_eq!(listed(&next), said);
        reads_whole(&next);
        projects(&next.events_from(0), &dirs[1]);
        assert_eq!(
            said_and_returned(&left_by(&next, &dirs[1])),
            (said.to_vec(), vec![])
        );
        let at = alone.expect("the rebuild").seq;
        for (at, said) in [(None, &said[..1]), (Some(at), &[])] {
            let carry = carry_from(&next, &dirs[1], at);
            let last = carried_at_work((&tree, &dirs[2]), Vec::new(), carry);
            assert_eq!(listed(&last), said);
        }
    }
    tidy(&[&tree]);
    tidy(&dirs.iter().collect::<Vec<_>>());
}

/// A rebuild carries what it always does as long as the next message may be
/// answered: after one refusal, after an answer here, and where the end of the
/// earlier session has only just left. So it does in a session of its own, and
/// once the notes went alone. With no notes there is nothing to go on from.
#[test]
fn a_rebuild_carries_the_notes_alone_only_where_nothing_else_leads_on() {
    let tree = scratch("only-tree");
    let dirs = ["1", "2"].map(|name| scratch(&format!("only-{name}")));
    let answer = || deltas(&["Yes."]);
    let no = || refuses(400);
    let busy = || refuses(503);
    // Whether the earlier session ends with an output, how the messages go
    // before a first rebuild, and whether that one and a second one, after one
    // more refusal, carry the notes alone.
    for (output_last, then, alone) in [
        (false, vec![no()], [false, true]),
        (false, vec![no(), busy()], [false, true]),
        (false, vec![no(), busy(), no()], [true, false]),
        (false, vec![no(), answer(), no(), no()], [false, false]),
        (true, vec![no(), no()], [false, true]),
        (true, vec![no(), no(), no()], [true, false]),
    ] {
        let end = if output_last { cut_short() } else { answer() };
        let first = stepped((&tree, &dirs[0]), vec![end], |_| {});
        let from = left_by(&first, &dirs[0]);
        // Nothing of a session whose only message had no answer came along.
        let failed = at_work(&tree, &dirs[0], vec![busy()], None);
        asked(&failed, "look");
        let nothing = left_by(&failed, &dirs[0]);
        for from in [Some(from), Some(nothing), None] {
            let goes_on = from.as_ref().is_some_and(|from| from.turns > 0);
            let acts = [then.clone(), vec![no(), answer()]].concat();
            let next = at_work(&tree, &dirs[1], acts, from);
            for _ in &then {
                asked(&next, "not this");
            }
            assert_eq!(
                next.declare_meditation(None),
                Err(Rejected::Refused(Refusal::NothingToMeditate))
            );
            next.pin("the port is 5182").expect("pinned");
            rebuilt_and_asked(&next, "nor this");
            let sent = rebuilt_and_asked(&next, "go on");
            assert_eq!(notes_alone(&next), alone.map(|alone| alone && goes_on));
            assert_eq!(
                holding(&sent, "look") > 0,
                goes_on && alone == [false, false]
            );
            reads_whole(&next);
            projects(&next.events_from(0), &dirs[1]);
        }
    }
    tidy(&[&tree]);
    tidy(&dirs.iter().collect::<Vec<_>>());
}

/// A conversation may only be too long for the new server. A rebuild may be all
/// that it takes, so the first one that the operator asks for carries what it
/// always does. Where the server refuses after that too, the next one carries
/// the notes alone.
#[test]
fn a_conversation_that_is_only_too_long_is_first_rebuilt_as_ever() {
    const TYPED: &str = r#"{"error":{"code":400,"type":"exceed_context_size_error"}}"#;
    let too_long = || vec![Step::Reject(400, TYPED.to_owned())];
    let tree = scratch("too-long-tree");
    let dirs = ["1", "2"].map(|name| scratch(&format!("too-long-{name}")));
    let first = at_work(&tree, &dirs[0], vec![deltas(&["Yes."])], None);
    asked(&first, "look");
    // The message after the rebuild goes twice, because the drive rebuilds for
    // it by itself.
    let mut acts: Vec<_> = (0..5).map(|_| too_long()).collect();
    acts.push(deltas(&["Yes."]));
    let next = at_work(&tree, &dirs[1], acts, Some(left_by(&first, &dirs[0])));
    asked(&next, "not this");
    asked(&next, "nor this");
    next.pin("the port is 5182").expect("pinned");
    let sent = rebuilt_and_asked(&next, "and now?");
    assert_eq!(holding(&sent, "look"), 1, "{:#?}", sent.messages);
    asked(&next, "and here?");
    let sent = rebuilt_and_asked(&next, "go on");
    assert_eq!(holding(&sent, "look"), 0, "{:#?}", sent.messages);
    let asked_for = next.events_from(0).into_iter().filter_map(|logged| {
        let Event::Meditated {
            reason: crate::meditation::Reason::Operator,
            earlier_left_out,
            ..
        } = logged.event
        else {
            return None;
        };
        Some(earlier_left_out.is_some())
    });
    assert_eq!(asked_for.collect::<Vec<_>>(), [false, true]);
    reads_whole(&next);
    projects(&next.events_from(0), &dirs[1]);
    tidy(&[&tree]);
    tidy(&dirs.iter().collect::<Vec<_>>());
}

/// A turn that was cut short in the earlier session and went on here is left out
/// then as well, though its message has a line in this log.
#[test]
fn a_cut_turn_is_in_no_list_once_the_notes_went_alone() {
    let (dir, second) = (scratch("listed-1"), scratch("listed-2"));
    let (log, at) = cut_with_words(&dir, false);
    let path = dir.join("session.log");
    std::fs::write(&path, text_of(&log)).expect("the log");
    let carry = crate::drive::carry::read_at(&path, &[], Some(log[at].seq)).expect("a carry");
    let no = || refuses(400);
    let acts = vec![no(), no(), no(), deltas(&["Yes."])];
    let served = crate::meditation::policy::Served::default();
    let next = windowed(acts, 100_000, served).with_carry(carry);
    let next = next.expect("it is carried");
    next.keep_recording_in(second.clone());
    next.pin("the port is 5182").expect("pinned");
    next.resume().expect("the cut turn resumes");
    wait_until(&next, "the refusal", settled);
    asked(&next, "not this");
    asked(&next, "nor this");
    assert_eq!(listed(&next), ["build it"]);
    let sent = rebuilt_and_asked(&next, "go on");
    assert_eq!(
        sent.messages.len(),
        3,
        "the head, the notes and the message"
    );
    assert_eq!(listed(&next), ["go on"]);
    assert_eq!(said_and_returned(&left_by(&next, &second)).0, ["go on"]);
    reads_whole(&next);
    projects(&next.events_from(0), &second);
    tidy(&[&dir, &second]);
}

/// The earlier session left a tangent open. Its close goes back to where the
/// tangent began, and that end had words behind an output. They stay behind too
/// where the notes go alone, and the log says the same.
#[test]
fn the_notes_go_alone_after_a_tangents_close_too() {
    let tree = scratch("aside-alone-tree");
    let dirs = ["1", "2"].map(|name| scratch(&format!("aside-alone-{name}")));
    let answer = || deltas(&["Yes."]);
    let first = stepped((&tree, &dirs[0]), vec![cut_short(), answer()], |session| {
        let _ = held(session, "see that?");
    });
    first.pin("the port is 5182").expect("pinned");
    first.open_tangent("t/1").expect("opened");
    asked(&first, "an aside");
    let acts = vec![refuses(400), refuses(400), answer()];
    let next = at_work(&tree, &dirs[1], acts, Some(left_by(&first, &dirs[0])));
    asked(&next, "not this");
    asked(&next, "nor this");
    next.close_tangent(&BTreeMap::new()).expect("closed");
    assert_eq!(listed(&next), ["look", "see that?"]);
    let sent = rebuilt_and_asked(&next, "go on");
    assert_eq!(notes_alone(&next), [true]);
    assert_eq!(
        sent.messages.len(),
        3,
        "the head, the notes and the message"
    );
    assert_eq!(listed(&next), ["go on"]);
    reads_whole(&next);
    projects(&next.events_from(0), &dirs[1]);
    tidy(&[&tree]);
    tidy(&dirs.iter().collect::<Vec<_>>());
}

/// The operator asks for a rebuild with the notes alone, by itself or with a move
/// to another phase. One that fires without them keeps to its own rules there.
#[test]
fn only_a_rebuild_that_is_asked_for_carries_the_notes_alone() {
    use crate::meditation::Reason;
    let tree = scratch("asked-tree");
    let dirs = ["1", "2"].map(|name| scratch(&format!("asked-{name}")));
    let first = at_work(&tree, &dirs[0], vec![deltas(&["Yes."])], None);
    first.pin("the port is 5182").expect("pinned");
    asked(&first, "look");
    for (reason, alone) in [
        (Reason::Operator, true),
        (Reason::Phase, true),
        (Reason::Budget, false),
        (Reason::Cadence, false),
        (Reason::Window, false),
    ] {
        let from = Some(left_by(&first, &dirs[0]));
        let next = at_work(&tree, &dirs[1], vec![refuses(400), refuses(400)], from);
        asked(&next, "not this");
        asked(&next, "nor this");
        let mut state = next.shared.lock();
        refill_trunk(&next.shared.template, &mut state, (reason, None), None);
        drop(state);
        assert_eq!(notes_alone(&next), [alone], "{reason:?}");
        projects(&next.events_from(0), &dirs[1]);
    }
    tidy(&[&tree]);
    tidy(&dirs.iter().collect::<Vec<_>>());
}

/// A session does not go on from a log whose last request or whose conversation
/// held a picture that is gone, since neither can be checked without it. It says
/// which picture that was, by the words that it was sent with.
#[test]
fn a_session_that_cannot_go_on_without_a_picture_says_which_one_it_was() {
    let (tree, dir) = (scratch("without-tree"), scratch("without-recording"));
    let two_lines = "Make it look like this one,\nand keep the colours that the page has now.";
    for (text, then, sent) in [
        ("like this", refuses(400), "with “like this”"),
        ("", refuses(400), "without words"),
        (
            two_lines,
            deltas(&["Yes."]),
            "with “Make it look like this one, and keep the colours that the pa…”",
        ),
    ] {
        let picture = picture_in(&dir, 90);
        let acts = vec![deltas(&["Yes."]), then, deltas(&["Yes."])];
        let session = at_work(&tree, &dir, acts, None);
        asked(&session, "look");
        let pictures = std::slice::from_ref(&picture);
        let attached = attach::attached_with(text, pictures, &Attaching::default());
        let attached = attached.expect("attached");
        session
            .ask_attached(attached, None, false)
            .expect("accepted");
        wait_until(&session, "the turn", |log| {
            turns_settled(log) == 2 && settled(log)
        });
        let log = text_of(&session.events_from(0));
        assert!(read_as(&log, &dir).is_ok(), "it is there");
        std::fs::remove_file(dir.join(&picture.file.path)).expect("removed");
        let at = dir.join("session.log");
        assert_eq!(
            read_as(&log, &dir).err(),
            Some(format!(
                "This session cannot go on from where {} stops: the picture that was sent {sent} \
                 is gone. Its file was {}, beside the log.",
                at.display(),
                picture.file.path
            ))
        );
    }
    tidy(&[&tree, &dir]);
}

/// A message that failed comes back to the operator, and the next one takes its
/// turn's number. Where a tangent was opened in between, that next one is said
/// in the tangent all the same, so it leaves with the tangent's close, and no
/// rebuild lists it (#1214).
#[test]
fn a_tangent_after_a_failed_message_is_in_no_list_once_it_is_closed() {
    let (tree, dir) = (scratch("aside-tree"), scratch("aside-1"));
    let second = scratch("aside-2");
    let answer = || deltas(&["Yes."]);
    let first = at_work(&tree, &dir, vec![answer(), refuses(503)], None);
    asked(&first, "look");
    asked(&first, "busy");
    first.open_tangent("t/1").expect("opened");
    let read = left_by(&first, &dir);
    assert_eq!(said_and_returned(&read), (vec!["look"], vec!["busy"]));
    let next = at_work(&tree, &second, vec![answer(), answer()], Some(read));
    asked(&next, "an aside");
    // It goes on from here with the tangent open, and closes it there.
    let read = left_by(&next, &second);
    assert_eq!(said_and_returned(&read).0, ["look", "an aside"]);
    next.close_tangent(&BTreeMap::new()).expect("closed");
    assert_eq!(listed(&next), ["look"]);
    asked(&next, "go on");
    let read = left_by(&next, &second);
    assert_eq!(said_and_returned(&read).0, ["look", "go on"]);
    projects(&next.events_from(0), &second);
    tidy(&[&tree, &dir, &second]);
}

/// A turn is cut short in a tangent, and the next session closes the tangent.
/// The turn left the conversation then, so neither that session nor the one
/// after it says any more that the last turn was cut short. They do where the
/// tangent was opened after that turn.
#[test]
fn a_turn_cut_short_in_a_tangent_is_not_named_once_that_is_closed() {
    let tree = scratch("named-tree");
    let dirs = ["1", "2", "3"].map(|name| scratch(&format!("named-{name}")));
    let answer = || deltas(&["Yes."]);
    let names_it = |sent: &RequestShape| {
        let notes = &sent.messages.last().expect("the message").notes;
        let mut notes = notes.iter().filter(|note| note.contains("an earlier one"));
        notes.next().expect("the note").contains("cut short")
    };
    for inside in [true, false] {
        let first = at_work(
            &tree,
            &dirs[0],
            vec![answer(), reads(&tree, 1, 2_000), refuses(503)],
            None,
        );
        asked(&first, "look");
        if inside {
            first.open_tangent("t/1").expect("opened");
        }
        asked(&first, "and here?");
        if !inside {
            first.open_tangent("t/1").expect("opened");
        }
        let from = left_by(&first, &dirs[0]);
        let next = at_work(&tree, &dirs[1], vec![answer(), answer()], Some(from));
        assert!(names_it(&asked(&next, "an aside")));
        next.close_tangent(&BTreeMap::new()).expect("closed");
        reads_whole(&next);
        let from = left_by(&next, &dirs[1]);
        let third = at_work(&tree, &dirs[2], vec![answer()], Some(from));
        for session in [&next, &third] {
            assert_eq!(names_it(&asked(session, "go on")), !inside);
            reads_whole(session);
        }
        assert!(!left_by(&next, &dirs[1]).beside.cut_short, "it was told");
    }
    tidy(&[&tree]);
    tidy(&dirs.iter().collect::<Vec<_>>());
}

/// A session that was carried from a rebuild goes on, and so does the one
/// that goes on from it. A picture in the conversation goes along each time.
#[test]
fn a_carried_session_goes_on_and_a_picture_goes_along() {
    let tree = scratch("chain-tree");
    let dirs = ["1", "2", "3", "4"].map(|name| scratch(&format!("chain-{name}")));
    let acts = vec![says("I see it.", 2_000), deltas(&[ROWS])];
    let session = at_work(&tree, &dirs[0], acts, None);
    session.ask("find it", None).expect("accepted");
    wait_until(&session, "the turn", settled);
    session.declare_meditation(None).expect("admitted");
    wait_until(&session, "the rebuild", meditated);
    let log = dirs[0].join("session.log");
    std::fs::write(&log, text_of(&session.events_from(0))).expect("the log");
    let carry = crate::drive::carry::read(&log, &[]).expect("a carry");

    let carried = {
        let (shape, tools) = counting(&tree, tool_loop::ToolSurface::Standard, false);
        let mut interview = in_the_starter_library_at("plan");
        interview.meditations.interview = true;
        let acts = [says("Like that.", 2_500)];
        Session::open_with(
            Canned::new(acts),
            shape,
            None,
            Some(tools),
            None,
            Some(interview),
        )
        .with_carry(carry)
        .expect("it is carried")
    };
    carried.keep_recording_in(dirs[1].clone());
    let picture = attach::uploaded(attach::tests::png("a picture"), Some(&dirs[1])).expect("kept");
    let attaching = Attaching {
        recording: Some(dirs[1].clone()),
        ..Attaching::default()
    };
    let attached = attach::attached_with("like this", std::slice::from_ref(&picture), &attaching)
        .expect("attached");
    carried
        .ask_attached(attached, None, false)
        .expect("accepted");
    wait_until(&carried, "the turn", settled);
    reads_whole(&carried);

    let mut from = left_by(&carried, &dirs[1]);
    assert_eq!(from.turns, 1);
    let mut before = carried.shared.transport.sent();
    let answers = [
        vec![reads(&tree, 1, 3_000), says("Yes.", 3_500)],
        vec![says("Yes.", 4_000)],
    ];
    for ((dir, acts), turn) in dirs[2..].iter().zip(answers).zip(2_u32..) {
        let next = at_work(&tree, dir, acts, Some(from));
        next.ask("is it so?", None).expect("accepted");
        let log = wait_until(&next, "the turn", settled);
        let asked =
            |logged: &Logged| matches!(logged.event, Event::Asked { turn: n, .. } if n == turn);
        assert!(log.iter().any(asked), "{log:#?}");
        let sent = next.shared.transport.sent();
        let (last, first) = (&before[before.len() - 1].messages, &sent[0].messages);
        assert_eq!(first[..last.len()], last[..], "what was sent goes on");
        assert_eq!(first.len(), last.len() + 2, "the answer and the message");
        let shown = first.iter().flat_map(|message| &message.images).count();
        assert_eq!(shown, 1, "the picture is there");
        assert!(first[1].content.contains(ROWS_KEPT), "{}", first[1].content);
        projects(&log, dir);
        reads_whole(&next);
        before = sent;
        from = left_by(&next, dir);
    }
    // The file that the first of the two read is still shown in the second.
    let shown: Vec<&str> = from.beside.calls.iter().map(|call| &*call.file).collect();
    assert_eq!(shown, ["log-1.txt"]);
    // Where the whole of an output that the conversation shows cut may be.
    let recordings = dirs[1..]
        .iter()
        .map(|dir| std::fs::canonicalize(dir).expect("it is there"));
    let recordings: Vec<String> = recordings
        .map(|dir| dir.to_string_lossy().into_owned())
        .collect();
    assert_eq!(from.beside.recordings, recordings);
    tidy(&[&tree]);
    tidy(&dirs.iter().collect::<Vec<_>>());
}

/// What the operator pins and edits in the new session has an id that the
/// working memory which came along does not hold, though this log counts its
/// lines from 0 again. A pin that came along is on the page: each live entry
/// stands in this log before the first message.
#[test]
fn what_came_along_stands_in_the_log_and_keeps_its_ids() {
    let (tree, dir) = (scratch("ids-tree"), scratch("ids-recording"));
    let second = scratch("ids-second");
    let session = at_work(&tree, &dir, vec![says("Hello.", 1_000)], None);
    let pinned: Vec<String> = ["use pnpm", "The port is 5182.", "The disk is full."]
        .into_iter()
        .map(|text| session.pin(text).expect("pinned"))
        .collect();
    session.retire_entry(&pinned[0]).expect("retired");
    session.ask("hello", None).expect("accepted");
    wait_until(&session, "the turn", settled);
    let read = left_by(&session, &dir);
    let next = at_work(&tree, &second, vec![says("Yes.", 1_100)], Some(read));
    let along: Vec<(String, bool)> = next
        .events_from(1)
        .iter()
        .filter_map(|logged| match &logged.event {
            Event::Patched {
                entry,
                carried,
                lane,
                ..
            } => {
                assert_eq!(lane.as_deref(), Some("operator"));
                assert_eq!(entry.pinned, Some(true));
                Some((entry.id.clone(), *carried))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        along,
        [(pinned[1].clone(), true), (pinned[2].clone(), true)]
    );
    // The next line's number is that of the third pin.
    assert_eq!(pinned[2], format!("user-pin-{}", next.events_from(0).len()));
    let fourth = next.pin("The tests run in Docker.").expect("pinned");
    assert!(!pinned.contains(&fourth), "{fourth}");
    next.retire_entry(&pinned[1]).expect("retired");
    next.ask("hello again", None).expect("accepted");
    wait_until(&next, "the turn", settled);
    reads_whole(&next);
    tidy(&[&tree, &dir, &second]);
}

/// Working memory has nowhere to go in a session that keeps none, and a phase
/// nowhere in a regimen that lacks it: both are refused, in a clause that the
/// start puts in a sentence.
#[test]
fn a_session_that_lacks_what_the_other_had_does_not_go_on() {
    let (tree, dir) = (scratch("lacks-tree"), scratch("lacks-recording"));
    let session = at_work(&tree, &dir, vec![says("Hello.", 1_000)], None);
    session.ask("hello", None).expect("accepted");
    wait_until(&session, "the turn", settled);
    let of = |interview: Option<Interview>, from: Resume| {
        Session::open_with(Canned::new([]), looping(), None, None, None, interview)
            .going_on_from(from)
            .err()
    };
    let without = left_by(&session, &dir);
    assert_eq!(of(None, without.clone()), None, "nothing is lost");
    let why = of(Some(phased_without_plan()), without).expect("no such phase");
    assert!(why.contains("the carried phase `plan` is not in"), "{why}");
    session.pin("The port is 5182.").expect("pinned");
    let why = of(None, left_by(&session, &dir)).expect("no working memory");
    assert!(why.contains("it holds working memory"), "{why}");
    tidy(&[&tree, &dir]);
}

/// An interview under phases that have no `plan`.
fn phased_without_plan() -> Interview {
    let phases = ["build".to_owned(), "review".to_owned()];
    Interview {
        phases: crate::meditation::phase::PhaseGraph::of(&phases).expect("two phases"),
        ..interviewing(&[])
    }
}
