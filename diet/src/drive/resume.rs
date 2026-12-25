//! A session that goes on from another's end: what `serve --resume LOG`
//! reads.
//!
//! [`super::carry`] starts a session from a refill that another one made.
//! This starts one from where another's log stops, whatever stopped it:
//!
//! * **The conversation** is rebuilt from the log's lines as every head is
//!   ([`projection::standing`]), and checked against the last head the log
//!   names.
//! * **Working memory** is the dump the last meditation kept, brought up to
//!   date by the lines after it ([`memory`]).
//! * **What stood beside the two** ([`Beside`]) is read off the lines too:
//!   everything the operator said, their changes no meditation has addressed,
//!   and what waited to be told with their next message.
//! * **What they said that the conversation does not hold** comes back to
//!   them ([`Returned`]).
//!
//! The log is only read. Nothing is restored into the worktree, which the new
//! session uses as it stands on the disk.
//!
//! A session that takes its last turn back reads its own log so far with the same
//! code ([`before`], #1180).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::{Value, json};

use crate::client::shape::Message;
use crate::formats::log::{self, Event};
use crate::formats::record::Regime;
use crate::object::tangent::{Disposition, Tangent};
use crate::object::{
    Confidence, EntryId, KeptFrom, OPERATOR, Origin, Patch, Provenance, Refutation, Vouched,
    WorkingObject,
};

use super::projection::{self, Standing};
use super::session::Pending;
use super::shown_files::Showing;

/// What a session goes on from: another's conversation, working memory and
/// what stood beside them, as its log leaves them.
#[derive(Debug, Clone)]
pub struct Resume {
    /// The conversation, and the turn the log stopped under.
    pub standing: Standing,
    /// Working memory, when it held anything.
    pub object: Option<WorkingObject>,
    /// What stood beside the two.
    pub beside: Beside,
    /// What the operator said that the conversation does not hold, in the
    /// order they said it.
    pub returned: Vec<Returned>,
    /// The phase the session was in.
    pub phase: Option<String>,
    /// The model that it asked last: its operator may have changed it (#1182).
    pub model: String,
    /// The context window it ran in.
    pub window: Window,
    /// The level of effort that it asked for last (#1182): none is the
    /// server's own default.
    pub effort: Option<String>,
    /// Each fork's change that waited to be told with the next ask, where a
    /// session tells them so: its op, the entry and the entry's text.
    pub undelivered: Vec<(log::PatchOp, String, String)>,
    /// The turns that ended, and whether each recorded something by the
    /// model's own call: what a self-capture reminder counts.
    pub recorded: Vec<(u32, bool)>,
    /// The worktree's files as they stood when the conversation began, by
    /// path to digest, when the log kept them.
    pub worktree_at_start: Option<BTreeMap<String, String>>,
    /// The directory that the session's commands ran in, when it had tools and
    /// its log says so.
    pub cwd: Option<String>,
    /// The MCP servers that it was started with (#1184).
    pub mcp_servers: Vec<log::McpServer>,
    /// The log's sha256.
    pub log_sha256: String,
    /// When its session opened.
    pub opened: u64,
    /// The `seq` of its last line.
    pub last_seq: u64,
    /// How many turns the conversation had.
    pub turns: u32,
    /// How many tangents had been opened.
    pub tangents: u64,
}

impl Resume {
    /// Size the conversation for a session whose MCP servers add `tokens` to
    /// each request (#1184). What was measured of it has the tools of the
    /// earlier session's own servers in it, and not these.
    pub fn sized_beside(&mut self, tokens: u64) {
        let theirs = super::mcp_servers::tokens_of(&self.mcp_servers);
        if let Some((measured, _)) = &mut self.beside.measured {
            *measured = measured.saturating_add(tokens).saturating_sub(theirs);
        }
    }
}

/// The context window of a session, in tokens, as its log says it; none where
/// the log says none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Window {
    /// The one that its operator named for it, whatever the server took of it.
    pub named: Option<u64>,
    /// The one that the conversation was last asked in.
    pub last: Option<u64>,
}

/// Something the operator said that a conversation does not hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Returned {
    /// What they said.
    pub text: String,
    /// The files they attached to it, each with its bytes; without, where its
    /// copy is gone, for the surface to say so.
    pub files: Vec<(log::RecordedFile, Option<Vec<u8>>)>,
}

/// What stands beside a conversation and its working memory, and is in
/// neither: kept in the recording of a session that goes on from another's
/// end or from its refill, so that a third can go on from its own.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Beside {
    /// Everything the operator said, each with its turn, in the order they
    /// said it: what a refill lists of it. Its turn is 0 where it was said
    /// before a carry, since a carried session counts its own turns from 1.
    pub said: Vec<(u32, String)>,
    /// Whether an answered request had held the end of the conversation
    /// ([`super::refused`]); none in what was kept before log v58.
    pub answered: Option<bool>,
    /// Their edits and flags that no meditation has addressed (#150).
    pub changes: Vec<Pending>,
    /// What the next message tells the model of the background commands that
    /// ended (#614), and of the operator's own ([`super::shell::untold`]).
    pub notices: Vec<String>,
    /// What it tells of where the earlier session stopped
    /// ([`super::session::resumed_note`]): whether the last turn stands in the
    /// conversation cut short, and whether a background command was still
    /// running, whose end is not known. Until a message has told it, each
    /// session hands it on.
    pub cut_short: bool,
    pub left_running: bool,
    /// The open tangent, as working memory stood where it began.
    pub tangent: Option<Tangent>,
    /// What the last trunk request came to: the prompt that the server
    /// measured, and the session's own estimate of it. It holds for the model
    /// that was asked, so one that asks another starts with none.
    pub measured: Option<(u64, u64)>,
    /// The turn of the latest meditation.
    pub meditated_at: u32,
    /// The phase that the last refill was made in, whose ground rules the
    /// conversation's head carried.
    pub refilled_in: Option<String>,
    /// The calls whose results the conversation still shows a file by.
    pub calls: Vec<Showing>,
    /// The directory of each recording that the conversation came from, the
    /// oldest first: where a long output that it shows cut is kept whole, and
    /// the model is pointed to.
    pub recordings: Vec<String>,
}

impl Beside {
    /// As it is kept.
    #[must_use]
    pub fn json(&self) -> String {
        json!({
            "said": self
                .said
                .iter()
                .map(|(turn, text)| json!({"turn": turn, "text": text}))
                .collect::<Vec<_>>(),
            "answered": self.answered,
            "changes": self
                .changes
                .iter()
                .map(|change| json!({
                    "entry": change.entry, "kind": change.kind, "note": change.note,
                }))
                .collect::<Vec<_>>(),
            "notices": self.notices,
            "cut_short": self.cut_short,
            "left_running": self.left_running,
            "tangent": self.tangent.as_ref().map(|tangent| json!({
                "id": tangent.id(),
                "at_turn": tangent.at_turn(),
                "at_version": tangent.at_version(),
                "prefix": tangent.prefix_at_open(),
            })),
            "measured": self.measured.map(|(prompt, estimate)| json!([prompt, estimate])),
            "meditated_at": self.meditated_at,
            "refilled_in": self.refilled_in,
            "calls": self
                .calls
                .iter()
                .map(|call| json!({
                    "file": call.file, "id": call.id, "turn": call.turn, "name": call.name,
                    "arguments": call.arguments, "shown": call.shown, "span": call.span,
                    "cleared": call.cleared,
                }))
                .collect::<Vec<_>>(),
            "recordings": self.recordings,
        })
        .to_string()
    }

    /// What [`Self::json`] wrote; `None` when `text` is not that.
    fn read(text: &str) -> Option<Self> {
        let read: Value = serde_json::from_str(text).ok()?;
        let number = |value: &Value| u32::try_from(value.as_u64()?).ok();
        let said =
            |value: &Value| Some((number(&value["turn"])?, value["text"].as_str()?.to_owned()));
        let texts = |value: &Value| {
            let texts = value.as_array()?.iter();
            Some(
                texts
                    .filter_map(|text| text.as_str().map(str::to_owned))
                    .collect(),
            )
        };
        let call = |value: &Value| {
            let text = |key: &str| value[key].as_str().map(str::to_owned);
            Some(Showing {
                file: text("file")?,
                id: text("id")?,
                turn: number(&value["turn"])?,
                name: text("name")?,
                arguments: text("arguments")?,
                shown: text("shown")?,
                span: text("span"),
                cleared: value["cleared"].as_bool()?,
            })
        };
        let change = |value: &Value| {
            Some(Pending {
                entry: value["entry"].as_str()?.to_owned(),
                kind: match value["kind"].as_str()? {
                    "edit" => "edit",
                    _ => "flag",
                },
                note: value["note"].as_str().map(str::to_owned),
            })
        };
        Some(Self {
            said: read["said"].as_array()?.iter().filter_map(said).collect(),
            answered: read["answered"].as_bool(),
            changes: read["changes"]
                .as_array()?
                .iter()
                .filter_map(change)
                .collect(),
            notices: texts(&read["notices"])?,
            cut_short: read["cut_short"] == true,
            left_running: read["left_running"] == true,
            tangent: match &read["tangent"] {
                Value::Null => None,
                tangent => Some(Tangent::reopened(
                    tangent["id"].as_str()?,
                    (
                        number(&tangent["at_turn"])?,
                        number(&tangent["at_version"])?,
                    ),
                    tangent["prefix"].as_str()?,
                )),
            },
            measured: read["measured"][0]
                .as_u64()
                .zip(read["measured"][1].as_u64()),
            meditated_at: number(&read["meditated_at"])?,
            refilled_in: read["refilled_in"].as_str().map(str::to_owned),
            calls: read["calls"].as_array()?.iter().filter_map(call).collect(),
            recordings: texts(&read["recordings"])?,
        })
    }
}

/// What the session whose log is `path` leaves to go on from, its working
/// memory under `regime`, the new session's.
///
/// # Errors
///
/// A sentence for the operator: the log cannot be read, nothing was asked in
/// it, or this build cannot rebuild its conversation. It names no flag, since
/// the desktop app shows it to a person who gives none.
pub fn read(path: &Path, regime: Option<&Regime>) -> Result<Resume, String> {
    let shown = path.display();
    let bytes = std::fs::read(path).map_err(|why| format!("{shown} cannot be read: {why}."))?;
    let text = log::decode(&bytes).map_err(|_| format!("{shown} is not a session's log."))?;
    if let Some(why) = super::sessions::unreadable(text.lines().next().unwrap_or_default()) {
        return Err(format!("{shown} cannot be gone on from. {why}"));
    }
    let lines = log::parse(text).map_err(|why| {
        format!("{shown} cannot be gone on from, since it does not read as a log: {why}.")
    })?;
    let recording = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let read = left(&lines, recording, regime).map_err(|why| {
        let why = picture_behind(&why, &lines, recording).unwrap_or(why);
        format!("This session cannot go on from where {shown} stops: {why}.")
    })?;
    Ok(Resume {
        log_sha256: crate::digest::sha256_hex(&bytes),
        ..read
    })
}

/// `why` a log cannot be gone on from, where that is the file of a picture of
/// the operator's: which one it was, by the words that it was sent with.
fn picture_behind(why: &str, lines: &[log::Line], recording: &Path) -> Option<String> {
    let said = lines.iter().filter_map(|line| match &line.event {
        Event::Ask { text, files, .. } | Event::Steer { text, files, .. } => {
            Some((text, files.as_ref()?))
        }
        _ => None,
    });
    let mut pictures = said.flat_map(|(text, files)| files.iter().map(move |file| (text, file)));
    let (text, file) = pictures.find(|(_, file)| why.contains(&file.path))?;
    let words = super::sessions::first_words(text);
    let begins: String = words.chars().take(60).collect();
    let sent = match begins.as_str() {
        "" => "without words".to_owned(),
        all if all == words => format!("with “{all}”"),
        begins => format!("with “{begins}…”"),
    };
    let now = if recording.join(&file.path).exists() {
        "cannot be read. Its file is"
    } else {
        "is gone. Its file was"
    };
    Some(format!(
        "the picture that was sent {sent} {now} {}, beside the log",
        file.path
    ))
}

/// What `lines`, a log with its recording in `recording`, leave to go on
/// from, but for the log's own digest; or why they leave nothing, in one
/// clause.
#[allow(clippy::too_many_lines)]
pub(super) fn left(
    lines: &[log::Line],
    recording: &Path,
    regime: Option<&Regime>,
) -> Result<Resume, String> {
    // What was taken back is no part of it.
    let (every, lines) = (lines, &*log::holding(lines));
    let Some(Event::SessionStart {
        opened,
        model,
        resumed_from,
        cwd,
        levers,
        mcp_servers,
        ..
    }) = lines.first().map(|line| &line.event)
    else {
        return Err("it does not begin with its session".to_owned());
    };
    let kept = |sha256: &str| kept_text(recording, sha256);
    let mut before = began_with(lines, recording)
        .ok_or("what the session started with is not kept beside its log")?;
    let turns_before = resumed_from.as_ref().map_or(0, |from| from.turns);
    let asked = lines.iter().rev().find_map(|line| match &line.event {
        Event::Ask { turn, .. } => Some(*turn),
        _ => None,
    });
    let standing = projection::standing((lines, every), Some(recording))?;
    if asked.is_none() && standing.messages.is_empty() {
        return Err("nothing was asked in it".to_owned());
    }
    // The turn that comes back to the operator whole: it is no part of the
    // conversation, so the next ask is that turn.
    let gone = standing.gone;
    let turns = gone.map_or(asked.unwrap_or(turns_before), |turn| turn - 1);
    let mut words = Words::of(lines, &standing, (&mut before, recording));
    words.stopped(&standing);
    words.back.extend(taken_back_last(every));
    let (object, tangent, undelivered) = memory(lines, &kept, regime, (&before, turns_before))?;
    // It forked after a turn that comes back whole, whose number the next ask
    // takes: that one is in the tangent (#1214).
    let tangent = tangent.map(|open| {
        let at = (open.at_turn().min(turns), open.at_version());
        Tangent::reopened(open.id(), at, open.prefix_at_open())
    });
    let (meditated_at, refilled_in) = last_refill(lines, &before);
    let (ended, left_running) = background(lines, &standing, recording);
    // A tangent's close took the last turn before this session along, where
    // that turn was in it.
    let closes = |line: &log::Line| matches!(line.event, Event::TangentClose { .. });
    let open = before.tangent.as_ref();
    if open.is_some_and(|open| open.at_turn() < turns_before) && lines.iter().any(closes) {
        before.cut_short = false;
    }
    let untold = resumed_from.is_some() && !told(lines, &before, &standing);
    let mut notices = before.notices;
    notices.retain(|text| !words.noted.contains(text));
    notices.extend(ended);
    notices.extend(told_of_commands(lines, &standing));
    let said = std::mem::take(&mut words.said);
    let still = |call: &Showing| {
        let messages = &mut standing.messages.iter();
        messages.any(|message| call.shown_in(message, &str::to_owned))
    };
    let mut calls: Vec<Showing> = before.calls.into_iter().filter(still).collect();
    calls.extend(super::carry::carried_calls(
        lines,
        u64::MAX,
        (&standing.messages, &[]),
    ));
    let mut recordings = before.recordings;
    let here = std::fs::canonicalize(recording).unwrap_or_else(|_| recording.to_path_buf());
    recordings.push(here.to_string_lossy().into_owned());
    Ok(Resume {
        object: object.filter(|object| object.entries().next().is_some()),
        returned: words.returned(recording),
        phase: super::carry::carried_phase(lines, u64::MAX),
        model: asked_last(lines).unwrap_or(model).to_owned(),
        window: window(levers.as_ref(), lines),
        effort: log::effort_at_the_end(lines).map(str::to_owned),
        undelivered,
        recorded: recorded(lines),
        worktree_at_start: worktree_at_start(lines, recording),
        cwd: cwd.clone(),
        mcp_servers: mcp_servers.clone().unwrap_or_default(),
        beside: Beside {
            said,
            answered: Some(standing.answered),
            changes: pending(lines, before.changes),
            notices,
            cut_short: standing.cut_short || (untold && before.cut_short),
            left_running: left_running || (untold && before.left_running),
            tangent,
            measured: measured(lines, before.measured),
            meditated_at,
            refilled_in,
            calls,
            recordings,
        },
        log_sha256: String::new(),
        opened: *opened,
        last_seq: lines.last().map_or(0, |line| line.seq),
        turns,
        tangents: resumed_from.as_ref().map_or(0, |from| from.tangents)
            + lines
                .iter()
                .filter(|line| matches!(line.event, Event::TangentOpen { .. }))
                .count() as u64,
        standing,
    })
}

/// What a session goes back to when its last turn is taken back (#1180): its
/// conversation, the one that an open tangent's close goes back to, and working
/// memory with that tangent.
pub(super) struct Before {
    pub(super) trunk: Vec<Message>,
    pub(super) object: Option<WorkingObject>,
    pub(super) tangent: Option<(Tangent, Vec<Message>)>,
    /// The turns that left nothing in the conversation: what was told in one of
    /// them was told to nobody.
    pub(super) nothing: BTreeSet<u32>,
}

/// [`Before`], read off `lines`: the ones of the session's own log that hold
/// without the turn. `recording` is its own, where it keeps one.
///
/// # Errors
///
/// In one clause, why they do not say it.
pub(super) fn before(
    lines: &[log::Line],
    recording: Option<&Path>,
    regime: Option<&Regime>,
) -> Result<Before, String> {
    let at_rest = projection::at_rest(lines, recording)?;
    let nowhere = Path::new("");
    let began_with = began_with(lines, recording.unwrap_or(nowhere))
        .ok_or("what the session started with is not kept beside its log")?;
    let turns_before = match lines.first().map(|line| &line.event) {
        Some(Event::SessionStart {
            resumed_from: Some(from),
            ..
        }) => from.turns,
        _ => 0,
    };
    let kept = |sha256: &str| kept_text(recording?, sha256);
    let (object, tangent, _) = memory(lines, &kept, regime, (&began_with, turns_before))?;
    Ok(Before {
        trunk: at_rest.trunk,
        object,
        tangent: tangent.zip(at_rest.fork_point),
        nothing: asked(lines)
            .filter(|turn| !at_rest.joined.contains(turn))
            .collect(),
    })
}

/// The turns that were asked in `lines`.
fn asked(lines: &[log::Line]) -> impl Iterator<Item = u32> {
    lines.iter().filter_map(|line| match &line.event {
        Event::Ask { turn, .. } => Some(*turn),
        _ => None,
    })
}

/// What the operator had said in the turn that they took back last (#1180),
/// each by the line that they said it on: it was in the box when the log
/// stopped, unless they said something since.
fn taken_back_last(lines: &[log::Line]) -> BTreeMap<u64, Said> {
    let last = lines.iter().rposition(|line| {
        matches!(
            line.event,
            Event::Ask { steer: None, .. } | Event::Steer { .. } | Event::TurnUndone { .. }
        )
    });
    let Some((at, Event::TurnUndone { from, .. })) = last.map(|at| (at, &lines[at].event)) else {
        return BTreeMap::new();
    };
    let (mut back, mut held) = (BTreeMap::new(), BTreeMap::new());
    for line in log::holding(&lines[..at]).iter() {
        match &line.event {
            Event::Ask { text, files, .. } if line.seq == *from => {
                back.insert(line.seq, as_logged(text, files.as_ref()));
            }
            // It may have been sent before the turn that it joined began.
            Event::Steer { text, files, .. } => {
                held.insert(line.seq, as_logged(text, files.as_ref()));
            }
            Event::Steered { steer, .. } if line.seq > *from => {
                back.extend(held.remove(steer).map(|said| (*steer, said)));
            }
            _ => {}
        }
    }
    back
}

/// What stood beside the conversation that a session started with, as the
/// first of `lines` names it: nothing, where it started with none, or where a
/// build from before log v58 carried it. `None`, when it is not kept.
fn began_with(lines: &[log::Line], recording: &Path) -> Option<Beside> {
    let sha256 = match &lines.first()?.event {
        Event::SessionStart {
            resumed_from: Some(from),
            ..
        } => Some(&from.beside_sha256),
        Event::SessionStart {
            carried_from: Some(from),
            ..
        } => from.beside_sha256.as_ref(),
        _ => None,
    };
    sha256.map_or(Some(Beside::default()), |sha256| {
        Beside::read(&kept_text(recording, sha256)?)
    })
}

/// Whether an answered request had held the end of the conversation that a
/// session started with, as what is kept as `sha256` says.
pub(super) fn answered(recording: &Path, sha256: &str) -> Option<bool> {
    Beside::read(&kept_text(recording, sha256)?)?.answered
}

/// What stands beside `trunk`, the conversation that a meditation kept, for a
/// session that is carried from it, `lines` the ones before that meditation;
/// and what the operator said that the new session does not hold, which comes
/// back to them as it does where a session goes on from another's end. That is
/// the message of a turn that the meditation cut, unless the turn is a `ride`:
/// what rode on, with the `steer` lines of what joined it after the meditation,
/// and whether an answer followed it. And it is what they said at the end of
/// either with no answer to it, which is taken out of there: the server may
/// refuse it (#1200). A clear or a wrap of theirs that no request had carried yet
/// is put into `trunk`.
///
/// A log that does not walk leaves nothing but what the next message tells.
pub(super) fn carried(
    lines: &[log::Line],
    recording: &Path,
    trunk: &mut Vec<Message>,
    ride: Option<(&mut Vec<Message>, Vec<u64>, bool)>,
) -> (Beside, Vec<Returned>) {
    let rides = ride.is_some();
    let Some((standing, nothing)) =
        projection::before_a_carry(lines, Some(recording), trunk, rides)
    else {
        let beside = Beside {
            notices: super::shell::untold(lines, &BTreeSet::new()),
            ..Beside::default()
        };
        return (beside, Vec::new());
    };
    let mut before = began_with(lines, recording).unwrap_or_default();
    let mut words = Words::of(lines, &standing, (&mut before, recording));
    let mut notices = before.notices;
    notices.retain(|text| !words.noted.contains(text));
    notices.extend(super::shell::untold(lines, &nothing));
    // A refill made before log v56 listed them, and the trunk ends without.
    if !super::refused::unsaid(trunk, standing.unheard.len()).is_empty() {
        words.stopped(&standing);
        notices.extend(told_with(&standing.unheard));
    }
    let mut answered = standing.answered;
    if let Some((riding, joined, followed)) = ride {
        if followed || !super::refused::last_calls(riding).is_empty() {
            answered = followed;
        }
        let unsaid = if followed {
            Vec::new()
        } else {
            super::refused::unsaid(riding, riding.len())
        };
        notices.extend(told_with(&unsaid));
        // What was held at the meditation joined the turn last. It rides on, or
        // comes back by its own line.
        let held = |steer: &&u64| words.held.contains_key(steer);
        let first = unsaid.len().saturating_sub(joined.len());
        let by_a_line = first..first + joined.iter().filter(held).count();
        let unsaid = unsaid.iter().enumerate();
        let unsaid = unsaid.filter(|(at, _)| !by_a_line.contains(at));
        words
            .given_back
            .extend(unsaid.map(|(_, said)| as_sent(said)));
        if followed {
            words.held.retain(|steer, _| !joined.contains(steer));
        }
    }
    let said = std::mem::take(&mut words.said).into_iter();
    let beside = Beside {
        said: said.map(|(_, text)| (0, text)).collect(),
        answered: Some(answered),
        notices,
        ..Beside::default()
    };
    (beside, words.returned(recording))
}

/// The notes of `messages` that tell of a command of the operator's.
fn told_with(messages: &[Message]) -> impl Iterator<Item = String> {
    let notes = messages.iter().flat_map(|message| &message.notes);
    notes.filter(|note| super::shell::is_note(note)).cloned()
}

/// What the next message tells the model of the commands that the operator ran
/// ([`super::shell::untold`]). What a message told that comes back, as
/// `standing` has it, is told again.
fn told_of_commands(lines: &[log::Line], standing: &Standing) -> Vec<String> {
    let nothing = asked(lines).filter(|turn| !standing.joined.contains(turn));
    let mut notes = super::shell::untold(lines, &nothing.collect());
    notes.extend(told_with(&standing.unheard));
    notes
}

/// Whether a message of this log told the model where the session before it
/// had stopped, which `before` says, and stands in the conversation, as
/// `standing` has it: its turn joined it, and no tangent's close took it.
fn told(lines: &[log::Line], before: &Beside, standing: &Standing) -> bool {
    let note = super::session::resumed_note(before.cut_short, before.left_running);
    let (mut told, mut at_open) = (false, false);
    for line in lines {
        match &line.event {
            Event::Notice { turn, text, .. } if standing.joined.contains(turn) => {
                told |= *text == note;
            }
            Event::TangentOpen { .. } => at_open = told,
            Event::TangentClose { .. } => told = at_open,
            _ => {}
        }
    }
    told
}

/// The turn of the last meditation, and the phase whose ground rules its
/// refill carried in the head: this log's last; or the one that the session
/// was carried with, or that stood `before` it went on from another's end.
fn last_refill(lines: &[log::Line], before: &Beside) -> (u32, Option<String>) {
    let of = |document: &Option<log::PhaseDocument>| {
        document.as_ref().map(|document| document.name.clone())
    };
    let own = lines.iter().rev().find_map(|line| match &line.event {
        Event::Meditation {
            at_turn,
            phase_document,
            ..
        } => Some((*at_turn, of(phase_document))),
        Event::SessionStart {
            carried_from: Some(_),
            phase_document,
            ..
        } => Some((before.meditated_at, of(phase_document))),
        _ => None,
    });
    own.unwrap_or_else(|| (before.meditated_at, before.refilled_in.clone()))
}

/// The worktree's files when the conversation of `lines` began, by path to
/// digest, as the first line names them.
pub(super) fn worktree_at_start(
    lines: &[log::Line],
    recording: &Path,
) -> Option<BTreeMap<String, String>> {
    let Event::SessionStart {
        worktree_start_sha256: Some(sha256),
        ..
    } = &lines.first()?.event
    else {
        return None;
    };
    serde_json::from_str(&kept_text(recording, sha256)?).ok()
}

/// The text kept as `sha256` in `recording`, when it is there and is those
/// bytes.
pub(super) fn kept_text(recording: &Path, sha256: &str) -> Option<String> {
    let bytes = std::fs::read(recording.join("files").join(sha256)).ok()?;
    (crate::digest::sha256_hex(&bytes) == sha256)
        .then(|| String::from_utf8(bytes).ok())
        .flatten()
}

/// A message of the operator's: its words, and the files attached to it. The
/// bytes of one that a line names are in the recording. A message with no line
/// at hand has them itself, as the model was sent them.
type Said = (String, Vec<(log::RecordedFile, Option<Vec<u8>>)>);

/// `text` with the `files` that its line names.
fn as_logged(text: &str, files: Option<&Vec<log::RecordedFile>>) -> Said {
    let files = files.into_iter().flatten().cloned();
    let files = files.map(|file| (file, None)).collect();
    (text.to_owned(), files)
}

/// `message`, of which no line is at hand.
fn as_sent(message: &Message) -> Said {
    let pictures = super::attach::pictures(message).into_iter();
    let files = pictures.map(|(file, bytes)| (file, Some(bytes)));
    (message.content.clone(), files.collect())
}

/// What the operator said in a log, and what became of it.
#[derive(Default)]
struct Words {
    /// What a turn that joined the conversation was asked, or took while it
    /// ran, each with its turn, in order: from the sessions before, and from
    /// this log.
    said: Vec<(u32, String)>,
    /// Where the open tangent began: the last turn before it, and its line, 0
    /// for one that a session before had opened.
    opened: Option<(u32, u64)>,
    /// What comes back to them, each by the line that they said it on: what
    /// the turn was asked and took that comes back whole, and what no answered
    /// request has held at the conversation's end.
    unsaid: BTreeMap<u64, Said>,
    /// What they said while a turn ran that is held still, by its `steer`
    /// line.
    held: BTreeMap<u64, Said>,
    /// What came back to them since they last said anything, by the same: it
    /// was in the box when the log stopped, or the server had refused it in a
    /// turn that stays without it.
    back: BTreeMap<u64, Said>,
    /// The same, of what an earlier session gave back.
    given_back: Vec<Said>,
    /// What they had said in a resumed turn (#1151) that comes back whole. It
    /// follows the turn's ask, the first of its log, which holds no line of it.
    rode: Vec<Said>,
    /// The notes told with what the conversation holds.
    noted: BTreeSet<String>,
    /// Whether a turn that finished a step kept what the server refused in
    /// it, as before log v56.
    kept_whole: bool,
    /// Where what no answered request has held begins in `said`, and what they
    /// sent of that while a turn ran, by the same as `held`.
    unheard: usize,
    joined: BTreeMap<u64, Said>,
    /// The trunk's latest request, with whether the server refused it.
    latest: Option<u64>,
    refused: bool,
}

impl Words {
    /// Those of `lines`, a log whose conversation is `standing`, after what was
    /// said in the sessions `before` it, which is taken from there.
    fn of(
        lines: &[log::Line],
        standing: &Standing,
        (before, recording): (&mut Beside, &Path),
    ) -> Self {
        let mut words = Self {
            unheard: before.said.len(),
            said: std::mem::take(&mut before.said),
            opened: before.tangent.as_ref().map(|open| (open.at_turn(), 0)),
            ..Self::default()
        };
        for line in lines {
            words.line(line, standing, recording);
        }
        words
    }

    /// One line of the log, whose conversation is `standing`.
    fn line(&mut self, line: &log::Line, standing: &Standing, recording: &Path) {
        let gone = standing.gone;
        match &line.event {
            Event::SessionStart { version, .. } => self.kept_whole = *version < 56,
            Event::AskReturned { text, files } => {
                self.given_back.push(as_logged(text, files.as_ref()));
            }
            Event::EarlierLeftOut {
                said: Some(said),
                files,
                ..
            } => {
                // It was the last that they had said, unless its turn left nothing.
                let held = self.said.len().saturating_sub(said.len());
                if self.said[held..].iter().map(|(_, text)| text).eq(said) {
                    self.said.truncate(held);
                    self.unheard = self.unheard.min(held);
                }
                // The line does not say which of them had which file.
                let mut files = files.as_ref();
                let said = said.iter().map(|text| as_logged(text, files.take()));
                self.given_back.extend(said);
            }
            Event::Ask {
                turn,
                text,
                files,
                steer,
                resumed,
                ..
            } => {
                // An ask that was a held message is nothing they said since,
                // and neither is one that goes on by itself.
                if let Some(steer) = steer {
                    self.held.remove(steer);
                } else if resumed.is_none() {
                    self.said_since();
                }
                // What they had said in a resumed turn (#1151), of which this
                // log has no line. An answer had followed it, or it came back.
                let rode = resumed.as_ref().and_then(|resumed| {
                    let rode = kept_text(recording, &resumed.steps_sha256)?;
                    crate::client::shape::messages_of_json(&rode).ok()
                });
                let rode = rode.into_iter().flatten();
                let rode = rode.filter(|message| message.role == crate::client::shape::Role::User);
                if gone == Some(*turn) {
                    let at = steer.unwrap_or(line.seq);
                    self.unsaid.insert(at, as_logged(text, files.as_ref()));
                    self.rode = rode.map(|message| as_sent(&message)).collect();
                    return;
                }
                // A turn that left nothing had the page's mark (#1200).
                if !standing.joined.contains(turn) {
                    return;
                }
                self.said.push((*turn, text.clone()));
                if resumed.is_some() {
                    self.said
                        .extend(rode.map(|message| (*turn, message.content)));
                    self.unheard = self.said.len();
                }
            }
            Event::Steer { text, files, .. } => {
                self.said_since();
                self.held.insert(line.seq, as_logged(text, files.as_ref()));
            }
            Event::Steered { turn, steer } => {
                if let Some(said) = self.held.remove(steer) {
                    if gone == Some(*turn) {
                        self.unsaid.insert(*steer, said);
                    } else if standing.joined.contains(turn) {
                        self.said.push((*turn, said.0.clone()));
                        self.joined.insert(*steer, said);
                    }
                }
            }
            Event::SteerReturned { steer } => {
                if let Some(said) = self.held.remove(steer) {
                    self.back.insert(*steer, said);
                }
            }
            Event::Notice { turn, text, .. } if standing.joined.contains(turn) => {
                self.noted.insert(text.clone());
            }
            Event::Request {
                lane: log::Lane::Trunk,
                ..
            } => (self.latest, self.refused) = (Some(line.seq), false),
            Event::Response { to_request, .. } if Some(*to_request) == self.latest => self.heard(),
            Event::Cancelled {
                request, partial, ..
            } if Some(*request) == self.latest && !partial.is_empty() => self.heard(),
            Event::RequestFailed { request, .. } if Some(*request) == self.latest => {
                self.refused = log::not_taken(&line.event);
            }
            Event::TurnSettled { .. } => self.settled(),
            // They had said the turn's own words since, which are in the box now.
            Event::TurnUndone { .. } => self.said_since(),
            Event::Meditation {
                earlier_left_out: Some(true),
                ..
            } => self.said.clear(),
            Event::TangentOpen { at_turn, .. } => self.opened = Some((*at_turn, line.seq)),
            Event::TangentClose { .. } => self.closed(),
            _ => {}
        }
    }

    /// A tangent is closed, and what was said in it left the conversation.
    fn closed(&mut self) {
        let Some((turn, at)) = self.opened.take() else {
            return;
        };
        self.said.retain(|(said, _)| *said <= turn);
        self.joined.retain(|steer, _| *steer < at);
    }

    /// The server answered a request, which held all that they had said.
    fn heard(&mut self) {
        self.unheard = self.said.len();
        self.joined.clear();
    }

    /// A turn is over. Where the server refused its last request, what no
    /// answered one had held is left out of what they said, as the session
    /// leaves it out ([`super::refused`]). It comes back to them, unless they
    /// said something since.
    fn settled(&mut self) {
        if self.refused && !self.kept_whole {
            self.said.truncate(self.unheard);
            self.back.append(&mut self.joined);
        }
    }

    /// The log stops, and its conversation is `standing`. What no answered
    /// request has held at its end comes back to them, refused or not. The
    /// session may have begun with it, and holds no line of it then: one that
    /// was carried before log v58, or one whose server has refused a request
    /// that held it.
    fn stopped(&mut self, standing: &Standing) {
        let began_with = standing.unheard.len().saturating_sub(self.joined.len());
        self.unheard = self.unheard.saturating_sub(began_with);
        let began_with = standing.unheard[..began_with].iter();
        self.given_back.extend(began_with.map(as_sent));
        if self.refused || !standing.unheard.is_empty() {
            self.said.truncate(self.unheard);
            self.unsaid.append(&mut self.joined);
        }
    }

    /// They said something, so what had come back before it was in the box
    /// then, and is not any more.
    fn said_since(&mut self) {
        self.back.clear();
        self.given_back.clear();
    }

    /// What comes back to them, in the order they said it, each file read
    /// back from `recording`.
    fn returned(self, recording: &Path) -> Vec<Returned> {
        let mut unsent = self.unsaid;
        unsent.extend(self.back);
        unsent.extend(self.held);
        let mut unsent = unsent.into_values();
        let resumed = (!self.rode.is_empty()).then(|| unsent.next());
        self.given_back
            .into_iter()
            .chain(resumed.flatten())
            .chain(self.rode)
            .chain(unsent)
            // A blank one had a picture alone, which stands with another here.
            .filter(|(text, files)| !text.trim().is_empty() || !files.is_empty())
            .map(|(text, files)| Returned {
                text,
                files: files
                    .into_iter()
                    .map(|(file, bytes)| {
                        let kept = || {
                            let bytes = std::fs::read(recording.join(&file.path)).ok()?;
                            (crate::digest::sha256_hex(&bytes) == file.sha256).then_some(bytes)
                        };
                        let bytes = bytes.or_else(kept);
                        (file, bytes)
                    })
                    .collect(),
            })
            .collect()
    }
}

/// The operator's changes to working memory that no meditation has addressed
/// (#150), from those that were waiting before the log began, `before`: each
/// edit and flag, but for the ones a meditation's line leaves out of its
/// `unaddressed`.
pub(super) fn pending(lines: &[log::Line], before: Vec<Pending>) -> Vec<Pending> {
    let mut changes = before;
    for line in lines {
        match &line.event {
            Event::Patch {
                lane: Some(lane),
                op: log::PatchOp::Supersede,
                entry,
                ..
            } if lane == OPERATOR => changes.push(Pending {
                entry: entry.id.clone(),
                kind: "edit",
                note: None,
            }),
            // The model's correction, which they accepted, is no edit.
            Event::Correction {
                outcome: log::SuggestionOutcome::Accepted,
                entry: Some(entry),
                ..
            } => changes.retain(|change| change.kind != "edit" || change.entry != *entry),
            Event::Flag { entry, note, .. } => changes.push(Pending {
                entry: entry.clone(),
                kind: "flag",
                note: Some(note.clone()),
            }),
            Event::Meditation { unaddressed, .. } => {
                let left = unaddressed.clone().unwrap_or_default();
                changes.retain(|change| left.contains(&change.entry));
            }
            _ => {}
        }
    }
    changes
}

/// What the next message tells the model of the background commands that
/// ended (#614), and whether one had not when the log stopped. A command told
/// of is one that a note names whose turn joined the conversation, as
/// `standing` has it.
fn background(lines: &[log::Line], standing: &Standing, recording: &Path) -> (Vec<String>, bool) {
    use super::background::{Job, OUTPUT_MOST, Status, end_of, id_tag, notification};
    let mut jobs: BTreeMap<&str, (Job, bool)> = BTreeMap::new();
    let mut notes = Vec::new();
    for line in lines {
        match &line.event {
            Event::ToolCall {
                background: Some(id),
                arguments,
                cwd,
                ..
            } => {
                let command = serde_json::from_str::<Value>(arguments)
                    .ok()
                    .and_then(|arguments| arguments["command"].as_str().map(str::to_owned))
                    .unwrap_or_default();
                let job = Job {
                    id: id.clone(),
                    command,
                    cwd: cwd.clone().unwrap_or_default(),
                    // Of the session that ran it, and no process of this one.
                    pid: 0,
                    output: std::path::PathBuf::new(),
                    status_file: std::path::PathBuf::new(),
                    status: Status::Running,
                    exit: None,
                    stopping: false,
                    outgrown: false,
                    listed: None,
                    pid_shown: None,
                };
                jobs.insert(id, (job, false));
            }
            Event::BackgroundEnded {
                job,
                status,
                exit,
                files,
            } => {
                let Some((job, ended)) = jobs.get_mut(job.as_str()) else {
                    continue;
                };
                *ended = true;
                job.status = match status {
                    log::BackgroundStatus::Completed => Status::Completed,
                    log::BackgroundStatus::Failed => Status::Failed,
                    log::BackgroundStatus::Cancelled => Status::Cancelled,
                };
                job.exit = exit.and_then(|code| i32::try_from(code).ok());
                let kept = files.iter().flatten().next();
                job.outgrown = job.status == Status::Cancelled
                    && kept.is_some_and(|file| file.bytes > OUTPUT_MOST);
                let output = kept.map(|file| {
                    let at = recording.join(&file.path);
                    std::fs::canonicalize(&at).unwrap_or(at)
                });
                job.output = output.unwrap_or_default();
                notes.push((id_tag(&job.id), notification(job, &end_of(&job.output))));
            }
            Event::Notice { turn, text, .. } if standing.joined.contains(turn) => {
                notes.retain(|(id, _)| !text.contains(id));
            }
            _ => {}
        }
    }
    (
        notes.into_iter().map(|(_, note)| note).collect(),
        jobs.values().any(|(_, ended)| !ended),
    )
}

/// The model that the operator last changed to (#1182), when they changed it.
fn asked_last(lines: &[log::Line]) -> Option<&str> {
    lines.iter().rev().find_map(|line| match &line.event {
        Event::ModelChanged { to, .. } => Some(to.as_str()),
        _ => None,
    })
}

/// The context window of a session whose start has `levers`: what they say
/// was declared and in force ([`super::served::in_force`]), and what the last
/// change of model says since.
fn window(levers: Option<&BTreeMap<String, String>>, lines: &[log::Line]) -> Window {
    let lever = |name: &str| {
        levers
            .and_then(|levers| levers.get(name))
            .map_or("", String::as_str)
    };
    let first = |said: &str| said.split(':').next()?.parse().ok();
    let started = lever("step_and_output_limits").split_once(":clamped:");
    let changed = lines.iter().rev().find_map(|line| match line.event {
        Event::ModelChanged { window, .. } => Some(window),
        _ => None,
    });
    Window {
        named: first(lever(super::served::CONTEXT_WINDOW)),
        last: changed.or_else(|| first(started?.1)),
    }
}

/// What the last trunk request came to, as the server measured it, with the
/// session's own estimate of it: what the next request is sized from (#588).
/// `before` is what the session started with. A pre-warm sends the trunk that
/// the next request will (#504), so its length counts too. A tangent's close
/// goes back to what stood before it opened.
fn measured(lines: &[log::Line], before: Option<(u64, u64)>) -> Option<(u64, u64)> {
    let mut sized: Option<(u64, u64)> = None;
    let mut measured = before;
    let mut at_open = None;
    for line in lines {
        match &line.event {
            Event::Request {
                lane: log::Lane::Trunk | log::Lane::Warm,
                sized_tokens,
                ..
            } => sized = sized_tokens.map(|tokens| (line.seq, tokens)),
            Event::Response {
                to_request,
                timings,
                usage,
                ..
            } => {
                let prompt = timings
                    .as_ref()
                    .filter(|timings| timings.prompt_n.is_some() || timings.cache_n.is_some())
                    .map(|timings| timings.prompt_n.unwrap_or(0) + timings.cache_n.unwrap_or(0))
                    .or_else(|| usage.as_ref().map(|usage| usage.prompt_tokens));
                if let (Some((request, estimate)), Some(prompt)) = (sized, prompt)
                    && request == *to_request
                {
                    measured = Some((prompt, estimate));
                }
            }
            Event::TangentOpen { .. } => at_open = measured,
            Event::TangentClose { .. } => measured = at_open,
            _ => {}
        }
    }
    measured
}

/// Each turn that a self-capture reminder counts (#609), and whether the
/// model recorded something in it.
fn recorded(lines: &[log::Line]) -> Vec<(u32, bool)> {
    let mut turns = Vec::new();
    let mut recorded = false;
    for line in lines {
        match &line.event {
            Event::Capture {
                fork: None,
                tool,
                outcome,
                ..
            } if tool == crate::capture::tools::CaptureTool::UpdateRecord.tag() => {
                recorded |= outcome == "recorded";
            }
            Event::TurnSettled {
                turn,
                reason: log::SettleReason::Final | log::SettleReason::MaxSteps,
            } => turns.push((*turn, std::mem::take(&mut recorded))),
            _ => {}
        }
    }
    turns
}

/// Working memory as `lines` leave it, the tangent still open over it, and
/// each fork's change since the last ask. It starts from the dump that the
/// last meditation kept, or the one the session started with, and each line
/// after it does what it did.
///
/// # Errors
///
/// When the session was carried with a working memory that is not beside its
/// log, and no meditation has kept one since.
#[allow(clippy::type_complexity)]
fn memory(
    lines: &[log::Line],
    kept: &dyn Fn(&str) -> Option<String>,
    regime: Option<&Regime>,
    (before, turns_before): (&Beside, u32),
) -> Result<
    (
        Option<WorkingObject>,
        Option<Tangent>,
        Vec<(log::PatchOp, String, String)>,
    ),
    String,
> {
    let Some(regime) = regime else {
        // Nothing keeps it, and nothing reads it but whether there is any.
        let held = lines
            .iter()
            .any(|line| matches!(line.event, Event::Patch { .. }));
        return if held {
            Err("it holds working memory, and a session with no regimen keeps none".to_owned())
        } else {
            Ok((None, None, Vec::new()))
        };
    };
    let dump = |sha256: &str| WorkingObject::from_dump(regime.clone(), &kept(sha256)?).ok();
    let from_a_dump = lines.iter().enumerate().rev().find_map(|(at, line)| {
        let sha256 = match &line.event {
            Event::Meditation { object_sha256, .. } => object_sha256.as_deref(),
            Event::SessionStart {
                carried_from: Some(from),
                ..
            } => from
                .rerooted
                .as_ref()
                .and_then(|rerooted| rerooted.object_sha256.as_deref())
                .or(from.object_sha256.as_deref()),
            Event::SessionStart {
                resumed_from: Some(from),
                ..
            } => from.object_sha256.as_deref(),
            _ => None,
        }?;
        Some((at, dump(sha256)?))
    });
    if from_a_dump.is_none()
        && matches!(
            lines.first().map(|line| &line.event),
            Some(Event::SessionStart {
                carried_from: Some(from),
                ..
            }) if from.object_sha256.is_some()
        )
    {
        return Err(
            "the working memory that the session was carried with is not kept beside its log"
                .to_owned(),
        );
    }
    let (at, object) = from_a_dump.map_or_else(
        || (None, WorkingObject::open(regime.clone())),
        |(at, object)| (Some(at), object),
    );
    let mut folding = Folding {
        object,
        turn: turns_before,
        tangent: before.tangent.clone(),
        forks: BTreeMap::new(),
        placed: BTreeMap::new(),
        undelivered: Vec::new(),
    };
    for (index, line) in lines.iter().enumerate() {
        // The dump that the session started with holds what came along with
        // the conversation, and more of each entry than its line says.
        let came_along = matches!(
            line.event,
            Event::Patch {
                carried: Some(true),
                ..
            }
        );
        folding.line(line, at.is_none_or(|at| index > at && !came_along));
    }
    Ok((Some(folding.object), folding.tangent, folding.undelivered))
}

/// Working memory while a log's lines are folded into it.
struct Folding {
    object: WorkingObject,
    /// The latest turn.
    turn: u32,
    tangent: Option<Tangent>,
    /// Each fork's lane and the turn it follows, by its line.
    forks: BTreeMap<u64, (log::Lane, u32)>,
    /// How many patches each lane, or each fork, has made in a turn: a
    /// line does not say where in its answer a patch stood, and they are
    /// logged in that order.
    placed: BTreeMap<(u32, String, Option<String>), u32>,
    undelivered: Vec<(log::PatchOp, String, String)>,
}

impl Folding {
    /// One line of the log; its change to working memory is made only when
    /// `counts`, the dump that was started from holding every one before.
    fn line(&mut self, line: &log::Line, counts: bool) {
        match &line.event {
            Event::Ask { turn, .. } => {
                self.turn = *turn;
                self.undelivered.clear();
            }
            Event::Fork { lane, of_turn, .. } => {
                self.forks.insert(line.seq, (*lane, *of_turn));
            }
            Event::Patch { .. } if counts => self.patch(&line.event),
            Event::Correction {
                outcome: log::SuggestionOutcome::Accepted,
                entry: Some(entry),
                ..
            } if counts => {
                if let Ok(id) = EntryId::new(entry)
                    && self
                        .object
                        .entry(&id)
                        .is_some_and(|entry| entry.supersedes.is_some() && entry.state.is_live())
                {
                    let _ = self.object.originate(&id, Origin::Corrected);
                }
            }
            Event::TangentOpen { id, at_turn, .. } => {
                self.tangent = Tangent::open(&self.object, id, *at_turn).ok();
            }
            Event::TangentClose {
                at_turn,
                kept,
                dropped,
                parked,
                ..
            } => {
                let ruled = [
                    (kept, Disposition::Keep),
                    (dropped, Disposition::Drop),
                    (parked, Disposition::Park),
                ];
                let map = ruled
                    .iter()
                    .flat_map(|(ids, ruling)| ids.iter().map(move |id| (id, *ruling)))
                    .filter_map(|(id, ruling)| Some((EntryId::new(id).ok()?, ruling)))
                    .collect();
                if let Some(tangent) = self.tangent.take()
                    && counts
                {
                    let _ = tangent.close(&mut self.object, *at_turn, &map);
                }
            }
            _ => {}
        }
    }

    /// A `patch` line's change, made as the session made it, and what its line
    /// says of where the words came from.
    fn patch(&mut self, change: &Event) {
        let Event::Patch {
            fork,
            lane,
            op,
            entry,
            supersedes,
            tangent,
            refuted,
            ..
        } = change
        else {
            return;
        };
        let (made_in, by) = match fork.and_then(|fork| self.forks.get(&fork)) {
            Some((lane, turn)) => (*turn, lane.tag().to_owned()),
            None => (self.turn, lane.clone().unwrap_or_default()),
        };
        // One that was taken back while an entry made in it stays (#1180) is none.
        let open = self.tangent.as_ref().map(Tangent::id);
        let tangent = tangent.clone().filter(|id| open == Some(id.as_str()));
        let from = fork.map(|fork| format!("f/{fork}"));
        let place = self
            .placed
            .entry((made_in, by.clone(), from.clone()))
            .or_default();
        let provenance = Provenance {
            turn: made_in,
            lane: by,
            fork: from,
            tangent,
            index: *place,
        };
        *place += 1;
        let named = |id: &str| EntryId::new(id).ok();
        let Some(id) = named(&entry.id) else { return };
        let target = id.clone();
        let patch = match op {
            log::PatchOp::Add => Some(Patch::Add {
                id: id.clone(),
                content: entry.text.clone(),
                provenance,
            }),
            log::PatchOp::Supersede => {
                supersedes
                    .as_deref()
                    .and_then(named)
                    .map(|voids| Patch::Supersede {
                        id: id.clone(),
                        content: entry.text.clone(),
                        voids,
                        provenance,
                        refuted: refuted.as_ref().and_then(refutation),
                    })
            }
            log::PatchOp::Resolve => Some(Patch::Resolve { target, provenance }),
            log::PatchOp::Retire => Some(Patch::Retire { target, provenance }),
            log::PatchOp::Park => Some(Patch::Park { target, provenance }),
        };
        let Some(patch) = patch else { return };
        // What a session that tells the model of its forks' changes tells it
        // of: the entry each one changed, as it read before.
        let changed = match &patch {
            Patch::Add { .. } => None,
            Patch::Supersede { voids: changed, .. }
            | Patch::Resolve {
                target: changed, ..
            }
            | Patch::Retire {
                target: changed, ..
            }
            | Patch::Park {
                target: changed, ..
            } => Some(changed),
        };
        if let (Some(_), Some(changed)) = (fork, changed)
            && let Some(held) = self.object.entry(changed)
        {
            self.undelivered
                .push((*op, changed.as_str().to_owned(), held.content.clone()));
        }
        if self.object.apply(&patch).is_err() {
            return;
        }
        let Some(id) = self.object.canonical(&id) else {
            return;
        };
        if let Some(origin) = origin(*op, entry) {
            let _ = self.object.originate(&id, origin);
        }
        if let Some(checked) = entry.confirms.as_deref().and_then(named) {
            let _ = self.object.confirm(&id, &checked);
        }
    }
}

/// What a `patch` line says of where its entry's words came from (#1050).
fn origin(op: log::PatchOp, entry: &log::PatchEntry) -> Option<Origin> {
    if op == log::PatchOp::Add && entry.pinned == Some(true) {
        return Some(Origin::Pinned);
    }
    if let Some(from) = entry.kept_from.as_deref().and_then(KeptFrom::from_word) {
        return Some(Origin::Kept {
            from,
            tag: entry.category.clone(),
        });
    }
    entry
        .authority
        .as_deref()
        .and_then(Vouched::from_word)
        .map(Origin::Noted)
}

/// What a `patch` line says showed an entry wrong (#878).
fn refutation(refuted: &log::Refuted) -> Option<Refutation> {
    Some(Refutation {
        confidence: Confidence::new(i64::try_from(refuted.confidence).ok()?)?,
        because: refuted.because.clone(),
        pointer: refuted.pointer.clone(),
    })
}
