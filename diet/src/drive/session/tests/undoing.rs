//! The last turn, taken back ([`Session::undo`], #1180): what the session sends
//! then, what its log holds, and what becomes of the files.

use super::going_on::{emptied, fitted, left_by, projects, unnumbered};
use super::*;
use crate::client::stream::Ended;
use crate::drive::attach::Attached;
use crate::drive::resume::Resume;
use crate::drive::session::undoing::{Files, InTheWay, Mark, Wants, staying};
use crate::drive::undo::Copies;

/// A model that does what each message tells it, in so many words, so that two
/// sessions which send the same are answered the same. A question before a
/// rebuild is answered with a row that names all it was asked over.
#[derive(Clone, Default)]
struct Told {
    /// Every request, in the order they came.
    sent: Arc<Mutex<Vec<RequestShape>>>,
    /// How many requests each message has had.
    steps: Arc<Mutex<BTreeMap<String, usize>>>,
    /// Where the model waits in a step that `listens`.
    waits: Arc<Mutex<Gate>>,
}

/// What begins each message, and no other text that a request holds.
const TURN: &str = "turn ";

impl Told {
    /// A message that the model takes as `turn`, and what it does in each step,
    /// before its answer.
    fn to(turn: usize, steps: &str) -> String {
        format!("{TURN}{turn}: {steps}")
    }

    /// What the model says to `shape`.
    fn says(&self, shape: &RequestShape) -> Vec<Step> {
        let operator = |message: &&Message| message.role == Role::User && !message.steered;
        let asked = |message: &&Message| operator(message) && message.content.starts_with(TURN);
        let last = shape.messages.last().expect("a message");
        if operator(&last) && !asked(&last) {
            let all: String = shape.messages.iter().map(|m| as_sent(m).content).collect();
            let seen = &crate::digest::sha256_hex(all.as_bytes())[..12];
            return deltas(&[&format!("found = {seen}\nsee = none\nthen = go on\n")]);
        }
        let asked = shape.messages.iter().rev().find(asked).expect("a message");
        let (turn, steps) = asked.content.split_once(": ").expect("its steps");
        let turn = turn.trim_start_matches(TURN);
        let mut taken = self.steps.lock().expect("no panic");
        let at = taken.entry(turn.to_owned()).or_default();
        let step = steps.split_whitespace().nth(*at);
        *at += 1;
        let id = format!("call-{turn}-{at}");
        let prompt = 1_000 + 10 * shape.messages.len() as u64;
        let run = |command: &str| {
            let command = serde_json::json!({ "command": command }).to_string();
            Step::call(0, &id, "bash", &command)
        };
        let read = {
            let file = format!("log-{}.txt", (turn.len() + *at * 7) % LOGS);
            let path = serde_json::json!({ "path": file }).to_string();
            Step::call(0, &id, "read", &path)
        };
        match step {
            None => vec![Step::Delta(format!("Answer {turn}.")), measured(prompt)],
            Some("reads") => vec![
                Step::Reasoning(format!("Step {at}.")),
                read,
                measured(prompt),
            ],
            Some("fills") => vec![read, measured(90_000)],
            Some("makes") => vec![
                run(&format!("echo {turn} > made-{turn}.txt")),
                measured(prompt),
            ],
            // The same in the background.
            Some("starts") => {
                let command = format!("echo {turn} > made-{turn}.txt");
                let call = serde_json::json!({"command": command, "is_background": true});
                vec![
                    Step::call(0, &id, "bash", &call.to_string()),
                    measured(prompt),
                ]
            }
            Some("changes") => vec![run(&format!("echo {turn} >> notes.md")), measured(prompt)],
            Some("removes") => vec![run("rm -f log-1.txt old.md"), measured(prompt)],
            Some("listens") => {
                let waits = self.waits.lock().expect("no panic").clone();
                vec![Step::Hold(waits), read, measured(prompt)]
            }
            // It answers, and what was said meanwhile begins the next turn.
            Some("hears") => {
                let waits = self.waits.lock().expect("no panic").clone();
                let answer = Step::Delta(format!("Answer {turn}."));
                vec![Step::Hold(waits), answer, measured(prompt)]
            }
            // The server's limit cuts the answer off inside a call (#1213).
            Some("cut") => vec![
                Step::call(
                    0,
                    &id,
                    "write",
                    "{\"path\": \"long.txt\", \"content\": \"The fir",
                ),
                Step::FinishReason("length".to_owned()),
                measured(prompt),
            ],
            Some("levels") => vec![Step::RefuseLevel("No such level.".to_owned(), None), read],
            Some("refused") => vec![Step::Reject(400, "not this".to_owned())],
            Some("busy") => vec![Step::Reject(503, "not now".to_owned())],
            Some(other) => panic!("no step is called `{other}`"),
        }
    }
}

impl Streaming for Told {
    fn stream(
        &self,
        shape: &RequestShape,
        deadline: Instant,
        cancel: &Cancel,
        on_delta: &mut dyn FnMut(Piece<'_>),
    ) -> Result<Ended, TransportFailure> {
        self.sent.lock().expect("no panic").push(shape.clone());
        Canned::new([self.says(shape)]).stream(shape, deadline, cancel, on_delta)
    }

    fn describes(&self) -> String {
        "a model that does as it is told (in memory)".to_owned()
    }
}

/// How many files a project has for the model to read.
const LOGS: usize = 9;

/// A project folder with some files in it.
pub(super) fn furnished(tree: &Path) {
    emptied(tree);
    for n in 0..LOGS {
        std::fs::write(tree.join(format!("log-{n}.txt")), log_of(n)).expect("written");
    }
    for name in ["notes.md", "old.md"] {
        std::fs::write(tree.join(name), "one\n").expect("written");
    }
}

/// `message` without what only a place in a log tells apart: the number of each
/// of the operator's ids, and the order that these numbers put their entries in.
fn as_sent(message: &Message) -> Message {
    let mut message = message.clone();
    if message.content.contains("user-") {
        let content = unnumbered(&message.content);
        let mut parts: Vec<&str> = content.split('\n').collect();
        parts.sort_unstable();
        message.content = parts.join("\n");
    }
    message.notes.sort_unstable();
    message
}

/// Every request of `sent`, whole, but for that ([`as_sent`]).
fn as_whole(sent: &[RequestShape]) -> Vec<RequestShape> {
    let one = |shape: &RequestShape| {
        let mut shape = shape.clone();
        shape.messages = shape.messages.iter().map(as_sent).collect();
        shape
    };
    sent.iter().map(one).collect()
}

/// Each file in `tree`, with what it holds.
pub(super) fn files_in(tree: &Path) -> BTreeMap<String, String> {
    let entries = std::fs::read_dir(tree).expect("the folder").flatten();
    entries
        .map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let text = std::fs::read_to_string(entry.path()).expect("a file");
            (name, text)
        })
        .collect()
}

/// One thing that the operator does.
#[derive(Debug, Clone, PartialEq)]
enum Does {
    /// They send a message, and say more while the turn runs.
    Asks(String, Option<String>),
    Pins(String),
    /// They change the model's note of this id, or flag it.
    Edits(String, String),
    Flags(String, String),
    Runs(String),
    Effort(Option<&'static str>),
    Model(&'static str, u64),
    /// They clear the output of this call.
    Clears(String),
    Opens(String),
    Closes,
    Rebuilds,
    Moves(&'static str),
    /// They go on with the session in another one.
    GoesOn,
    Undoes,
}

/// A person at a session, one after another going on from the last.
struct Person {
    model: Told,
    tree: PathBuf,
    dirs: Vec<PathBuf>,
    session: Session<Told>,
}

impl Person {
    fn new(name: &str) -> Self {
        let tree = scratch(&format!("undo-{name}-tree"));
        furnished(&tree);
        let model = Told::default();
        let dir = scratch(&format!("undo-{name}-0"));
        Self {
            session: Self::opened(&model, (&tree, &dir), None),
            dirs: vec![dir],
            model,
            tree,
        }
    }

    fn opened(model: &Told, (tree, dir): (&Path, &Path), from: Option<Resume>) -> Session<Told> {
        let (shape, mut tools, mut interview) = fitted((tree, dir));
        tools.background = true;
        interview.operator_unilateral = true;
        let asked = Some(tools);
        let session = Session::open_with(model.clone(), shape, None, asked, None, Some(interview));
        let session = match from {
            Some(from) => session.going_on_from(from).expect("it goes on"),
            None => session,
        };
        session.keep_recording_in(dir.to_path_buf());
        keeps_copies(&session);
        session
    }

    fn sent(&self) -> Vec<RequestShape> {
        self.model.sent.lock().expect("no panic").clone()
    }

    fn dir(&self) -> &Path {
        self.dirs.last().expect("a recording")
    }

    /// Nothing runs any more, and each state of the files is taken.
    fn rests(&self) {
        rested(&self.session);
    }

    /// The turn that an undo takes, by the lines that hold.
    fn last_turn(&self) -> Option<u32> {
        last_turn(&self.session)
    }

    /// Whether they could do `does`, once all that it began has ended.
    fn does(&mut self, does: &Does) -> bool {
        let done = match does {
            Does::Asks(text, meanwhile) => {
                let waits = Gate::new();
                *self.model.waits.lock().expect("no panic") = waits.clone();
                self.session.ask(text, None).expect("accepted");
                if let Some(meanwhile) = meanwhile {
                    assert!(waits.wait_for_a_waiter(), "a step");
                    self.session
                        .steer(Attached::plain(meanwhile))
                        .expect("held");
                }
                waits.open();
                true
            }
            Does::Pins(text) => self.session.pin(text).is_ok(),
            Does::Edits(id, text) => self.session.edit_entry(id, text).is_ok(),
            Does::Flags(id, note) => self.session.flag_entry(id, note).is_ok(),
            Does::Runs(command) => {
                shelled(&self.session, command);
                true
            }
            Does::Effort(level) => self.session.change_effort(*level).is_ok(),
            Does::Model(model, window) => {
                let reported = || Ok(Some((*window, "reported")));
                self.session.change_model(model, reported).is_ok()
            }
            Does::Clears(call) => self
                .call(call)
                .is_some_and(|seq| self.session.wrap_without_span(seq).is_ok()),
            Does::Opens(id) => self.session.open_tangent(id).is_ok(),
            Does::Closes => {
                let state = self.session.shared.lock();
                let scope = state.tangent.as_ref().zip(state.interview.as_ref()).map(
                    |((tangent, ..), interview)| {
                        let made = tangent.scope(&interview.object).into_iter();
                        made.map(|entry| {
                            let keep = crate::object::tangent::Disposition::Keep;
                            (entry.id.as_str().to_owned(), keep)
                        })
                        .collect::<BTreeMap<_, _>>()
                    },
                );
                drop(state);
                scope.is_some_and(|scope| self.session.close_tangent(&scope).is_ok())
            }
            Does::Rebuilds => self.session.declare_meditation(None).is_ok(),
            Does::Moves(phase) => self.session.move_phase(phase, false).is_ok(),
            Does::GoesOn => {
                let from = left_by(&self.session, self.dir());
                let name = self.tree.file_name().expect("a name").to_string_lossy();
                let dir = scratch(&format!("{name}-{}", self.dirs.len()));
                self.session = Self::opened(&self.model, (&self.tree, &dir), Some(from));
                self.dirs.push(dir);
                true
            }
            Does::Undoes => {
                let turn = self.last_turn().unwrap_or(1);
                self.session.undo(turn, Some(Wants::Back)).is_ok()
            }
        };
        self.rests();
        done
    }

    /// The line of the call `id`, where it holds.
    fn call(&self, id: &str) -> Option<u64> {
        let state = self.session.shared.lock();
        state
            .log
            .iter()
            .rev()
            .find_map(|logged| match &logged.event {
                Event::ToolCalled(line) if line.id == id => Some(logged.seq),
                _ => None,
            })
    }

    /// The model's own live notes, and the calls whose outputs can be cleared.
    fn there(&self) -> (Vec<String>, Vec<String>) {
        let state = self.session.shared.lock();
        let object = &state.interview.as_ref().expect("working memory").object;
        let notes = object.live().map(|entry| entry.id.as_str().to_owned());
        let calls = state.log.iter().filter_map(|logged| match &logged.event {
            Event::ToolCalled(line) => Some(line.id.clone()),
            _ => None,
        });
        (
            notes.filter(|id| id.starts_with("row-")).collect(),
            calls.collect(),
        )
    }
}

impl Drop for Person {
    fn drop(&mut self) {
        self.session.end_commands();
        tidy(&[&self.tree]);
        tidy(&self.dirs.iter().collect::<Vec<_>>());
    }
}

/// `session` has nothing left to do, and nothing to look at.
pub(super) fn rested<S: Streaming + 'static>(session: &Session<S>) {
    let give_up = Instant::now() + Duration::from_secs(60);
    let mut state = session.shared.lock();
    while !(state.idle() && state.files.as_ref().is_none_or(Files::rests)) {
        assert!(Instant::now() < give_up, "gave up: {:#?}", state.log);
        state = session
            .shared
            .changed
            .wait_timeout(state, Duration::from_millis(50))
            .unwrap_or_else(PoisonError::into_inner)
            .0;
    }
}

/// Waits until a command has made the file `at`.
fn there(at: &Path) {
    let give_up = Instant::now() + Duration::from_secs(60);
    while !at.exists() {
        assert!(Instant::now() < give_up, "it never ran");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// What a command runs to wait until the test has made the file `at`. It ends by
/// itself after some minutes, so a test that fails leaves nothing that runs on.
fn waits_for(at: &Path) -> String {
    let at = at.display();
    format!("for n in $(seq 12000); do [ -e '{at}' ] && break; sleep 0.01; done")
}

/// A session that has the tools of the stand-in MCP server
/// (`tests/fixtures/mcp-server.py`), which adds each message that it reads to the file
/// `heard`. Its model plays `acts`.
fn beside_a_server(
    at: (&Path, &Path),
    heard: &Path,
    acts: impl IntoIterator<Item = Vec<Step>>,
) -> Session<Canned> {
    beside_a_server_as(|_, _, _| {}, at, heard, acts)
}

/// [`beside_a_server`], with what `set` sets of its requests, its tools and its
/// working memory.
pub(super) fn beside_a_server_as(
    set: impl FnOnce(&mut RequestShape, &mut Tools, &mut Interview),
    (tree, dir): (&Path, &Path),
    heard: &Path,
    acts: impl IntoIterator<Item = Vec<Step>>,
) -> Session<Canned> {
    use crate::drive::mcp_servers::{Servers, named};
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/mcp-server.py");
    let notes = serde_json::json!(
        {"command": "python3", "args": ["-I", script], "env": {"HEARD": heard}}
    );
    let block = serde_json::json!({"mcpServers": {"notes": notes}}).to_string();
    let guard = || std::process::Command::new("/usr/bin/env");
    let servers = Servers::start(&named(&block).expect("a block"), &guard, (tree, dir));
    let (mut shape, mut tools, mut interview) = fitted((tree, dir));
    set(&mut shape, &mut tools, &mut interview);
    shape.tools.extend(servers.definitions());
    let (model, tools, interview) = (Canned::new(acts), Some(tools), Some(interview));
    let session = Session::open_with(model, shape, None, tools, None, interview);
    let session = session.with_mcp_servers(servers, None);
    session.keep_recording_in(dir.to_path_buf());
    session
}

/// A call to the tool `tool` of that server.
fn asks_a_server(id: &str, tool: &str) -> Step {
    Step::call(0, id, &format!("mcp__notes__{tool}"), r#"{"text": "so"}"#)
}

/// `session` keeps copies of the files. Its calls and its end wait for them, however
/// slow the disk is that the test runs on.
pub(super) fn keeps_copies<S: Streaming + 'static>(session: &Session<S>) {
    session.keep_copies();
    let mut state = session.shared.lock();
    let files = state.files.as_mut().expect("copies");
    files.waits.1 = Duration::from_secs(600);
    files.at_the_end = Duration::from_secs(600);
}

/// The last turn of `session`, by the lines that hold.
fn last_turn<S: Streaming + 'static>(session: &Session<S>) -> Option<u32> {
    let state = session.shared.lock();
    state
        .log
        .iter()
        .rev()
        .find_map(|logged| match logged.event {
            Event::Asked { turn, .. } => Some(turn),
            _ => None,
        })
}

/// Numbers that come in the same order each time, from `seed`.
struct Chance(u64);

impl Chance {
    fn below(&mut self, most: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % most as u64).expect("small")
    }

    fn of<'a, T>(&mut self, all: &'a [T]) -> Option<&'a T> {
        (!all.is_empty()).then(|| &all[self.below(all.len())])
    }
}

/// What the operator does as their act `n`, by `chance`, at `person`'s session.
fn anything(chance: &mut Chance, n: usize, person: &Person) -> Does {
    const STEPS: &[&str] = &[
        "",
        "reads",
        "makes",
        "changes",
        "fills",
        "removes",
        "reads fills reads",
        "makes changes",
        "reads refused",
        "refused",
        "busy",
        "reads busy",
        "listens reads",
        "reads listens",
        "listens refused",
        "fills makes",
        "fills refused",
        "cut makes",
        "reads cut",
        "cut fills refused",
        "listens cut busy",
        "hears",
        "reads hears",
        "makes hears",
    ];
    let (notes, calls) = person.there();
    match chance.below(32) {
        0..=9 => {
            let steps = chance.of(STEPS).expect("some");
            let waits = steps.contains("listens") || steps.contains("hears");
            Does::Asks(Told::to(n, steps), waits.then(|| format!("and this, {n}")))
        }
        10 | 11 => Does::Pins(format!("Fact {n}.")),
        12 => chance.of(&notes).map_or(Does::Rebuilds, |id| {
            Does::Edits(id.clone(), format!("found = mine {n}"))
        }),
        13 => chance.of(&notes).map_or(Does::Rebuilds, |id| {
            Does::Flags(id.clone(), format!("Is it so? {n}"))
        }),
        14 | 15 => Does::Runs(format!("echo printed {n}; echo {n} >> mine.txt")),
        16 => Does::Effort(*chance.of(&[None, Some("low"), Some("high")]).expect("some")),
        17 => {
            let models = [
                ("a-model", 100_000),
                ("another", 100_000),
                ("a-model", 120_000),
            ];
            let (model, window) = *chance.of(&models).expect("some");
            Does::Model(model, window)
        }
        18 => chance
            .of(&calls)
            .map_or(Does::Rebuilds, |call| Does::Clears(call.clone())),
        19 => Does::Opens(format!("t/{n}")),
        20 => Does::Closes,
        21 => Does::Rebuilds,
        22 => Does::Moves(
            chance
                .of(&["plan", "build", "test", "orient"])
                .expect("some"),
        ),
        23 if person.session.shared.lock().turns > 0 => Does::GoesOn,
        _ => Does::Undoes,
    }
}

/// What the operator did that holds, each with the requests it had sent, and
/// what was there for them to change as they did it.
type Did = (Does, std::ops::Range<usize>, (Vec<String>, Vec<String>));

/// The last message of `did` and what came after it are taken back: of these, what
/// they did with their own hand stays, to what was there before it.
fn without_the_last(did: &mut Vec<Did>) {
    let asked = |(does, ..): &Did| matches!(does, Does::Asks(..));
    let at = did.iter().rposition(asked).expect("a message");
    let (_, _, (notes, calls)) = did.remove(at);
    let since = did.split_off(at);
    did.extend(since.into_iter().filter(|(does, ..)| match does {
        Does::Pins(_) | Does::Runs(_) | Does::Effort(_) | Does::Model(..) => true,
        Does::Edits(id, _) | Does::Flags(id, _) => notes.contains(id),
        Does::Clears(call) => calls.contains(call),
        _ => false,
    }));
}

/// What `session` holds is what the lines of its log say that hold: these lines,
/// each output that is to be cleared, or is, and each program that a call started.
fn holds_what_its_log_says<S: Streaming + 'static>(session: &Session<S>) {
    let all: Vec<log::Line> = session.events_from(0).iter().map(line_of).collect();
    let held = log::holding(&all);
    let state = session.shared.lock();
    let own = state.log.iter().map(|logged| logged.seq);
    assert!(own.eq(held.iter().map(|line| line.seq)), "{:#?}", state.log);
    let (mut wraps, mut programs) = (BTreeMap::new(), BTreeSet::new());
    for line in held.iter() {
        match &line.event {
            log::Event::WrapAccepted { call, .. } => drop(wraps.insert(*call, false)),
            log::Event::Wrapped { call, .. } => drop(wraps.insert(*call, true)),
            log::Event::ToolCall {
                background: Some(job),
                ..
            } => {
                programs.insert(job);
            }
            _ => {}
        }
    }
    assert!(state.jobs.keys().eq(programs));
    let own = state.wraps.iter().map(|(call, wrap)| (*call, wrap.applied));
    assert_eq!(own.collect::<BTreeMap<_, _>>(), wraps);
}

/// What stands beside the conversation of `session` that no line says.
fn beside<S: Streaming + 'static>(session: &Session<S>) -> String {
    let state = session.shared.lock();
    format!("{:?}", Mark::of(&state, &session.shared.template))
}

/// A session does `most` things, some of them undos, and another does only what
/// held in the end. Both have sent the same then, whole and in the same order,
/// and the files are the same. How many turns were taken back.
fn as_if_it_had_never_been(seed: u64, most: usize) -> usize {
    let mut chance = Chance(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut person = Person::new("one");
    let mut did: Vec<Did> = Vec::new();
    // How it stood before each message that they sent, by the place of that.
    let mut stood: BTreeMap<usize, String> = BTreeMap::new();
    let mut taken = 0;
    for n in 0..most {
        let does = anything(&mut chance, n, &person);
        let (there, from) = (person.there(), person.sent().len());
        let last = person.last_turn();
        let opened = person.session.shared.lock().tangent.is_some();
        let before = beside(&person.session);
        if does == Does::Undoes {
            // The heads of the turn that is taken back rebuild from the log so far.
            projects(&person.session.events_from(0), person.dir());
        }
        let done = person.does(&does);
        if does == Does::Undoes {
            let tangent = did
                .iter()
                .rposition(|(does, ..)| matches!(does, Does::Opens(_)));
            let asked = did
                .iter()
                .rposition(|(does, ..)| matches!(does, Does::Asks(..)));
            let within = !opened || asked > tangent;
            assert_eq!(
                done,
                last.is_some() && within,
                "seed {seed}, act {n}: {did:#?}"
            );
            if let Some(at) = asked.filter(|_| done) {
                without_the_last(&mut did);
                taken += 1;
                // Unless they have done something since that stays.
                let before = stood.split_off(&at).remove(&at);
                if let Some(before) = before.filter(|_| did.len() == at) {
                    assert_eq!(beside(&person.session), before, "seed {seed}, act {n}");
                }
            }
            holds_what_its_log_says(&person.session);
            reads_whole(&person.session);
            continue;
        }
        let to = person.sent().len();
        if matches!(does, Does::Asks(..)) {
            stood.insert(did.len(), before);
        }
        match &does {
            Does::Asks(text, Some(more)) if text.ends_with("hears") => {
                // Two turns, and each may be taken back alone.
                let (_, steps) = text.split_once(": ").expect("its steps");
                let next = from + steps.split(' ').count();
                did.push((Does::Asks(text.clone(), None), from..next, there.clone()));
                // The second one makes nothing that they could change.
                let there = person.there();
                did.push((Does::Asks(more.clone(), None), next..to, there));
            }
            _ if done => did.push((does.clone(), from..to, there)),
            _ => {}
        }
        if does == Does::GoesOn {
            // No undo goes back over it, and nothing is on the other side.
            assert_eq!(person.last_turn(), None);
        }
    }
    reads_whole(&person.session);
    projects(&person.session.events_from(0), person.dir());
    let mut other = Person::new("other");
    for (does, ..) in &did {
        assert!(other.does(does), "seed {seed}: {does:?} of {did:#?}");
    }
    let all = person.sent();
    let sent: Vec<RequestShape> = did
        .iter()
        .flat_map(|(_, sent, _)| all[sent.clone()].to_vec())
        .collect();
    let acts: Vec<&Does> = did.iter().map(|(does, ..)| does).collect();
    let (one, two) = (as_whole(&sent), as_whole(&other.sent()));
    for (at, (one, two)) in one.iter().zip(&two).enumerate() {
        for (one, two) in one.messages.iter().zip(&two.messages) {
            assert_eq!(one, two, "seed {seed}, request {at}: {acts:#?}");
        }
        assert_eq!(one, two, "seed {seed}, request {at}: {acts:#?}");
    }
    assert_eq!(one.len(), two.len(), "seed {seed}: {acts:#?}");
    assert_eq!(files_in(&person.tree), files_in(&other.tree), "seed {seed}");
    taken
}

/// After an undo, a session sends byte for byte what one would that never had the
/// turn: at the next message, and at every one after it. So it is with a rebuild
/// in the turn or after it, a message that the server refused, words said while the
/// turn ran, what the operator did between two turns, a tangent, another phase,
/// model or effort, a cleared output, and a session that goes on from another. The
/// files are the same too, with the operator's own.
#[test]
fn after_an_undo_everything_is_as_if_the_turn_had_never_been() {
    // Of the first forty, the ones in which the most different things happen.
    let taken: usize = [8, 10, 11, 12, 22, 23]
        .map(|seed| as_if_it_had_never_been(seed, 18))
        .into_iter()
        .sum();
    assert!(taken > 12, "only {taken} turns were taken back");
}

/// What the message of a turn told the model, and what its requests cleared, is told
/// and cleared again by the next message: a command that the operator ran before the
/// turn, an output that they cleared before it, a phase that they moved to, and that
/// the session goes on from another. An output of the turn that they cleared leaves
/// with it. And so does a message that was sent while the turn before ran, and came
/// too late for it.
#[test]
fn the_next_message_tells_what_the_one_taken_back_had_told() {
    let asks = |turn: usize, steps: &str| Does::Asks(Told::to(turn, steps), None);
    let clears = |call: &str| Does::Clears(call.to_owned());
    let runs = || Does::Runs("echo mine".to_owned());
    let (now, next) = (Does::Undoes, asks(9, "reads"));
    let told = [asks(1, "reads"), clears("call-1-1"), runs()];
    let late = Does::Asks(Told::to(1, "hears"), Some("and this".to_owned()));
    let after = |act: Does| {
        let before = [asks(1, "reads"), act];
        let does = [&before[..], &[asks(2, "reads"), now.clone(), next.clone()]].concat();
        (does, [&before[..], std::slice::from_ref(&next)].concat())
    };
    let ((resumed, instead), (moved, only)) = (after(Does::GoesOn), after(Does::Moves("build")));
    for (name, does, instead) in [
        ("resumed", resumed, instead),
        ("moved", moved, only),
        (
            "told",
            [
                &told[..],
                &[
                    asks(2, "reads"),
                    clears("call-2-1"),
                    Does::Rebuilds,
                    now.clone(),
                    next.clone(),
                ],
            ]
            .concat(),
            [&told[..], std::slice::from_ref(&next)].concat(),
        ),
        (
            "late",
            vec![late, now.clone(), next.clone()],
            vec![asks(1, "hears"), next.clone()],
        ),
    ] {
        let (mut one, mut two) = (Person::new(name), Person::new(&format!("{name}-other")));
        for (person, acts) in [(&mut one, does), (&mut two, instead)] {
            for act in acts {
                assert!(person.does(&act), "{name}: {act:?}");
                holds_what_its_log_says(&person.session);
            }
            reads_whole(&person.session);
            projects(&person.session.events_from(0), person.dir());
        }
        let last = |person: &Person| as_whole(&person.sent()).split_off(person.sent().len() - 2);
        assert_eq!(last(&one), last(&two), "{name}");
        assert_eq!(
            one.session.trunk().len(),
            two.session.trunk().len(),
            "{name}"
        );
    }
}

/// A session over `tree` whose model does as it is told, its recording in `dir`.
fn told(tree: &Path, dir: &Path) -> (Told, Session<Told>) {
    let model = Told::default();
    let session = Person::opened(&model, (tree, dir), None);
    (model, session)
}

/// `session` is asked `steps` as turn `turn`, and all that comes of it is over.
fn asks(session: &Session<Told>, turn: usize, steps: &str) {
    session.ask(&Told::to(turn, steps), None).expect("accepted");
    rested(session);
}

/// What the last undo of `session` did to the files.
pub(super) fn undone<S: Streaming + 'static>(session: &Session<S>) -> log::UndoneFiles {
    let log = session.events_from(0);
    let last = log.iter().rev().find_map(|logged| match &logged.event {
        Event::TurnUndone { files, .. } => Some(files.as_ref().clone()),
        _ => None,
    });
    last.expect("an undo")
}

/// Why an undo was refused, and what it says of that.
pub(super) fn refused_undo<S: Streaming + 'static>(
    session: &Session<S>,
    turn: u32,
) -> (Refusal, Option<InTheWay>) {
    match session.undo(turn, None) {
        Err((Rejected::Refused(because), way)) => (because, way),
        other => panic!("not refused: {other:?}"),
    }
}

/// An undo is made between turns, of the last one, and says why where it is not.
/// What it cannot do changes nothing.
#[test]
fn an_undo_that_cannot_be_made_says_why_and_changes_nothing() {
    let (tree, dir) = (scratch("undo-refused-tree"), scratch("undo-refused"));
    furnished(&tree);
    let (model, session) = told(&tree, &dir);
    assert_eq!(refused_undo(&session, 1), (Refusal::NothingToUndo, None));
    asks(&session, 1, "reads");
    asks(&session, 2, "makes");
    for turn in [0, 1, 3] {
        assert_eq!(refused_undo(&session, turn), (Refusal::Stale, None));
    }
    let waits = Gate::new();
    *model.waits.lock().expect("no panic") = waits.clone();
    session
        .ask(&Told::to(3, "listens"), None)
        .expect("accepted");
    assert!(waits.wait_for_a_waiter(), "a step");
    assert_eq!(refused_undo(&session, 3), (Refusal::InFlight, None));
    waits.open();
    rested(&session);
    // A tangent with no turn of its own: the last one is not in it.
    session.open_tangent("t/1").expect("opened");
    assert_eq!(refused_undo(&session, 3), (Refusal::TangentOpen, None));
    session.close_tangent(&BTreeMap::new()).expect("closed");
    let trunk = session.trunk();
    // What the first message had with it is gone from the recording.
    for logged in &mut session.shared.lock().log {
        if let Event::Asked { turn: 1, files, .. } = &mut logged.event {
            files.push(log::RecordedFile {
                path: "files/gone.png".to_owned(),
                sha256: "a".repeat(64),
                media_type: "image/png".to_owned(),
                bytes: 4,
            });
        }
    }
    let (Refusal::NotRebuilt, Some(InTheWay::NotRebuilt(why))) = refused_undo(&session, 3) else {
        panic!("it cannot be rebuilt");
    };
    assert!(why.contains("files/gone.png"), "{why}");
    assert_eq!(session.trunk(), trunk);
    assert_eq!(last_turn(&session), Some(3));
    assert!(files_in(&tree).contains_key("made-2.txt"));
    let said: Vec<Refusal> = session
        .events_from(0)
        .iter()
        .filter_map(|logged| match &logged.event {
            Event::Refused {
                command: CommandKind::Undo,
                because,
                ..
            } => Some(*because),
            _ => None,
        })
        .collect();
    assert_eq!(said.len(), 7, "each is in the log: {said:?}");
    assert!(!said.contains(&Refusal::AsksFirst), "it changed no file");
    session.end(None).expect("ended");
    assert_eq!(refused_undo(&session, 3), (Refusal::Ended, None));
    session.end_commands();
    tidy(&[&tree, &dir]);
}

/// Of the lines after a turn's ask, the ones that stay when it is taken back: what
/// the operator did with their own hand, but to what leaves; the end of what an
/// earlier turn began; and what they noted as they did it. Each of these lines says
/// whether it does.
#[test]
fn what_the_operator_did_stays_and_what_the_turn_made_goes() {
    let entry = |id: &str| serde_json::json!({"id": id, "text": id});
    let patch = |lane: &str, op: &str, id: &str| serde_json::json!({"kind": "patch", "lane": lane, "op": op, "entry": entry(id)});
    let supersede = |id: &str, old: &str| {
        let mut line = patch("operator", "supersede", id);
        line["supersedes"] = old.into();
        line
    };
    let flag =
        |id: &str| serde_json::json!({"kind": "flag", "turn": 3, "entry": id, "note": "Is it so?"});
    let clear = |call: u64, from: u64| serde_json::json!({"kind": "wrap.accepted", "call": call, "from": from});
    let note = |command: &str| serde_json::json!({"kind": "operator.note", "command": command, "note": "I think so."});
    let ended = |job: &str| serde_json::json!({"kind": "background.ended", "job": job, "status": "completed", "exit": 0});
    let called = serde_json::json!({
        "kind": "tool_call", "request": 32, "turn": 3, "id": "call-9", "name": "bash",
        "arguments": "{}", "argv": ["true"], "confined": ["true"], "isolation": "none",
        "network": "host", "outcome": "ran", "exit": 0, "stdout": "", "stdout_bytes": 0,
        "stderr": "", "stderr_bytes": 0, "background": "bg-2"
    });
    let files =
        |turn: u64| serde_json::json!({"kind": "files.changed", "turn": turn, "changes": []});
    let own = serde_json::json!({
        "kind": "shell", "command": "true", "cwd": "~/a", "isolation": "none", "network": "host"
    });
    let own_end = serde_json::json!({
        "kind": "shell.ended", "shell": 58, "outcome": "exited", "exit": 0, "shown": ""
    });
    let lines = [
        (
            serde_json::json!({"kind": "ask", "turn": 3, "text": "go"}),
            false,
        ),
        (
            serde_json::json!({"kind": "request", "turn": 3, "lane": "trunk"}),
            false,
        ),
        // The model's own note, and what they made of it.
        (patch("self-capture", "add", "new"), false),
        (flag("new"), false),
        (supersede("user-1", "new"), false),
        (flag("user-1"), false),
        // Their pin, and what they did to it and to an older note.
        (patch("operator", "add", "user-pin-2"), true),
        (note("flag-entry"), true),
        (flag("user-pin-2"), true),
        (supersede("user-3", "old"), true),
        (patch("operator", "retire", "user-3"), true),
        (note("flag-entry"), false),
        (flag("new"), false),
        // Their pin of what the model had noted: the note is theirs from here on.
        (patch("operator", "add", "new"), true),
        (flag("new"), true),
        // The model's change to a note of theirs, which they accepted.
        (supersede("user-4", "old"), false),
        (
            serde_json::json!({
                "kind": "correction", "refused": 12, "outcome": "accepted", "entry": "user-4"
            }),
            false,
        ),
        // Outputs that they cleared: of a turn before, of this one, and in the
        // words of an answer that came since.
        (clear(5, 5), true),
        (called, false),
        (clear(48, 48), false),
        (clear(5, 32), false),
        // Programs of a turn before and of this one, and their own command.
        (ended("bg-1"), true),
        (ended("bg-2"), false),
        (files(2), true),
        (files(3), false),
        (
            serde_json::json!({"kind": "settlement", "from": "turn", "to": "awaiting"}),
            false,
        ),
        (
            serde_json::json!({"kind": "tangent.open", "id": "t/1", "at_turn": 3, "trunk_messages": 5}),
            false,
        ),
        (
            serde_json::json!({
                "kind": "model.changed", "from": "a", "to": "b", "window": 9000,
                "window_by": "reported"
            }),
            false,
        ),
        (own, true),
        (own_end, true),
    ];
    let read: Vec<log::Line> = (30..)
        .zip(&lines)
        .map(|(seq, (line, _))| {
            let mut line = line.clone();
            (line["seq"], line["t"]) = (seq.into(), 0.into());
            log::line(&line.to_string()).unwrap_or_else(|why| panic!("{line}: {why}"))
        })
        .collect();
    let stays = staying(&read);
    for (line, (_, holds)) in read.iter().zip(&lines) {
        assert_eq!(stays.contains(&line.seq), *holds, "{line:?}");
        assert!(!holds || log::may_stay(&line.event), "{line:?}");
    }
    assert!(stays.is_sorted());
}

/// What the operator's own commands wrote while a call ran is theirs, and stays,
/// also of one that began before the turn. The call's own change goes back, though
/// another command of theirs ran the whole time, as a server does. A commit that the
/// call made stays, and is named.
#[test]
fn what_the_operator_wrote_while_a_call_ran_stays_and_so_does_a_commit() {
    let (tree, dir) = (scratch("undo-while-tree"), scratch("undo-while"));
    furnished(&tree);
    std::fs::create_dir_all(&dir).expect("a folder");
    let git =
        |arguments: &str| format!("git -c user.name=a -c user.email=a@example.com {arguments}");
    let (runs, go) = (dir.join("runs"), dir.join("go"));
    let call = format!(
        "touch '{}'; {}; echo two >> notes.md; {}",
        runs.display(),
        waits_for(&go),
        git("commit -qam two")
    );
    let run = serde_json::json!({ "command": call }).to_string();
    let (shape, tools, interview) = fitted((&tree, &dir));
    let session = Session::open_with(
        Canned::new([
            vec![Step::call(0, "call-1", "bash", &run)],
            deltas(&["Two."]),
        ]),
        shape,
        None,
        Some(tools),
        None,
        Some(interview),
    );
    let head = || {
        let head = std::process::Command::new("git")
            .args(["rev-parse", "HEAD"])
            .current_dir(&tree)
            .output();
        String::from_utf8(head.expect("git").stdout).expect("a name")
    };
    shelled(&session, "git init -q && git add -A");
    shelled(&session, &git("commit -qm one"));
    let first = head();
    keeps_copies(&session);
    let enough = dir.join("enough");
    let server = session.shell("sleep 600").expect("it runs");
    let early = format!("{}; echo mine > early.txt", waits_for(&enough));
    let early = session.shell(&early).expect("it runs");
    session.ask("two lines, please", None).expect("accepted");
    there(&runs);
    shelled(&session, "echo mine > mine.txt");
    std::fs::write(&enough, "").expect("written");
    wait_until(&session, "the early one's end", |log| {
        shell_end(log, early).is_some()
    });
    std::fs::write(&go, "").expect("written");
    rested(&session);
    let second = head();
    assert_ne!(first, second);
    session.undo(1, Some(Wants::Back)).expect("undone");
    let files = undone(&session);
    assert_eq!(files.back, ["notes.md"]);
    let theirs = ["early.txt", "mine.txt"].map(|path| log::LeftFile {
        path: path.to_owned(),
        why: Some(log::FileStays::NotTheTurns),
    });
    assert_eq!(files.left, theirs);
    session.stop_shell(server).expect("it still runs");
    assert_eq!(files.commit.as_deref(), Some(second.trim()));
    assert_eq!(head(), second);
    let notes = std::fs::read_to_string(tree.join("notes.md"));
    assert_eq!(notes.expect("the file"), "one\n");
    reads_whole(&session);
    session.end_commands();
    tidy(&[&tree, &dir]);
}

/// A call that can change a file waits until the files are copied as they were
/// before the turn. A stop reaches it there, and it never runs, not in the
/// background either. The copies go with the session, and the ones that a killed
/// session left as the next one starts.
#[test]
fn a_call_waits_for_the_copies_and_can_be_stopped() {
    for step in ["makes", "starts"] {
        let name = format!("undo-waits-{step}");
        let (tree, dir) = (scratch(&format!("{name}-tree")), scratch(&name));
        furnished(&tree);
        std::fs::create_dir_all(dir.join("undo-copies-7.git/objects")).expect("a killed one's");
        let (_, session) = told(&tree, &dir);
        assert_eq!(stores(&dir), 0);
        // A line says at once that a call waits.
        let mut state = session.shared.lock();
        state.files.as_mut().expect("copies").waits.0 = Duration::ZERO;
        drop(state);
        let copies = the_copies(&session);
        let kept = copies.lock().expect("no panic");
        session.ask(&Told::to(1, step), None).expect("accepted");
        wait_until(&session, "the call that waits", |log| {
            log.iter()
                .any(|logged| matches!(logged.event, Event::FilesAwaited { .. }))
        });
        session.cancel(1, None).expect("stopped");
        let log = wait_until(&session, "the turn's end", |log| {
            log.iter()
                .any(|logged| matches!(logged.event, Event::TurnSettled { .. }))
        });
        let [line] = lines(&log).try_into().expect("one line");
        assert_eq!(line.outcome, log::ToolOutcome::Cancelled, "{step}");
        assert_eq!(line.background, None, "{step}");
        let told = line.shown.expect("what the model is told");
        assert!(told.contains("do not retry"), "{step}: {told}");
        assert!(!files_in(&tree).contains_key("made-1.txt"), "{step}");
        drop(kept);
        rested(&session);
        reads_whole(&session);
        assert_eq!(stores(&dir), 1);
        session.end_commands();
        assert_eq!(stores(&dir), 0);
        tidy(&[&tree, &dir]);
    }
}

/// A tool of an MCP server can change a file as a command can, and nobody can tell
/// either who wrote it. So the turn says so of the file, and an undo asks first. A
/// server that stopped in the turn is gone all the same. Its line holds on, and the
/// next call to it is told.
#[test]
fn a_tool_of_a_server_counts_as_a_command() {
    let (tree, dir) = (scratch("undo-server-tree"), scratch("undo-server"));
    furnished(&tree);
    let acts = [
        deltas(&["Hello."]),
        vec![asks_a_server("call-1", "echo")],
        vec![asks_a_server("call-2", "leave")],
        deltas(&["It is noted."]),
        vec![asks_a_server("call-3", "echo")],
        deltas(&["It is gone."]),
    ];
    let session = beside_a_server((&tree, &dir), &tree.join("heard.txt"), acts);
    keeps_copies(&session);
    let before = files_in(&tree);
    let asks = |text: &str| {
        session.ask(text, None).expect("accepted");
        rested(&session);
    };
    asks("hello");
    asks("note it");
    let of_it = |logged: Logged| match logged.event {
        Event::FilesChanged { changes, .. } => Some(changes),
        _ => None,
    };
    let changes = session.events_from(0).into_iter().find_map(of_it);
    let file = |file: &log::ChangedFile| (file.path.clone(), file.by_command);
    let changes: Vec<_> = changes.expect("its files").iter().map(file).collect();
    assert_eq!(changes, [("heard.txt".to_owned(), Some(true))]);
    let first = InTheWay::ByCommand(vec!["heard.txt".to_owned()], None);
    assert_eq!(refused_undo(&session, 2), (Refusal::AsksFirst, Some(first)));
    session.undo(2, Some(Wants::Back)).expect("undone");
    assert_eq!(undone(&session).back, ["heard.txt"]);
    assert_eq!(files_in(&tree), before);
    let lines: Vec<log::Line> = session.events_from(0).iter().map(line_of).collect();
    let gone = |line: &log::Line| matches!(line.event, log::Event::McpEnded { .. });
    assert!(log::holding(&lines).iter().any(gone), "{lines:#?}");
    asks("and now?");
    let refused = |logged: &Logged| match &logged.event {
        Event::ToolCalled(line) => line.reason,
        _ => None,
    };
    let refused: Vec<_> = session.events_from(0).iter().filter_map(refused).collect();
    assert_eq!(refused, [log::ToolRefusal::ServerGone]);
    let sent = session.shared.transport.sent();
    let said = |at: usize| sent[at].messages[1..].iter().map(|said| &*said.content);
    assert_eq!(said(4).collect::<Vec<_>>(), ["hello", "Hello.", "and now?"]);
    reads_whole(&session);
    projects(&session.events_from(0), &dir);
    session.end_commands();
    tidy(&[&tree, &dir]);
}

/// A call to a server waits for the copies too. Where a stop reaches it there, the
/// server is asked nothing: what its tool does may be done elsewhere, and no undo
/// takes that back.
#[test]
fn a_call_to_a_server_waits_for_the_copies_and_can_be_stopped() {
    let (tree, dir) = (scratch("undo-asks-one-tree"), scratch("undo-asks-one"));
    furnished(&tree);
    let heard = dir.join("heard");
    let acts = [vec![asks_a_server("call-1", "echo")]];
    let session = beside_a_server((&tree, &dir), &heard, acts);
    keeps_copies(&session);
    let state = session.shared.lock();
    let copies = Arc::clone(&state.files.as_ref().expect("copies").copies);
    drop(state);
    let kept = copies.lock().expect("no panic");
    session.ask("note it", None).expect("accepted");
    wait_until(&session, "the call", |log| {
        log.iter()
            .any(|logged| matches!(logged.event, Event::Called { .. }))
    });
    std::thread::sleep(Duration::from_millis(200));
    session.cancel(1, None).expect("stopped");
    wait_until(&session, "the turn's end", |log| {
        log.iter()
            .any(|logged| matches!(logged.event, Event::TurnSettled { .. }))
    });
    drop(kept);
    rested(&session);
    session.end(None).expect("ended");
    session.until_mcp_servers_end();
    let heard = std::fs::read_to_string(&heard).expect("what it read");
    assert!(
        heard.contains("the end") && !heard.contains("tools/call"),
        "{heard}"
    );
    tidy(&[&tree, &dir]);
}

/// A turn that was stopped while it waited for the copies tells nothing of the next
/// one. That one waits until the files are looked at as they are before itself.
#[test]
fn a_turn_does_not_go_by_what_an_earlier_one_had_waited_for() {
    let (tree, dir) = (scratch("undo-own-tree"), scratch("undo-own"));
    furnished(&tree);
    let (_, session) = told(&tree, &dir);
    let mut state = session.shared.lock();
    let files = state.files.as_mut().expect("copies");
    files.waits.0 = Duration::from_millis(50);
    let copies = Arc::clone(&files.copies);
    drop(state);
    let kept = copies.lock().expect("no panic");
    let waits = |of: &'static str, over: bool| {
        move |logged: &Logged| match &logged.event {
            Event::FilesAwaited { call, wait_ms, .. } => call == of && wait_ms.is_some() == over,
            _ => false,
        }
    };
    let first = waits("call-1-1", false);
    session.ask(&Told::to(1, "makes"), None).expect("accepted");
    wait_until(&session, "the first call", |log| log.iter().any(&first));
    session.cancel(1, None).expect("stopped");
    wait_until(&session, "the turn's end", |log| {
        let ends = |logged: &Logged| matches!(logged.event, Event::TurnSettled { .. });
        log.iter().any(ends)
    });
    let second = waits("call-2-1", false);
    session.ask(&Told::to(2, "makes"), None).expect("accepted");
    wait_until(&session, "the second call", |log| log.iter().any(&second));
    // The files are looked at as they were before the first turn, and no further.
    let state = session.shared.lock();
    drop(kept);
    let kept = loop {
        std::thread::sleep(Duration::from_millis(5));
        let kept = copies.lock().expect("no panic");
        if stores(&dir) == 1 {
            break kept;
        }
    };
    drop(state);
    std::thread::sleep(Duration::from_millis(300));
    let goes_on = waits("call-2-1", true);
    assert!(!session.events_from(0).iter().any(&goes_on));
    drop(kept);
    rested(&session);
    assert!(session.events_from(0).iter().any(&goes_on));
    session.undo(2, Some(Wants::Back)).expect("undone");
    assert_eq!(undone(&session).back, ["made-2.txt"]);
    session.end_commands();
    tidy(&[&tree, &dir]);
}

/// A call that waits long for the first copy of the files says so. After a while it
/// runs all the same, and so does the next one. The files of that turn stay at an
/// undo, which says why. The ones of the next turn go back.
#[test]
fn a_call_that_waits_too_long_for_the_copies_runs_without_them() {
    let (tree, dir) = (scratch("undo-late-tree"), scratch("undo-late"));
    furnished(&tree);
    let (_, session) = told(&tree, &dir);
    let mut state = session.shared.lock();
    let files = state.files.as_mut().expect("copies");
    files.waits = (Duration::from_millis(100), Duration::from_millis(300));
    let copies = Arc::clone(&files.copies);
    drop(state);
    let kept = copies.lock().expect("no panic");
    let steps = Told::to(1, "makes changes");
    session.ask(&steps, None).expect("accepted");
    wait_until(&session, "the turn's end", |log| {
        log.iter()
            .any(|logged| matches!(logged.event, Event::TurnSettled { .. }))
    });
    drop(kept);
    rested(&session);
    let log = session.events_from(0);
    let waited: Vec<_> = log
        .iter()
        .filter_map(|logged| match &logged.event {
            Event::FilesAwaited { call, wait_ms, .. } => Some((logged.seq, &**call, *wait_ms)),
            _ => None,
        })
        .collect();
    let [(_, "call-1-1", None), (seq, "call-1-1", Some(ms))] = waited[..] else {
        panic!("one call waited: {waited:?}");
    };
    assert!((300..60_000).contains(&ms), "{ms}");
    let ran = |logged: &&Logged| matches!(logged.event, Event::ToolCalled(_));
    let ran: Vec<u64> = log.iter().filter(ran).map(|logged| logged.seq).collect();
    assert!(ran.len() == 2 && ran[0] > seq, "{ran:?}");
    let why = "The turn went on before the first copy of the project's files was made.";
    let all_stay = log::UndoneFiles {
        all_stay: Some(why.to_owned()),
        ..log::UndoneFiles::default()
    };
    let question = Some(InTheWay::NoFile(Box::new(all_stay.clone())));
    assert_eq!(refused_undo(&session, 1), (Refusal::AsksFirst, question));
    session.undo(1, Some(Wants::Back)).expect("undone");
    assert_eq!(undone(&session), all_stay);
    assert!(files_in(&tree).contains_key("made-1.txt"));
    let mut state = session.shared.lock();
    state.files.as_mut().expect("copies").waits.1 = Duration::from_secs(600);
    drop(state);
    asks(&session, 2, "makes");
    session.undo(1, Some(Wants::Back)).expect("undone");
    assert_eq!(undone(&session).back, ["made-2.txt"]);
    reads_whole(&session);
    session.end_commands();
    tidy(&[&tree, &dir]);
}

/// What the operator changes between two calls of a turn stays at an undo, though a
/// later `edit` or a later command changed the same file again, and though the turn
/// had made it. What an undo takes away of the turn's is in a folder that its line
/// names.
#[test]
fn what_the_operator_changed_between_two_calls_stays() {
    let (tree, dir) = (scratch("undo-between-tree"), scratch("undo-between"));
    furnished(&tree);
    let call = |id: &str, tool: &str, call: &serde_json::Value| {
        vec![Step::call(0, id, tool, &call.to_string())]
    };
    let command = |command: &str| serde_json::json!({ "command": command });
    let edit = serde_json::json!(
        {"file_path": "notes.md", "old_string": "mine", "new_string": "mine and more"}
    );
    let plan = serde_json::json!({"path": "plan.md", "content": "a plan\n"}).to_string();
    let waits = [Gate::new(), Gate::new()];
    let held = |n: usize| vec![Step::Hold(waits[n].clone())];
    let first = "for file in notes.md old.md; do echo two >> $file; done; echo a > made.md";
    let last = "for file in old.md plan.md log-1.txt; do echo three >> $file; done";
    let (shape, tools, interview) = fitted((&tree, &dir));
    let session = Session::open_with(
        Canned::new([
            [
                call("call-1", "bash", &command(first)),
                vec![Step::call(1, "call-0", "write", &plan)],
            ]
            .concat(),
            [held(0), call("call-2", "edit", &edit)].concat(),
            [held(1), call("call-3", "bash", &command(last))].concat(),
            deltas(&["Done."]),
        ]),
        shape,
        None,
        Some(tools),
        None,
        Some(interview),
    );
    keeps_copies(&session);
    session.ask("change them", None).expect("accepted");
    for (wait, files) in waits
        .iter()
        .zip([&["notes.md"][..], &["old.md", "plan.md"]])
    {
        assert!(wait.wait_for_a_waiter(), "a step");
        // Nobody saves a file in the moment in which a call ends. Linux gives a file the
        // time of the last tick of its clock, which can lie before that.
        std::thread::sleep(Duration::from_millis(100));
        for file in files {
            std::fs::write(tree.join(file), "mine\n").expect("written");
        }
        wait.open();
    }
    rested(&session);
    let by_command: Vec<(String, Option<bool>)> = session
        .events_from(0)
        .into_iter()
        .find_map(|logged| match logged.event {
            Event::FilesChanged { changes, .. } => Some(changes),
            _ => None,
        })
        .expect("its files")
        .into_iter()
        .map(|file| (file.path, file.by_command))
        .collect();
    let file = |path: &str, by_command| (path.to_owned(), by_command);
    assert_eq!(
        by_command,
        [
            file("log-1.txt", Some(true)),
            file("made.md", Some(true)),
            file("notes.md", None),
            file("old.md", None),
            file("plan.md", None),
        ]
    );
    let before = files_in(&tree);
    session.undo(1, Some(Wants::Back)).expect("undone");
    let files = undone(&session);
    let left = ["notes.md", "old.md", "plan.md"].map(|path| log::LeftFile {
        path: path.to_owned(),
        why: Some(log::FileStays::ChangedMeanwhile),
    });
    assert_eq!(files.left, left);
    assert_eq!(files.back, ["log-1.txt", "made.md"]);
    let (now, both) = (files_in(&tree), "mine\nthree\n".to_owned());
    assert_eq!(now["notes.md"], "mine and more\n");
    assert_eq!((&now["old.md"], &now["plan.md"]), (&both, &both));
    assert_eq!(now["log-1.txt"], log_of(1));
    let kept = files_in(Path::new(&files.kept_in.expect("a folder")));
    assert!(kept.keys().eq(&files.back));
    assert!(kept.iter().all(|(path, text)| before[path] == *text));
    reads_whole(&session);
    session.end_commands();
    tidy(&[&tree, &dir]);
}

/// How many folders of copies the recording in `dir` has.
fn stores(dir: &Path) -> usize {
    let entries = std::fs::read_dir(dir).expect("the recording").flatten();
    let names = entries.map(|entry| entry.file_name().to_string_lossy().into_owned());
    names
        .filter(|name| name.starts_with("undo-copies-"))
        .count()
}

/// Whoever asks the server to wait until the session rests is answered as soon as
/// the files have been looked at, also after a turn that changed none. No line says
/// so then, and the answer does not wait for the server's next heartbeat.
#[test]
fn a_wait_for_rest_ends_with_the_look_at_the_files_though_no_line_says_so() {
    use crate::drive::serve::{Config, Server};
    use std::io::{Read as _, Write as _};
    use std::net::{TcpListener, TcpStream};
    let (tree, dir) = (scratch("undo-rest-tree"), scratch("undo-rest"));
    furnished(&tree);
    let (_, session) = told(&tree, &dir);
    let state = session.shared.lock();
    let copies = Arc::clone(&state.files.as_ref().expect("copies").copies);
    drop(state);
    let session = Arc::new(session);
    let config = Config::default();
    let beats = config.heartbeat;
    let listener = TcpListener::bind("127.0.0.1:0").expect("loopback");
    let server = Server::start(listener, Arc::clone(&session), config, |_| String::new())
        .expect("the server starts");
    let kept = copies.lock().expect("no panic");
    session.ask(&Told::to(1, ""), None).expect("accepted");
    let lines = wait_until(&session, "the turn", settled).len();
    std::thread::scope(|scope| {
        let waits = scope.spawn(|| {
            let (begun, address) = (Instant::now(), server.addr());
            let mut asked = TcpStream::connect(address).expect("connected");
            write!(
                asked,
                "GET /wait?until=idle&timeout=60 HTTP/1.1\r\nHost: {address}\r\n\r\n"
            )
            .expect("asked");
            let mut said = String::new();
            asked.read_to_string(&mut said).expect("answered");
            (said.contains("\"idle\":true"), begun.elapsed())
        });
        std::thread::sleep(Duration::from_millis(200));
        assert!(!waits.is_finished(), "nobody has looked at the files yet");
        drop(kept);
        let (idle, took) = waits.join().expect("no panic");
        assert!(idle && took < beats / 2, "{took:?}");
    });
    assert_eq!(session.events_from(0).len(), lines, "no line came");
    drop(server);
    session.end_commands();
    tidy(&[&tree, &dir]);
}

/// The copies that `session` keeps.
fn the_copies(session: &Session<Told>) -> Arc<Mutex<Copies>> {
    let state = session.shared.lock();
    Arc::clone(&state.files.as_ref().expect("copies").copies)
}

/// `session` was asked as turn `turn`, which made a file and is over. Nobody has looked
/// at the files since, and nobody does before what this gives is dropped.
fn over<'a>(
    (model, session): (&Told, &Session<Told>),
    copies: &'a Mutex<Copies>,
    turn: usize,
) -> MutexGuard<'a, Copies> {
    let waits = Gate::new();
    *model.waits.lock().expect("no panic") = waits.clone();
    session
        .ask(&Told::to(turn, "makes listens"), None)
        .expect("accepted");
    assert!(waits.wait_for_a_waiter(), "a step");
    let kept = copies.lock().expect("no panic");
    waits.open();
    let give_up = Instant::now() + Duration::from_secs(60);
    while !session.shared.lock().idle() {
        assert!(Instant::now() < give_up, "it never ended");
        std::thread::sleep(Duration::from_millis(10));
    }
    kept
}

/// A session that ends as soon as its turn does still says which files that turn
/// changed: the end waits until they are compared (#1261).
#[test]
fn a_session_that_ends_says_first_which_files_its_last_turn_changed() {
    let (tree, dir) = (scratch("undo-end-tree"), scratch("undo-end"));
    furnished(&tree);
    let (model, session) = told(&tree, &dir);
    let copies = the_copies(&session);
    let kept = over((&model, &session), &copies, 1);
    std::thread::scope(|scope| {
        let ends = scope.spawn(|| session.end(None));
        std::thread::sleep(Duration::from_millis(200));
        assert!(!ends.is_finished(), "nobody has looked at the files yet");
        drop(kept);
        ends.join().expect("no panic").expect("ended");
    });
    let log = session.events_from(0);
    let named = log.iter().position(|logged| {
        matches!(&logged.event, Event::FilesChanged { turn: 1, changes, .. } if changes.len() == 1)
    });
    let ends = |logged: &Logged| {
        matches!(
            logged.event,
            Event::Settled {
                to: Settlement::Ended,
                ..
            }
        )
    };
    assert!(named < log.iter().position(ends) && named.is_some());
    reads_whole(&session);
    session.end_commands();
    tidy(&[&tree, &dir]);
}

/// The end waits for no copy of the files that no line comes of. A first one takes long
/// in a large project. A turn that ran no call changed nothing until then, and neither
/// did a call that was stopped while it waited for that copy.
#[test]
fn an_end_does_not_wait_for_a_copy_that_no_line_comes_of() {
    for steps in ["", "makes"] {
        let name = format!("undo-first-{steps}");
        let (tree, dir) = (scratch(&format!("{name}-tree")), scratch(&name));
        furnished(&tree);
        let (_, session) = told(&tree, &dir);
        let most = Duration::from_secs(20);
        let mut state = session.shared.lock();
        let files = state.files.as_mut().expect("copies");
        files.at_the_end = most;
        // A line says at once that a call waits.
        files.waits.0 = Duration::ZERO;
        drop(state);
        let copies = the_copies(&session);
        let kept = copies.lock().expect("no panic");
        session.ask(&Told::to(1, steps), None).expect("accepted");
        if !steps.is_empty() {
            wait_until(&session, "the call that waits", |log| {
                log.iter()
                    .any(|logged| matches!(logged.event, Event::FilesAwaited { .. }))
            });
            session.cancel(1, None).expect("stopped");
        }
        wait_until(&session, "the turn", settled);
        let begun = Instant::now();
        session.end(None).expect("ended");
        assert!(begun.elapsed() < most / 2, "{steps}: {:?}", begun.elapsed());
        drop(kept);
        session.end_commands();
        tidy(&[&tree, &dir]);
    }
}

/// An undo waits until the files are copied as the turn left them, however soon it
/// comes, and so does whoever waits for the session to rest. And where the session
/// ends first, no line comes after its end.
#[test]
fn an_undo_waits_until_the_files_of_the_turn_are_copied() {
    let (tree, dir) = (scratch("undo-soon-tree"), scratch("undo-soon"));
    furnished(&tree);
    let (model, session) = told(&tree, &dir);
    let copies = the_copies(&session);
    let kept = over((&model, &session), &copies, 1);
    let rests = || match session.status() {
        Value::Object(status) => status.get("idle") == Some(&Value::Boolean(true)),
        _ => false,
    };
    assert!(!rests());
    std::thread::scope(|scope| {
        let undo = scope.spawn(|| session.undo(1, Some(Wants::Back)));
        std::thread::sleep(Duration::from_millis(200));
        assert!(!undo.is_finished());
        drop(kept);
        undo.join().expect("no panic").expect("undone");
    });
    assert_eq!(undone(&session).back, ["made-1.txt"]);
    assert!(rests());
    let kept = over((&model, &session), &copies, 2);
    assert!(!rests());
    // The end waits for the files too, and here that takes too long.
    let most = Duration::from_millis(100);
    let mut state = session.shared.lock();
    state.files.as_mut().expect("copies").at_the_end = most;
    drop(state);
    let begun = Instant::now();
    session.end(None).expect("ended");
    assert!(begun.elapsed() >= most);
    assert!(rests(), "nothing comes after the end");
    drop(kept);
    rested(&session);
    let last = session.events_from(0).pop().expect("a line");
    let ended = matches!(
        last.event,
        Event::Settled {
            to: Settlement::Ended,
            ..
        }
    );
    assert!(ended, "{last:?}");
    session.end_commands();
    tidy(&[&tree, &dir]);
}

/// A rebuild that waits for the operator goes with the turn that it was made after,
/// so that their next message is taken.
#[test]
fn a_rebuild_that_is_held_goes_with_the_turn() {
    let acts = ["1. KEEP\n2. KEEP\n", "nothing to say", "Yes."];
    let session = three_decisions_then(
        |meditations| {
            meditations.audit = true;
            meditations.reconcile_gate = crate::meditation::policy::ReconcileGate::Refuse;
        },
        acts.map(|text| deltas(&[text])).to_vec(),
    );
    let flagged = live_entries(&session)[0].0.clone();
    session.flag_entry(&flagged, "still so?").expect("a flag");
    session.declare_meditation(None).expect("admitted");
    wait_until(&session, "the hold", |log| {
        log.iter()
            .any(|logged| matches!(logged.event, Event::MeditationHeld { .. }))
    });
    let held = Err(Rejected::Refused(Refusal::MeditationHeld));
    assert_eq!(session.ask("go on", None), held);
    session.undo(1, Some(Wants::Back)).expect("undone");
    session.ask("go on", None).expect("accepted");
    rested(&session);
    assert_eq!(session.trunk().len(), 3);
    reads_whole(&session);
}

/// A pin whose text the model had noted in the turn is the operator's own, and
/// stays: the note is there still, as theirs.
#[test]
fn a_pin_of_what_the_model_had_noted_stays() {
    let mut person = Person::new("pinned");
    assert!(person.does(&Does::Asks(Told::to(1, "reads"), None)));
    assert!(person.does(&Does::Asks(Told::to(2, "reads"), None)));
    assert!(person.does(&Does::Rebuilds));
    let live = |person: &Person| -> Vec<(String, bool)> {
        let state = person.session.shared.lock();
        let object = &state.interview.as_ref().expect("working memory").object;
        let pinned = |entry| crate::meditation::pins::is_pin(object, entry);
        object
            .live()
            .map(|entry| (entry.content.clone(), pinned(entry)))
            .collect()
    };
    let row = live(&person).swap_remove(0).0;
    assert!(person.does(&Does::Pins(row.clone())));
    assert_eq!(live(&person), [(row.clone(), true)], "the same note");
    assert!(person.does(&Does::Undoes));
    assert_eq!(live(&person), [(row.clone(), true)]);
    let left = left_by(&person.session, person.dir());
    let memory = left.object.expect("working memory");
    let theirs: Vec<&str> = memory.live().map(|entry| entry.content.as_str()).collect();
    assert_eq!(theirs, [row.as_str()]);
    // The model is told of it, and a rebuild carries it.
    assert!(person.does(&Does::Rebuilds));
    assert!(person.does(&Does::Asks(Told::to(3, ""), None)));
    let sent = person.sent();
    let mut whole = sent.last().expect("a request").messages.iter();
    let found = row.lines().next().expect("what was found");
    assert!(
        whole.any(|message| message.content.contains(found)),
        "{sent:#?}"
    );
    reads_whole(&person.session);
    projects(&person.session.events_from(0), person.dir());
}

/// A pin that they made in a tangent which goes with the turn stays, and is in none:
/// the next tangent may have the same id.
#[test]
fn a_pin_that_was_made_in_a_tangent_that_goes_is_in_none() {
    let mut person = Person::new("aside");
    let opens = Does::Opens("t/1".to_owned());
    for does in [
        Does::Asks(Told::to(1, ""), None),
        Does::Asks(Told::to(2, ""), None),
    ] {
        assert!(person.does(&does));
    }
    for does in [&opens, &Does::Pins("Use pnpm.".to_owned()), &Does::Closes] {
        assert!(person.does(does));
    }
    let within = |person: &Person| -> Vec<Option<String>> {
        let state = person.session.shared.lock();
        let object = &state.interview.as_ref().expect("working memory").object;
        let made = object.live().flat_map(|entry| &entry.provenances);
        made.map(|made| made.tangent.clone()).collect()
    };
    assert_eq!(within(&person), [Some("t/1".to_owned())]);
    assert!(person.does(&Does::Undoes));
    assert_eq!(within(&person), [None]);
    assert!(person.does(&opens) && person.does(&Does::Closes));
    reads_whole(&person.session);
}

/// A program that the turn left running is stopped with it, the undo names it, and the
/// model is not told of its end. What it wrote while no call ran stays, and is named,
/// since the operator could have written it. The programs that an earlier turn started run on; and where
/// one ended in the turn that was taken back, the next message tells of that, once.
#[test]
fn a_program_goes_with_the_turn_that_started_it() {
    let (tree, dir) = (scratch("undo-programs-tree"), scratch("undo-programs"));
    furnished(&tree);
    let starts = |id: &str, command: &str| {
        let call = serde_json::json!({"command": command, "is_background": true}).to_string();
        vec![Step::call(0, id, "bash", &call)]
    };
    let (shape, mut tools, interview) = fitted((&tree, &dir));
    tools.background = true;
    let server = serde_json::json!({"command": "sleep 601", "is_background": true}).to_string();
    let late = format!("{}; echo over", waits_for(Path::new("go")));
    // It writes once the call that started it is over.
    let over = dir.join("over");
    let second = format!("{}; echo $$ > pid; sleep 600", waits_for(&over));
    let wrote = Gate::new();
    let session = Session::open_with(
        Canned::new([
            [
                starts("call-1", &late),
                vec![Step::call(1, "call-0", "bash", &server)],
            ]
            .concat(),
            deltas(&["It runs."]),
            starts("call-2", &second),
            [vec![Step::Hold(wrote.clone())], deltas(&["That one too."])].concat(),
            deltas(&["It is over."]),
            deltas(&["found = it is over\nsee = none\nthen = none\n"]),
            deltas(&["And now?"]),
        ]),
        shape,
        None,
        Some(tools),
        None,
        Some(interview),
    );
    keeps_copies(&session);
    let asks = |text: &str| {
        session.ask(text, None).expect("accepted");
        rested(&session);
    };
    asks("start it");
    session.ask("and the other", None).expect("accepted");
    assert!(wrote.wait_for_a_waiter(), "a step");
    std::thread::sleep(Duration::from_millis(100));
    std::fs::write(&over, "").expect("written");
    there(&tree.join("pid"));
    wrote.open();
    rested(&session);
    let ends = |log: &[Logged]| {
        let ended = |logged: &&Logged| matches!(logged.event, Event::BackgroundEnded { .. });
        log.iter().filter(ended).count()
    };
    std::fs::write(tree.join("go"), "").expect("written");
    wait_until(&session, "the first one's end", |log| ends(log) == 1);
    // Told with the message of a turn that is taken back too, and so is the rebuild
    // after it, which lists what still runs.
    let before = beside(&session);
    asks("what is new?");
    let told = |sent: &RequestShape| {
        let last = sent.messages.last().expect("a message");
        last.notes
            .iter()
            .filter(|note| note.contains("over"))
            .count()
    };
    assert_eq!(told(&session.shared.transport.sent()[4]), 1);
    session.declare_meditation(None).expect("admitted");
    rested(&session);
    let rebuilt = session.trunk();
    assert!(rebuilt[1].content.contains("sleep 601"), "{rebuilt:#?}");
    session.undo(3, None).expect("undone");
    assert_eq!(beside(&session), before);
    session.undo(2, None).expect("undone");
    let log = session.events_from(0);
    let stopped = |logged: &Logged| match &logged.event {
        Event::TurnUndone { stopped, .. } => Some(stopped.clone()),
        _ => None,
    };
    let stopped: Vec<Vec<String>> = log.iter().filter_map(stopped).collect();
    assert_eq!(stopped, [Vec::new(), vec![second]]);
    let at = |event: fn(&Event) -> bool| log.iter().rposition(|logged| event(&logged.event));
    let stopped = at(|event| matches!(event, Event::BackgroundEnded { .. })).expect("its end");
    assert!(stopped < at(|event| matches!(event, Event::TurnUndone { .. })).expect("the undo"));
    assert_eq!(ends(&log), 2);
    let why = Some(log::FileStays::NotTheTurns);
    let path = "pid".to_owned();
    assert_eq!(undone(&session).left, [log::LeftFile { path, why }]);
    let state = session.shared.lock();
    let runs = state
        .jobs
        .values()
        .filter(|job| job.status == crate::drive::background::Status::Running);
    let runs: Vec<&str> = runs.map(|job| job.command.as_str()).collect();
    assert_eq!(runs, ["sleep 601"]);
    drop(state);
    holds_what_its_log_says(&session);
    asks("go on");
    let sent = session.shared.transport.sent();
    assert_eq!(told(&sent[6]), 1, "{:#?}", sent[6].messages.last());
    assert_eq!(sent[6].messages.len(), 7, "one turn, and this");
    reads_whole(&session);
    session.end_commands();
    tidy(&[&tree, &dir]);
}

/// What the operator had said in the turn that they took back last was in the box
/// when the session stopped. So it comes back with the session that goes on, with
/// what they said while the turn ran, unless they said something since.
#[test]
fn the_words_that_were_taken_back_last_come_back_with_the_session() {
    let mut person = Person::new("words");
    let said = |n: usize| format!("and this, {n}");
    assert!(person.does(&Does::Asks(Told::to(1, ""), None)));
    assert!(person.does(&Does::Asks(Told::to(2, "listens"), Some(said(2)))));
    assert!(person.does(&Does::Asks(Told::to(3, "listens"), Some(said(3)))));
    let back = |person: &Person| -> Vec<String> {
        let left = left_by(&person.session, person.dir());
        left.returned.into_iter().map(|back| back.text).collect()
    };
    assert_eq!(back(&person), Vec::<String>::new());
    assert!(person.does(&Does::Undoes));
    assert_eq!(back(&person), [Told::to(3, "listens"), said(3)]);
    assert!(person.does(&Does::Undoes));
    assert_eq!(back(&person), [Told::to(2, "listens"), said(2)]);
    assert!(person.does(&Does::Asks(Told::to(4, "reads"), None)));
    assert_eq!(back(&person), Vec::<String>::new());
    let left = left_by(&person.session, person.dir());
    let said: Vec<&str> = left.beside.said.iter().map(|(_, text)| &**text).collect();
    assert_eq!(said, [Told::to(1, ""), Told::to(4, "reads")]);
    assert_eq!(left.turns, 2);
}

/// A turn that ran a call says which files it changed, whoever wrote them, and
/// keeps the changed lines beside the log. It names so many, and counts the rest.
/// One that ran none says nothing. An undo names them as well.
#[test]
fn a_turn_says_which_files_it_changed() {
    let (tree, dir) = (scratch("undo-files-tree"), scratch("undo-files"));
    furnished(&tree);
    let many = "for n in $(seq 1000 1204); do echo $n > new-$n.txt; done; rm old.md";
    let command = |command: &str| {
        let call = serde_json::json!({ "command": command }).to_string();
        vec![Step::call(0, "call-1", "bash", &call)]
    };
    let (shape, tools, interview) = fitted((&tree, &dir));
    let session = Session::open_with(
        Canned::new([
            deltas(&["Nothing yet."]),
            command("printf 'two\\n' >> notes.md; touch empty; printf 'a\\0' > picture"),
            deltas(&["Two lines."]),
            command(many),
            deltas(&["All of them."]),
            command("cat notes.md"),
            deltas(&["Two."]),
        ]),
        shape,
        None,
        Some(tools),
        None,
        Some(interview),
    );
    keeps_copies(&session);
    for text in ["hello", "another line", "and many", "how many lines?"] {
        session.ask(text, None).expect("accepted");
        rested(&session);
    }
    let said: Vec<_> = session
        .events_from(0)
        .iter()
        .filter_map(|logged| match &logged.event {
            Event::FilesChanged {
                turn,
                changes,
                more,
                lines_sha256,
            } => Some((*turn, changes.clone(), *more, lines_sha256.clone())),
            _ => None,
        })
        .collect();
    let turns: Vec<u32> = said.iter().map(|(turn, ..)| *turn).collect();
    assert_eq!(turns, [2, 3, 4], "the first ran no call");
    let new = Some(log::FileChange::New);
    let file = |path: &str, change, lines: Option<(u64, u64)>| log::ChangedFile {
        path: path.to_owned(),
        change,
        added: lines.map(|(added, _)| added),
        removed: lines.map(|(_, removed)| removed),
        by_command: Some(true),
    };
    let few = [
        file("empty", new, Some((0, 0))),
        file("notes.md", None, Some((1, 0))),
        file("picture", new, None),
    ];
    assert_eq!((said[0].1.as_slice(), said[0].2), (&few[..], None));
    let kept = dir
        .join("files")
        .join(said[0].3.as_ref().expect("the lines"));
    let lines: BTreeMap<String, String> =
        serde_json::from_str(&std::fs::read_to_string(kept).expect("kept")).expect("JSON");
    let notes = BTreeMap::from([(
        "notes.md".to_owned(),
        "@@ -1 +1,2 @@\n one\n+two\n".to_owned(),
    )]);
    assert_eq!(lines, notes);
    assert_eq!((said[1].1.len(), said[1].2), (200, Some(6)));
    assert_eq!(said[2].1, [], "it changed none");
    assert_eq!(said[2].3, None);
    session.undo(4, Some(Wants::Back)).expect("undone");
    assert_eq!(undone(&session), log::UndoneFiles::default());
    session.undo(3, Some(Wants::Back)).expect("undone");
    let files = undone(&session);
    assert_eq!((files.back.len(), files.back_more), (200, Some(6)));
    assert!(files.left.is_empty());
    assert_eq!(files_in(&tree).len(), LOGS + 4);
    reads_whole(&session);
    session.end_commands();
    // All that the undo took away is there still, and the copies are not.
    let kept = files_in(Path::new(&files.kept_in.expect("a folder")));
    assert_eq!((kept.len(), stores(&dir)), (205, 0));
    tidy(&[&tree, &dir]);
}

/// A file that git ignores does not go back. A turn whose `write` or `edit` changed
/// it names it, and so does the undo. A call that failed changed nothing.
#[test]
fn a_file_that_git_ignores_is_named_where_a_call_wrote_it() {
    let (tree, dir) = (scratch("undo-ignored-tree"), scratch("undo-ignored"));
    furnished(&tree);
    for (name, text) in [(".gitignore", "*.env\n"), (".env", "PORT=1\n")] {
        std::fs::write(tree.join(name), text).expect("written");
    }
    let init = std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(&tree)
        .status();
    assert!(init.expect("git").success());
    let calls = [
        (
            "edit",
            serde_json::json!({"file_path": "./.env", "old_string": "1", "new_string": "2"}),
        ),
        (
            "edit",
            serde_json::json!({"file_path": "notes.md", "old_string": "no such text", "new_string": ""}),
        ),
        (
            "write",
            serde_json::json!({"path": tree.join("of/a.env"), "content": "PORT=3\n"}),
        ),
        (
            "bash",
            serde_json::json!({"command": "echo PORT=4 > its.env"}),
        ),
    ];
    let calls = (0..)
        .zip(&calls)
        .map(|(n, (tool, call))| Step::call(n, &format!("call-{n}"), tool, &call.to_string()));
    let (shape, tools, interview) = fitted((&tree, &dir));
    let session = Session::open_with(
        Canned::new([calls.collect(), deltas(&["Done."])]),
        shape,
        None,
        Some(tools),
        None,
        Some(interview),
    );
    keeps_copies(&session);
    session.ask("another port", None).expect("accepted");
    rested(&session);
    let named = session
        .events_from(0)
        .into_iter()
        .find_map(|logged| match logged.event {
            Event::FilesChanged { changes, .. } => Some(changes),
            _ => None,
        });
    let files = [".env", "of/a.env"].map(str::to_owned);
    let bare = files.clone().map(|path| log::ChangedFile {
        path,
        change: None,
        added: None,
        removed: None,
        by_command: None,
    });
    assert_eq!(named.expect("its files"), bare);
    // None of them can go back, so it asks whether the conversation is to go alone.
    let left = files.map(|path| log::LeftFile {
        path,
        why: Some(log::FileStays::Ignored),
    });
    let all_stay = log::UndoneFiles {
        left: left.to_vec(),
        ..log::UndoneFiles::default()
    };
    let question = Some(InTheWay::NoFile(Box::new(all_stay.clone())));
    assert_eq!(refused_undo(&session, 1), (Refusal::AsksFirst, question));
    session.undo(1, Some(Wants::Leave)).expect("undone");
    assert_eq!(undone(&session), all_stay);
    reads_whole(&session);
    session.end_commands();
    tidy(&[&tree, &dir]);
}

/// Where the files have no copies, none can go back, and an undo says so first. It
/// names the ones that an `edit` or a `write` wrote. Then the conversation goes back
/// alone, and the line says that the files stay. A turn that can have changed nothing
/// goes back with no question.
#[test]
fn an_undo_without_copies_leaves_the_files_and_says_so() {
    let (tree, dir) = (scratch("undo-bare-tree"), scratch("undo-bare"));
    furnished(&tree);
    let call = |n: u64, tool: &str, call: &serde_json::Value| {
        Step::call(n, &format!("call-{n}"), tool, &call.to_string())
    };
    let plan = serde_json::json!({"path": "plan.md", "content": "a plan\n"});
    let fails = serde_json::json!(
        {"file_path": "notes.md", "old_string": "no such text", "new_string": ""}
    );
    let acts = [
        vec![call(0, "write", &plan)],
        deltas(&["It is planned."]),
        vec![call(2, "bash", &serde_json::json!({"command": "ls"}))],
        deltas(&["Some files."]),
        vec![asks_a_server("call-3", "echo")],
        deltas(&["It says so."]),
        vec![
            call(4, "read", &serde_json::json!({"path": "notes.md"})),
            call(5, "edit", &fails),
        ],
        deltas(&["One line."]),
    ];
    let session = beside_a_server((&tree, &dir), &dir.join("heard"), acts);
    for text in ["plan it", "what is there?", "ask it", "edit it"] {
        session.ask(text, None).expect("accepted");
        rested(&session);
    }
    session.undo(4, None).expect("undone");
    let none = log::UndoneFiles::default();
    assert_eq!(undone(&session), none, "its edit failed");
    let why = "This session keeps no copies of the project's files.";
    let plan = log::LeftFile {
        path: "plan.md".to_owned(),
        why: None,
    };
    for (turn, left) in [(3, Vec::new()), (2, Vec::new()), (1, vec![plan])] {
        let all_stay = log::UndoneFiles {
            left,
            all_stay: Some(why.to_owned()),
            ..log::UndoneFiles::default()
        };
        let question = Some(InTheWay::NoFile(Box::new(all_stay.clone())));
        assert_eq!(refused_undo(&session, turn), (Refusal::AsksFirst, question));
        session.undo(turn, Some(Wants::Leave)).expect("undone");
        assert_eq!(undone(&session), all_stay);
    }
    assert!(files_in(&tree).contains_key("plan.md"));
    assert_eq!(session.trunk().len(), 1);
    reads_whole(&session);
    session.end_commands();
    tidy(&[&tree, &dir]);
}

/// An undo asks first where a file would go back that the operator may have saved
/// while a command ran, also where a `write` of the turn had written it, and however
/// soon it comes after the turn. Nothing has changed by that, and nothing is stopped. Then all of it goes back, or the named files stay and
/// the others go back.
#[test]
fn an_undo_asks_first_where_a_command_changed_files() {
    let (tree, dir) = (scratch("undo-asks-tree"), scratch("undo-asks"));
    furnished(&tree);
    let turn = |n: u64| {
        let call = |at: u64, tool: &str, call: &serde_json::Value| {
            Step::call(at, &format!("call-{n}-{at}"), tool, &call.to_string())
        };
        let plan = serde_json::json!({"path": "plan.md", "content": "a plan\n"});
        let list = serde_json::json!({"path": "list.md", "content": "a list\n"});
        // Whoever saves a file while a command runs does it as the command would.
        let runs = "echo two >> notes.md; echo a > made.txt; echo more >> plan.md";
        let runs = serde_json::json!({ "command": runs });
        let stays = serde_json::json!({"command": "sleep 600", "is_background": true});
        vec![
            call(0, "write", &plan),
            call(1, "write", &list),
            call(2, "bash", &runs),
            call(3, "bash", &stays),
        ]
    };
    let (shape, mut tools, interview) = fitted((&tree, &dir));
    tools.background = true;
    let waits = [Gate::new(), Gate::new()];
    let done = |n: usize| [vec![Step::Hold(waits[n].clone())], deltas(&["Done."])].concat();
    let session = Session::open_with(
        Canned::new([turn(1), done(0), turn(2), done(1)]),
        shape,
        None,
        Some(tools),
        None,
        Some(interview),
    );
    keeps_copies(&session);
    let state = session.shared.lock();
    let copies = Arc::clone(&state.files.as_ref().expect("copies").copies);
    drop(state);
    let before = files_in(&tree);
    let still_runs = || {
        let state = session.shared.lock();
        let mut jobs = state.jobs.values();
        jobs.any(|job| job.status == crate::drive::background::Status::Running)
    };
    let answers = [
        (
            Wants::Leave,
            &["list.md"][..],
            &["made.txt", "notes.md", "plan.md"][..],
        ),
        (
            Wants::Back,
            &["list.md", "made.txt", "notes.md", "plan.md"],
            &[],
        ),
    ];
    for (wait, (wants, back, left)) in waits.iter().zip(answers) {
        furnished(&tree);
        session.ask("do it", None).expect("accepted");
        assert!(wait.wait_for_a_waiter(), "a step");
        // Nobody has looked at the files yet as the turn leaves them.
        let kept = copies.lock().expect("no panic");
        wait.open();
        let give_up = Instant::now() + Duration::from_secs(60);
        while !session.shared.lock().idle() {
            assert!(Instant::now() < give_up, "it never ended");
            std::thread::sleep(Duration::from_millis(10));
        }
        let after = files_in(&tree);
        let asked = std::thread::scope(|scope| {
            let undo = scope.spawn(|| refused_undo(&session, 1));
            std::thread::sleep(Duration::from_millis(100));
            assert!(!undo.is_finished());
            drop(kept);
            undo.join().expect("no panic")
        });
        let named = ["made.txt", "notes.md", "plan.md"];
        let named = named.map(str::to_owned).to_vec();
        let asks = InTheWay::ByCommand(named, None);
        assert_eq!(asked, (Refusal::AsksFirst, Some(asks)));
        assert_eq!((files_in(&tree), last_turn(&session)), (after, Some(1)));
        assert!(still_runs(), "it stops nothing yet");
        session.undo(1, Some(wants)).expect("undone");
        assert!(!still_runs());
        let files = undone(&session);
        assert_eq!(files.back, back);
        let left: Vec<log::LeftFile> = (left.iter())
            .map(|path| log::LeftFile {
                path: (*path).to_owned(),
                why: Some(log::FileStays::AsAsked),
            })
            .collect();
        assert_eq!(files.left, left);
    }
    assert_eq!(files_in(&tree), before);
    reads_whole(&session);
    session.end_commands();
    tidy(&[&tree, &dir]);
}

/// After an undo the model and the level of effort are the ones in force now, and
/// the log says them again where the lines that hold say others. The time since the
/// turn that was taken back is no idle gap, so the next message goes without one.
#[test]
fn an_undo_keeps_the_model_and_the_effort_and_ends_the_gap() {
    let (tree, dir) = (scratch("undo-settings-tree"), scratch("undo-settings"));
    furnished(&tree);
    let (model, session) = told(&tree, &dir);
    asks(&session, 1, "");
    session.change_effort(Some("low")).expect("changed");
    asks(&session, 2, "");
    let reported = || Ok(Some((90_000, "reported")));
    session.change_model("another", reported).expect("changed");
    session.change_effort(Some("high")).expect("changed");
    let settled =
        session.events_from(0).iter().rev().find_map(|logged| {
            matches!(logged.event, Event::TurnSettled { .. }).then_some(logged.seq)
        });
    session.undo(2, Some(Wants::Back)).expect("undone");
    let log = session.events_from(0);
    let [.., model_again, effort_again] = log.as_slice() else {
        panic!("two lines");
    };
    let expected = Event::ModelChanged {
        from: "a-model".to_owned(),
        to: "another".to_owned(),
        window: 90_000,
        window_by: "reported",
    };
    assert_eq!(model_again.event, expected);
    let expected = Event::EffortChanged {
        from: Some("low".to_owned()),
        to: Some("high".to_owned()),
        refused: None,
    };
    assert_eq!(effort_again.event, expected);
    let gap = IdleGap {
        opened_by: settled.expect("a turn"),
        notice: 1,
        read: 2,
        compose: 3,
        away: 0,
        blocked: 0,
        ended_by: GapEnd::Ask,
    };
    session.ask(&Told::to(3, ""), Some(gap)).expect("accepted");
    rested(&session);
    let gaps = |logged: &&Logged| matches!(logged.event, Event::IdleGap(_));
    assert_eq!(session.events_from(0).iter().filter(gaps).count(), 0);
    let last = || {
        let sent = model.sent.lock().expect("no panic");
        let last = sent.last().expect("a request");
        (last.model.clone(), last.effort().map(str::to_owned))
    };
    assert_eq!(last(), ("another".to_owned(), Some("high".to_owned())));
    // The server refuses the level in a turn that is taken back: it still does.
    asks(&session, 4, "levels");
    session.undo(3, Some(Wants::Back)).expect("undone");
    let expected = Event::EffortChanged {
        from: Some("high".to_owned()),
        to: None,
        refused: None,
    };
    assert_eq!(
        session.events_from(0).pop().map(|logged| logged.event),
        Some(expected)
    );
    asks(&session, 5, "");
    assert_eq!(last(), ("another".to_owned(), None));
    // A window that was read again after the turn is a change too.
    let reported = || Ok(Some((70_000, "reported")));
    session.change_model("another", reported).expect("changed");
    session.undo(3, Some(Wants::Back)).expect("undone");
    let expected = Event::ModelChanged {
        from: "another".to_owned(),
        to: "another".to_owned(),
        window: 70_000,
        window_by: "reported",
    };
    assert_eq!(
        session.events_from(0).pop().map(|logged| logged.event),
        Some(expected)
    );
    reads_whole(&session);
    session.end_commands();
    tidy(&[&tree, &dir]);
}

/// A session that is carried from this one's last rebuild starts from the last one
/// that holds, and from none of a turn that was taken back.
#[test]
fn a_rebuild_that_was_taken_back_is_not_carried() {
    let mut person = Person::new("carried");
    assert!(person.does(&Does::Asks(Told::to(1, "reads"), None)));
    assert!(person.does(&Does::Pins("The port is 5182.".to_owned())));
    assert!(person.does(&Does::Rebuilds));
    assert!(person.does(&Does::Asks(Told::to(2, "reads"), None)));
    assert!(person.does(&Does::Rebuilds));
    let carried = |person: &Person| {
        let path = person.dir().join("session.log");
        let text = super::going_on::text_of(&person.session.events_from(0));
        std::fs::write(&path, text).expect("the log");
        let carry = crate::drive::carry::read(&path, &[]);
        carry.map(|carry| carry.from.meditation_seq)
    };
    let last = carried(&person).expect("the second one");
    assert!(person.does(&Does::Undoes));
    let first = carried(&person).expect("the first one");
    assert!(first < last, "{first} and {last}");
    assert!(person.does(&Does::Undoes));
    let none = carried(&person).expect_err("there is none");
    assert!(none.contains("holds no meditation"), "{none}");
}
