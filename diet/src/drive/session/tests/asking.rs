//! What waits for the operator's yes, in a session that asks for it (#1251).

use super::going_on::{left_by, projects, read_as, text_of};
use super::undoing::{
    beside_a_server_as, files_in, furnished, keeps_copies, refused_undo, rested, undone,
};
use super::*;
use crate::drive::session::undoing::Wants;
use serde_json::json;

/// What the model is told of a call that the operator said no to.
const DECLINED: &str = "(the drive did not run this call: the user declined it.)\n";

/// A call that waits for a yes, and does something to one of the files in the
/// project folder: the tool, its arguments, the file, and what this holds once
/// it is done.
type Waits = (&'static str, serde_json::Value, &'static str, &'static str);

/// One call of each kind that waits.
fn each_kind() -> [Waits; 4] {
    [
        (
            "bash",
            json!({"command": "echo two >> old.md"}),
            "old.md",
            "one\ntwo\n",
        ),
        (
            "write",
            json!({"path": "old.md", "content": "one new\n"}),
            "old.md",
            "one new\n",
        ),
        // One that can be made again.
        (
            "edit",
            json!({"file_path": "old.md", "old_string": "one", "new_string": "one two"}),
            "old.md",
            "one two\n",
        ),
        // What the server read, which the file `heard` has.
        (
            "mcp__notes__echo",
            json!({"text": "so"}),
            "heard",
            "tools/call",
        ),
    ]
}

/// A step that makes the call `name` with `arguments`.
fn makes(id: &str, name: &str, arguments: &serde_json::Value) -> Vec<Step> {
    vec![Step::call(0, id, name, &arguments.to_string())]
}

/// A session over the files of a project that waits for `who` before the model
/// does something. It has the tools of an MCP server, which adds what it reads to
/// the file `heard` of the project. Its model plays `acts`.
fn waiting_for(who: Option<Decider>, name: &str, acts: Vec<Vec<Step>>) -> Asked {
    waiting_with(|tools| tools.asks = who, name, acts)
}

/// [`waiting_for`], with what `set` sets of its tools.
fn waiting_with(set: impl FnOnce(&mut Tools), name: &str, acts: Vec<Vec<Step>>) -> Asked {
    let (tree, dir) = (
        scratch(&format!("asks-{name}-tree")),
        scratch(&format!("asks-{name}")),
    );
    furnished(&tree);
    let set = |_: &mut RequestShape, tools: &mut Tools, _: &mut Interview| set(tools);
    let heard = tree.join("heard");
    let session = beside_a_server_as(set, (&tree, &dir), &heard, acts);
    Asked { session, tree, dir }
}

/// [`waiting_for`]'s session, with its folders, which go with it.
struct Asked {
    session: Session<Canned>,
    tree: PathBuf,
    dir: PathBuf,
}

impl Asked {
    /// What the file `name` of the project holds.
    fn file(&self, name: &str) -> String {
        std::fs::read_to_string(self.tree.join(name)).unwrap_or_default()
    }

    /// The operator answers the call that waits, which is `call`.
    fn answers(&self, call: &str, decision: Decision) {
        assert_eq!(waiting_on(&self.session).id, call);
        self.session.approve(call, decision).expect("it waits");
    }

    /// The turn that runs has ended, however it did: its log.
    fn settles(&self) -> Vec<Logged> {
        let log = wait_until(&self.session, "the turn", settled);
        rested(&self.session);
        reads_whole(&self.session);
        log
    }
}

impl Drop for Asked {
    fn drop(&mut self) {
        self.session.end_commands();
        tidy(&[&self.tree, &self.dir]);
    }
}

/// How the operator answered, as a call's line has it: when, and how far it goes.
fn yes(line: &ToolLine) -> Option<(log::ApprovalScope, Option<u64>)> {
    line.approval
        .as_ref()
        .map(|given| (given.scope, given.decided_at))
}

/// A command waits, in the background too, and so do a `write`, an `edit` and a
/// tool of an MCP server. What only looks, what stops the model's own command, its
/// notes, its phases and a supplied answer do not, and neither does a command
/// of the operator's own. With nobody to answer, what waits is declined. None of
/// it is done, and the turn goes on.
#[test]
fn what_does_something_waits_for_a_yes_and_nothing_else_does() {
    let calls = [
        ("bash", json!({"command": "touch made"}), true),
        (
            "bash",
            json!({"command": "touch made", "is_background": true}),
            true,
        ),
        ("write", json!({"path": "made", "content": "x"}), true),
        (
            "edit",
            json!({"file_path": "old.md", "old_string": "one", "new_string": "two"}),
            true,
        ),
        ("mcp__notes__echo", json!({"text": "so"}), true),
        ("read", json!({"path": "old.md"}), false),
        ("grep", json!({"pattern": "one"}), false),
        ("glob", json!({"pattern": "*.md"}), false),
        ("task_stop", json!({"task_id": "none"}), false),
        (
            "update_record",
            json!({"field": "fact", "content": "There are two files."}),
            false,
        ),
        ("resolve_entry", json!({"id": "none"}), false),
        ("answer", json!({"rule": "none"}), false),
        (
            PHASE_TOOL,
            json!({"to": "build", "reason": "It is planned."}),
            false,
        ),
    ];
    let supplied = crate::drive::answer::AnswerTool::read(
        r#"{"name":"answer","description":"Give it.","parameters":{"type":"object","properties":{"rule":{"type":"string"}},"required":["rule"]},"result":"Taken."}"#,
    )
    .expect("it reads");
    let step = |(at, (name, arguments, _)): (u64, &(&str, serde_json::Value, bool))| {
        Step::call(at, &format!("call-{at}"), name, &arguments.to_string())
    };
    let acts = [(0..).zip(&calls).map(step).collect()];
    let (tree, dir) = (scratch("asks-what-tree"), scratch("asks-what"));
    furnished(&tree);
    let before = files_in(&tree);
    let set = |shape: &mut RequestShape, tools: &mut Tools, interview: &mut Interview| {
        tools.asks = Some(Decider::Decline);
        tools.background = true;
        shape.tools = tool_loop::ToolSurface::Standard.tools_with(true);
        interview.self_capture = Some(crate::capture::tools::Cadence::DEFAULT);
        declare_self_capture(shape, Some(interview));
        crate::drive::answer::declare(shape, &supplied).expect("declared");
    };
    let heard = dir.join("heard");
    let session = beside_a_server_as(set, (&tree, &dir), &heard, acts);
    let session = session.with_answer_tool(supplied.clone(), &"a".repeat(64));
    session.ask("do all of it", None).expect("accepted");
    let log = wait_until(&session, "the turn", settled);
    rested(&session);
    reads_whole(&session);
    let written = lines(&log);
    let declined = |line: &ToolLine| line.reason == Some(log::ToolRefusal::Declined);
    let waited: Vec<(&str, bool)> = written.iter().map(|l| (&*l.name, declined(l))).collect();
    let waits: Vec<(&str, bool)> = calls
        .iter()
        .map(|(name, _, waits)| (*name, *waits))
        .collect();
    assert_eq!(waited, waits);
    for line in written.iter().filter(|line| declined(line)) {
        assert_eq!(line.shown.as_deref(), Some(DECLINED), "{line:?}");
        assert_eq!(line.approval, None, "{line:?}");
        // A command that was read says which one it was.
        assert_eq!(line.argv.is_some(), line.name == "bash", "{line:?}");
    }
    assert_eq!(settled_as(&log), Some(SettleReason::Final));
    assert_eq!(files_in(&tree), before);
    assert!(
        !std::fs::read_to_string(&heard)
            .expect("it began")
            .contains("tools/call")
    );

    shelled(&session, "touch theirs");
    assert!(tree.join("theirs").exists());
    session.end_commands();
    tidy(&[&tree, &dir]);
}

/// A no is a no to that call, a yes to it is a yes to that call alone, and the
/// next one asks again. The line of each says so, and so does the receipt.
#[test]
fn a_no_and_a_yes_are_for_one_call() {
    for (name, arguments, file, done) in each_kind() {
        let acts = ["call-1", "call-2", "call-3"].map(|id| makes(id, name, &arguments));
        let acts = acts.into_iter().chain([deltas(&["done"])]).collect();
        let asked = waiting_for(Some(Decider::Operator), &format!("one-{name}"), acts);
        let session = &asked.session;
        session.ask("go", None).expect("accepted");
        let before = {
            waiting_on(session);
            asked.file(file)
        };
        asked.answers("call-1", Decision::Decline);
        waiting_on(session);
        assert_eq!(asked.file(file), before, "{name}");
        asked.answers("call-2", Decision::Once);
        assert_eq!(waiting_on(session).id, "call-3", "{name}");
        assert!(
            asked.file(file).contains(done),
            "{name}: {}",
            asked.file(file)
        );
        asked.answers("call-3", Decision::Decline);
        let log = asked.settles();
        let written = lines(&log);
        assert_eq!(written[0].reason, Some(log::ToolRefusal::Declined));
        assert_eq!(written[0].shown.as_deref(), Some(DECLINED));
        assert_eq!(written[1].outcome, log::ToolOutcome::Ran, "{written:#?}");
        let given = yes(&written[1]).expect("a yes");
        assert_eq!(given.0, log::ApprovalScope::Once);
        assert!(given.1.is_some());
        assert_eq!((yes(&written[0]), yes(&written[2])), (None, None));
        let sent = session.shared.transport.sent();
        assert_eq!(sent[1].messages.last().expect("a result").content, DECLINED);
        let mut receipt = String::new();
        let value = session.receipt().expect("a receipt");
        crate::formats::record::json::render(&value, &mut receipt);
        let counts = r#""approvals":{"declined":2,"once":1,"session":0}"#;
        assert!(receipt.contains(counts), "{receipt}");
        projects(&session.events_from(0), &asked.dir);
    }
}

/// A yes to everything is one to whatever comes, and holds over a rebuild of the
/// context. Each line after it has that one yes. It does not come along into a
/// session that goes on from this one.
#[test]
fn a_yes_to_everything_holds_until_the_session_ends() {
    let kinds = each_kind();
    for first in 0..kinds.len() {
        let mut order: Vec<&Waits> = kinds.iter().collect();
        order.rotate_left(first);
        let call = |at: usize| makes(&format!("call-{at}"), order[at].0, &order[at].1);
        let acts = vec![
            call(0),
            call(1),
            deltas(&["So far."]),
            // The question before a rebuild.
            deltas(&["found = none\nsee = none\nthen = go on\n"]),
            call(2),
            call(3),
            deltas(&["Done."]),
        ];
        let asked = waiting_for(Some(Decider::Operator), &format!("all-{first}"), acts);
        let session = &asked.session;
        session.ask("go", None).expect("accepted");
        waiting_on(session);
        asked.answers("call-0", Decision::Session);
        asked.settles();
        session.declare_meditation(None).expect("declared");
        rested(session);
        session.ask("go on", None).expect("accepted");
        wait_until(session, "the second turn", |log| {
            log.iter()
                .any(|logged| matches!(logged.event, Event::TurnSettled { turn: 2, .. }))
        });
        rested(session);
        reads_whole(session);
        let log = session.events_from(0);
        assert!(
            log.iter()
                .any(|l| matches!(l.event, Event::Meditated { .. }))
        );
        let written = lines(&log);
        let given = yes(&written[0]);
        assert_eq!(
            given.map(|given| given.0),
            Some(log::ApprovalScope::Session)
        );
        assert_eq!(written.len(), 4, "{written:#?}");
        for line in &written {
            assert_eq!(line.outcome, log::ToolOutcome::Ran, "{line:?}");
            assert_eq!(yes(line), given, "{line:?}");
        }
        assert_eq!(session.shared.lock().counts.session, 1);
        projects(&log, &asked.dir);
    }

    let acts = |id: &str| vec![vec![bash(id, "touch made")], deltas(&["Done."])];
    let asked = waiting_for(Some(Decider::Operator), "goes-on", acts("call-1"));
    asked.session.ask("go", None).expect("accepted");
    asked.answers("call-1", Decision::Session);
    asked.settles();
    let from = left_by(&asked.session, &asked.dir);
    let next = waiting_for(Some(Decider::Operator), "goes-on-next", acts("call-2"));
    let (canned, tools) = (Canned::new(acts("call-2")), asking(&next.tree));
    let session = Session::open_with(
        canned,
        looping(),
        None,
        Some(tools),
        None,
        Some(interviewing(&[])),
    );
    let session = session.going_on_from(from).expect("it goes on");
    session.ask("go on", None).expect("accepted");
    assert_eq!(waiting_on(&session).id, "call-2");
    session.approve("call-2", Decision::Once).expect("it waits");
    wait_until(&session, "the turn", settled);
}

/// A question has the tool and the arguments as the model wrote them, and what a
/// person needs beside them: the folder of a command, an `edit` and a `write`,
/// the file that a `write` would replace, the lines that an `edit` changes, and the
/// server and the title of a tool of an MCP server.
#[test]
fn a_question_says_what_it_is_about() {
    let long = "a line\n".repeat(8_000);
    let cwd = "~/git/a-worktree";
    let calls = [
        ("bash", json!({"command": "ls"}), json!({"cwd": cwd})),
        (
            "write",
            json!({"path": "made", "content": "x"}),
            json!({"cwd": cwd}),
        ),
        (
            "write",
            json!({"path": "old.md", "content": "x"}),
            json!({"cwd": cwd, "replaces": {"text": "one\n"}}),
        ),
        (
            "write",
            json!({"path": "long", "content": "x"}),
            json!({"cwd": cwd, "replaces": {}}),
        ),
        (
            "write",
            json!({"path": "no-text", "content": "x"}),
            json!({"cwd": cwd, "replaces": {}}),
        ),
        (
            "edit",
            json!({"file_path": "old.md", "old_string": "one", "new_string": "two"}),
            json!({"cwd": cwd, "replaces": {"text": "one\n"}}),
        ),
        // The line goes with its end, so the one after it changes too.
        (
            "edit",
            json!({"file_path": "nine", "old_string": "line 5\n", "new_string": "five"}),
            json!({"cwd": cwd, "replaces": {"text": "line 2\nline 3\nline 4\nline 5\nline 6\nline 7\nline 8\n"}}),
        ),
        (
            "edit",
            json!({"file_path": "no-text", "old_string": "a", "new_string": "b"}),
            json!({"cwd": cwd, "replaces": {}}),
        ),
        (
            "mcp__notes__echo",
            json!({"text": "so"}),
            json!({"server": "notes", "title": "Give the text back"}),
        ),
    ];
    let act = |(at, (name, arguments, _)): (usize, &(&str, serde_json::Value, _))| {
        makes(&format!("call-{at}"), name, arguments)
    };
    let acts = calls.iter().enumerate().map(act).chain([deltas(&["done"])]);
    let asked = waiting_for(Some(Decider::Operator), "about", acts.collect());
    std::fs::write(asked.tree.join("long"), &long).expect("written");
    std::fs::write(asked.tree.join("no-text"), b"\xff\xfe\x00 a").expect("written");
    let nine = [1, 2, 3, 4, 5, 6, 7, 8, 9].map(|line| format!("line {line}\n"));
    std::fs::write(asked.tree.join("nine"), nine.concat()).expect("written");
    asked.session.ask("go", None).expect("accepted");
    for (at, (name, arguments, beside)) in calls.iter().enumerate() {
        let id = format!("call-{at}");
        let prompt = waiting_on(&asked.session);
        let mut says = beside.clone();
        says["request"] = json!(prompt.request);
        says["id"] = json!(id);
        says["name"] = json!(name);
        says["arguments"] = json!(arguments.to_string());
        let said: serde_json::Value = serde_json::from_str(&prompt.render()).expect("JSON");
        assert_eq!(said, says);
        asked.answers(&id, Decision::Decline);
    }
    asked.settles();
}

/// The operator may save the file while a question about it waits. Their yes was to
/// what the question said. Where that is not so any more they are asked again, also
/// after a yes to everything, which does not hold then. The question says how often
/// they were asked before, and what the call would do now, and the file stays as they
/// saved it. An `edit` keeps what they changed far from its lines, so nothing is asked.
#[test]
fn a_question_comes_again_where_the_file_is_another_one_since() {
    let write = |file: &str| ("write", json!({"path": file, "content": "the model's\n"}));
    let edit = |file: &str| {
        let arguments = json!({"file_path": file, "old_string": "two", "new_string": "2"});
        ("edit", arguments)
    };
    let text = |text: &str| (text.as_bytes().to_vec(), Some(json!({ "text": text })));
    let unseen = |bytes: &[u8]| (bytes.to_vec(), Some(json!({})));
    let many = |line: &str| line.repeat(8_000).into_bytes();
    // The call, its file, what that held, and each time that the operator saves it: what
    // it holds then, and what the question that comes again says of it.
    let cases = [
        (
            write("over"),
            "over",
            b"first\n".to_vec(),
            vec![text("mine\n"), text("mine, once more\n")],
        ),
        (write("new"), "new", Vec::new(), vec![text("mine\n")]),
        (
            write("bytes"),
            "bytes",
            vec![0xff, 1],
            vec![unseen(&[0xff, 2])],
        ),
        (
            write("long"),
            "long",
            many("a line\n"),
            vec![unseen(&many("a word\n"))],
        ),
        (
            edit("near"),
            "near",
            b"one\ntwo\n".to_vec(),
            vec![text("mine\ntwo\n")],
        ),
        (
            edit("far"),
            "far",
            b"two\n3\n4\n5\n6\n".to_vec(),
            vec![(b"two\n3\n4\n5\n6\nmine\n".to_vec(), None)],
        ),
    ];
    let acts = (cases.iter().enumerate())
        .map(|(at, ((name, arguments), ..))| makes(&format!("call-{at}"), name, arguments))
        .chain([deltas(&["done"])]);
    let asked = waiting_for(Some(Decider::Operator), "again", acts.collect());
    let at = |file: &str| asked.tree.join(file);
    for (_, file, held, _) in cases.iter().filter(|(_, file, ..)| *file != "new") {
        std::fs::write(at(file), held).expect("written");
    }
    let session = &asked.session;
    session.ask("go", None).expect("accepted");
    for (n, (_, file, _, saves)) in cases.iter().enumerate() {
        let id = format!("call-{n}");
        assert_eq!(waiting_on(session).again, 0, "{file}");
        let mut last = Decision::Once;
        for (times, (mine, replaces)) in (1..).zip(saves) {
            std::fs::write(at(file), mine).expect("written");
            let Some(replaces) = replaces else { continue };
            last = Decision::Decline;
            asked.answers(&id, Decision::Session);
            let prompt = asked_before(session, times);
            let said: serde_json::Value = serde_json::from_str(&prompt.render()).expect("JSON");
            assert_eq!(said["again"], json!(times), "{file}");
            // A page that connects now is not told that this one is over.
            assert_eq!(session.decided(), None, "{file}");
            assert_eq!(said["replaces"], *replaces, "{file}");
            assert_eq!(
                std::fs::read(at(file)).expect("it is there"),
                *mine,
                "{file}"
            );
        }
        asked.answers(&id, last);
        assert_eq!(session.decided().map(|(_, id)| id), Some(id));
    }
    let log = asked.settles();
    let made: Vec<_> = lines(&log).iter().map(|line| line.reason).collect();
    let declined = Some(log::ToolRefusal::Declined);
    assert_eq!(made, [[declined; 5].as_slice(), &[None]].concat());
    assert_eq!(asked.file("far"), "2\n3\n4\n5\n6\nmine\n");
}

/// The question that waits once the operator was asked `again` times before.
fn asked_before(session: &Session<Canned>, again: u32) -> Prompt {
    let give_up = Instant::now() + PATIENCE;
    loop {
        let prompt = waiting_on(session);
        if prompt.again == again {
            return prompt;
        }
        assert!(
            Instant::now() < give_up,
            "it does not come again: {prompt:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A call that cannot be made is no question. It fails with the words that it has
/// in a session that does not ask, its lack of changes among them, and its line
/// has no yes.
#[test]
fn a_call_that_cannot_be_made_fails_as_ever_and_asks_nothing() {
    let edit = |file: &str, old: &str, new: &str| json!({"file_path": file, "old_string": old, "new_string": new});
    let calls = [
        ("bash", json!({"cmd": "ls"})),
        ("bash", json!({"command": "ls", "timeout": -1})),
        ("write", json!({"path": "made"})),
        ("write", json!({"path": "~/made", "content": "x"})),
        ("edit", edit("old.md", "three", "two")),
        ("edit", edit("twice.md", "one", "two")),
        ("edit", edit("old.md", "one", "one")),
        ("edit", edit("gone.md", "one", "two")),
        ("edit", edit("unread.md", "one", "two")),
        ("mcp__notes__echo", json!(["so"])),
        // It ends the server, so this one can be made and the next cannot.
        ("mcp__notes__leave", json!({})),
        ("mcp__notes__echo", json!({"text": "so"})),
    ];
    let fails = |who: Option<Decider>| {
        let read = |id: &str, file: &str| makes(id, "read", &json!({ "path": file }));
        let act = |(at, (name, arguments)): (usize, &(&str, serde_json::Value))| {
            makes(&format!("call-{at}"), name, arguments)
        };
        let acts = [read("read-1", "old.md"), read("read-2", "twice.md")]
            .into_iter()
            .chain(calls.iter().enumerate().map(act))
            .chain([deltas(&["done"])])
            .collect();
        let set = |tools: &mut Tools| {
            tools.asks = who;
            let tree = tools.worktree.clone();
            tools.call_hooks = vec![
                Box::new(crate::drive::call_changes::Counting::new(&tree)),
                Box::new(crate::drive::edit_requires_shown::Shown::new(&tree)),
            ];
        };
        let named = if who.is_some() { "asks" } else { "never" };
        let asked = waiting_with(set, &format!("fails-{named}"), acts);
        std::fs::write(asked.tree.join("twice.md"), "one\none\n").expect("written");
        std::fs::write(asked.tree.join("unread.md"), "one\n").expect("written");
        asked
    };
    let ends = |asked: &Asked| -> Vec<_> {
        let log = asked.settles();
        assert_eq!(settled_as(&log), Some(SettleReason::Final));
        let end = |line: ToolLine| {
            let gone = line.name == "mcp__notes__leave";
            let given = yes(&line).filter(|(scope, _)| *scope != log::ApprovalScope::Off);
            assert_eq!(given.is_some(), gone && asked.asks(), "{line:?}");
            let tree = asked.tree.to_string_lossy();
            let shown = line.shown.map(|shown| shown.replace(&*tree, "TREE"));
            (line.outcome, line.reason, line.failed, shown)
        };
        lines(&log).into_iter().map(end).collect()
    };
    let never = fails(None);
    never.session.ask("go", None).expect("accepted");
    let as_ever = ends(&never);
    let asked = fails(Some(Decider::Operator));
    asked.session.ask("go", None).expect("accepted");
    let leave = waiting_on(&asked.session);
    assert_eq!(leave.name, "mcp__notes__leave", "nothing before it asked");
    asked.answers(&leave.id, Decision::Once);
    assert_eq!(ends(&asked), as_ever);
    let failed = as_ever.iter().skip(2).filter(|(_, reason, failed, _)| {
        *failed || reason.is_some_and(|reason| reason != log::ToolRefusal::Declined)
    });
    assert_eq!(failed.count(), calls.len(), "{as_ever:#?}");
}

impl Asked {
    /// Whether the session asks.
    fn asks(&self) -> bool {
        self.session
            .shared
            .tools
            .as_ref()
            .is_some_and(|tools| tools.asks.is_some())
    }
}

/// A stop, or the end of the session, while a call waits settles the turn, and
/// the call is not made.
#[test]
fn a_stop_and_an_end_settle_the_turn_of_a_call_that_waits() {
    for ((name, arguments, file, done), end) in each_kind()
        .into_iter()
        .flat_map(|kind| [(kind.clone(), false), (kind, true)])
    {
        let acts = vec![makes("call-1", name, &arguments), deltas(&["never"])];
        let asked = waiting_for(Some(Decider::Operator), &format!("stop-{name}-{end}"), acts);
        let session = &asked.session;
        let turn = session.ask("go", None).expect("accepted").turn;
        waiting_on(session);
        if end {
            session.end(None).expect("an end reaches it");
        } else {
            session.cancel(turn, None).expect("a stop reaches it");
        }
        let to = [Settlement::Awaiting, Settlement::Ended][usize::from(end)];
        let log = wait_until(
            session,
            "the turn",
            |log| matches!(log.last().map(|l| &l.event), Some(Event::Settled { to: at, .. }) if *at == to),
        );
        let [line] = lines(&log).try_into().expect("one line");
        assert_eq!(line.outcome, log::ToolOutcome::Cancelled, "{name}");
        assert_eq!(line.approval, None, "{name}");
        assert_eq!(settled_as(&log), Some(SettleReason::Cancelled));
        assert!(session.waiting().is_none());
        assert_eq!(session.shared.transport.sent().len(), 1);
        session.until_mcp_servers_end();
        assert!(!asked.file(file).contains(done), "{name}");
    }
}

/// Where the session ends while a call waits, it says first which files the turn had
/// changed until then, as it does after any turn (#1261).
#[test]
fn an_end_while_a_call_waits_says_which_files_the_turn_had_changed() {
    let arguments = json!({"command": "echo two >> old.md"});
    let acts = ["call-1", "call-2"].map(|id| makes(id, "bash", &arguments));
    let asked = waiting_for(Some(Decider::Operator), "end-files", acts.to_vec());
    let session = &asked.session;
    keeps_copies(session);
    session.ask("go", None).expect("accepted");
    asked.answers("call-1", Decision::Once);
    assert_eq!(waiting_on(session).id, "call-2");
    session.end(None).expect("an end reaches it");
    let log = wait_until(
        session,
        "the end",
        |log| matches!(log.last().map(|l| &l.event), Some(Event::Settled { to, .. }) if *to == Settlement::Ended),
    );
    let named = log.iter().find_map(|logged| match &logged.event {
        Event::FilesChanged { turn, changes, .. } => Some((*turn, changes.clone())),
        _ => None,
    });
    let (turn, changes) = named.expect("a line of the files");
    let paths: Vec<&str> = changes.iter().map(|change| &*change.path).collect();
    assert_eq!((turn, paths), (1, vec!["old.md"]));
    reads_whole(session);
}

/// The operator may work on their files while a call waits. What they saved then
/// is theirs: an undo of the turn takes back what the call did, and leaves that. Of
/// the file that the call names it gives back what they saved there.
#[test]
fn what_the_operator_saved_while_a_call_waited_stays_at_an_undo() {
    for (name, arguments, file, done) in each_kind() {
        let acts = vec![makes("call-1", name, &arguments), deltas(&["done"])];
        let asked = waiting_for(Some(Decider::Operator), &format!("undo-{name}"), acts);
        let session = &asked.session;
        keeps_copies(session);
        session.ask("go", None).expect("accepted");
        waiting_on(session);
        // Longer than it takes to copy the files, had that not waited for the yes.
        std::thread::sleep(Duration::from_millis(500));
        std::fs::write(asked.tree.join("notes.md"), "mine\n").expect("written");
        std::fs::write(asked.tree.join("new.md"), "mine too\n").expect("written");
        let names_it = ["write", "edit"].contains(&name);
        if names_it {
            std::fs::write(asked.tree.join(file), "mine\none\n").expect("written");
        }
        // Nobody answers in the moment in which they save a file.
        std::thread::sleep(Duration::from_millis(100));
        let before = asked.file(file);
        asked.answers("call-1", Decision::Once);
        if names_it {
            asked_before(session, 1);
            asked.answers("call-1", Decision::Once);
        }
        asked.settles();
        assert!(
            asked.file(file).contains(done),
            "{name}: {}",
            asked.file(file)
        );
        session.undo(1, Some(Wants::Back)).expect("undone");
        assert_eq!(undone(session).back, [file], "{name}");
        assert_eq!(asked.file(file), before, "{name}");
        assert_eq!(asked.file("notes.md"), "mine\n", "{name}");
        assert_eq!(asked.file("new.md"), "mine too\n", "{name}");
    }
}

/// So does a file that the model reaches through a link, to the file or to its folder.
#[test]
fn what_the_operator_saved_stays_at_an_undo_through_a_link_too() {
    for (named, link, to, file) in [
        ("link.md", "link.md", "old.md", "old.md"),
        ("way/deep.md", "way", "in", "in/deep.md"),
    ] {
        let arguments = json!({"path": named, "content": "the model's\n"});
        let acts = vec![makes("call-1", "write", &arguments), deltas(&["done"])];
        let asked = waiting_for(Some(Decider::Operator), &format!("undo-{link}"), acts);
        let at = |name: &str| asked.tree.join(name);
        std::fs::create_dir(at("in")).expect("a folder");
        std::fs::write(at("in/deep.md"), "one\n").expect("written");
        std::os::unix::fs::symlink(to, at(link)).expect("a link");
        let session = &asked.session;
        keeps_copies(session);
        session.ask("go", None).expect("accepted");
        waiting_on(session);
        // Longer than it takes to copy the files as the turn begins.
        std::thread::sleep(Duration::from_millis(500));
        std::fs::write(at(file), "mine\n").expect("written");
        // Nobody answers in the moment in which they save a file.
        std::thread::sleep(Duration::from_millis(100));
        asked.answers("call-1", Decision::Once);
        asked_before(session, 1);
        asked.answers("call-1", Decision::Once);
        asked.settles();
        assert_eq!(asked.file(file), "the model's\n", "{named}");
        session.undo(1, Some(Wants::Back)).expect("undone");
        assert_eq!(undone(session).back, [file], "{named}");
        assert_eq!(asked.file(file), "mine\n", "{named}");
    }
}

/// Git takes no file of a `.git`, so none goes back. An undo says first that it stays,
/// after a yes to its change as in a session that does not ask.
#[test]
fn an_allowed_change_that_git_leaves_out_stays_and_is_named() {
    let file = ".git/info/exclude";
    let said = [None, Some(Decider::Operator)].map(|who| {
        let arguments = json!({"path": file, "content": "*.log\n"});
        let acts = vec![makes("call-1", "write", &arguments), deltas(&["done"])];
        let asked = waiting_for(who, &format!("left-out-{}", who.is_some()), acts);
        let init = std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(&asked.tree)
            .status();
        assert!(init.expect("git").success());
        std::fs::create_dir_all(asked.tree.join(".git/info")).expect("a folder");
        std::fs::write(asked.tree.join(file), "*.txt\n").expect("written");
        keeps_copies(&asked.session);
        asked.session.ask("go", None).expect("accepted");
        if who.is_some() {
            waiting_on(&asked.session);
            asked.answers("call-1", Decision::Once);
        }
        asked.settles();
        assert_eq!(asked.file(file), "*.log\n");
        refused_undo(&asked.session, 1)
    });
    let [as_ever, asked] = said;
    assert!(format!("{as_ever:?}").contains(file), "{as_ever:?}");
    assert_eq!(asked, as_ever);
}

/// A session that does not ask waits for nothing. Its start says so, and so does
/// the line of each command.
#[test]
fn a_session_that_does_not_ask_waits_for_nothing() {
    for asks in [false, true] {
        let acts = each_kind()
            .iter()
            .filter(|(name, ..)| *name != "edit")
            .map(|(name, arguments, ..)| makes(&format!("call-{name}"), name, arguments))
            .chain([deltas(&["done"])])
            .collect();
        let who = asks.then_some(Decider::Decline);
        let asked = waiting_for(who, &format!("never-{asks}"), acts);
        asked.session.ask("go", None).expect("accepted");
        let log = asked.settles();
        assert!(matches!(
            line_of(&log[0]).event,
            log::Event::SessionStart { approvals_off, .. } if approvals_off == (!asks).then_some(true)
        ));
        let written = lines(&log);
        let ran = written
            .iter()
            .filter(|l| l.outcome == log::ToolOutcome::Ran);
        assert_eq!(ran.count(), if asks { 0 } else { 3 }, "{written:#?}");
        let off = |line: &ToolLine| yes(line) == Some((log::ApprovalScope::Off, None));
        let says_so: Vec<bool> = written.iter().map(off).collect();
        assert_eq!(says_so, [!asks, false, false]);
    }
}

/// A log stops where a call had no result yet. After a yes to everything the call was
/// made at once, so another session goes on with a turn that may have done it, also
/// where the operator has taken the turn back in which they said it. After a yes to
/// one call it may still have waited, and its message comes back unsent.
#[test]
fn a_call_without_a_result_counts_as_made_after_a_yes_to_everything_alone() {
    for (decision, undone, made) in [
        (Decision::Session, false, true),
        (Decision::Session, true, true),
        (Decision::Once, false, false),
    ] {
        let acts = vec![
            vec![bash("call-1", "touch one")],
            deltas(&["Done."]),
            vec![bash("call-2", "touch two")],
            deltas(&["Done too."]),
        ];
        let name = format!("cut-{made}-{undone}");
        let asked = waiting_for(Some(Decider::Operator), &name, acts);
        let session = &asked.session;
        session.ask("make one", None).expect("accepted");
        asked.answers("call-1", decision);
        asked.settles();
        if undone {
            session.undo(1, Some(Wants::Back)).expect("undone");
        }
        session.ask("make two", None).expect("accepted");
        let calls = |log: &[Logged]| {
            let calls = log.iter().enumerate();
            calls
                .filter_map(|(at, l)| matches!(l.event, Event::Called { .. }).then_some(at))
                .nth(1)
        };
        let log = wait_until(session, "the second call", |log| calls(log).is_some());
        let stops = calls(&log).expect("the second call");
        let read = read_as(&text_of(&log[..=stops]), &asked.dir).expect("it goes on");
        assert_eq!(read.standing.gone, (!made).then_some(2), "{decision:?}");
        assert_eq!(read.returned.len(), usize::from(!made), "{decision:?}");
        let last = read.standing.messages.last().expect("a message");
        assert_eq!(last.content == UNRECORDED_CALL, made, "{last:?}");
        if !made {
            asked.answers("call-2", Decision::Decline);
        }
        wait_until(session, "its end", |log| {
            log.iter()
                .filter(|l| matches!(l.event, Event::TurnSettled { .. }))
                .count()
                == 2
        });
    }
}
