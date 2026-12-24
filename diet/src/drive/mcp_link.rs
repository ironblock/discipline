//! The link to one MCP server (#1184): its process, and the messages that go
//! to it and come from it. [`super::mcp_servers`] says what it is asked.
//!
//! It speaks JSON-RPC 2.0, one message to a line, over the server's standard
//! input and output. A thread of its own writes to the server, so one that
//! reads nothing holds nobody up, and a stop reaches a call to it. A line that
//! is no message is passed over: programs that start a server print to its
//! output too.
//!
//! **A server ends with its session, however that ends.** The drive has no
//! signal handler (#230), and it may be killed. So it starts each server under
//! a [`guard`], which is this program again. The guard hands on what the drive
//! writes, and when the drive lets go of it or is gone, that input ends. The
//! guard then ends the server and what the server started, all of which is in
//! one process group. A process that began a session of its own (`setsid`)
//! escapes it.

use std::collections::VecDeque;
use std::io::{BufRead as _, BufReader, Read, Write as _};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::client::arguments::without_halves;

/// The longest message that is read from a server, `OpenCode` 2's.
pub const LONGEST: usize = 16 * 1024 * 1024;

/// How much of a line of its standard error is read.
const LONGEST_SAID: usize = 64 * 1024;

/// How many of the last lines of its standard error are kept. A program often
/// says why it stopped some lines before its last one: Node ends with its own
/// version, and npm with the name of a file.
const LAST_LINES: usize = 20;

/// How often a request looks whether it was stopped.
const LOOKS: Duration = Duration::from_millis(50);

/// How long the end of what a server says is waited for, once it is gone.
const LAST_WORDS: Duration = Duration::from_millis(500);

/// How long a server has to end by itself once its input ended, and then how
/// long it has once it was asked to: `OpenCode` 2's and Qwen Code's.
const GRACE: Duration = Duration::from_secs(2);

/// Why a request has no result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unanswered {
    /// The server is gone.
    Gone,
    /// It did not answer in time.
    Late,
    /// The request was stopped.
    Stopped,
    /// It sent a message longer than [`LONGEST`].
    TooLong,
    /// Its answer cannot be read.
    Unreadable,
    /// It answered with an error, and said this.
    Refused {
        /// The error's code.
        code: i64,
        /// What it said.
        message: String,
    },
}

/// What was heard of a server.
#[derive(Default)]
struct Heard {
    /// The request that waits for its answer, by its id.
    waits: Option<u64>,
    /// The answer that came for it.
    answer: Option<Result<Value, Unanswered>>,
    /// The last lines that it wrote to its standard error.
    said: VecDeque<String>,
    /// Its output has ended.
    gone: bool,
    /// Its standard error has.
    silent: bool,
    /// The drive let go of it.
    let_go: bool,
    /// How its [`guard`] exited, once it has.
    exit: Option<ExitStatus>,
}

/// What the link's threads share.
struct Ends {
    heard: Mutex<Heard>,
    changed: Condvar,
    /// To the thread that writes to the server. With none, its input ends.
    write: Mutex<Option<mpsc::Sender<String>>>,
}

impl Ends {
    fn heard(&self) -> MutexGuard<'_, Heard> {
        self.heard.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Change what was heard, and wake who waits for it.
    fn hear(&self, change: impl FnOnce(&mut Heard)) {
        change(&mut self.heard());
        self.changed.notify_all();
    }

    fn write(&self) -> MutexGuard<'_, Option<mpsc::Sender<String>>> {
        self.write.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn send(&self, message: &Value) {
        if let Some(write) = self.write().as_ref() {
            let _ = write.send(format!("{message}\n"));
        }
    }

    /// End the server's input.
    fn close(&self) {
        *self.write() = None;
    }

    /// One message of the server's: an answer, or something it asks or tells.
    fn message(&self, message: &Value) {
        if let Value::Array(several) = message {
            return several.iter().for_each(|message| self.message(message));
        }
        if let Some(method) = message["method"].as_str() {
            // It may ask whether the drive is there. The drive offers a server
            // nothing else, and it said so.
            match message.get("id") {
                Some(id) if method == "ping" => {
                    self.send(&json!({"jsonrpc": "2.0", "id": id, "result": {}}));
                }
                Some(id) => self.send(&json!({"jsonrpc": "2.0", "id": id, "error":
                    {"code": -32601, "message": format!("{method} is not offered here")}})),
                None => {}
            }
            return;
        }
        let id = &message["id"];
        let id = id.as_u64().or_else(|| id.as_str()?.parse().ok());
        // Some write both, with a `null` for the one that is not there.
        let error = &message["error"];
        let answer = match message.get("result").filter(|_| error.is_null()) {
            Some(result) => Ok(result.clone()),
            None => Err(Unanswered::Refused {
                code: error["code"].as_i64().unwrap_or_default(),
                message: error["message"]
                    .as_str()
                    .unwrap_or("it gave no reason")
                    .to_owned(),
            }),
        };
        // The answer to a request that was given up is nobody's.
        self.hear(|heard| {
            if id.is_some() && heard.waits == id {
                heard.answer = Some(answer);
            }
        });
    }

    /// `line`, which is no JSON. Where it is an object that names the request
    /// that waits, it is the answer to it, and no other will come. Any other
    /// is something that the server's program prints there.
    fn unread(&self, line: &str) {
        self.hear(|heard| {
            let waits = heard.waits.filter(|_| line.starts_with('{'));
            if waits.is_some_and(|id| names(line, id)) {
                heard.answer = Some(Err(Unanswered::Unreadable));
            }
        });
    }
}

/// `line` as the message that it is, read as other clients read it: U+FFFD
/// stands for half of a character ([`without_halves`]).
fn message_in(line: &str) -> Option<Value> {
    let read = serde_json::from_str(line);
    read.or_else(|_| serde_json::from_str(&without_halves(line)))
        .ok()
}

/// Whether `line`, which is no JSON, has an `id` that is `id`.
fn names(line: &str, id: u64) -> bool {
    line.split("\"id\"").skip(1).any(|after| {
        let value = after.trim_start().strip_prefix(':').unwrap_or_default();
        let value = value.trim_start_matches([' ', '"']);
        let digits = value.split(|c: char| !c.is_ascii_digit()).next();
        digits.and_then(|digits| digits.parse().ok()) == Some(id)
    })
}

/// A server that runs.
pub struct Link {
    ends: Arc<Ends>,
    asked: AtomicU64,
}

impl std::fmt::Debug for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Link").field("gone", &self.gone()).finish()
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.let_go();
    }
}

impl Link {
    /// Start the server that `command` runs, while this program starts no other
    /// ([`crate::isolation::started`]): on macOS each could keep the other's
    /// input open.
    ///
    /// # Errors
    ///
    /// When it could not be started.
    pub fn open(mut command: Command) -> std::io::Result<Self> {
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt as _;
            // A group of its own, so that what ends the drive's ends no guard.
            command.process_group(0);
        }
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut process = crate::isolation::started(&mut command)?;
        let missing = || std::io::Error::other("a pipe to it is missing");
        let mut input = process.stdin.take().ok_or_else(missing)?;
        let output = process.stdout.take().ok_or_else(missing)?;
        let errors = process.stderr.take().ok_or_else(missing)?;
        let (write, written) = mpsc::channel::<String>();
        let ends = Arc::new(Ends {
            heard: Mutex::default(),
            changed: Condvar::new(),
            write: Mutex::new(Some(write)),
        });
        let thread = |name: &str| std::thread::Builder::new().name(name.to_owned());
        // Its input ends with this thread.
        thread("diet-mcp-to").spawn(move || {
            for message in written {
                let sent = input.write_all(message.as_bytes());
                if sent.and_then(|()| input.flush()).is_err() {
                    return;
                }
            }
        })?;
        let from = Arc::clone(&ends);
        thread("diet-mcp-from").spawn(move || {
            lines(output, LONGEST, |line, whole| {
                if !whole {
                    return from.hear(|heard| heard.answer = Some(Err(Unanswered::TooLong)));
                }
                let line = String::from_utf8_lossy(line);
                match message_in(&line) {
                    Some(message) => from.message(&message),
                    None => from.unread(&line),
                }
            });
            // One that says nothing more is let go of, if it runs or not.
            from.close();
            from.hear(|heard| heard.gone = true);
        })?;
        let from = Arc::clone(&ends);
        thread("diet-mcp-said").spawn(move || {
            lines(errors, LONGEST_SAID, |line, _| {
                let line = String::from_utf8_lossy(line).trim_end().to_owned();
                if !line.is_empty() {
                    from.hear(|heard| {
                        heard.said.push_back(line);
                        if heard.said.len() > LAST_LINES {
                            heard.said.pop_front();
                        }
                    });
                }
            });
            from.hear(|heard| heard.silent = true);
        })?;
        // One that has exited is gone, though a program that it started may
        // hold its output open. An answer that it wrote before is still read.
        let from = Arc::clone(&ends);
        thread("diet-mcp-exit").spawn(move || {
            let exit = process.wait().ok();
            from.hear(|heard| heard.exit = exit);
            let more = |heard: &mut Heard| !heard.gone;
            let waited = from
                .changed
                .wait_timeout_while(from.heard(), LAST_WORDS, more);
            drop(waited);
            from.close();
            from.hear(|heard| heard.gone = true);
        })?;
        Ok(Self {
            ends,
            asked: AtomicU64::new(0),
        })
    }

    /// Tell the server `method`, which has no answer.
    pub fn tell(&self, method: &str, params: &Value) {
        self.ends
            .send(&json!({"jsonrpc": "2.0", "method": method, "params": params}));
    }

    /// Ask the server `method`, and wait for its answer until `until`, or
    /// until `stop` says so. One request is asked at a time.
    ///
    /// # Errors
    ///
    /// Why there is no result. A request that is given up is told to the
    /// server as cancelled.
    pub fn ask(
        &self,
        method: &str,
        params: &Value,
        until: Instant,
        stop: &dyn Fn() -> bool,
    ) -> Result<Value, Unanswered> {
        let id = self.asked.fetch_add(1, Ordering::Relaxed) + 1;
        let mut heard = self.ends.heard();
        heard.waits = Some(id);
        heard.answer = None;
        self.ends
            .send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        let given_up = loop {
            if let Some(answer) = heard.answer.take() {
                heard.waits = None;
                return answer;
            }
            if heard.gone {
                heard.waits = None;
                return Err(Unanswered::Gone);
            }
            if stop() {
                break Unanswered::Stopped;
            }
            if Instant::now() >= until {
                break Unanswered::Late;
            }
            let waited = self.ends.changed.wait_timeout(heard, LOOKS);
            heard = waited.unwrap_or_else(PoisonError::into_inner).0;
        };
        heard.waits = None;
        drop(heard);
        self.tell("notifications/cancelled", &json!({"requestId": id}));
        Err(given_up)
    }

    /// Whether the server is gone.
    pub fn gone(&self) -> bool {
        self.ends.heard().gone
    }

    /// Wait until the server is gone. Whether it went by itself: `false` when
    /// the drive let go of it.
    pub fn until_gone(&self) -> bool {
        let heard = self.ends.heard();
        let waits = |heard: &mut Heard| !heard.gone && !heard.let_go;
        let heard = self.ends.changed.wait_while(heard, waits);
        !heard.unwrap_or_else(PoisonError::into_inner).let_go
    }

    /// The last lines that the server wrote to its standard error, the empty
    /// ones left out. Those of one that is gone are waited for.
    pub fn said(&self) -> Vec<String> {
        let heard = self.ends.heard();
        let more = |heard: &mut Heard| heard.gone && !heard.silent;
        let heard = self
            .ends
            .changed
            .wait_timeout_while(heard, LAST_WORDS, more);
        let heard = heard.unwrap_or_else(PoisonError::into_inner).0;
        heard.said.iter().cloned().collect()
    }

    /// How the server exited, once it is gone.
    pub fn exit(&self) -> Option<u64> {
        let runs = |heard: &mut Heard| heard.exit.is_none();
        let heard = self.ends.heard();
        let heard = self
            .ends
            .changed
            .wait_timeout_while(heard, LAST_WORDS, runs);
        let exit = heard.unwrap_or_else(PoisonError::into_inner).0.exit;
        u64::try_from(exit?.code()?).ok()
    }

    /// Let go of the server: its input ends, and its [`guard`] ends it.
    pub fn let_go(&self) {
        self.ends.close();
        self.ends.hear(|heard| heard.let_go = true);
    }

    /// Whether the server has ended, with what it started.
    pub fn ended(&self) -> bool {
        self.ends.heard().exit.is_some()
    }

    /// Wait until a server that was let go of has [ended](Self::ended). Its
    /// [`guard`] sees to that within twice [`GRACE`], and on a machine with no
    /// time to spare a little later.
    pub fn until_ended(&self) {
        let runs = |heard: &mut Heard| heard.exit.is_none();
        let heard = self.ends.heard();
        let ended = self.ends.changed.wait_timeout_while(heard, 5 * GRACE, runs);
        drop(ended);
    }
}

/// Each line of `from` without its end, until `from` ends. Of one longer than
/// `longest`, only that much is read, and `each` is told that it is not whole.
fn lines(from: impl Read, longest: usize, mut each: impl FnMut(&[u8], bool)) {
    let mut from = BufReader::new(from);
    let (mut line, mut whole) = (Vec::new(), true);
    loop {
        let Ok(read) = from.fill_buf() else { return };
        if read.is_empty() {
            // What a program wrote last may lack a line's end.
            if !line.is_empty() {
                each(&line, whole);
            }
            return;
        }
        let end = read.iter().position(|byte| *byte == b'\n');
        let part = &read[..end.unwrap_or(read.len())];
        let room = longest - line.len();
        whole &= part.len() <= room;
        line.extend_from_slice(&part[..part.len().min(room)]);
        let taken = end.map_or(read.len(), |end| end + 1);
        from.consume(taken);
        if end.is_some() {
            each(&line, whole);
            line.clear();
            whole = true;
        }
    }
}

/// Run `command`, a server and its arguments, until it exits or this program's
/// standard input ends. Then end what is left of it: the server has [`GRACE`]
/// to end by itself, its whole process group is asked to end, and what is still
/// there after [`GRACE`] more is killed. It returns once none of them is there.
/// The code to exit with: the server's own, or 128 and the number of the signal
/// that ended it.
#[cfg(unix)]
#[must_use]
pub fn guard(command: &[String]) -> u8 {
    use std::os::unix::process::{CommandExt as _, ExitStatusExt as _};
    let Some((program, arguments)) = command.split_first() else {
        return 2;
    };
    let started = Command::new(program)
        .args(arguments)
        .stdin(Stdio::piped())
        .process_group(0)
        .spawn();
    let mut server = match started {
        Ok(server) => server,
        Err(why) => {
            let _ = writeln!(
                std::io::stderr(),
                "Its program could not be started: {why}."
            );
            return 127;
        }
    };
    let group = server.id();
    let input = server.stdin.take();
    let (tell, told) = mpsc::channel();
    let ended = tell.clone();
    // What comes in is read even where the server reads nothing, or its end
    // would not be noticed.
    let (hand, handed) = mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let messages = std::io::stdin().lock().split(b'\n');
        for message in messages.map_while(Result::ok) {
            let _ = hand.send(message);
        }
        let _ = ended.send(None);
    });
    std::thread::spawn(move || {
        let Some(mut input) = input else { return };
        for mut message in handed {
            message.push(b'\n');
            if input.write_all(&message).is_err() {
                return;
            }
        }
    });
    std::thread::spawn(move || {
        let code = server.wait().map_or(1, |status| {
            let signal = status.signal().map(|signal| 128 + signal);
            status.code().or(signal).unwrap_or(1)
        });
        let _ = tell.send(Some(u8::try_from(code).unwrap_or(1)));
    });
    let code = match told.recv() {
        Ok(Some(code)) => Some(code),
        _ => told.recv_timeout(GRACE).ok().flatten(),
    };
    for end in ["-TERM", "-KILL"] {
        signal(end, group);
        let until = Instant::now() + GRACE;
        while signal("-0", group) && Instant::now() < until {
            std::thread::sleep(LOOKS);
        }
    }
    code.unwrap_or(1)
}

/// Send `what` to the process group `group`: whether it has a member.
#[cfg(unix)]
fn signal(what: &str, group: u32) -> bool {
    Command::new("/bin/kill")
        .args([what, "--", &format!("-{group}")])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The answer to a request is known by its id, however it is written. An id
    /// inside another number is another one.
    #[test]
    fn a_line_that_cannot_be_read_names_a_request_by_its_id() {
        for line in [
            r#"{"jsonrpc":"2.0","id":12,"result":{"mean":NaN}}"#,
            r#"{"result": {"mean": NaN}, "jsonrpc": "2.0", "id" : 12}"#,
            r#"{"id": "12", "result": {"id": 7, "mean": NaN}}"#,
        ] {
            assert!(names(line, 12), "{line}");
            assert!(!names(line, 1) && !names(line, 2) && !names(line, 123));
        }
        assert!(!names(r#"{"ids": 12, "text": "id 12"}"#, 12));
    }

    /// A line is read whole up to the longest one, and one that is longer is
    /// told as cut, with the next one whole again.
    #[test]
    fn a_line_that_is_too_long_is_cut_and_the_next_is_whole() {
        let mut read = Vec::new();
        lines(&b"one\nfour\n\nfive5\nend"[..], 4, |line, whole| {
            read.push((String::from_utf8_lossy(line).into_owned(), whole));
        });
        let expected = [
            ("one", true),
            ("four", true),
            ("", true),
            ("five", false),
            ("end", true),
        ];
        assert_eq!(read, expected.map(|(line, whole)| (line.to_owned(), whole)));
    }
}
