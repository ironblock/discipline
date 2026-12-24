//! The sessions whose logs a folder keeps, a line of facts for each: what
//! `diet-drive sessions FOLDER...` prints, and what the desktop app lists.
//!
//! A log can be 50 MB, nearly all of it streamed pieces of answers. What a
//! list shows stands at a log's two ends, so nothing between them is read:
//! how the session began at the first, and its latest turn at the last.

use std::io::{BufRead, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::undo;
use crate::formats::log;

/// How many characters of the first ask a line carries.
const ASK_CHARS: usize = 200;

/// How much of a log's beginning is read for its first ask, and for the
/// folder its session worked in. A log names that where it begins, and an
/// older one beside its first ask, or on the first command that ran.
const BEGINNING: u64 = 4 * 1024 * 1024;

/// How much of a log's end is read at first for its latest turn, and for a
/// change of model since. A line can be longer, and then twice as much is
/// read, and so on. A change that stands further from the end is not seen: no
/// line after it names the model, and to look for it would be to read on
/// through the whole of a long log.
const END: u64 = 64 * 1024;

/// What one log says of its session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    /// Where the log is.
    pub log: PathBuf,
    /// When the session began, in milliseconds since the Unix epoch.
    pub opened: u64,
    /// When the session that it goes on from began, when it goes on from one.
    pub from: Option<u64>,
    /// The folder its commands ran in, absolute; `None` when it ran none, or
    /// its log does not say.
    pub worktree: Option<String>,
    /// The model it asked for: the last one that its operator changed to
    /// (#1182), where what is read of the log's end shows the change, and else
    /// the one that it began with.
    pub model: String,
    /// The first words of its first ask.
    pub ask: Option<String>,
    /// How many turns its conversation has had, with those of the sessions
    /// it goes on from.
    pub turns: u64,
    /// Why no session can go on from it, when that shows at its ends.
    pub why_not: Option<String>,
}

impl Kept {
    /// The line `diet-drive sessions` prints for it. The desktop shell reads
    /// it, so its keys are fixed: each is there on every line, `null` where
    /// the log does not say.
    #[must_use]
    pub fn line(&self) -> String {
        json!({
            "log": self.log.to_string_lossy(),
            "opened": self.opened,
            "from": self.from,
            "worktree": self.worktree,
            "model": self.model,
            "ask": self.ask,
            "turns": self.turns,
            "resumes": self.why_not.is_none(),
            "why_not": self.why_not,
        })
        .to_string()
    }
}

/// The sessions whose logs are in `folders`, newest first: each file that
/// ends in `.log` in a folder, or in a folder directly in it, and that
/// begins with a session. `home` is what a log's `~` stands for.
///
/// # Errors
///
/// The first folder that cannot be read.
pub fn kept_in(folders: &[PathBuf], home: Option<&Path>) -> Result<Vec<Kept>, String> {
    let mut kept: Vec<Kept> = logs_in(folders)?
        .into_iter()
        .filter_map(|log| facts(std::fs::File::open(&log).ok()?, log, home).ok()?)
        .collect();
    kept.sort_by(|a, b| b.opened.cmp(&a.opened).then_with(|| a.log.cmp(&b.log)));
    Ok(kept)
}

/// Deletes the copies of a project's files that a session left in `folders`, or in
/// a folder directly in one, when it was killed ([`undo::sweep`]). The app gives
/// each session a folder of its own, so no later one starts beside them.
pub fn sweep(folders: &[PathBuf]) {
    for folder in folders {
        undo::sweep(folder);
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            undo::sweep(&entry.path());
        }
    }
}

/// The files that end in `.log` in `folders`, and in each folder directly in
/// one, each once.
fn logs_in(folders: &[PathBuf]) -> Result<std::collections::BTreeSet<PathBuf>, String> {
    let mut logs = std::collections::BTreeSet::new();
    let mut take = |path: PathBuf| {
        if path.extension().is_some_and(|end| end == "log") && path.is_file() {
            logs.insert(path);
        }
    };
    for folder in folders {
        let entries = std::fs::read_dir(folder)
            .map_err(|why| format!("{} cannot be read: {why}", folder.display()))?;
        for path in entries.flatten().map(|entry| entry.path()) {
            match std::fs::read_dir(&path) {
                Ok(inner) => inner.flatten().for_each(|entry| take(entry.path())),
                Err(_) => take(path),
            }
        }
    }
    Ok(logs)
}

/// What `file`, the log at `log`, says of its session; `None` when it does
/// not begin with one.
fn facts(
    mut file: impl Read + Seek,
    log: PathBuf,
    home: Option<&Path>,
) -> std::io::Result<Option<Kept>> {
    let mut reader = std::io::BufReader::new(&mut file).take(BEGINNING);
    let mut first = String::new();
    if reader.read_line(&mut first).is_err() {
        return Ok(None);
    }
    let Some(start) = of_kind(&first, "session.start") else {
        return Ok(None);
    };
    let (ask, worktree) = beginning(reader, start["cwd"].as_str().map(str::to_owned));
    // Before its first ask, a session that goes on from another has that
    // one's turns.
    let (latest, changed_to) = ending(&mut file)?;
    let turns = match latest {
        0 => start["resumed_from"]["turns"].as_u64().unwrap_or(0),
        turns => turns,
    };
    let empty = turns == 0 && start["carried_from"].is_null();
    let why_not = unreadable(first.trim_end())
        .or_else(|| empty.then(|| "Nothing was asked in this session.".to_owned()));
    Ok(Some(Kept {
        log,
        opened: start["opened"].as_u64().unwrap_or(0),
        from: start["resumed_from"]["opened"]
            .as_u64()
            .or_else(|| start["carried_from"]["log_opened"].as_u64()),
        worktree: worktree.map(|label| super::profile::expanded(&label, home)),
        model: changed_to.unwrap_or_else(|| start["model"].as_str().unwrap_or_default().to_owned()),
        ask,
        turns,
        why_not,
    }))
}

/// `line` as JSON, when it is a line of `kind`.
fn of_kind(line: &str, kind: &str) -> Option<Value> {
    serde_json::from_str::<Value>(line)
        .ok()
        .filter(|line| line["kind"] == kind)
}

/// Why this build cannot read a log that begins with the line `first`, as a
/// sentence; `None` when it can.
pub(super) fn unreadable(first: &str) -> Option<String> {
    let version = serde_json::from_str::<Value>(first).ok()?["version"].as_i64();
    if version > Some(log::VERSION) {
        return Some("A newer version of the program wrote this session.".to_owned());
    }
    log::line(first)
        .err()
        .map(|why| format!("The first line of its log does not read: {why}."))
}

/// The first words of a session's first ask, and the folder it worked in, as
/// its log writes a path: `worktree`, when its first line names it, else from
/// the lines after that.
fn beginning(
    lines: impl BufRead,
    mut worktree: Option<String>,
) -> (Option<String>, Option<String>) {
    let mut ask = None;
    for line in lines.lines().map_while(Result::ok) {
        // A streamed piece names neither, and is told without reading it.
        if !["\"ask\"", "\"notice\"", "\"cwd\""]
            .iter()
            .any(|word| line.contains(word))
        {
            continue;
        }
        let Ok(line) = serde_json::from_str::<Value>(&line) else {
            break;
        };
        let text = line["text"].as_str().unwrap_or_default();
        let named = match line["kind"].as_str() {
            Some("ask") => {
                ask.get_or_insert_with(|| first_words(text));
                None
            }
            Some("notice") => super::session::cwd_named(text),
            Some("tool_call") => line["cwd"].as_str(),
            _ => None,
        };
        worktree = worktree.or_else(|| named.map(str::to_owned));
        if ask.is_some() && worktree.is_some() {
            break;
        }
    }
    (ask.filter(|words| !words.is_empty()), worktree)
}

/// The first words of `text`, on one line.
pub(super) fn first_words(text: &str) -> String {
    let mut words = String::new();
    for word in text.split_whitespace() {
        if !words.is_empty() {
            words.push(' ');
        }
        words.push_str(word);
        if words.chars().count() >= ASK_CHARS {
            break;
        }
    }
    words.chars().take(ASK_CHARS).collect()
}

/// The number of the latest turn a log names, read back from its end: its
/// last line of an ask, of a request on the trunk, or of a turn's end; or the
/// one before a turn that was taken back. 0 when nothing was asked. And the
/// model that its operator last changed to, where what was read shows it.
fn ending(file: &mut (impl Read + Seek)) -> std::io::Result<(u64, Option<String>)> {
    let length = file.seek(SeekFrom::End(0))?;
    let mut read = END;
    loop {
        let from = length.saturating_sub(read);
        file.seek(SeekFrom::Start(from))?;
        let mut bytes = Vec::new();
        file.by_ref().take(length - from).read_to_end(&mut bytes)?;
        let text = String::from_utf8_lossy(&bytes);
        let turn = text
            .rsplit('\n')
            .filter(|line| line.contains("\"turn\":"))
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .filter(|line| match line["kind"].as_str() {
                Some("ask" | "turn.settled" | "turn.undone") => true,
                Some("request") => line["lane"] == "trunk",
                _ => false,
            })
            .find_map(|line| {
                let undone = u64::from(line["kind"] == "turn.undone");
                line["turn"].as_u64()?.checked_sub(undone)
            });
        if turn.is_some() || from == 0 {
            let changed = text
                .rsplit('\n')
                .filter(|line| line.contains("\"model.changed\""))
                .find_map(|line| of_kind(line, "model.changed"))
                .and_then(|line| line["to"].as_str().map(str::to_owned));
            return Ok((turn.unwrap_or(0), changed));
        }
        read *= 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A session's first line, opened at `opened`, as `version` writes one.
    fn start(version: i64, opened: u64) -> String {
        json!({
            "seq": 0, "t": 0, "kind": "session.start", "version": version, "opened": opened,
            "model": "my-model", "head": [{"role": "system", "content": "You help."}],
        })
        .to_string()
    }

    /// Turn 1's ask of `text` and the note that names its folder, then the
    /// first lines of its request.
    fn asked(text: &str) -> Vec<String> {
        vec![
            json!({"seq": 1, "t": 1, "kind": "ask", "turn": 1, "text": text}).to_string(),
            json!({"seq": 2, "t": 1, "kind": "settlement", "from": "awaiting", "to": "turn"})
                .to_string(),
            json!({"seq": 3, "t": 1, "kind": "notice", "turn": 1,
                   "text": super::super::session::start_cwd_note("~/projects/my-app")})
            .to_string(),
            json!({"seq": 4, "t": 1, "kind": "request", "turn": 1, "lane": "trunk"}).to_string(),
        ]
    }

    /// `lines` as a log's text, each line ended.
    fn text(lines: &[String]) -> String {
        lines.join("\n") + "\n"
    }

    /// What `log`'s text says, with a home of its own.
    fn read(log: &str) -> Option<Kept> {
        facts(
            std::io::Cursor::new(log.as_bytes().to_vec()),
            PathBuf::from("/data/session.log"),
            Some(Path::new("/a-home")),
        )
        .expect("it reads")
    }

    /// A file that counts what is read of it: a log's beginning and its end,
    /// with `gap` bytes of streamed pieces between them, made as they are read.
    struct Long {
        beginning: Vec<u8>,
        gap: u64,
        end: Vec<u8>,
        at: u64,
        read: std::rc::Rc<std::cell::Cell<u64>>,
    }

    impl Long {
        fn len(&self) -> u64 {
            (self.beginning.len() + self.end.len()) as u64 + self.gap
        }

        fn byte(&self, at: u64) -> u8 {
            const PIECE: &[u8] = b"{\"kind\":\"delta\",\"text\":\"a word \"}\n";
            let after = at.checked_sub(self.beginning.len() as u64);
            match after {
                None => self.beginning[usize::try_from(at).expect("small")],
                Some(at) if at < self.gap => {
                    PIECE[usize::try_from(at % PIECE.len() as u64).expect("small")]
                }
                Some(at) => self.end[usize::try_from(at - self.gap).expect("small")],
            }
        }
    }

    impl Read for Long {
        fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
            let left = self.len().saturating_sub(self.at);
            let count = into.len().min(usize::try_from(left).unwrap_or(usize::MAX));
            for byte in &mut into[..count] {
                *byte = self.byte(self.at);
                self.at += 1;
            }
            self.read.set(self.read.get() + count as u64);
            Ok(count)
        }
    }

    impl Seek for Long {
        fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
            self.at = match to {
                SeekFrom::Start(at) => at,
                SeekFrom::End(back) => self.len().saturating_add_signed(back),
                SeekFrom::Current(on) => self.at.saturating_add_signed(on),
            };
            Ok(self.at)
        }
    }

    /// What a list shows of a session stands on one line, its folder as the
    /// machine's own path, and every key is there.
    #[test]
    fn a_line_says_how_a_session_began_and_how_far_it_came() {
        let mut lines = vec![start(log::VERSION, 1_797_840_900_000)];
        lines.extend(asked("Make the\n  failing tests pass."));
        lines.push(
            json!({"seq": 9, "t": 9, "kind": "turn.settled", "turn": 12, "reason": "final"})
                .to_string(),
        );
        let kept = read(&text(&lines)).expect("a session");
        let line: Value = serde_json::from_str(&kept.line()).expect("JSON");
        assert_eq!(
            line,
            json!({
                "log": "/data/session.log",
                "opened": 1_797_840_900_000_u64,
                "from": null,
                "worktree": "/a-home/projects/my-app",
                "model": "my-model",
                "ask": "Make the failing tests pass.",
                "turns": 12,
                "resumes": true,
                "why_not": null,
            })
        );
    }

    /// A log written before the first ask named the folder has it on the
    /// first command that ran. A long ask is cut.
    #[test]
    fn an_older_logs_folder_is_read_from_its_first_command() {
        let call = json!({"seq": 9, "t": 9, "kind": "tool_call", "turn": 1, "request": 4,
                          "name": "bash", "cwd": "/work/there"});
        let mut lines = vec![start(12, 7)];
        lines.extend(asked(&"word ".repeat(400)));
        lines.remove(3);
        lines.push(call.to_string());
        let kept = read(&text(&lines)).expect("a session");
        assert_eq!(kept.worktree.as_deref(), Some("/work/there"));
        let ask = kept.ask.expect("an ask");
        assert_eq!(ask.chars().count(), ASK_CHARS);
        assert!(ask.starts_with("word word "), "{ask}");
    }

    /// The model is the last one that the operator changed to, where the
    /// change stands in what is read of the end. A log that is no longer than
    /// that shows each.
    #[test]
    fn the_model_is_the_last_one_that_the_logs_end_shows() {
        let changed = |to: &str| {
            json!({"seq": 9, "t": 9, "kind": "model.changed", "from": "a", "to": to,
                   "window": 65536, "window_by": "reported"})
            .to_string()
        };
        let mut lines = vec![start(log::VERSION, 7)];
        lines.extend(asked("Build it."));
        let model = |lines: &[String]| read(&text(lines)).expect("a session").model;
        assert_eq!(model(&lines), "my-model");
        lines.extend([changed("small"), changed("large")]);
        lines.extend(asked("And test it."));
        assert_eq!(model(&lines), "large");
        // Far from the end, it is not seen.
        let piece = json!({"seq": 9, "t": 9, "kind": "delta", "request": 4, "text": "a word "});
        lines.extend(vec![piece.to_string(); 2_000]);
        lines.extend(asked("Again."));
        assert_eq!(model(&lines), "my-model");
    }

    /// A session that goes on from another says when that one began. It has
    /// that one's turns before its own first ask, and can be gone on from
    /// then too. Its folder stands on its first line.
    #[test]
    fn a_session_that_goes_on_lists_with_the_turns_before_it() {
        let sha256 = "c".repeat(64);
        let mut first: Value = serde_json::from_str(&start(log::VERSION, 7)).expect("JSON");
        first["cwd"] = json!("~/projects/other");
        first["resumed_from"] = json!({
            "log_sha256": sha256, "opened": 5, "last_seq": 90, "turns": 12,
            "trunk_sha256": sha256, "beside_sha256": sha256,
        });
        let kept = read(&text(&[first.to_string()])).expect("a session");
        assert_eq!((kept.from, kept.turns), (Some(5), 12));
        assert_eq!((kept.ask, kept.why_not), (None, None));
        assert_eq!(kept.worktree.as_deref(), Some("/a-home/projects/other"));
        let mut lines = vec![first.to_string()];
        lines.push(asked("Go on.")[0].replace("\"turn\":1", "\"turn\":13"));
        let kept = read(&text(&lines)).expect("a session");
        assert_eq!((kept.turns, kept.ask.as_deref()), (13, Some("Go on.")));
    }

    /// A turn that was taken back is not one of the session's.
    #[test]
    fn a_turn_that_was_taken_back_is_not_counted() {
        let undone =
            |turn: u64| json!({"seq": 9, "t": 9, "kind": "turn.undone", "turn": turn, "from": 1});
        let mut lines = vec![start(log::VERSION, 7)];
        lines.extend(asked("Build it."));
        lines.push(asked("And test it.")[0].replace("\"turn\":1", "\"turn\":2"));
        lines.push(undone(2).to_string());
        assert_eq!(read(&text(&lines)).expect("a session").turns, 1);
        lines.push(undone(1).to_string());
        let kept = read(&text(&lines)).expect("a session");
        assert_eq!((kept.turns, kept.why_not.is_some()), (0, true));
    }

    /// The streamed pieces between a log's two ends are not read, so a log of
    /// 50 MB is listed as fast as a short one: also when its last line is
    /// longer than what is read of the end at first.
    #[test]
    fn a_long_log_is_not_read_through() {
        let mut beginning = vec![start(log::VERSION, 7)];
        beginning.extend(asked("Build it."));
        let settled = json!({"seq": 9, "t": 9, "kind": "turn.settled", "turn": 31,
                             "reason": "final"});
        let ran = json!({"seq": 10, "t": 9, "kind": "tool_call", "turn": 1,
                         "shown": "x".repeat(200_000)});
        for (end, bound) in [
            (vec![settled.to_string()], 200_000),
            (vec![settled.to_string(), ran.to_string()], 1_000_000),
        ] {
            let read = std::rc::Rc::new(std::cell::Cell::new(0));
            let long = Long {
                beginning: text(&beginning).into_bytes(),
                gap: 50 * 1024 * 1024,
                end: format!("\n{}", text(&end)).into_bytes(),
                at: 0,
                read: std::rc::Rc::clone(&read),
            };
            let kept = facts(long, PathBuf::from("/data/session.log"), None)
                .expect("it reads")
                .expect("a session");
            assert_eq!((kept.turns, kept.ask.as_deref()), (31, Some("Build it.")));
            assert!(read.get() < bound, "{} bytes were read", read.get());
        }
    }

    /// A log cut in the middle of a line, by a kill or a full disk, still
    /// lists: its last whole line of a turn says how far it came.
    #[test]
    fn a_log_cut_in_the_middle_of_a_line_still_lists() {
        let mut lines = vec![start(log::VERSION, 7)];
        lines.extend(asked("Build it."));
        let whole = text(&lines);
        let kept = read(&format!("{whole}{{\"kind\":\"request\",\"turn\":9,\"la"));
        assert_eq!(kept.map(|kept| kept.turns), Some(1));
    }

    /// A session that no other can go on from says why in a sentence, with
    /// what its log still says. A file that begins with no session is none.
    #[test]
    fn a_session_that_none_can_go_on_from_says_why() {
        let quiet = read(&text(&[start(log::VERSION, 7)])).expect("a session");
        assert_eq!(quiet.turns, 0);
        assert_eq!(
            quiet.why_not.as_deref(),
            Some("Nothing was asked in this session.")
        );
        let mut newer = vec![start(log::VERSION + 1, 7)];
        newer.extend(asked("Build it."));
        let newer = read(&text(&newer)).expect("a session");
        assert_eq!(newer.ask.as_deref(), Some("Build it."));
        assert_eq!(
            newer.why_not.as_deref(),
            Some("A newer version of the program wrote this session.")
        );
        for other in ["", "a line of another program\n", "{\"kind\":\"start\"}\n"] {
            assert_eq!(read(other), None, "{other:?}");
        }
    }

    /// A folder's sessions are the logs in it and in each folder directly in
    /// it, as the desktop app keeps them, newest first.
    #[test]
    fn a_folders_sessions_are_listed_newest_first() {
        let folder =
            std::env::temp_dir().join(format!("diet-sessions-listed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let keep = |at: &str, opened: u64| {
            let path = folder.join(at);
            std::fs::create_dir_all(path.parent().expect("a folder")).expect("made");
            let mut lines = vec![start(log::VERSION, opened)];
            lines.extend(asked("Build it."));
            std::fs::write(&path, text(&lines)).expect("written");
        };
        keep("2026-01-01_my-app/session.log", 1);
        keep("2026-01-03_my-app/session.log", 3);
        keep("other.log", 2);
        keep("2026-01-01_my-app/files/deeper.log", 4);
        keep("notes.txt", 5);
        std::fs::write(folder.join("server.log"), "it listens\n").expect("written");
        let listed = kept_in(std::slice::from_ref(&folder), None).expect("it lists");
        assert_eq!(
            listed.iter().map(|kept| kept.opened).collect::<Vec<_>>(),
            [3, 2, 1]
        );
        let gone = kept_in(&[folder.join("none")], None).expect_err("not there");
        assert!(gone.contains("none cannot be read"), "{gone}");
        // What a killed session left goes, there and beside its own log.
        let left =
            ["undo-copies-2.git", "2026-01-03_my-app/undo-copies-3.git"].map(|at| folder.join(at));
        for at in &left {
            std::fs::create_dir_all(at.join("objects")).expect("made");
        }
        sweep(&[folder.clone(), folder.join("none")]);
        assert!(left.iter().all(|at| !at.exists()) && folder.join("other.log").exists());
        let _ = std::fs::remove_dir_all(&folder);
    }
}
