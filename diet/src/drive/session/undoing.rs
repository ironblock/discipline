//! The last turn, taken back ([`Session::undo`], #1180).
//!
//! The session goes on as if the turn had never been: the next request is, byte
//! for byte, the one that it would have sent then. No copy of the session is kept
//! for that. Its own log says what it needs:
//!
//! * **The conversation, working memory and an open tangent** are read off the
//!   lines before the turn's ask, by the code that reads another session's log for
//!   `--resume` ([`resume::before`]).
//! * **What no line says**, or says in other words, is a few small values, kept as
//!   each turn begins ([`Mark`]).
//! * **The files** have copies of their own ([`super::super::undo`]), which a
//!   thread takes as each turn begins and ends ([`Files`]).
//!
//! The lines of the turn, and the ones since, leave [`State::log`], so that nothing
//! in the session reads them again. The log that is written and served has them
//! all ([`State::lines_from`]). A `turn.undone` line says which ones hold no more.
//!
//! **What does not go back**, since it is not the turn's:
//!
//! * What the operator did with their own hand since: a pin, a fact that they
//!   kept, an edit, a flag, an output of an earlier turn that they cleared, and
//!   a command that they ran. The line names each ([`staying`]).
//! * The model and the level of effort, as they are now. Where the lines that
//!   hold say another, the session says them again, in a line of its own.
//! * Their yes to everything until the session ends.
//!
//! A phase goes back with the turn, and so does a tangent that was closed since:
//! both say where the conversation stood. A call that the turn left running in the
//! background is stopped. The model would not know of it, and it could write the
//! files again. A program that a command left running by itself, as with `&`, is
//! not: the session does not know of it.
//!
//! **What the operator has to know before** is asked first ([`InTheWay`]), by the
//! session and not by the surface: only the session has seen the files as the turn
//! left them, and it can be some seconds until it has.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant, SystemTime};

use super::super::call_changes::{Keys, Stat};
use super::super::mcp_servers::is_a_servers;
use super::super::resume::{self, Before};
use super::super::shown::ShownRoots;
use super::super::undo::{self, Change, Copies, NoState, Span, Stays, Turn, Wrote};
use super::super::{attach, background, shell, standard, tool_loop};
use super::{CommandKind, Event, Logged, Refusal, Rejected, Session, Shared, State, line_of};
use crate::client::shape::{Message, RequestShape};
use crate::client::stream::{Cancel, Streaming};
use crate::formats::log;
use crate::object::OPERATOR;

/// The most files that a line names of what a turn did, or an undo.
const NAMED: usize = 200;

/// How long an undo waits for the calls to end that the turn left running.
const STOPS_WITHIN: Duration = Duration::from_secs(5);

/// How long a call waits for the first copy of the project's files before a line
/// says so, and how long before it runs all the same.
const WAITS: (Duration, Duration) = (Duration::from_secs(1), Duration::from_secs(20));

/// How long the end of a session waits until the files are compared after its last
/// turn. The app gives a whole end ten seconds.
const AT_THE_END: Duration = Duration::from_secs(4);

/// Declares [`Mark`], and how it is taken and given back.
macro_rules! mark {
    ($($(#[$why:meta])* $field:ident: $holds:ty,)*) => {
        /// What stood beside the conversation as a turn began, which no line of
        /// the log says.
        #[derive(Debug, Clone)]
        pub(super) struct Mark {
            $($(#[$why])* $field: $holds,)*
            /// How many items the archive held, which only grows.
            archived: usize,
            /// What the next request was sized from at the open tangent's
            /// beginning.
            tangent_sizing: Option<super::Measured>,
            /// How much of the conversation the server's cache was written with
            /// last, where that is how it begins.
            cached: Option<usize>,
            /// What each command in the background had printed when a refill
            /// last listed it.
            listed: Vec<(String, Option<u64>)>,
            /// The model that was asked, its context window and the level of
            /// effort.
            asked: (String, Option<u64>, Option<String>),
        }

        impl Mark {
            pub(super) fn of(state: &State, template: &RequestShape) -> Self {
                Self {
                    $($field: state.$field.clone(),)*
                    archived: state.archive.len(),
                    tangent_sizing: state.tangent.as_ref().map(|(_, _, sizing)| *sizing),
                    cached: state
                        .cache_written
                        .as_ref()
                        .filter(|written| state.trunk.starts_with(written))
                        .map(Vec::len),
                    listed: state
                        .jobs
                        .iter()
                        .map(|(id, job)| (id.clone(), job.listed))
                        .collect(),
                    asked: asked(template),
                }
            }

            /// `state` as it was, but for what the log says.
            fn give_back(self, state: &mut State) {
                $(state.$field = self.$field;)*
                state.archive.keep_first(self.archived);
                for (id, listed) in self.listed {
                    if let Some(job) = state.jobs.get_mut(&id) {
                        job.listed = listed;
                    }
                }
            }
        }
    };
}

mark! {
    turns: u32,
    joined: BTreeSet<u32>,
    refilled: bool,
    // What came from the session before, which a refusal can take out (#1214).
    said_before: Vec<(u32, String)>,
    answered_before: Option<bool>,
    rode: Vec<Message>,
    resumed_notes: Vec<String>,
    resumed_at: usize,
    // What waits to be told, or to be answered.
    notices: Vec<String>,
    undelivered: Vec<(log::PatchOp, String, String)>,
    operator_pending: Vec<super::Pending>,
    reminder: Option<crate::capture::tools::Reminder>,
    reminder_due: Option<String>,
    suggestions: super::Suggestions,
    corrections: super::Corrections,
    // The phase.
    phase: Option<String>,
    phase_note_due: Option<String>,
    proposal: Option<super::PendingProposal>,
    operator_proposal: Option<(String, bool)>,
    operator_note_due: Option<String>,
    move_after_turn: Option<String>,
    // What the next request, and the next rebuild, are measured from.
    sent_estimate: Option<u64>,
    last_sized: Option<(u64, u32, Option<u64>)>,
    measured_prompt: Option<(u64, u64)>,
    trunk_tokens: Option<u64>,
    step_tokens: Option<u64>,
    overflow_retried: Option<u32>,
    turns_at_meditation: u32,
    phase_entered: u64,
    phase_floor: u64,
    phase_grown: u64,
    meditation_floor: u64,
    native_files: crate::meditation::native::Files,
    // What the side questions count.
    step_counters: crate::drive::warrants::Counters,
    shadow_counters: crate::drive::warrants::Counters,
    refute_steps: (u64, u64),
    recorded_this_turn: bool,
    captures_this_turn: u32,
    mechanical: Option<crate::capture::mechanical::Lane>,
}

/// What the requests of `template` ask, and how much it is to think: the model,
/// its context window and the level of effort.
fn asked(template: &RequestShape) -> (String, Option<u64>, Option<String>) {
    (
        template.model.clone(),
        template.limits.context_window,
        template.effort().map(str::to_owned),
    )
}

/// The session's copies of the project's files, and what it knows of each turn.
pub(super) struct Files {
    pub(super) copies: Arc<Mutex<Copies>>,
    /// The recording, where they are, and when the session opened, which names
    /// what it puts there.
    beside: PathBuf,
    opened: u64,
    /// Where a state of the files is asked for. A thread of its own takes them,
    /// one after another, so that nobody waits but a call that could change a
    /// file, and an undo.
    asked: mpsc::Sender<Look>,
    /// How many of them it has not taken yet.
    due: usize,
    /// How many of these the session's end waits for: the ones by which a line will name
    /// what a turn changed.
    compares: usize,
    /// Whether the one that the latest turn began with is among them.
    begins: bool,
    /// Whether a call of the latest turn ran before that one was taken.
    late: bool,
    /// How long one waits for it ([`WAITS`]).
    pub(super) waits: (Duration, Duration),
    /// How long the session's end waits for those ([`AT_THE_END`]).
    pub(super) at_the_end: Duration,
    /// The latest turn's `ask` line.
    ask: u64,
    /// What ran since the latest turn began that can change a file.
    ran: Vec<Ran>,
    /// The files that the latest turn's `edit`s and `write`s wrote.
    wrote: Wrote,
    /// What each turn that ran a call did, by its `ask` line.
    turns: Vec<(u64, Result<Turn, NoState>)>,
}

/// Something that can change a file, and when it ran.
struct Ran {
    who: Who,
    from: SystemTime,
    to: Option<SystemTime>,
    /// Whether it ran when the latest turn began.
    before: bool,
}

/// What can change a file. A program that a call left running can too, for as
/// long as it runs. But so can the operator then, and nothing tells the two apart:
/// so what changes while none of these runs is not taken for the turn's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Who {
    /// A call of the model's.
    Call,
    /// A command of the operator's, by its `shell` line.
    Operator(u64),
}

/// A state of the files to take.
enum Look {
    /// As the turn of this `ask` line begins.
    Before(u64),
    /// As a turn has ended, with when its calls ran, what they named that they
    /// wrote, and whether they ran before the first state was taken.
    After {
        ask: u64,
        turn: u32,
        calls: Vec<Span>,
        wrote: Wrote,
        late: bool,
        /// Whether the session's end waits for it. A call that was stopped while it
        /// waited for the first state changed nothing, and of one that ran before it no
        /// line comes.
        compares: bool,
    },
}

impl Files {
    /// Whether every state that was asked for is taken.
    pub(super) fn rests(&self) -> bool {
        self.due == 0
    }

    /// `event` is logged as line `seq`.
    pub(super) fn follow(&mut self, seq: u64, event: &Event) {
        match event {
            Event::Asked { .. } => {
                self.ask = seq;
                (self.begins, self.late) = (true, false);
                self.ran
                    .retain(|ran| ran.who != Who::Call && ran.to.is_none());
                for ran in &mut self.ran {
                    ran.before = true;
                }
                self.ask_for(Look::Before(seq));
            }
            Event::TurnSettled { turn, .. } => self.settled(*turn),
            Event::ShellStarted { .. } => self.starts(Who::Operator(seq)),
            Event::ShellEnded { shell, .. } => self.ends(Who::Operator(*shell)),
            _ => {}
        }
    }

    fn ask_for(&mut self, look: Look) {
        let compares = matches!(look, Look::After { compares: true, .. });
        // Its thread ends with the session alone.
        if self.asked.send(look).is_ok() {
            self.due += 1;
            self.compares += usize::from(compares);
        }
    }

    fn starts(&mut self, who: Who) {
        self.ran.push(Ran {
            who,
            from: SystemTime::now(),
            to: None,
            before: false,
        });
    }

    fn ends(&mut self, who: Who) {
        let running = |ran: &&mut Ran| ran.who == who && ran.to.is_none();
        if let Some(ran) = self.ran.iter_mut().rev().find(running) {
            ran.to = Some(SystemTime::now());
        }
    }

    /// When each call of the turn ran, or each command of the `operator`'s: until
    /// now, where it still runs. A command of theirs that runs through the whole
    /// turn, such as a server, tells nothing of what changed in it, and is none.
    fn spans(&self, operator: bool) -> Vec<Span> {
        let now = SystemTime::now();
        self.ran
            .iter()
            .filter(|ran| (ran.who != Who::Call) == operator)
            .filter(|ran| !ran.before || ran.to.is_some())
            .map(|ran| (ran.from, ran.to.unwrap_or(now)))
            .collect()
    }

    /// Turn `turn` is over. One that ran no call changed no file.
    fn settled(&mut self, turn: u32) {
        let calls = self.spans(false);
        if !calls.is_empty() {
            let (ask, wrote) = (self.ask, std::mem::take(&mut self.wrote));
            self.ask_for(Look::After {
                ask,
                turn,
                calls,
                wrote,
                late: self.late,
                compares: !self.begins,
            });
        }
    }
}

/// A call of the model's that can change a file runs until this goes.
pub(super) struct Runs<'a, S>(&'a Shared<S>);

impl<S> Drop for Runs<'_, S> {
    fn drop(&mut self) {
        if let Some(files) = &mut self.0.lock().files {
            files.ends(Who::Call);
        }
    }
}

/// The call `call` of `request` begins, which can change a file: a command, a tool
/// of an MCP server, or an `edit` or a `write` that names the `one` that it writes, and
/// whether the operator has allowed it. It begins once the state of the files before
/// the turn is taken, or a stop has reached it, or it has waited too long. And it notes
/// which files somebody changed since the last one.
pub(super) fn runs<'a, S>(
    shared: &'a Shared<S>,
    (request, call): (u64, &str),
    one: Option<(&str, bool)>,
    cancel: &Cancel,
) -> Runs<'a, S> {
    let since = Instant::now();
    let waits_for = |wait_ms| Event::FilesAwaited {
        request,
        call: call.to_owned(),
        wait_ms,
    };
    let mut said = false;
    let mut state = shared.lock();
    while !cancel.is_asked()
        && let Some(files) = state
            .files
            .as_mut()
            .filter(|files| files.begins && !files.late)
    {
        let (says, most) = files.waits;
        files.late = since.elapsed() >= most;
        if !said && since.elapsed() >= says {
            said = true;
            state.push(waits_for(None));
            shared.changed.notify_all();
        }
        state = shared
            .changed
            .wait_timeout(state, Duration::from_millis(50))
            .unwrap_or_else(PoisonError::into_inner)
            .0;
    }
    if said {
        let waited = u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX);
        state.push(waits_for(Some(waited)));
        shared.changed.notify_all();
    }
    let looks = (state.files.as_ref())
        .filter(|files| !files.begins && !files.late)
        .map(|files| {
            let copies = Arc::clone(&files.copies);
            (copies, files.spans(false), files.wrote.clone())
        });
    drop(state);
    if let Some((copies, calls, wrote)) = looks {
        let mut copies = copies.lock().unwrap_or_else(PoisonError::into_inner);
        copies.note(&calls, &wrote, one);
    }
    if let Some(files) = &mut shared.lock().files {
        files.starts(Who::Call);
    }
    Runs(shared)
}

/// The file that an `edit` or a `write` `named`, as a state of the files has it: by
/// its path from the project folder `worktree`, or whole where it is outside it.
pub(super) fn held(worktree: &Path, named: &str) -> String {
    let keys = Keys::of(worktree);
    // Through a link, and under the name that it has on the disk, as the write goes.
    let at = std::fs::canonicalize(worktree.join(named));
    let at = at.map_or_else(|_| named.to_owned(), |at| at.to_string_lossy().into_owned());
    keys.named(&keys.key(&at))
}

/// An `edit` or a `write` of the turn has just written the file at `path` ([`held`])
/// of `worktree`. Git may not list it, and then this is all that is known of it. And
/// where it is not so any more later, something else has changed it too.
pub(super) fn wrote<S>(shared: &Shared<S>, worktree: &Path, path: String) {
    let left = std::fs::symlink_metadata(worktree.join(&path));
    if let (Some(files), Ok(left)) = (&mut shared.lock().files, left) {
        files.wrote.insert(path, Stat::of(&left));
    }
}

/// `state`, once the files are compared after each turn that is over, or after a while.
/// A session is about to end: no line comes after that, and so none would say which files
/// its last turn changed (#1261). It does not wait for a first copy of the files, which
/// no line comes of.
pub(super) fn compared<'a, S>(
    shared: &'a Shared<S>,
    state: MutexGuard<'a, State>,
) -> MutexGuard<'a, State> {
    let Some(most) = state.files.as_ref().map(|files| files.at_the_end) else {
        return state;
    };
    let due = |state: &mut State| state.files.as_ref().is_some_and(|files| files.compares > 0);
    let waited = shared.changed.wait_timeout_while(state, most, due);
    waited.unwrap_or_else(PoisonError::into_inner).0
}

/// Takes each state of the files that is `asked` for, until the session is gone.
/// Once a turn's is compared with the one before it, a line names what it changed.
fn looks<S>(shared: &Weak<Shared<S>>, copies: &Mutex<Copies>, asked: &mpsc::Receiver<Look>) {
    // An undo has the session's lock and waits for the copies, and here it is the
    // other way round. But an undo waits for these first.
    let theirs = || {
        let shared = shared.upgrade();
        let state = shared.as_ref().map(|shared| shared.lock());
        let files = state.as_ref().and_then(|state| state.files.as_ref());
        files.map_or_else(Vec::new, |files| files.spans(true))
    };
    while let Ok(look) = asked.recv() {
        let mut copies = copies.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut begins, mut compared) = (None, false);
        let done = match look {
            Look::Before(ask) => {
                let _ = copies.begin();
                begins = Some(ask);
                None
            }
            Look::After {
                ask,
                turn,
                calls,
                wrote,
                late,
                compares,
            } => {
                compared = compares;
                if late {
                    copies.too_late();
                }
                let did = copies.end((&calls, &wrote), theirs);
                let lines = did.as_ref().map(|did| given(&copies, did));
                Some((ask, turn, lines.unwrap_or_default(), did))
            }
        };
        drop(copies);
        let Some(shared) = shared.upgrade() else {
            return;
        };
        let mut state = shared.lock();
        let line = done.and_then(|(ask, turn, lines, did)| {
            let line = did.as_ref().ok().map(|did| state.changed(turn, did, lines));
            if let Some(files) = &mut state.files {
                files.turns.push((ask, did));
            }
            line
        });
        if let Some(files) = &mut state.files {
            files.due -= 1;
            files.compares -= usize::from(compared);
            // What an earlier turn waited for says nothing of the one that waits now.
            files.begins &= begins != Some(files.ask);
        }
        if let Some(line) = line.filter(|_| state.settlement != super::Settlement::Ended) {
            state.push(line);
        }
        drop(state);
        shared.changed.notify_all();
    }
}

/// The files that `did` names as the turn's own.
fn the_turns(did: &Turn) -> impl Iterator<Item = &Change> {
    did.changes.iter().filter(|change| change.is_the_turns())
}

/// The changed lines of the files that a line names of `did`, as a JSON object of
/// each path to its lines; none where no text changed.
fn given(copies: &Copies, did: &Turn) -> Option<String> {
    let named: Vec<&Change> = the_turns(did).take(NAMED).collect();
    let lines = copies.lines(did, &named).ok()?;
    (!lines.is_empty()).then(|| serde_json::json!(lines).to_string())
}

/// How many there are past the ones that a line names.
fn more(all: usize) -> Option<u64> {
    all.checked_sub(NAMED + 1).map(|more| more as u64 + 1)
}

/// Why an undo left a file, in the log's words.
fn why(stays: Stays) -> log::FileStays {
    match stays {
        Stays::ChangedSince => log::FileStays::ChangedSince,
        Stays::NotTheTurns => log::FileStays::NotTheTurns,
        Stays::ChangedMeanwhile => log::FileStays::ChangedMeanwhile,
        Stays::Older => log::FileStays::Older,
        Stays::NoCopy => log::FileStays::NoCopy,
        Stays::InTheWay => log::FileStays::InTheWay,
        Stays::Unwritable => log::FileStays::Unwritable,
        Stays::Ignored => log::FileStays::Ignored,
        Stays::Outside => log::FileStays::Outside,
        Stays::AsAsked => log::FileStays::AsAsked,
    }
}

/// Why no file goes back in a session that keeps no copies of them.
const NO_COPIES: &str = "This session keeps no copies of the project's files.";

/// What stands in the way of an undo, beside the tag of its refusal. The paths are
/// as the lines of the log have them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InTheWay {
    /// Why the log does not say how the conversation stood, in one clause
    /// ([`Refusal::NotRebuilt`]).
    NotRebuilt(String),
    /// These files would go back, and changed while a command of the turn ran. The
    /// operator may have saved one of them then, so they are asked first
    /// ([`Refusal::AsksFirst`]). How many more there are.
    ByCommand(Vec<String>, Option<u64>),
    /// No file of the turn's can go back, so the operator is asked whether they want
    /// the conversation back alone ([`Refusal::AsksFirst`]). What the line of the undo
    /// would say of the files.
    NoFile(Box<log::UndoneFiles>),
}

/// What the operator wants of the files that changed while a command of the turn
/// ran ([`InTheWay::ByCommand`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wants {
    /// They go back like the others.
    Back,
    /// They stay as they are.
    Leave,
}

/// What a line says where `why` every file of a turn stays, `named` as far as they are
/// known.
fn all_stay<'a>(
    why: String,
    named: impl ExactSizeIterator<Item = &'a String>,
    shown: &ShownRoots,
) -> log::UndoneFiles {
    log::UndoneFiles {
        left_more: more(named.len()),
        left: (named.take(NAMED))
            .map(|path| log::LeftFile {
                path: shown.text(path),
                why: None,
            })
            .collect(),
        all_stay: Some(why),
        ..log::UndoneFiles::default()
    }
}

/// The same where `why` none of the files goes back that `turn` changed: nothing where
/// it changed none.
fn none_goes(turn: &Turn, why: &NoState, shown: &ShownRoots) -> Option<log::UndoneFiles> {
    let named: Vec<&String> = the_turns(turn).map(|change| &change.path).collect();
    (!named.is_empty()).then(|| all_stay(why.to_string(), named.into_iter(), shown))
}

/// What a line says of the files that stay, each with its own reason.
fn left(files: Vec<(String, Stays)>, shown: &ShownRoots) -> log::UndoneFiles {
    log::UndoneFiles {
        left_more: more(files.len()),
        left: (files.into_iter().take(NAMED))
            .map(|(path, stays)| log::LeftFile {
                path: shown.text(&path),
                why: Some(why(stays)),
            })
            .collect(),
        ..log::UndoneFiles::default()
    }
}

/// The lines that hold on when a turn is taken back, of `since`: its `ask`, and
/// every line after it that holds until then. They are what the operator did with
/// their own hand, unless it was done to something that leaves; the end of a
/// program that an earlier turn started; the files that one had changed; and the
/// end of an MCP server, which the session does not start again.
pub(super) fn staying(since: &[log::Line]) -> Vec<u64> {
    use log::Event as Line;
    let Some((from, turn)) = since.first().and_then(|line| match line.event {
        Line::Ask { turn, .. } => Some((line.seq, turn)),
        _ => None,
    }) else {
        return Vec::new();
    };
    // What the lines that leave had made.
    let (mut entries, mut programs) = (BTreeSet::new(), BTreeSet::new());
    let mut stays = BTreeSet::new();
    for (at, line) in since.iter().enumerate() {
        let holds = match &line.event {
            Line::Patch {
                lane: Some(lane),
                op,
                entry,
                supersedes,
                ..
            } if lane == OPERATOR => {
                // The model's own change to an entry of theirs, which they took.
                let accepted = since.get(at + 1).is_some_and(|next| {
                    matches!(&next.event, Line::Correction { entry: Some(id), .. } if *id == entry.id)
                });
                let of = match op {
                    log::PatchOp::Add => None,
                    log::PatchOp::Supersede => supersedes.as_deref(),
                    _ => Some(entry.id.as_str()),
                };
                !accepted && !of.is_some_and(|of| entries.contains(of))
            }
            Line::Flag { entry, .. } => !entries.contains(entry.as_str()),
            Line::WrapAccepted {
                call, from: source, ..
            } => *call < from && *source < from,
            Line::Shell { .. } | Line::ShellEnded { .. } | Line::McpEnded { .. } => true,
            Line::BackgroundEnded { job, .. } => !programs.contains(job.as_str()),
            Line::FilesChanged { turn: of, .. } => *of != turn,
            _ => false,
        };
        if holds {
            stays.insert(line.seq);
        }
        match &line.event {
            Line::Patch { entry, .. } if holds => {
                entries.remove(entry.id.as_str());
            }
            Line::Patch {
                entry,
                op: log::PatchOp::Add | log::PatchOp::Supersede,
                ..
            } => {
                entries.insert(entry.id.as_str());
            }
            Line::ToolCall {
                background: Some(job),
                ..
            } => {
                programs.insert(job.as_str());
            }
            _ => {}
        }
    }
    // What they noted as they did it, on the line before.
    for pair in since.windows(2) {
        if matches!(pair[0].event, Line::OperatorNote { .. }) && stays.contains(&pair[1].seq) {
            stays.insert(pair[0].seq);
        }
    }
    stays.into_iter().collect()
}

impl State {
    /// The line that names what `did` changed in turn `turn`, and the changed
    /// `lines`, kept in the recording.
    fn changed(&self, turn: u32, did: &Turn, lines: Option<String>) -> Event {
        let changes = the_turns(did).take(NAMED).map(|change| log::ChangedFile {
            path: self.shown_roots.text(&change.path),
            change: match (change.is_new(), change.is_gone()) {
                (true, _) => Some(log::FileChange::New),
                (_, true) => Some(log::FileChange::Gone),
                _ => None,
            },
            added: change.lines.map(|(added, _)| added),
            removed: change.lines.map(|(_, removed)| removed),
            by_command: change.by_command.then_some(true),
        });
        let kept = lines.zip(self.recording.as_ref()).and_then(|(lines, dir)| {
            attach::kept_whole(dir, lines.as_bytes(), "application/json").ok()
        });
        Event::FilesChanged {
            turn,
            changes: changes.collect(),
            more: more(the_turns(did).count()),
            lines_sha256: kept.map(|file| file.sha256),
        }
    }

    /// The last turn that can be taken back: its `ask` line, and its number.
    fn last_turn(&self) -> Option<(u64, u32)> {
        self.log.iter().rev().find_map(|logged| match logged.event {
            Event::Asked { turn, .. } => Some((logged.seq, turn)),
            _ => None,
        })
    }

    /// Whether a tangent is open that began after line `from`.
    fn tangent_since(&self, from: u64) -> bool {
        let opened = self.log.iter().rev().find_map(|logged| {
            matches!(logged.event, Event::TangentOpened { .. }).then_some(logged.seq)
        });
        self.tangent.is_some() && opened > Some(from)
    }

    /// Asks each call to stop that a turn after line `from` left running in the
    /// background: the commands of the ones that still run.
    fn stop_programs(&mut self, from: u64) -> Vec<String> {
        let started: BTreeSet<&str> = self
            .log
            .iter()
            .rev()
            .take_while(|logged| logged.seq > from)
            .filter_map(|logged| match &logged.event {
                Event::ToolCalled(line) => line.background.as_deref(),
                _ => None,
            })
            .collect();
        let mut runs = Vec::new();
        for job in self.jobs.values_mut() {
            if job.status == background::Status::Running && started.contains(job.id.as_str()) {
                runs.push(self.shown_roots.text(&job.command));
                if !std::mem::replace(&mut job.stopping, true) {
                    background::stop_group(job.pid);
                }
            }
        }
        runs
    }

    /// What the operator is asked before the turn of the `ask` line `from` is taken
    /// back: nothing where all of the turn's files go back that can, and none but its
    /// `edit`s and `write`s can have written them.
    fn asks_first(&self, from: u64) -> Option<InTheWay> {
        let wrote = self.could_change(from)?;
        let shown = &self.shown_roots;
        // The ones that the calls name are known also where there is no copy.
        let no_file = |files| Some(InTheWay::NoFile(Box::new(files)));
        let no_copy = |why: String| no_file(all_stay(why, wrote.iter(), shown));
        let Some(files) = &self.files else {
            return no_copy(NO_COPIES.to_owned());
        };
        let turn = match &files.turns.iter().find(|(ask, _)| *ask == from)?.1 {
            Ok(turn) => turn,
            Err(why) => return no_copy(why.to_string()),
        };
        let copies = files.copies.lock().unwrap_or_else(PoisonError::into_inner);
        let ahead = match copies.ahead(turn) {
            Ok(ahead) => ahead,
            Err(why) => return none_goes(turn, &why, shown).and_then(no_file),
        };
        if !ahead.by_command.is_empty() {
            let named = ahead.by_command.iter().take(NAMED);
            return Some(InTheWay::ByCommand(
                named.map(|path| shown.text(path)).collect(),
                more(ahead.by_command.len()),
            ));
        }
        let none = !ahead.goes && !ahead.left.is_empty();
        none.then(|| left(ahead.left, shown)).and_then(no_file)
    }

    /// The files that the `edit`s and `write`s since line `from` wrote, as the log says
    /// it. None where no call since then can have changed a file: no command ran either,
    /// and no tool of an MCP server.
    fn could_change(&self, from: u64) -> Option<BTreeSet<String>> {
        let (mut wrote, mut any) = (BTreeSet::new(), false);
        for logged in self.log.iter().rev().take_while(|logged| logged.seq > from) {
            let Event::ToolCalled(line) = &logged.event else {
                continue;
            };
            let began = line.outcome != log::ToolOutcome::Refused;
            if began && (line.name == tool_loop::BASH || is_a_servers(&line.name)) {
                any = true;
            } else if began
                && !line.failed
                && [standard::EDIT, standard::WRITE].contains(&line.name.as_str())
                && let Some(named) = standard::shown_file(&line.name, &line.arguments)
            {
                any = true;
                let within = self.worktree.as_deref().map(|tree| held(tree, &named));
                wrote.insert(within.unwrap_or(named));
            }
        }
        any.then_some(wrote)
    }

    /// Puts the files back that the turn of the `ask` line `from` changed, but for
    /// the ones that the operator wants to `leave`.
    fn files_back(&mut self, from: u64, leave: bool) -> log::UndoneFiles {
        let wrote = self.could_change(from);
        let shown = &self.shown_roots;
        let no_copy = |why: String| {
            let wrote = wrote.as_ref();
            wrote.map_or_else(log::UndoneFiles::default, |wrote| {
                all_stay(why, wrote.iter(), shown)
            })
        };
        let Some(files) = &mut self.files else {
            return no_copy(NO_COPIES.to_owned());
        };
        let Some(at) = files.turns.iter().position(|(ask, _)| *ask == from) else {
            return log::UndoneFiles::default();
        };
        let did = match files.turns.split_off(at).swap_remove(0).1 {
            Ok(did) => did,
            Err(why) => return no_copy(why.to_string()),
        };
        let into = files.beside.join(format!("undone-{}-{from}", files.opened));
        let mut copies = files.copies.lock().unwrap_or_else(PoisonError::into_inner);
        let back = match copies.undo(&did, leave, &into) {
            Ok(back) => back,
            Err(why) => return none_goes(&did, &why, shown).unwrap_or_default(),
        };
        log::UndoneFiles {
            back_more: more(back.back.len()),
            kept_in: (back.kept).then(|| {
                let home = std::env::var_os("HOME").map(PathBuf::from);
                tool_loop::cwd_label(&into, home.as_deref())
            }),
            back: back.back.into_iter().take(NAMED).collect(),
            commit: did.commit,
            ..left(back.left, shown)
        }
    }

    /// Goes back to `before`, where the session stood at the `ask` line `from`.
    /// Of the lines since, `stays` hold on. What was asked then
    /// ([`Mark::asked`]).
    fn go_back(
        &mut self,
        from: u64,
        stays: &[u64],
        before: Before,
    ) -> Option<(String, Option<u64>, Option<String>)> {
        let at = self.log.partition_point(|logged| logged.seq < from);
        let (stay, gone): (Vec<Logged>, Vec<Logged>) = self
            .log
            .split_off(at)
            .into_iter()
            .partition(|logged| stays.contains(&logged.seq));
        // What was said while the turn before ran, and began this one.
        let taken: Vec<u64> = gone
            .iter()
            .filter_map(|logged| log::took(&line_of(logged).event))
            .collect();
        let held = |logged: &mut Logged| taken.contains(&logged.seq);
        self.taken_back.extend(self.log.extract_if(.., held));
        for logged in &gone {
            if let Event::ToolCalled(line) = &logged.event
                && let Some(id) = &line.background
            {
                self.jobs.remove(id);
            }
        }
        let since: Vec<log::Line> = stay.iter().map(line_of).collect();
        self.log.extend(stay);
        self.taken_back.extend(gone);
        self.taken_back.sort_by_key(|logged| logged.seq);
        let at = self.marks.partition_point(|(ask, _)| *ask < from);
        let mark = self.marks.drain(at..).next();
        let sizing = mark.as_ref().and_then(|(_, mark)| mark.tangent_sizing);
        let asked = mark.as_ref().map(|(_, mark)| mark.asked.clone());
        let cached = mark.as_ref().and_then(|(_, mark)| mark.cached);
        if let Some((_, mark)) = mark {
            mark.give_back(self);
        }
        self.trunk = before.trunk;
        self.cache_written = cached.map(|most| self.trunk[..most].to_vec());
        self.tangent = before
            .tangent
            .map(|(tangent, fork_point)| (tangent, fork_point, sizing.unwrap_or_default()));
        if let (Some(interview), Some(object)) = (&mut self.interview, before.object) {
            interview.object = object;
        }
        // What was done since that holds on.
        self.operator_pending = resume::pending(&since, std::mem::take(&mut self.operator_pending));
        for line in &since {
            if let log::Event::BackgroundEnded { job, .. } = &line.event
                && let Some(job) = self.jobs.get(job)
            {
                let printed = std::fs::read(&job.output).unwrap_or_default();
                let note = background::notification(job, &self.shown_roots.bytes(&printed));
                self.notices.push(self.shown_roots.text(&note));
            }
        }
        let holds = |state: &Self, call: u64, applied: bool| {
            state.log.iter().any(|logged| match logged.event {
                Event::Wrapped { call: of, .. } => applied && of == call,
                Event::WrapAccepted { call: of, .. } => !applied && of == call,
                _ => false,
            })
        };
        let mut wraps = std::mem::take(&mut self.wraps);
        wraps.retain(|call, _| holds(self, *call, false));
        for (call, wrap) in &mut wraps {
            wrap.applied = holds(self, *call, true);
        }
        self.wraps = wraps;
        let lines: Vec<log::Line> = self.log.iter().map(line_of).collect();
        self.shells
            .go_back(shell::untold_by_line(&lines, &before.nothing));
        // A rebuild that waits for the operator would have been of the turn.
        self.held = None;
        asked
    }

    /// The model and the level of effort that `now` asks for, each in a line of
    /// its own where the lines that hold say another: what `then` was asked.
    fn say_again(
        &mut self,
        then: (String, Option<u64>, Option<String>),
        now: (String, Option<u64>, Option<String>),
    ) {
        let ((model, window, effort), (asked, read_in, level)) = (then, now);
        if (&model, window) != (&asked, read_in)
            && let Some(window) = read_in
        {
            self.push(Event::ModelChanged {
                from: model,
                to: asked,
                window,
                window_by: self.window_by.unwrap_or("kept"),
            });
        }
        if effort != level {
            self.push(Event::EffortChanged {
                from: effort,
                to: level,
                refused: None,
            });
        }
    }
}

impl<S: Streaming + 'static> Session<S> {
    /// Keep copies of the project's files as each turn begins and has ended
    /// (#1180): an undo puts them back, and a line names what each turn changed.
    /// They are in a folder of the recording that names this session by when it
    /// opened, since another's log can be beside its own: `undo-copies-OPENED.git`,
    /// and a second one once that is full, `undo-copies-OPENED-2.git`. Such a folder
    /// goes first that a session left there which was killed.
    /// Nothing for a session that keeps no recording, or that runs no commands.
    pub fn keep_copies(&self) {
        let opened = self.opened();
        let mut state = self.shared.lock();
        let (Some(dir), Some(project)) = (&state.recording, &state.worktree) else {
            return;
        };
        undo::sweep(dir);
        let beside = std::path::absolute(dir).unwrap_or_else(|_| dir.clone());
        let store = undo::store_in(dir, opened);
        let copies = Arc::new(Mutex::new(Copies::new(&store, project)));
        let (asked, receive) = mpsc::channel();
        let (weak, theirs) = (Arc::downgrade(&self.shared), Arc::clone(&copies));
        let begun = std::thread::Builder::new()
            .name("diet-files".to_owned())
            .spawn(move || looks(&weak, &theirs, &receive));
        if begun.is_ok() {
            state.files = Some(Files {
                copies,
                beside,
                opened,
                asked,
                due: 0,
                compares: 0,
                begins: false,
                late: false,
                waits: WAITS,
                at_the_end: AT_THE_END,
                ask: 0,
                ran: Vec::new(),
                wrote: Wrote::new(),
                turns: Vec::new(),
            });
        }
    }

    /// Whether a line of this session's names `sha256` as the changed lines of a
    /// turn's files, which its recording has.
    #[must_use]
    pub fn names_changed_lines(&self, sha256: &str) -> bool {
        let state = self.shared.lock();
        let names = |logged: &Logged| match &logged.event {
            Event::FilesChanged { lines_sha256, .. } => lines_sha256.as_deref() == Some(sha256),
            _ => false,
        };
        state.log.iter().chain(&state.taken_back).any(names)
    }

    /// Delete the copies, as the session ends.
    pub(super) fn close_copies(&self) {
        let copies = self.shared.lock().files.take().map(|files| files.copies);
        if let Some(copies) = copies {
            copies
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .close();
        }
    }

    /// Take turn `turn` back, the last one (#1180): the session goes on as if it
    /// had never been, and the files that it changed are as they were before it.
    /// Another undo takes the turn before that. Returns the sequence number of the
    /// [`Event::TurnUndone`] that says what became of all that.
    ///
    /// The turn is named, as [`Self::cancel`]'s is, so that one that is sent twice
    /// does not take two.
    ///
    /// Each call that the turn left running in the background is stopped first. A
    /// file that somebody has changed since stays as it is, and so does what the
    /// operator did with their own hand, the model and the level of effort.
    ///
    /// Where a file would go back that the operator may have saved while a command
    /// ran, or where no file can, they are asked first: the undo is refused with what
    /// stands in its way. It goes through once it says what they want of the files
    /// (`wants`).
    ///
    /// # Errors
    ///
    /// Refused, and logged unless the session has ended: [`Refusal::Ended`];
    /// [`Refusal::InFlight`] as [`Self::change_model`]'s;
    /// [`Refusal::NothingToUndo`]; [`Refusal::Stale`] where `turn` is not the last;
    /// [`Refusal::TangentOpen`] where the open tangent has no turn; and
    /// [`Refusal::AsksFirst`] and [`Refusal::NotRebuilt`], with what stands in the
    /// way. Nothing has changed then, but that those calls are stopped where it is
    /// the last of these.
    pub fn undo(
        &self,
        turn: u32,
        wants: Option<Wants>,
    ) -> Result<u64, (Rejected, Option<InTheWay>)> {
        let between = || {
            let state = self.between_turns(CommandKind::Undo);
            state.map_err(|refused| (refused, None))
        };
        let refused = |state, because| Err((self.refused(state, CommandKind::Undo, because), None));
        let mut state = between()?;
        // The calls that it stops, and until when it waits for them.
        let mut stops: Option<(Vec<String>, Instant)> = None;
        let from = loop {
            let Some((from, last)) = state.last_turn() else {
                return refused(state, Refusal::NothingToUndo);
            };
            if last != turn {
                return refused(state, Refusal::Stale);
            }
            if state.tangent_since(from) {
                return refused(state, Refusal::TangentOpen);
            }
            if state.files.as_ref().is_none_or(Files::rests) {
                if stops.is_none()
                    && wants.is_none()
                    && let Some(asks) = state.asks_first(from)
                {
                    let refused = self.refused(state, CommandKind::Undo, Refusal::AsksFirst);
                    return Err((refused, Some(asks)));
                }
                let run = state.stop_programs(from);
                let until = Instant::now() + STOPS_WITHIN;
                let (_, until) = stops.get_or_insert_with(|| (run.clone(), until));
                if run.is_empty() || Instant::now() >= *until {
                    break from;
                }
            }
            // Whatever began meanwhile goes first.
            drop(
                self.shared
                    .changed
                    .wait_timeout(state, Duration::from_millis(50))
                    .unwrap_or_else(PoisonError::into_inner),
            );
            state = between()?;
        };
        let at = state.log.partition_point(|logged| logged.seq < from);
        let mut lines: Vec<log::Line> = state.log.iter().map(line_of).collect();
        let stays = staying(&lines[at..]);
        lines.retain(|line| line.seq < from || stays.contains(&line.seq));
        let interview = state.interview.as_ref();
        let regime = interview.map(|interview| interview.object.regime().clone());
        let before = match resume::before(&lines, state.recording.as_deref(), regime.as_ref()) {
            Ok(before) => before,
            Err(why) => {
                let refused = self.refused(state, CommandKind::Undo, Refusal::NotRebuilt);
                return Err((refused, Some(InTheWay::NotRebuilt(why))));
            }
        };
        let files = Box::new(state.files_back(from, wants == Some(Wants::Leave)));
        let then = state.go_back(from, &stays, before);
        let undone = state.push(Event::TurnUndone {
            turn,
            from,
            stays,
            stopped: stops.map(|(stopped, _)| stopped).unwrap_or_default(),
            files,
        });
        if let Some(then) = then {
            state.say_again(then, asked(&self.shared.template));
        }
        drop(state);
        self.shared.changed.notify_all();
        Ok(undone)
    }
}
