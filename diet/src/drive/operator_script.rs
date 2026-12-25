//! The operator script (#908): a run's log read back into a scenario that
//! holds every move its operator made -- the asks and their files, the
//! scoping marks, meditations, flags and edits, the phase moves and rulings,
//! the tangents, the operator's gestures (the app audit's page walk, F20),
//! and the end -- so `diet-drive scenario` can play them again.
//!
//! The script fixes the inputs, not what comes back. Each step keeps its
//! place (`place`, which the runner does not read): the turn it belongs to,
//! and for every ask after the first, the response it followed. A scenario's
//! steps run once the session has settled, so every derived move but a wrap
//! runs between turns; a background job, or a command of the operator's own,
//! that ended between turns, before the next move, is waited for, as the
//! operator's next move came after it.
//! Only the first ask is fixed: every later one was typed in
//! answer to what the model did, and a scripted run of it is not that
//! answer. The header lists the fixed asks (`fixed_asks`), and a person who
//! knows a later ask was written in advance adds its index.
//!
//! A move with no step here is refused, naming its line, and never
//! dropped: a stop, a call moved to the background, a tangent closed with more
//! than one ruling, a meditation declared with a phase move, a refused command that is not an ask, a keep
//! from an ask, a message sent while a turn ran, a command of the operator's
//! own that they stopped, an undo that the drive asked about and that they did
//! not go through with, a gesture whose line the runner would not find
//! again, a chip answered out of order, a fork queued mid-turn that fired
//! before the turn's next request (N4), and any other gesture serve admits
//! while a turn runs -- a keep, a flag, an edit, a retire, a chip's answer, a
//! command of the operator's own -- logged mid-turn (audit 14): a scripted
//! step runs between turns, so it is never moved after the turn.
//! One queued that fired at the gap derives as a fork posted then.
//!
//! A wrap made while a turn ran keeps its place in the turn (#1035): it says
//! how many requests the turn had sent, its turn's ask is not waited for, and
//! the turn's end is. Each wrap that was applied names the head digest of the
//! request that first carried it, which the replay's is compared with.
//!
//! A turn that the operator took back (#1180) is asked again and taken back
//! again. The step has what they said of its files where the drive asked first,
//! and every later move is read by the lines that hold.
//!
//! A ruling on the model's phase proposal derives naming no call (audit
//! 14): the runner rules the proposal pending then, as MCP's `rule_phase`
//! does, since a served model never reproduces the run's call ids. A step
//! that names a line by its call's id -- a keep, a fork or a wrap at a call
//! -- still finds it by that id, which only a substrate that reproduces the
//! run (a canned one) gives back.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde_json::{Map, Value, json};

/// Whether `line` is one of the operator's gestures serve admits while a
/// turn runs (#1038, #1113), and that has no step there: a keep, an edit or a
/// retire (the operator's `patch`), a flag, a chip's answer, or a command of
/// their own. An entry that a wrap wrote, one of `wrapping`, is the wrap's.
fn mid_turn_gesture(line: &Map<String, Value>, wrapping: &BTreeSet<&str>) -> bool {
    match text(line, "kind") {
        Some("flag" | "shell") => true,
        // The operator's answer; serve logs a chip let go or withdrawn itself.
        Some("suggestion" | "correction") => {
            matches!(text(line, "outcome"), Some("accepted" | "rejected"))
        }
        Some("patch") => {
            text(line, "lane") == Some("operator")
                && !entry_id(line).is_some_and(|id| wrapping.contains(id))
        }
        _ => false,
    }
}

/// The id of the entry that a `patch` line writes or retires.
fn entry_id(line: &Map<String, Value>) -> Option<&str> {
    let entry = line.get("entry").and_then(Value::as_object)?;
    text(entry, "id")
}

/// A run's operator moves, as a scenario's parts.
#[derive(Debug, Clone, PartialEq)]
pub struct Derived {
    /// The trunk's head as the run's `session.start` holds it, with what
    /// the replay's start adds again taken off: the instruction files'
    /// render (#559), read from the replay's worktree, and the fork ask
    /// set's priming (#598), from its regimen.
    pub head: String,
    /// The instruction files the run's start read, by path in its
    /// worktree: what a replay's worktree must hold for its head to match.
    pub instruction_files: Vec<String>,
    /// One `step` line per move, in the log's order.
    pub steps: Vec<Value>,
    /// The indices, among the asks, of those that are fixed: the first.
    pub fixed_asks: Vec<u64>,
    /// The operator's answer to each question of the drive's before a call, in
    /// order (the header's `approvals`).
    pub approvals: Vec<String>,
    /// Each file an ask attached: its place in the replay's worktree, and
    /// its path in the recording beside the log.
    pub files: BTreeMap<String, String>,
}

/// A move the scenario format cannot express, or a log that is not one to
/// derive from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// The line, by its `seq`, when one line is why.
    pub seq: Option<u64>,
    /// That line's kind.
    pub kind: Option<String>,
    /// Why.
    pub why: String,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.seq, &self.kind) {
            (Some(seq), Some(kind)) => write!(f, "line {seq} (`{kind}`): {}", self.why),
            _ => f.write_str(&self.why),
        }
    }
}

impl std::error::Error for Refusal {}

fn refused(line: &Map<String, Value>, why: impl Into<String>) -> Refusal {
    Refusal {
        seq: line.get("seq").and_then(Value::as_u64),
        kind: line.get("kind").and_then(Value::as_str).map(str::to_owned),
        why: why.into(),
    }
}

fn text<'a>(line: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    line.get(key).and_then(Value::as_str)
}

/// Every line of `log`, read as the log module reads it and then as JSON
/// objects.
fn lines_of(log: &str) -> Result<Vec<Map<String, Value>>, Refusal> {
    crate::formats::log::read(log).map_err(|why| Refusal {
        seq: None,
        kind: None,
        why: format!("the log does not read: {why}"),
    })?;
    log.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| match serde_json::from_str(line) {
            Ok(Value::Object(object)) => Ok(object),
            _ => Err(Refusal {
                seq: None,
                kind: None,
                why: "a log line is not an object".to_owned(),
            }),
        })
        .collect()
}

/// Working memory's live entries as the log's patches leave them, by id:
/// what a `pick` is written from.
#[derive(Default)]
struct Live(BTreeMap<String, String>);

impl Live {
    fn patched(&mut self, line: &Map<String, Value>) {
        let Some(entry) = line.get("entry").and_then(Value::as_object) else {
            return;
        };
        let (Some(id), content) = (text(entry, "id"), text(entry, "text")) else {
            return;
        };
        match text(line, "op") {
            Some("add") => {
                self.0
                    .insert(id.to_owned(), content.unwrap_or_default().to_owned());
            }
            Some("supersede") => {
                if let Some(old) = text(line, "supersedes") {
                    self.0.remove(old);
                }
                self.0
                    .insert(id.to_owned(), content.unwrap_or_default().to_owned());
            }
            Some(_) => {
                self.0.remove(id);
            }
            None => {}
        }
    }

    fn closed(&mut self, line: &Map<String, Value>) {
        for key in ["dropped", "parked"] {
            for id in line
                .get(key)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                self.0.remove(id);
            }
        }
    }

    /// The `pick` that names entry `id` alone: its text, when no other live
    /// entry holds it.
    fn pick(&self, id: &str, line: &Map<String, Value>) -> Result<String, Refusal> {
        let content = self
            .0
            .get(id)
            .ok_or_else(|| refused(line, format!("entry `{id}` is not live in working memory")))?;
        let holding = self
            .0
            .values()
            .filter(|other| other.contains(content.as_str()))
            .count();
        if content.is_empty() || holding != 1 {
            return Err(refused(
                line,
                format!("entry `{id}`'s text does not pick it alone among the live entries"),
            ));
        }
        // A leading `$` doubled, so the pick reads as text, not a bound name.
        Ok(if content.starts_with('$') {
            format!("${content}")
        } else {
            content.clone()
        })
    }
}

/// The line `seq` names among `before`, the lines logged before a gesture.
fn line_at(before: &[Map<String, Value>], seq: u64) -> Option<&Map<String, Value>> {
    before
        .iter()
        .find(|line| line.get("seq").and_then(Value::as_u64) == Some(seq))
}

/// How a gesture's step names the line `seq` (the app audit's page walk,
/// F20): a `tool_call` by its id, a `response` by its text -- as the runner
/// finds it again, the last such line among `before`.
fn line_pick(
    before: &[Map<String, Value>],
    seq: u64,
    gesture: &Map<String, Value>,
) -> Result<Value, Refusal> {
    let line = line_at(before, seq).ok_or_else(|| {
        refused(
            gesture,
            format!("it names line {seq}, which is not before it"),
        )
    })?;
    let last = |found: &dyn Fn(&Map<String, Value>) -> bool| {
        before
            .iter()
            .rev()
            .find(|line| found(line))
            .and_then(|line| line.get("seq").and_then(Value::as_u64))
    };
    match text(line, "kind") {
        Some("tool_call") => {
            let id = text(line, "id").unwrap_or_default();
            if id.is_empty()
                || last(&|other| {
                    text(other, "kind") == Some("tool_call") && text(other, "id") == Some(id)
                }) != Some(seq)
            {
                return Err(refused(
                    gesture,
                    format!("call `{id}` at line {seq} is not the last call of its id"),
                ));
            }
            Ok(json!({"call": id}))
        }
        Some("response") => {
            let said = text(line, "text").unwrap_or_default();
            if said.is_empty()
                || last(&|other| {
                    text(other, "kind") == Some("response")
                        && text(other, "text").is_some_and(|text| text.contains(said))
                }) != Some(seq)
            {
                return Err(refused(
                    gesture,
                    format!("the answer at line {seq} is not the last one holding its text"),
                ));
            }
            Ok(json!({"answer": said}))
        }
        _ => Err(refused(
            gesture,
            format!("line {seq} is neither a call nor an answer"),
        )),
    }
}

/// The step of an operator's pin or keep, `entry` the operator entry it
/// wrote: a pin's own words, or a keep's span from the last call's result or
/// answer holding it, as the runner finds it again.
fn keep_step(
    before: &[Map<String, Value>],
    entry: &Map<String, Value>,
    gesture: &Map<String, Value>,
) -> Result<Value, Refusal> {
    let span = text(entry, "text").unwrap_or_default();
    if entry.get("pinned").and_then(Value::as_bool) == Some(true) {
        return Ok(json!({"step": "pin", "text": span, "place": {"between": true}}));
    }
    let from = match text(entry, "kept_from") {
        Some("tool-result") => before
            .iter()
            .rev()
            .find(|line| {
                text(line, "kind") == Some("tool_call")
                    && text(line, "shown").is_some_and(|shown| shown.contains(span))
            })
            .and_then(|line| line.get("seq").and_then(Value::as_u64))
            .map(|seq| line_pick(before, seq, gesture))
            .transpose()?,
        Some("answer") => before
            .iter()
            .any(|line| {
                text(line, "kind") == Some("response")
                    && text(line, "text").is_some_and(|said| said.contains(span))
            })
            .then(|| json!({"answer": span})),
        kept_from => {
            return Err(refused(
                gesture,
                format!(
                    "a keep from `{}` has no step: a step keeps from a call's result or an answer",
                    kept_from.unwrap_or_default()
                ),
            ));
        }
    };
    let from = from.ok_or_else(|| refused(gesture, "no line before it holds its span"))?;
    let mut step = json!({"step": "keep", "from": from, "span": span, "place": {"between": true}});
    if let Some(tag) = text(entry, "category") {
        step["tag"] = json!(tag);
    }
    Ok(step)
}

/// The first chip of `open` unanswered: what a `suggestion` or `correction`
/// step answers. A line answering another is refused.
fn answered_first(
    open: &mut Vec<u64>,
    answers: Option<u64>,
    line: &Map<String, Value>,
) -> Result<(), Refusal> {
    match (open.first().copied(), answers) {
        (Some(first), Some(answers)) if first == answers => {
            open.remove(0);
            Ok(())
        }
        _ => Err(refused(
            line,
            "it answers a chip that is not the first unanswered: its step answers the first",
        )),
    }
}

/// `log`'s operator moves as a scenario's steps, `priming` -- the fork ask
/// set's, as the regimen the replay runs under adds it -- taken off the head.
///
/// # Errors
///
/// A log that does not read, a head that is not one system message, or a
/// move the scenario format cannot express, naming its line.
pub fn derive(log: &str, priming: Option<&str>) -> Result<Derived, Refusal> {
    derived(&lines_of(log)?, priming)
}

/// [`derive`] over a log's lines, read.
#[allow(clippy::too_many_lines)]
fn derived(lines: &[Map<String, Value>], priming: Option<&str>) -> Result<Derived, Refusal> {
    let start = lines
        .first()
        .filter(|line| text(line, "kind") == Some("session.start"));
    let Some(start) = start else {
        return Err(Refusal {
            seq: None,
            kind: None,
            why: "the log does not open with `session.start`".to_owned(),
        });
    };
    let head = match start
        .get("head")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
    {
        Some([message]) if message.get("role").and_then(Value::as_str) == Some("system") => message
            .get("content")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        _ => return Err(refused(start, "its head is not one system message")),
    };
    // The run's own nonce (#932), which the replay's start puts again.
    let head = match text(start, "head_nonce") {
        Some(nonce) => head
            .strip_prefix(&crate::drive::regimen::nonce_line(nonce))
            .map(str::to_owned)
            .ok_or_else(|| refused(start, "it names a head nonce its head does not open with"))?,
        None => head,
    };
    let instruction_files: Vec<String> = start
        .get("instruction_files")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|file| file.get("path").and_then(Value::as_str))
        .map(str::to_owned)
        .collect();
    // `instructions::into_system`'s join, then `session::primed`'s.
    let head = if instruction_files.is_empty() {
        head
    } else {
        match head.rfind("\n\n---\n\n--- Context from: ") {
            Some(at) => head[..at].to_owned(),
            None => {
                return Err(refused(
                    start,
                    "it names instruction files its head does not hold",
                ));
            }
        }
    };
    let head = priming
        .map(|priming| format!("\n\n{}", priming.trim()))
        .and_then(|suffix| head.strip_suffix(&suffix).map(str::to_owned))
        .unwrap_or(head);

    let mut steps: Vec<Value> = Vec::new();
    let mut files = BTreeMap::new();
    let mut live = Live::default();
    let mut lane_of: BTreeMap<u64, String> = BTreeMap::new();
    let mut answered: Option<u64> = None;
    let mut gap: Option<(u64, u64)> = None;
    let mut asks = 0_u64;
    let mut held_open = false;
    let mut approvals: Vec<String> = Vec::new();
    // When the latest yes to more than one call was given, which stands on the
    // line of each.
    let mut for_more: Option<u64> = None;
    let mut awaiting = false;
    // Whether a turn runs (audit 14): a gesture logged then has no step, but
    // for a wrap. Then its place is said by the trunk requests that the turn
    // had sent, its ask, by its index among the steps, is not waited for, and
    // the turn's end is, once it has come (#1035).
    let mut in_turn = false;
    let mut requests = 0_u64;
    let mut turns_ask: Option<usize> = None;
    let mut end_due = false;
    // The open grade step (#942): its task, its index among the steps, and
    // the latest grade of it, which the next ask of its task answers.
    let mut grading: Option<OpenGrade> = None;
    // The operator's gestures (the app audit's page walk, F20): the forks an
    // accepted suggestion fired and the entries a wrap kept, which are that
    // gesture's and no step of their own; the chips not yet answered.
    let fired: BTreeSet<u64> = lines
        .iter()
        .filter(|line| text(line, "kind") == Some("suggestion"))
        .filter_map(|line| line.get("fork").and_then(Value::as_u64))
        .collect();
    let wrapping: BTreeSet<&str> = lines
        .iter()
        .filter(|line| text(line, "kind") == Some("wrap.accepted"))
        .filter_map(|line| text(line, "entry"))
        .collect();
    // The operator's entries a retire names, which their keep or edit binds
    // by the entry's own id, and the retire picks by that name: their text
    // may not pick them alone.
    let retired: BTreeSet<&str> = lines
        .iter()
        .filter(|line| {
            text(line, "kind") == Some("patch")
                && text(line, "lane") == Some("operator")
                && text(line, "op") == Some("retire")
        })
        .filter_map(entry_id)
        .collect();
    let mut bound: BTreeSet<&str> = BTreeSet::new();
    let mut shadows: Vec<u64> = Vec::new();
    let mut refusals: Vec<u64> = Vec::new();
    // The lines that no undo took back (#1180), and whether the drive has asked
    // first about the one that comes.
    let mut holding: Vec<&Map<String, Value>> = Vec::new();
    let mut asked_first = false;

    for (at, line) in lines.iter().enumerate() {
        let before = &lines[..at];
        let kind = text(line, "kind").unwrap_or_default();
        let seq = line.get("seq").and_then(Value::as_u64).unwrap_or_default();
        let turn = line.get("turn").and_then(Value::as_u64);
        holding.push(line);
        if in_turn && mid_turn_gesture(line, &wrapping) {
            return Err(refused(
                line,
                format!(
                    "an operator's `{kind}` made while a turn ran, mid-turn: a scripted step \
                     runs between turns"
                ),
            ));
        }
        match kind {
            "request" => {
                let lane = text(line, "lane").unwrap_or_default();
                requests += u64::from(lane == "trunk");
                lane_of.insert(seq, lane.to_owned());
            }
            "response" => {
                let to = line.get("to_request").and_then(Value::as_u64);
                if to.and_then(|to| lane_of.get(&to)).map(String::as_str) == Some("trunk") {
                    answered = Some(seq);
                }
            }
            "idle.gap" => {
                gap = Some((
                    line.get("read").and_then(Value::as_u64).unwrap_or_default(),
                    line.get("compose")
                        .and_then(Value::as_u64)
                        .unwrap_or_default(),
                ));
            }
            // A feedback ask (#942): the grade step sends it, so it is no
            // step of its own; its text, filled, stands in for its template.
            "ask" if fed_back(grading.as_ref(), text(line, "task")) => {
                (requests, turns_ask) = (0, None);
                if let Some((_, at, Some((attempt, attempts, right)))) = grading
                    .as_mut()
                    .map(|(task, at, last)| (task, *at, last.take()))
                {
                    let key = if right {
                        "right"
                    } else if attempt < attempts {
                        "wrong"
                    } else {
                        "last"
                    };
                    if steps[at][key].as_str().is_none_or(str::is_empty) {
                        steps[at][key] = json!(text(line, "text").unwrap_or_default());
                    }
                }
            }
            "grade" => {
                let task = text(line, "task").unwrap_or_default().to_owned();
                let attempt = line.get("attempt").and_then(Value::as_u64).unwrap_or(1);
                let attempts = line
                    .get("attempts")
                    .and_then(Value::as_u64)
                    .unwrap_or(attempt);
                let right = line.get("right").and_then(Value::as_bool).unwrap_or(false);
                let open = grading.as_ref().is_some_and(|(open, _, _)| *open == task);
                if attempt == 1 || !open {
                    let sha = text(line, "check_sha256").unwrap_or_default();
                    steps.push(json!({
                        "step": "grade",
                        "task": task,
                        "check": format!(
                            "echo 'the run graded with a check its log keeps only the sha256 of \
                             ({sha}): write the check here' >&2; exit 1"
                        ),
                        "attempts": attempts,
                        "wrong": "",
                        "place": {
                            "turn": turn,
                            "between": true,
                            "note": "the log keeps the check's sha256, not the check, and the feedback \
                                     asks filled, not their templates: `check` fails until it is \
                                     written, and `wrong`, `last` and `right` are the run's texts",
                        },
                    }));
                    grading = Some((task, steps.len() - 1, None));
                }
                if let Some((_, _, last)) = grading.as_mut() {
                    *last = Some((attempt, attempts, right));
                }
            }
            "ask" => {
                let mut step =
                    json!({"step": "ask", "text": text(line, "text").unwrap_or_default()});
                if let Some(task) = text(line, "task") {
                    step["task"] = json!(task);
                }
                if line.get("scoping").and_then(Value::as_bool) == Some(true) {
                    step["scoping"] = json!(true);
                }
                let mut attach = Vec::new();
                for file in line
                    .get("files")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let (Some(sha), Some(path)) = (
                        file.get("sha256").and_then(Value::as_str),
                        file.get("path").and_then(Value::as_str),
                    ) else {
                        return Err(refused(line, "a file it attached names no digest or path"));
                    };
                    let extension = file
                        .get("media_type")
                        .and_then(Value::as_str)
                        .and_then(|media| media.split('/').nth(1))
                        .unwrap_or("bin");
                    let place = format!("attached/{sha}.{extension}");
                    files.insert(place.clone(), path.to_owned());
                    attach.push(Value::String(place));
                }
                if !attach.is_empty() {
                    step["attach"] = Value::Array(attach);
                }
                let mut place = json!({"turn": turn, "between": true});
                if asks > 0
                    && let Some(response) = answered
                {
                    place["answers"] = json!(response);
                }
                if let Some((read, compose)) = gap.take() {
                    place["read_ms"] = json!(read);
                    place["compose_ms"] = json!(compose);
                }
                step["place"] = place;
                (requests, turns_ask) = (0, Some(steps.len()));
                steps.push(step);
                asks += 1;
            }
            "steer" => {
                return Err(refused(
                    line,
                    "a message sent mid-turn is not written: each step here runs between turns",
                ));
            }
            "model.changed" => {
                return Err(refused(
                    line,
                    "a change of model has no step: a script runs on the one model that its \
                     regimen is played on",
                ));
            }
            // The server's refusal of a level is no move of the operator's.
            "effort.changed" if line.get("request").is_none() => {
                return Err(refused(
                    line,
                    "a change of effort has no step: a script runs at the effort that its regimen \
                     names",
                ));
            }
            "shell" => steps.push(json!({
                "step": "shell",
                "command": text(line, "command").unwrap_or_default(),
                "place": {"between": true},
            })),
            "shell.ended" => {
                if text(line, "outcome") == Some("stopped") {
                    // The end of the session stops what still runs, and so
                    // does the replay's.
                    if !ends_with_the_session(&lines[at..]) {
                        return Err(refused(
                            line,
                            "a command of their own that the operator stopped has no step",
                        ));
                    }
                } else if awaiting {
                    // As with a background job: what came after its end waits.
                    steps.push(json!({
                        "step": "wait",
                        "until": "shell.ended",
                        "where": {"outcome": text(line, "outcome").unwrap_or_default()},
                        "place": {"between": true},
                    }));
                }
            }
            // The drive asked first, and the undo that came next has the
            // operator's answer.
            "refused"
                if text(line, "command") == Some("undo")
                    && text(line, "because") == Some("asks-first") =>
            {
                if !undo_comes(&lines[at + 1..]) {
                    return Err(refused(
                        line,
                        "an undo that the operator did not go through with has no step",
                    ));
                }
                asked_first = true;
            }
            "turn.undone" => {
                let mut step = json!({"step": "undo", "place": {"turn": turn, "between": true}});
                if std::mem::take(&mut asked_first) {
                    // Files that stay because they said so are their answer.
                    let mut left = line
                        .get("left")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten();
                    let leaves = left.any(|file| file["why"] == "as-asked");
                    step["files"] = json!(if leaves { "leave" } else { "back" });
                }
                steps.push(step);
                // What the turn did is as if it had never been (#1180).
                let from = line.get("from").and_then(Value::as_u64).unwrap_or_default();
                let stays = line.get("stays").and_then(Value::as_array);
                let holds = |seq: Option<u64>| {
                    seq.is_some_and(|seq| {
                        seq < from || stays.is_some_and(|stays| stays.contains(&json!(seq)))
                    })
                };
                holding.retain(|line| holds(line.get("seq").and_then(Value::as_u64)));
                shadows.retain(|chip| holds(Some(*chip)));
                refusals.retain(|chip| holds(Some(*chip)));
                live = Live::default();
                for line in &holding {
                    match text(line, "kind") {
                        Some("patch") => live.patched(line),
                        Some("tangent.close") => live.closed(line),
                        _ => {}
                    }
                }
                grading = None;
            }
            "refused" => {
                if text(line, "command") != Some("ask") {
                    return Err(refused(
                        line,
                        format!(
                            "a refused `{}` has no step: only a refused ask does",
                            text(line, "command").unwrap_or_default()
                        ),
                    ));
                }
                steps.push(json!({
                    "step": "ask",
                    "text": "",
                    "refused": text(line, "because").unwrap_or_default(),
                    "place": {
                        "between": true,
                        "note": "the log keeps no refused ask's text: the refusal turns on the \
                                 session's state, not on what was typed",
                    },
                }));
            }
            "flag" => {
                let entry = text(line, "entry").unwrap_or_default();
                steps.push(json!({
                    "step": "flag",
                    "pick": live.pick(entry, line)?,
                    "note": text(line, "note").unwrap_or_default(),
                    "place": {"turn": turn, "between": true},
                }));
            }
            "patch" if text(line, "lane") == Some("operator") => {
                let entry = line.get("entry").and_then(Value::as_object);
                match text(line, "op") {
                    Some("add") => {
                        let entry = entry.ok_or_else(|| refused(line, "its entry is missing"))?;
                        let id = text(entry, "id").unwrap_or_default();
                        if !wrapping.contains(id) {
                            let mut step = keep_step(before, entry, line)?;
                            if retired.contains(id) {
                                step["as"] = json!(id);
                                bound.insert(id);
                            }
                            steps.push(step);
                        }
                    }
                    Some("retire") => {
                        let id = entry
                            .and_then(|entry| text(entry, "id"))
                            .unwrap_or_default();
                        let pick = if bound.contains(id) {
                            format!("${id}")
                        } else {
                            live.pick(id, line)?
                        };
                        steps.push(json!({
                            "step": "retire",
                            "pick": pick,
                            "place": {"between": true},
                        }));
                    }
                    Some("supersede") => {
                        let old = text(line, "supersedes").unwrap_or_default();
                        let new = entry.and_then(|entry| text(entry, "id"));
                        let mut step = json!({
                            "step": "edit",
                            "pick": live.pick(old, line)?,
                            "text": entry
                                .and_then(|entry| text(entry, "text"))
                                .unwrap_or_default(),
                            "place": {"between": true},
                        });
                        if let Some(new) = new.filter(|new| retired.contains(new)) {
                            step["as"] = json!(new);
                            bound.insert(new);
                        }
                        steps.push(step);
                    }
                    op => {
                        return Err(refused(
                            line,
                            format!(
                                "an operator's `{}` has no step: only a keep, an edit and a \
                                 retire do",
                                op.unwrap_or_default()
                            ),
                        ));
                    }
                }
                live.patched(line);
            }
            "patch" => live.patched(line),
            "fork" if text(line, "why") == Some("operator") && !fired.contains(&seq) => {
                // Queued mid-turn and fired at the next request boundary
                // (N4): a scripted step runs once the session has settled.
                if line.get("queued_at").is_some() && text(line, "timing") == Some("during_turn") {
                    return Err(refused(
                        line,
                        "a fork queued mid-turn fired before the turn's next request: a \
                         scripted step runs between turns",
                    ));
                }
                let place = if let Some(cut) = line.get("cut").and_then(Value::as_u64) {
                    cut
                } else {
                    let request = line.get("at").and_then(Value::as_u64);
                    before
                        .iter()
                        .find(|other| {
                            text(other, "kind") == Some("response")
                                && other.get("to_request").and_then(Value::as_u64) == request
                        })
                        .and_then(|other| other.get("seq").and_then(Value::as_u64))
                        .ok_or_else(|| refused(line, "its request has no answer before it"))?
                };
                let mut step = json!({
                    "step": "fork",
                    "at": line_pick(before, place, line)?,
                    "place": {"between": true},
                });
                match text(line, "ask") {
                    Some(crate::drive::session::OPERATOR_TEXT_ASK) => {
                        step["text"] = json!(text(line, "question").unwrap_or_default());
                    }
                    ask => step["ask"] = json!(ask.unwrap_or_default()),
                }
                steps.push(step);
            }
            "wrap.accepted" => {
                let call = line
                    .get("call")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| refused(line, "it names no call"))?;
                let mut step = json!({
                    "step": "wrap",
                    "call": line_pick(before, call, line)?["call"],
                });
                // With no entry the result was cleared, and nothing kept.
                if let Some(entry) = text(line, "entry") {
                    let span = live
                        .0
                        .get(entry)
                        .ok_or_else(|| refused(line, format!("entry `{entry}` is not live")))?;
                    let from = line
                        .get("from")
                        .and_then(Value::as_u64)
                        .ok_or_else(|| refused(line, "it names no source"))?;
                    step["from"] = line_pick(before, from, line)?;
                    step["span"] = json!(span);
                }
                let applied = lines[at..].iter().find(|later| {
                    text(later, "kind") == Some("wrapped")
                        && later.get("call").and_then(Value::as_u64) == Some(call)
                });
                if let Some(prefix) = applied.and_then(|applied| text(applied, "prefix_after")) {
                    step["prefix"] = json!(prefix);
                }
                if in_turn {
                    let ask = turns_ask.ok_or_else(|| {
                        refused(
                            line,
                            "it was made in a turn that no ask of the script begins",
                        )
                    })?;
                    steps[ask]["wait"] = json!(false);
                    step["after_requests"] = json!(requests);
                    end_due = true;
                }
                step["place"] = json!({"between": !in_turn});
                steps.push(step);
            }
            "fork.shadowed" => shadows.push(seq),
            "patch.refused" => refusals.push(seq),
            "suggestion" | "correction" => {
                let (open, key) = if kind == "suggestion" {
                    (&mut shadows, "shadow")
                } else {
                    (&mut refusals, "refused")
                };
                let answers = line.get(key).and_then(Value::as_u64);
                let answer = match text(line, "outcome") {
                    Some("accepted") => Some("accept"),
                    Some("rejected") => Some("reject"),
                    _ => None,
                };
                match answer {
                    Some(answer) => {
                        answered_first(open, answers, line)?;
                        steps.push(json!({
                            "step": kind,
                            "answer": answer,
                            "place": {"between": true},
                        }));
                    }
                    // Unanswered: the chip lapsed, no step's.
                    None => open.retain(|chip| Some(*chip) != answers),
                }
            }
            "meditation.held" => {
                if text(line, "reason") == Some("operator") {
                    steps.push(json!({"step": "declare-meditation", "place": {"between": true}}));
                    held_open = true;
                }
            }
            "meditation" => {
                if line.get("refilled_anyway").and_then(Value::as_bool) == Some(true) {
                    steps.push(json!({"step": "refill-anyway", "place": {"between": true}}));
                    held_open = false;
                } else if text(line, "reason") == Some("operator") {
                    if held_open {
                        held_open = false;
                    } else if line.contains_key("phase") {
                        return Err(refused(
                            line,
                            "a meditation declared with a phase move has no step: \
                             `move-phase` with `meditate` writes a different move",
                        ));
                    } else {
                        steps.push(json!({
                            "step": "declare-meditation",
                            "place": {"between": true},
                        }));
                    }
                }
            }
            "phase.ruled" => match (text(line, "by"), text(line, "call")) {
                (Some("operator"), _) => steps.push(json!({
                    "step": "move-phase",
                    "to": text(line, "to").unwrap_or_default(),
                    "meditate": text(line, "choice") == Some("meditation"),
                    "place": {"between": true},
                })),
                // The model's proposal, pending as it was ruled: the
                // replay rules its own (audit 14).
                (None, Some(_)) => steps.push(json!({
                    "step": "rule-phase",
                    "choice": text(line, "choice").unwrap_or_default(),
                    "place": {"between": true},
                })),
                _ => {}
            },
            "phase.proposed" => {
                if text(line, "by") == Some("operator") {
                    let mut step = json!({
                        "step": "propose-phase",
                        "to": text(line, "to").unwrap_or_default(),
                        "place": {"between": true},
                    });
                    if let Some(meditate) = line.get("meditate").and_then(Value::as_bool) {
                        step["meditate"] = json!(meditate);
                    }
                    steps.push(step);
                }
            }
            "phase.started" => steps.push(json!({
                "step": "start-phase",
                "phase": text(line, "phase").unwrap_or_default(),
                "place": {"between": true},
            })),
            "tangent.open" => steps.push(json!({
                "step": "open-tangent",
                "id": text(line, "id").unwrap_or_default(),
                "place": {"between": true},
            })),
            "tangent.close" => {
                let ruled: Vec<&str> = ["keep", "drop", "park"]
                    .into_iter()
                    .zip(["kept", "dropped", "parked"])
                    .filter(|(_, key)| {
                        line.get(*key)
                            .and_then(Value::as_array)
                            .is_some_and(|ids| !ids.is_empty())
                    })
                    .map(|(word, _)| word)
                    .collect();
                let each = match ruled.as_slice() {
                    [] => "keep",
                    [one] => one,
                    _ => {
                        return Err(refused(
                            line,
                            "a tangent closed with more than one ruling has no step: \
                             `close-tangent` rules one way on every entry",
                        ));
                    }
                };
                steps.push(
                    json!({"step": "close-tangent", "each": each, "place": {"between": true}}),
                );
                live.closed(line);
            }
            "stop.asked" => {
                return Err(refused(
                    line,
                    "a stop is not written: each step here runs once the session has settled",
                ));
            }
            "tool_call" => {
                if text(line, "reason") == Some("declined") {
                    approvals.push("decline".to_owned());
                } else if let Some(approval) = line.get("approval").and_then(Value::as_object)
                    && let Some(at) = approval.get("decided_at").and_then(Value::as_u64)
                {
                    let scope = match text(approval, "scope").unwrap_or_default() {
                        // One for the whole project, in a log up to v60.
                        "workspace" => "session",
                        scope => scope,
                    };
                    if scope == "once" || for_more.replace(at) != Some(at) {
                        approvals.push(scope.to_owned());
                    }
                }
                if line.contains_key("background") {
                    let asked = text(line, "arguments")
                        .and_then(|arguments| serde_json::from_str::<Value>(arguments).ok())
                        .and_then(|arguments| {
                            arguments.get("is_background").and_then(Value::as_bool)
                        })
                        == Some(true);
                    if !asked {
                        return Err(refused(
                            line,
                            "a call the operator moved to the background has no step",
                        ));
                    }
                }
            }
            "settlement" => {
                awaiting = text(line, "to") == Some("awaiting");
                in_turn = text(line, "to") == Some("turn");
                if !in_turn && std::mem::take(&mut end_due) {
                    steps.push(json!({
                        "step": "wait",
                        "until": "idle",
                        "timeout": crate::drive::scenario::STEP_PATIENCE.as_secs(),
                        "place": {"between": true},
                    }));
                }
                if text(line, "to") == Some("ended") {
                    steps.push(json!({"step": "end"}));
                }
            }
            // A background job that ended between turns, before the next
            // move: the operator's next move came after it, so the script
            // waits for it (its id is the run's own; its status is not). One
            // that an undo stopped is stopped by the replay's.
            "background.ended" if awaiting && !stopped_by_an_undo(&lines[at..]) => {
                steps.push(json!({
                    "step": "wait",
                    "until": "background.ended",
                    "where": {"status": text(line, "status").unwrap_or_default()},
                    "place": {"between": true},
                }));
            }
            _ => {}
        }
    }
    Ok(Derived {
        head,
        instruction_files,
        steps,
        fixed_asks: if asks > 0 { vec![0] } else { Vec::new() },
        approvals,
        files,
    })
}

/// Whether an undo comes in `rest` before anything else that the operator does.
fn undo_comes(rest: &[Map<String, Value>]) -> bool {
    let next = |line: &&Map<String, Value>| {
        matches!(
            text(line, "kind"),
            Some("turn.undone" | "refused" | "ask" | "settlement")
        )
    };
    rest.iter()
        .find(next)
        .is_some_and(|line| text(line, "kind") == Some("turn.undone"))
}

/// Whether the job of `rest`'s first line, a `background.ended`, was running
/// when an undo came, which stopped it.
fn stopped_by_an_undo(rest: &[Map<String, Value>]) -> bool {
    text(&rest[0], "status") == Some("cancelled") && undo_comes(&rest[1..])
}

/// Whether `rest`, from a `shell.ended` line on, is the session's end: only
/// ends of the operator's commands and an idle gap come before it.
fn ends_with_the_session(rest: &[Map<String, Value>]) -> bool {
    rest.iter()
        .find(|line| !matches!(text(line, "kind"), Some("shell.ended" | "idle.gap")))
        .is_some_and(|line| text(line, "to") == Some("ended"))
}

/// The open grade step (#942): its task, its index among the steps, and
/// the latest grade of it -- attempt, attempts, right -- until an ask
/// answers it.
type OpenGrade = (String, usize, Option<(u64, u64, bool)>);

/// Whether an ask of `task` answers the open grade step's latest grade:
/// the feedback the step itself sends (#942).
fn fed_back(grading: Option<&OpenGrade>, task: Option<&str>) -> bool {
    grading.is_some_and(|(open, _, last)| last.is_some() && Some(open.as_str()) == task)
}

/// `log`'s operator lines, each with what the operator put in and what it
/// did, and nothing a run decides on its own -- no `seq`, no `t`, an entry
/// named by its text rather than its id: what a derived script's replay
/// must log again, line for line (#908).
///
/// # Errors
///
/// A log that does not read.
#[allow(clippy::too_many_lines)]
pub fn operator_lines(log: &str) -> Result<Vec<Value>, Refusal> {
    let lines = lines_of(log)?;
    let mut texts: BTreeMap<String, String> = BTreeMap::new();
    let mut out = Vec::new();
    let named = |texts: &BTreeMap<String, String>, ids: Option<&Value>| -> Vec<String> {
        ids.and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|id| texts.get(id).cloned().unwrap_or_else(|| id.to_owned()))
            .collect()
    };
    for line in &lines {
        let kind = text(line, "kind").unwrap_or_default();
        let pick = |keys: &[&str]| -> Value {
            let mut object = Map::new();
            object.insert("kind".to_owned(), json!(kind));
            for key in keys {
                if let Some(value) = line.get(*key) {
                    object.insert((*key).to_owned(), value.clone());
                }
            }
            Value::Object(object)
        };
        match kind {
            "grade" => out.push(pick(&[
                "turn",
                "task",
                "attempt",
                "attempts",
                "right",
                "timed_out",
            ])),
            "ask" => {
                let mut ask = pick(&["turn", "text", "scoping", "task"]);
                let digests: Vec<Value> = line
                    .get("files")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|file| file.get("sha256").cloned())
                    .collect();
                if !digests.is_empty() {
                    ask["files"] = Value::Array(digests);
                }
                out.push(ask);
            }
            "refused" if text(line, "command") == Some("ask") => {
                out.push(pick(&["command", "because", "during"]));
            }
            "flag" => {
                let mut flag = pick(&["turn", "note"]);
                let entry = text(line, "entry").unwrap_or_default();
                flag["entry"] = json!(
                    texts
                        .get(entry)
                        .cloned()
                        .unwrap_or_else(|| entry.to_owned())
                );
                out.push(flag);
            }
            "patch" => {
                let entry = line.get("entry").and_then(Value::as_object);
                let content = entry
                    .and_then(|entry| text(entry, "text"))
                    .unwrap_or_default();
                if text(line, "lane") == Some("operator") {
                    let old = text(line, "supersedes").unwrap_or_default();
                    let mut patch = json!({
                        "kind": kind,
                        "op": text(line, "op"),
                        "text": content,
                        "supersedes": texts.get(old).cloned().unwrap_or_else(|| old.to_owned()),
                    });
                    // A keep's tag and where it kept from (the app audit's page walk, F20).
                    for key in ["category", "kept_from"] {
                        if let Some(value) = entry.and_then(|entry| entry.get(key)) {
                            patch[key] = value.clone();
                        }
                    }
                    out.push(patch);
                }
                if let Some(id) = entry.and_then(|entry| text(entry, "id")) {
                    texts.insert(id.to_owned(), content.to_owned());
                }
            }
            // The operator's gestures (the app audit's page walk, F20).
            "fork" if text(line, "why") == Some("operator") => {
                let mut fork = pick(&["why", "ask"]);
                if text(line, "ask") == Some(crate::drive::session::OPERATOR_TEXT_ASK) {
                    fork["question"] = json!(text(line, "question"));
                }
                out.push(fork);
            }
            "wrap.accepted" => {
                let mut wrap = pick(&[]);
                if let Some(entry) = text(line, "entry") {
                    let kept = texts.get(entry).cloned();
                    wrap["entry"] = json!(kept.unwrap_or_else(|| entry.to_owned()));
                }
                out.push(wrap);
            }
            "shell" => out.push(pick(&["command"])),
            "turn.undone" => out.push(pick(&["turn", "back", "left"])),
            "suggestion" | "correction"
                if matches!(text(line, "outcome"), Some("accepted" | "rejected")) =>
            {
                out.push(pick(&["outcome"]));
            }
            "meditation.held" if text(line, "reason") == Some("operator") => {
                out.push(pick(&["reason"]));
            }
            "meditation"
                if text(line, "reason") == Some("operator")
                    || line.get("refilled_anyway").and_then(Value::as_bool) == Some(true) =>
            {
                out.push(pick(&["reason", "refilled_anyway"]));
            }
            // The ruling, not the model's call id (audit 14).
            "phase.ruled" => out.push(pick(&["by", "choice", "from", "to"])),
            "phase.proposed" if text(line, "by") == Some("operator") => {
                out.push(pick(&["by", "to", "meditate"]));
            }
            "phase.started" => out.push(pick(&["phase"])),
            "tangent.open" => out.push(pick(&["id", "at_turn"])),
            "tangent.close" => out.push(json!({
                "kind": kind,
                "id": text(line, "id"),
                "kept": named(&texts, line.get("kept")),
                "dropped": named(&texts, line.get("dropped")),
                "parked": named(&texts, line.get("parked")),
            })),
            "settlement" if text(line, "to") == Some("ended") => out.push(pick(&["to"])),
            _ => {}
        }
    }
    Ok(out)
}

/// The scenario `derived` makes, as JSON Lines: its header -- `name`, the
/// regimen and head beside it, the files it seeds, the operator's answers and
/// the fixed asks -- then the `reply` lines of another
/// scenario (`canned`) when a canned replay needs them, then its steps. A
/// canned source's own `seed` joins the files seeded, each under `seed/`, and
/// its MCP servers are the script's too.
#[must_use]
pub fn scenario_text(name: &str, derived: &Derived, canned: &Canned) -> String {
    let mut header = json!({
        "scenario": name,
        "regimen": "regimen.toml",
        "head": "head.md",
        "fixed_asks": derived.fixed_asks,
    });
    let mut seed: Map<String, Value> = derived
        .files
        .keys()
        .map(|place| (place.clone(), json!(format!("files/{}", file_name(place)))))
        .collect();
    for place in canned.seed.keys() {
        seed.insert(place.clone(), json!(format!("seed/{place}")));
    }
    if !seed.is_empty() {
        header["seed"] = Value::Object(seed);
    }
    if !derived.approvals.is_empty() {
        header["approvals"] = json!(derived.approvals);
    }
    if let Some(servers) = &canned.mcp_servers {
        header["mcp_servers"] = servers.clone();
    }
    let mut out = format!("{header}\n");
    for line in &canned.lines {
        out.push_str(line);
        out.push('\n');
    }
    for step in &derived.steps {
        out.push_str(&step.to_string());
        out.push('\n');
    }
    out
}

/// A seeded file's name beside the script: its place's last part.
#[must_use]
pub fn file_name(place: &str) -> &str {
    place.rsplit('/').next().unwrap_or(place)
}

/// What a derived script takes from another scenario to replay on the
/// canned substrate: its `reply` lines, as written, its
/// worktree `seed` -- each path in the worktree, and its source relative to
/// that scenario -- and its MCP servers, whose tools the replies call.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Canned {
    /// The `reply` lines.
    pub lines: Vec<String>,
    /// The seed.
    pub seed: BTreeMap<String, String>,
    /// The servers, with the folder that each starts in
    /// ([`servers_in`](crate::drive::scenario::servers_in)).
    pub mcp_servers: Option<Value>,
}

/// What `scenario`, a file in `folder`, lends a canned replay ([`Canned`]).
///
/// # Errors
///
/// A scenario that does not read.
pub fn canned_of(
    scenario: &str,
    folder: &std::path::Path,
) -> Result<Canned, crate::drive::scenario::ScenarioError> {
    use crate::drive::scenario;
    let read = scenario::parse(scenario)?;
    let servers =
        (!read.mcp_servers.is_empty()).then(|| scenario::servers_in(&read.mcp_servers, folder));
    Ok(Canned {
        lines: scenario
            .lines()
            .filter(|line| {
                serde_json::from_str::<Value>(line).is_ok_and(|value| value.get("reply").is_some())
            })
            .map(str::to_owned)
            .collect(),
        seed: read.seed,
        mcp_servers: servers.and_then(|servers| serde_json::from_str(&servers).ok()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A log's lines from `rest`, after a start whose head is `head`.
    fn log(head: &str, rest: &[Value]) -> Vec<Map<String, Value>> {
        std::iter::once(json!({
            "seq": 0, "kind": "session.start",
            "head": [{"role": "system", "content": head}],
        }))
        .chain(rest.iter().cloned())
        .enumerate()
        .map(|(seq, mut line)| {
            line["seq"] = json!(seq);
            match line {
                Value::Object(object) => object,
                _ => unreachable!(),
            }
        })
        .collect()
    }

    fn refusal(lines: &[Value]) -> Refusal {
        derived(&log("h", lines), None).expect_err("refused")
    }

    /// #908: every move the format cannot express is refused, naming its
    /// line by `seq` and kind -- never dropped.
    #[test]
    fn a_move_the_format_cannot_express_is_refused_naming_its_line() {
        let changed = refusal(&[json!({"kind": "model.changed", "from": "a", "to": "b"})]);
        assert_eq!(
            (changed.seq, changed.kind.as_deref()),
            (Some(1), Some("model.changed"))
        );
        let changed = refusal(&[json!({"kind": "effort.changed", "to": "low"})]);
        assert_eq!(
            (changed.seq, changed.kind.as_deref()),
            (Some(1), Some("effort.changed"))
        );
        // The drive's question, and no undo after it.
        let asked = refusal(&[
            json!({"kind": "refused", "command": "undo", "because": "asks-first"}),
            json!({"kind": "ask", "turn": 2, "text": "Go on."}),
        ]);
        assert_eq!(
            (asked.seq, asked.kind.as_deref()),
            (Some(1), Some("refused"))
        );
        assert!(asked.to_string().contains("did not go through"), "{asked}");
        let stop = refusal(&[json!({"kind": "stop.asked", "turn": 1})]);
        assert_eq!(
            (stop.seq, stop.kind.as_deref()),
            (Some(1), Some("stop.asked"))
        );
        assert!(
            stop.to_string().starts_with("line 1 (`stop.asked`): "),
            "{stop}"
        );
        let moved = refusal(&[json!({
            "kind": "tool_call", "background": "bg_1", "arguments": "{\"command\": \"sleep 9\"}",
        })]);
        assert_eq!(moved.kind.as_deref(), Some("tool_call"), "{moved}");
        let mixed = refusal(&[json!({
            "kind": "tangent.close", "id": "t", "kept": ["a"], "dropped": ["b"], "parked": [],
        })]);
        assert_eq!(mixed.kind.as_deref(), Some("tangent.close"));
        let phased =
            refusal(&[json!({"kind": "meditation", "reason": "operator", "phase": {"to": "b"}})]);
        assert_eq!(phased.kind.as_deref(), Some("meditation"));
        let command =
            refusal(&[json!({"kind": "refused", "command": "flag-entry", "because": "x"})]);
        assert_eq!(command.kind.as_deref(), Some("refused"));
        let unpicked = refusal(&[json!({"kind": "flag", "turn": 1, "entry": "gone", "note": "n"})]);
        assert_eq!(unpicked.kind.as_deref(), Some("flag"));
        // The operator's gestures (the app audit's page walk, F20).
        let asked = refusal(&[
            json!({"kind": "patch", "lane": "operator", "op": "add", "entry": {
                "id": "operator-1", "text": "x", "kept_from": "ask",
            }}),
        ]);
        assert!(asked.to_string().contains("a keep from `ask`"), "{asked}");
        let bare = refusal(&[json!({"kind": "wrap.accepted", "call": 1, "from": 1})]);
        assert_eq!(bare.kind.as_deref(), Some("wrap.accepted"), "{bare}");
        let out_of_order = refusal(&[
            json!({"kind": "fork.shadowed", "why": "open"}),
            json!({"kind": "fork.shadowed", "why": "open"}),
            json!({"kind": "suggestion", "shadow": 2, "outcome": "rejected"}),
        ]);
        assert_eq!(
            (out_of_order.seq, out_of_order.kind.as_deref()),
            (Some(3), Some("suggestion")),
            "{out_of_order}"
        );
        let not_last = refusal(&[
            json!({"kind": "tool_call", "id": "c", "shown": "x"}),
            json!({"kind": "tool_call", "id": "c", "shown": "y"}),
            json!({"kind": "fork", "why": "operator", "ask": "open_next", "at": 0, "cut": 1}),
        ]);
        assert!(
            not_last.to_string().contains("not the last call of its id"),
            "{not_last}"
        );
        // N4: a fork queued mid-turn that fired at the next request boundary.
        let boundary = refusal(&[
            json!({"kind": "tool_call", "id": "c", "shown": "x"}),
            json!({
                "kind": "fork", "why": "operator", "ask": "operator-text", "question": "why?",
                "at": 0, "cut": 1, "timing": "during_turn", "queued_at": 3,
            }),
        ]);
        assert_eq!(
            (boundary.seq, boundary.kind.as_deref()),
            (Some(2), Some("fork")),
            "{boundary}"
        );
        assert!(
            boundary.to_string().contains("queued mid-turn"),
            "{boundary}"
        );
    }

    /// Each answer of the operator's before a call is written once, in the order
    /// they gave them: a yes to more than one call stands on the line of each
    /// that ran under it, and a call that they said no to is refused `declined`.
    /// An older log has one for the whole project, which none can give any more.
    #[test]
    fn each_answer_before_a_call_is_written_once_in_order() {
        let ran = |scope: &str, at: u64| json!({"kind": "tool_call", "approval": {"scope": scope, "decided_at": at}});
        let lines = [
            json!({"kind": "tool_call", "approval": {"scope": "off"}}),
            ran("once", 5),
            json!({"kind": "tool_call", "outcome": "refused", "reason": "declined"}),
            json!({"kind": "tool_call", "outcome": "refused", "reason": "unparsable"}),
            ran("workspace", 7),
            ran("workspace", 7),
            ran("session", 9),
            ran("session", 9),
        ];
        let answers = ["once", "decline", "session", "session"];
        let read = derived(&log("h", &lines), None).expect("derived");
        assert_eq!(read.approvals, answers);
        let written = scenario_text("s", &read, &Canned::default());
        let read = crate::drive::scenario::parse(&written).expect("it reads back");
        assert_eq!(read.approvals, answers);
    }

    /// Audit 14: serve admits a keep, a flag, an edit, a retire and a command
    /// of the operator's own while a turn runs (#1038, #1113), but a scripted
    /// step runs between turns: each one logged mid-turn is refused, naming
    /// its line, never moved after the turn. Logged after the turn settled, it
    /// derives.
    #[test]
    fn a_gesture_made_mid_turn_is_refused_naming_its_line() {
        let turn = json!({"kind": "settlement", "from": "awaiting", "to": "turn"});
        let gestures = [
            json!({"kind": "flag", "turn": 1, "entry": "e", "note": "n"}),
            json!({"kind": "patch", "lane": "operator", "op": "add", "entry": {"id": "operator-1", "text": "x"}}),
            json!({"kind": "patch", "lane": "operator", "op": "supersede", "supersedes": "e", "entry": {"id": "operator-2", "text": "y"}}),
            json!({"kind": "patch", "lane": "operator", "op": "retire", "entry": {"id": "operator-1"}}),
            json!({"kind": "shell", "command": "npm test", "cwd": "~/projects/my-app"}),
            json!({"kind": "steer", "turn": 1, "text": "x"}),
        ];
        for gesture in gestures {
            let kind = gesture["kind"].as_str().expect("a kind").to_owned();
            let mid_turn = refusal(&[turn.clone(), gesture.clone()]);
            assert_eq!(
                (mid_turn.seq, mid_turn.kind.as_deref()),
                (Some(2), Some(kind.as_str())),
                "{mid_turn}"
            );
            assert!(mid_turn.to_string().contains("mid-turn"), "{mid_turn}");
        }
    }

    /// A command that the operator ran in the project folder is a step
    /// (#1197), and its end before their next move is waited for. One that the
    /// session's end stopped is stopped by the replay's. One that the operator
    /// stopped is refused, naming its line, so a script never leaves out what
    /// they did.
    #[test]
    fn a_command_the_operator_ran_is_a_step_and_its_end_is_waited_for() {
        let place = json!({"between": true});
        let ran = json!({"kind": "shell", "command": "npm test", "cwd": "~/projects/my-app"});
        let ended = |outcome: &str| json!({"kind": "shell.ended", "shell": 2, "outcome": outcome});
        let settles = |to: &str| json!({"kind": "settlement", "to": to});
        let steps = |lines: &[Value]| derived(&log("h", lines), None).map(|derived| derived.steps);
        let shell = json!({"step": "shell", "command": "npm test", "place": place});
        assert_eq!(
            steps(&[settles("awaiting"), ran.clone(), ended("exited")]),
            Ok(vec![
                shell.clone(),
                json!({
                    "step": "wait", "until": "shell.ended", "where": {"outcome": "exited"},
                    "place": place,
                }),
            ])
        );
        let gap = json!({"kind": "idle.gap"});
        let to_the_end = [
            settles("awaiting"),
            ran.clone(),
            ended("stopped"),
            gap,
            settles("ended"),
        ];
        assert_eq!(steps(&to_the_end), Ok(vec![shell, json!({"step": "end"})]));
        let stopped = steps(&[settles("awaiting"), ran, ended("stopped")]).expect_err("refused");
        assert_eq!(
            (stopped.seq, stopped.kind.as_deref()),
            (Some(3), Some("shell.ended"))
        );
        assert!(stopped.to_string().contains("no step"), "{stopped}");
    }

    /// #1180: a turn that the operator took back is asked again, and taken back
    /// again. The step has what they said of the files, where the drive asked
    /// first. What comes after it goes by working memory as it was before that
    /// turn, and a job that the undo stopped is not waited for.
    #[test]
    fn a_turn_that_was_taken_back_is_asked_and_taken_back_again() {
        let settles = |to: &str| json!({"kind": "settlement", "to": to});
        let entry = |id: &str, text: &str| json!({"id": id, "text": text});
        let ask = |turn: u64, text: &str| json!({"kind": "ask", "turn": turn, "text": text});
        let asks_first = json!({"kind": "refused", "command": "undo", "because": "asks-first"});
        let steps = derived(
            &log(
                "h",
                &[
                    ask(1, "one"),
                    settles("turn"),
                    json!({"kind": "patch", "lane": "interview", "op": "add", "entry": entry("e1", "a fact")}),
                    settles("awaiting"),
                    ask(2, "two"),
                    settles("turn"),
                    json!({
                        "kind": "patch", "lane": "interview", "op": "supersede", "supersedes": "e1",
                        "entry": entry("e2", "another"),
                    }),
                    settles("awaiting"),
                    asks_first.clone(),
                    json!({"kind": "background.ended", "status": "cancelled"}),
                    json!({"kind": "turn.undone", "turn": 2, "from": 5, "back": ["notes.md"]}),
                    json!({"kind": "flag", "turn": 1, "entry": "e1", "note": "true"}),
                    ask(2, "two, in other words"),
                    settles("turn"),
                    settles("awaiting"),
                    asks_first,
                    json!({
                        "kind": "turn.undone", "turn": 2, "from": 13,
                        "left": [{"path": "notes.md", "why": "as-asked"}],
                    }),
                    json!({"kind": "turn.undone", "turn": 1, "from": 1}),
                ],
            ),
            None,
        )
        .expect("derived")
        .steps;
        let place = |turn: u64| json!({"turn": turn, "between": true});
        let kinds: Vec<&str> = steps
            .iter()
            .filter_map(|step| step["step"].as_str())
            .collect();
        assert_eq!(
            kinds,
            ["ask", "ask", "undo", "flag", "ask", "undo", "undo"],
            "{steps:?}"
        );
        assert_eq!(
            steps[2],
            json!({"step": "undo", "files": "back", "place": place(2)})
        );
        assert_eq!(steps[3]["pick"], "a fact");
        assert_eq!(steps[5]["files"], "leave");
        assert_eq!(steps[6], json!({"step": "undo", "place": place(1)}));
    }

    /// #1035: a wrap made while a turn ran keeps its place in the turn: it
    /// says how many requests the turn had sent, its turn's ask is not waited
    /// for, and the turn's end is. One that was applied names the next
    /// request's digest. One that keeps no span names its call alone.
    #[test]
    fn a_wrap_keeps_its_place_in_the_turn_and_one_with_no_span_names_its_call_alone() {
        let settles = |to: &str| json!({"kind": "settlement", "to": to});
        let request = |lane: &str| json!({"kind": "request", "lane": lane});
        let kept = json!({"id": "user-9", "text": "one note"});
        let steps = derived(
            &log(
                "h",
                &[
                    json!({"kind": "ask", "turn": 1, "text": "read both"}),
                    settles("turn"),
                    request("trunk"),
                    json!({"kind": "tool_call", "id": "c-1", "shown": "one note"}),
                    json!({"kind": "tool_call", "id": "c-2", "shown": "two notes"}),
                    request("capture"),
                    request("trunk"),
                    json!({"kind": "patch", "lane": "operator", "op": "add", "entry": kept}),
                    json!({"kind": "wrap.accepted", "call": 4, "from": 4, "entry": "user-9"}),
                    json!({"kind": "wrapped", "call": 4, "from": 4, "prefix_after": "d1"}),
                    request("trunk"),
                    settles("awaiting"),
                    json!({"kind": "wrap.accepted", "call": 5, "from": 5}),
                ],
            ),
            None,
        )
        .expect("derived")
        .steps;
        assert_eq!(steps[0]["wait"], json!(false), "{steps:?}");
        assert_eq!(
            steps[1..],
            [
                json!({
                    "step": "wrap", "call": "c-1", "from": {"call": "c-1"}, "span": "one note",
                    "after_requests": 2, "prefix": "d1", "place": {"between": false},
                }),
                json!({
                    "step": "wait", "until": "idle", "timeout": 900, "place": {"between": true},
                }),
                json!({"step": "wrap", "call": "c-2", "place": {"between": true}}),
            ]
        );
    }

    /// A pin derives as one, in the operator's own words, and an operator's
    /// retire of it picks it by the name that the step binds.
    #[test]
    fn a_pin_derives_as_a_pin_and_its_retire_finds_it() {
        let pinned = json!({"id": "user-pin-1", "text": "Never round.", "pinned": true});
        let lines = log(
            "h",
            &[
                json!({"kind": "patch", "lane": "operator", "op": "add", "entry": pinned}),
                json!({"kind": "patch", "lane": "operator", "op": "retire", "entry": pinned}),
            ],
        );
        let steps = derived(&lines, None).expect("derived").steps;
        let place = json!({"between": true});
        assert_eq!(
            steps,
            [
                json!({"step": "pin", "text": "Never round.", "as": "user-pin-1", "place": place}),
                json!({"step": "retire", "pick": "$user-pin-1", "place": place}),
            ]
        );
    }

    /// Audit 14: the model's proposal ruled derives as a ruling on the
    /// pending one -- no call id, which a replay against a served model
    /// never reproduces -- and its operator line compares the ruling, not
    /// the model's id.
    #[test]
    fn a_ruling_derives_without_the_runs_call_id() {
        let lines = log(
            "h",
            &[
                json!({"kind": "phase.proposed", "call": "call_c44dca3e", "to": "build"}),
                json!({"kind": "phase.ruled", "call": "call_c44dca3e", "choice": "keep", "to": "build"}),
            ],
        );
        let derived = derived(&lines, None).expect("derived");
        let ruling = derived
            .steps
            .iter()
            .find(|step| step["step"] == "rule-phase")
            .expect("a rule-phase step");
        assert!(ruling.get("call").is_none(), "{ruling}");
        assert_eq!(ruling["choice"], json!("keep"));
        let compared = operator_lines(include_str!(
            "../../formats/log/fixtures/valid/a-v8-session-in-a-phase-library.jsonl"
        ))
        .expect("its lines");
        let ruled = compared
            .iter()
            .find(|line| line["kind"] == "phase.ruled")
            .expect("the ruling");
        assert!(ruled.get("call").is_none(), "{ruled}");
    }

    /// #908: the moves it writes keep their place -- the first ask fixed,
    /// a later one marked with the response it followed -- and the head is
    /// what the replay's start begins from: the instruction files' render
    /// and the priming taken off.
    #[test]
    fn the_moves_keep_their_place_and_the_head_what_the_start_adds_comes_off() {
        let lines = log(
            "you are the trunk\n\nPRIMING\n\n---\n\n--- Context from: AGENTS.md ---\nx\n--- End of Context from: AGENTS.md ---",
            &[
                json!({"kind": "ask", "turn": 1, "text": "first"}),
                json!({"kind": "request", "lane": "trunk", "turn": 1}),
                json!({"kind": "response", "to_request": 2, "text": "ok"}),
                json!({"kind": "settlement", "from": "turn", "to": "awaiting"}),
                json!({"kind": "idle.gap", "read": 40, "compose": 900}),
                json!({"kind": "ask", "turn": 2, "text": "second", "scoping": true}),
                json!({"kind": "settlement", "from": "awaiting", "to": "ended"}),
            ],
        );
        let mut lines = lines;
        lines[0].insert(
            "instruction_files".to_owned(),
            json!([{"path": "AGENTS.md", "sha256": "0"}]),
        );
        let derived = derived(&lines, Some("PRIMING")).expect("derived");
        assert_eq!(derived.head, "you are the trunk");
        assert_eq!(derived.instruction_files, ["AGENTS.md"]);
        assert_eq!(derived.fixed_asks, [0]);
        assert_eq!(derived.steps.len(), 3);
        assert!(
            derived.steps[0]["place"].get("answers").is_none(),
            "the first is fixed"
        );
        assert_eq!(
            derived.steps[1]["place"]["answers"],
            json!(3),
            "{}",
            derived.steps[1]
        );
        assert_eq!(derived.steps[1]["place"]["compose_ms"], json!(900));
        assert_eq!(derived.steps[1]["scoping"], json!(true));
        assert_eq!(derived.steps[2]["step"], json!("end"));
        // And the scenario it writes reads as one.
        let text = scenario_text("s", &derived, &Canned::default());
        let read = crate::drive::scenario::parse(&text).expect("a scenario");
        assert_eq!(read.fixed_asks, [0]);
        assert_eq!(read.steps.len(), 3);
    }

    /// The operator's gestures (the app audit's page walk, F20): each one a
    /// log holds derives as its step -- an entry picked by its text, a line
    /// by its call's id or its answer's text, never by a seq -- and the steps
    /// read as a scenario again. The replay's operator lines are the round
    /// trip's, in `drive_scenario_cli`.
    #[test]
    #[allow(clippy::too_many_lines)]
    fn every_gesture_derives_as_its_step() {
        let answer = "It holds a note.\n\nAlso: ports.";
        // Seqs 1 to 5: a trunk request that called `call-1`, its result,
        // and the request after it, answered.
        let prefix = [
            json!({"kind": "request", "lane": "trunk", "turn": 1}),
            json!({"kind": "response", "to_request": 1, "text": "Reading it."}),
            json!({"kind": "tool_call", "id": "call-1", "request": 1, "turn": 1, "shown": "a note\n"}),
            json!({"kind": "request", "lane": "trunk", "turn": 1}),
            json!({"kind": "response", "to_request": 4, "text": answer}),
        ];
        let kept = |text: &str, from: &str| {
            json!({"kind": "patch", "lane": "operator", "op": "add", "entry": {
                "id": "operator-6", "text": text, "authority": "operator", "kept_from": from,
            }})
        };
        let keep = json!({"step": "keep", "from": {"call": "call-1"}, "span": "a note"});
        let refused = json!({
            "kind": "patch.refused", "lane": "self-capture", "op": "resolve",
            "entry": "operator-6", "reason": "operator-entry",
        });
        let shadowed = json!({"kind": "fork.shadowed", "why": "open", "at": 4});
        let cases: Vec<(&str, Vec<Value>, Vec<Value>)> = vec![
            (
                "a keep from a tool result",
                vec![
                    json!({"kind": "patch", "lane": "operator", "op": "add", "entry": {
                        "id": "operator-6", "text": "a note", "category": "notes",
                        "authority": "operator", "kept_from": "tool-result",
                    }}),
                ],
                vec![
                    json!({"step": "keep", "from": {"call": "call-1"}, "span": "a note", "tag": "notes"}),
                ],
            ),
            (
                "a keep from an answer",
                vec![kept("Also: ports.", "answer")],
                vec![
                    json!({"step": "keep", "from": {"answer": "Also: ports."}, "span": "Also: ports."}),
                ],
            ),
            (
                "a fork at a call, by a pinned ask",
                vec![json!({
                    "kind": "fork", "lane": "interview", "why": "operator", "trigger": "operator",
                    "ask": "open_next", "at": 1, "cut": 3,
                })],
                vec![json!({"step": "fork", "at": {"call": "call-1"}, "ask": "open_next"})],
            ),
            (
                "a fork at an answer, in the operator's words",
                vec![json!({
                    "kind": "fork", "lane": "interview", "why": "operator", "trigger": "operator",
                    "ask": "operator-text", "question": "What is in it?", "at": 4,
                })],
                vec![json!({"step": "fork", "at": {"answer": answer}, "text": "What is in it?"})],
            ),
            (
                "a wrap",
                vec![
                    kept("It holds a note.", "answer"),
                    json!({"kind": "wrap.accepted", "call": 3, "from": 5, "entry": "operator-6"}),
                ],
                vec![json!({
                    "step": "wrap", "call": "call-1", "from": {"answer": answer},
                    "span": "It holds a note.",
                })],
            ),
            (
                "a suggestion rejected, after one that lapsed",
                vec![
                    shadowed.clone(),
                    json!({"kind": "suggestion", "shadow": 6, "outcome": "unanswered"}),
                    shadowed.clone(),
                    json!({"kind": "suggestion", "shadow": 8, "outcome": "rejected"}),
                ],
                vec![json!({"step": "suggestion", "answer": "reject"})],
            ),
            (
                "a suggestion accepted, its fork no step of its own",
                vec![
                    shadowed.clone(),
                    json!({
                        "kind": "fork", "lane": "interview", "why": "operator",
                        "trigger": "operator", "ask": "open_next", "at": 4,
                    }),
                    json!({"kind": "suggestion", "shadow": 6, "outcome": "accepted", "fork": 7}),
                ],
                vec![json!({"step": "suggestion", "answer": "accept"})],
            ),
            (
                "a correction rejected",
                vec![
                    kept("a note", "tool-result"),
                    refused.clone(),
                    json!({"kind": "correction", "refused": 7, "outcome": "rejected"}),
                ],
                vec![
                    keep.clone(),
                    json!({"step": "correction", "answer": "reject"}),
                ],
            ),
            (
                "a correction accepted",
                vec![
                    kept("a note", "tool-result"),
                    refused,
                    json!({"kind": "patch", "lane": "self-capture", "op": "resolve",
                           "entry": {"id": "operator-6", "text": "a note"}}),
                    json!({"kind": "correction", "refused": 7, "outcome": "accepted", "entry": "operator-6"}),
                ],
                vec![
                    keep.clone(),
                    json!({"step": "correction", "answer": "accept"}),
                ],
            ),
            (
                "a retire",
                vec![
                    kept("a note", "tool-result"),
                    json!({"kind": "patch", "lane": "operator", "op": "retire",
                           "entry": {"id": "operator-6", "text": "a note"}}),
                ],
                vec![
                    json!({"step": "keep", "from": {"call": "call-1"}, "span": "a note", "as": "operator-6"}),
                    json!({"step": "retire", "pick": "$operator-6"}),
                ],
            ),
            (
                "a retire of an entry whose text another live entry holds",
                vec![
                    json!({"kind": "patch", "lane": "mechanical", "op": "add",
                           "entry": {"id": "mechanical/notes.md", "text": "files: a note"}}),
                    kept("a note", "tool-result"),
                    json!({"kind": "patch", "lane": "operator", "op": "retire",
                           "entry": {"id": "operator-6", "text": "a note"}}),
                ],
                vec![
                    json!({"step": "keep", "from": {"call": "call-1"}, "span": "a note", "as": "operator-6"}),
                    json!({"step": "retire", "pick": "$operator-6"}),
                ],
            ),
        ];
        let mut wrong = Vec::new();
        for (name, rest, expected) in cases {
            let lines: Vec<Value> = prefix.iter().cloned().chain(rest).collect();
            let read = log("h", &lines);
            let steps = match derived(&read, None) {
                Ok(derived) => {
                    let text = scenario_text("s", &derived, &Canned::default());
                    if let Err(error) = crate::drive::scenario::parse(&text) {
                        wrong.push(format!("{name}: its steps do not read: {error}"));
                    }
                    derived
                        .steps
                        .into_iter()
                        .map(|mut step| {
                            if let Some(step) = step.as_object_mut() {
                                step.remove("place");
                            }
                            step
                        })
                        .collect::<Vec<_>>()
                }
                Err(refusal) => {
                    wrong.push(format!("{name}: refused: {refusal}"));
                    continue;
                }
            };
            if steps != expected {
                wrong.push(format!(
                    "{name}: derived {}, not {}",
                    json!(steps),
                    json!(expected)
                ));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// An entry whose text starts with `$` is picked as `$$...`: a single
    /// `$` would read as a bound name.
    #[test]
    fn a_pick_of_text_starting_with_a_dollar_doubles_it() {
        let derived = derived(
            &log(
                "h",
                &[
                    json!({"kind": "patch", "lane": "self-capture", "op": "add",
                           "entry": {"id": "r1/c/note", "text": "$HOME is unset in the sandbox"}}),
                    json!({"kind": "patch", "lane": "operator", "op": "supersede",
                           "supersedes": "r1/c/note",
                           "entry": {"id": "operator-2", "text": "HOME is unset in the sandbox"}}),
                ],
            ),
            None,
        )
        .expect("derived");
        assert_eq!(
            derived.steps[0]["pick"],
            json!("$$HOME is unset in the sandbox")
        );
    }
}
