//! A session served over HTTP: its log as a stream of server-sent events,
//! its commands as JSON posts (#117 R2c, increment I4 of
//! `diet/drive/plans/r2c-proposal.md`).
//!
//! These routes, and nothing else answers:
//!
//! * `GET /events` replays the log from a sequence number and then tails it,
//!   every line or, with `kinds=<kind>,<kind>`, only those kinds; with
//!   `elide=confined` each call's confinement argv is dropped (#1037).
//!   Each event is `id: <opened>-<seq>` and one `data:` line; `opened` is the
//!   session's own start time, read from its first event, so a page that
//!   resumes against a restarted process is told `410` instead of being fed
//!   another session's events as if they continued its own (D7).
//! * `GET /line/<seq>` answers one logged line whole, and `GET
//!   /refill-preview` the next refill (#1038): its render, sections and
//!   whole message, read by the refill's own code. `GET /wrap-preview/<seq>`
//!   answers what a wrap of that `tool_call` line's result would have the
//!   server read again (#1035), `{"tokens": <n>}`, or `404` where no wrap of
//!   it would be taken ([`Session::wrap_preview`]).
//!   While a session's shadows are hidden, `/events` and `/line/<seq>`
//!   leave their `fork.shadowed` lines out; `/events` declares each one it
//!   leaves out, `event: skipped` with the line's `id:` and `{"seq"}`, so a
//!   reader that holds the log gapless reads on past it.
//! * `GET /state` answers what the session is doing now, as one JSON
//!   object ([`Session::status`], #756); `GET /wait?until=idle|<kind>&
//!   after=<seq>&timeout=<s>` answers the same once the session is idle or
//!   a line of that kind is logged after `after`, with the line as `event`,
//!   or at the timeout (capped at [`WAIT_CAP`]) with `timed_out`. Neither
//!   logs anything. `GET /memory` answers working memory as the session
//!   holds it ([`Session::memory`]): the live entries, or every one with
//!   `?all`, in the object's own dump shape.
//! * `GET /models` answers the models that the session's server lists, each
//!   with its context window when the server gives one (#1182): the line that
//!   `diet-drive models` prints, asked with the session's own key, headers,
//!   proxy and certificates, and holding none of them. It logs nothing.
//!   `{"kind": "change-model", "model": <name>}` asks another of them from the
//!   next request on, or reads the window of the one in use again. Any session
//!   but one on the operator's own server keeps the model that it started with:
//!   there the route is `404`, and the command is refused in a sentence. So it
//!   is with `{"kind": "change-effort", "effort": <level>}`, which asks for
//!   another level of effort from the next request on, or for the server's own
//!   default where it names no `effort`.
//! * `{"kind": "undo", "turn": <turn>}` takes the last turn back, and the files
//!   that it changed ([`Session::undo`], #1180). It answers `{"undone": <seq>}`,
//!   the line that says what became of them. A refusal of it that says
//!   `not-rebuilt` says `why` too. One that says `asks-first` says what the
//!   operator has to know before ([`stands_in_the_way`]). The command goes through once
//!   it has `files`, which says what they want of the files that a command may not
//!   have changed alone: `back`, or `leave`.
//! * `GET /paths?like=<text>` answers the project's files and folders whose
//!   path is like the text a person typed after `@` ([`super::paths`]), the
//!   best first, as `{"paths": [<path>, ...]}`: each from the project's
//!   folder, a folder with a slash at its end. `like` may be given again,
//!   with the same text in another normal form. `missing` says why files may
//!   be missing: `reading` while the project is read for the first time, and
//!   `cut` when it was too large to read whole. A file whose name holds a
//!   character that does not show is not among them. `404` when the session
//!   has no project folder. It logs nothing.
//! * `GET /slash-commands` answers the person's own commands and the
//!   project's, read from their files now ([`super::slash`]), as
//!   `{"commands": [{"name", "description"?, "text", "from"}], "left_out":
//!   [{"file", "reason"}]}`: `from` is `person` or `project`, and
//!   `left_out` names each file or folder that was left out. It logs
//!   nothing.
//! * `POST /commands` takes `{"kind": <command>, ...}`. A refusal is `409`
//!   with its tag, and the session has logged it (D8). A malformed command
//!   is `400`, logging nothing; one carrying keys its kind does not take
//!   names them, `{"stray_keys": [...]}`. An ask may carry
//!   `"scoping": true`, the operator's mark that warrants the capture gap's
//!   fork (#374); its `ask` line carries it.
//! * `POST /approve` takes `{"call": <id>, "scope": once|session|workspace|
//!   decline}`, the operator's answer to the prompt waiting on that call
//!   (#298 point 8): `204`, or `409` with its tag (`nothing-waiting`,
//!   `stale`; `not-standing`, `no-store` beside them), logging nothing.
//!   Beside the log's lines `/events` carries two named events with no
//!   `id:`, never logged (#389, ruled 5982826097, as #400's surface reads
//!   them): `waiting` `{request, id, command, cwd, reason, segments}`, re-sent
//!   after the history on every connect while it waits, and `answered`
//!   `{request, id}` once the operator decides. The log (v4) records the
//!   decision on the call's own `tool_call` line.
//! * `POST /files` takes a PNG's raw bytes as `image/png` (#513): `200`
//!   `{"sha256", "bytes"}`, `400` without the PNG signature, `413` past
//!   `attach::MAX_BYTES`. The bytes are held for the session and, with a
//!   recording, copied to `<recording>/files/<sha256>`; the `ask` line
//!   names an upload either way, since this route answers it. An ask's optional
//!   `"files": [<sha256>, ...]` attaches them, before the PNGs its words
//!   name; a digest that `GET /files/<sha256>` does not answer refuses the
//!   ask `400`. That route answers the bytes as `image/png` -- an upload's, or
//!   any picture's that the recording holds, as one attached by path or one
//!   from the session that this one goes on from -- or `404`. The changed
//!   lines that a `files.changed` line names (#1180) it answers as JSON. A word
//!   of the ask that ends in `.png` and names no file attaches nothing: the ask
//!   goes as it stands, and its answer names the word,
//!   `"no_such_file": [<word>, ...]`.
//!
//! # Who may drive it
//!
//! Loopback is not a boundary against the author's own browser: any page they
//! visit can reach `127.0.0.1`, and was measured doing so (R2c critique,
//! finding 1). So every request's `Host` must be one this server answers to,
//! an `Origin`, when present, must be on the allowed list, and a post must be
//! `application/json` -- which a page on another site can only send after a
//! preflight, and the preflight is answered only for an origin on the
//! allowed list (D17; #719, for the native shell's webview), every answer to
//! one saying the origin is allowed. `/files` takes
//! `image/png`, which is no form encoding either, so the same holds. What this does not stop
//! is another program on the same machine, or another host once the server
//! listens off loopback; that is Basic auth's job (I7, D10). With a
//! [`Credential`] set, every request that passes those checks must also
//! present it, or is `401` -- on every route, and on paths that are none.
//!
//! # One thread per connection
//!
//! A reader holds its thread for as long as it reads, and readers get owned
//! copies of the log (`Session::wait_from`), so none of them can stall the
//! session or another client. Each connection has a read timeout while its
//! request arrives and a write timeout for as long as it is written to, and
//! there is a cap on how many there are at once (D11).
//!
//! How a logged event is written is a parameter, [`Render`] -- the binary
//! passes `session::render`, the log format's own writer (`diet/formats/log`)
//! -- and nothing here reads an event's kind but `/wait`, which reads the
//! log's own line for it (`session::line_value`), whatever `Render` is.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};
use std::io::{self, Read as _, Write as _};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use super::attach::{self, Attaching, Unattachable, Upload};
use super::paths::Paths;
use super::session::{
    CommandKind, Forking, GapEnd, IdleGap, InTheWay, Logged, Refusal, Rejected, Said, Session,
    Settlement, Wants,
};
use super::tool_loop::{Decision, Prompt};
use crate::client::stream::Streaming;
use crate::digest::sha256;
use crate::formats::record::json::{self, Value};

/// How one logged event is written as the `data:` of its server-sent event.
/// It must not contain a line break: one event, one `data:` line.
pub type Render = fn(&Logged) -> String;

/// Write `session`'s log to `out` as each line is appended (`--log`, #157):
/// each line's `render`, then a line break, in one write, flushed -- byte for
/// byte the `data:` text `GET /events` streams, one line each, from the
/// first. The write is the appending thread's own ([`Session::write_through`],
/// #230), so a line is written before its append returns; a kill can tear
/// only the line being written. The first write that fails is handed to
/// `failed`, and nothing is written after it.
pub fn write_through<S: Streaming + 'static>(
    session: &Session<S>,
    render: Render,
    mut out: impl io::Write + Send + 'static,
    mut failed: impl FnMut(io::Error) + Send + 'static,
) {
    let mut broken = false;
    session.write_through(Box::new(move |logged| {
        if broken {
            return;
        }
        let line = render(logged);
        debug_assert!(!line.contains('\n'), "one event, one line: {line}");
        if let Err(why) = out
            .write_all(format!("{line}\n").as_bytes())
            .and_then(|()| out.flush())
        {
            broken = true;
            failed(why);
        }
    }));
}

/// What starting a session's writers emptied that held something -- a
/// previous record, its sidecar, a previous log -- so that a failure after
/// it says so: a previous record lost without a trace is what the first real
/// drive would meet (#264, ruled (i)).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Emptied(Vec<String>);

impl Emptied {
    /// Note that `what` was emptied.
    pub fn push(&mut self, what: String) {
        self.0.push(what);
    }

    /// `why`, and what was already emptied before it, when anything was.
    #[must_use]
    pub fn named(&self, why: String) -> String {
        if self.0.is_empty() {
            why
        } else {
            format!(
                "{why}; already emptied before this failure: {}",
                self.0.join(", ")
            )
        }
    }
}

/// How soon a comment follows the last line of a stream. `WebKit`'s network
/// stack, which the desktop app reads through, may hold a write back when it
/// comes within a millisecond of the one before it, until more comes. A turn's
/// last lines come that close together, so the page got them a heartbeat late
/// and showed the turn as running until then. A long session's history is still
/// on its way when this comment comes, and may be held back with it. So each
/// comment after it waits twice as long as the one before, up to a heartbeat.
const AFTER_A_LINE: Duration = Duration::from_millis(50);

/// How a server behaves at its edges.
#[derive(Debug, Clone)]
pub struct Config {
    /// How long a stream may be silent before a comment line is sent. The
    /// write is also how a reader that left is noticed. After a line, the
    /// first one comes sooner ([`AFTER_A_LINE`]).
    pub heartbeat: Duration,
    /// How long a request may take to arrive, head and body together: one
    /// deadline for the whole request, not a bound on each read, so a client
    /// that sends a byte at a time cannot hold its connection open.
    pub read_timeout: Duration,
    /// How long one write to a client may block.
    pub write_timeout: Duration,
    /// How many connections may be open at once.
    pub max_connections: usize,
    /// The largest request head read, in bytes.
    pub max_head: usize,
    /// The largest command body read, in bytes.
    pub max_body: usize,
    /// The origins allowed to drive the session, as a browser sends them
    /// (`http://localhost:5173`). Each one's host and port is also accepted
    /// as a `Host`, which is what a development proxy forwards.
    pub allowed_origins: Vec<String>,
    /// The Basic credential every request must present. `None` asks for
    /// none, which the binary allows on loopback only.
    pub credential: Option<Credential>,
    /// What an ask's named PNGs are checked against and copied to (#372).
    /// The default has no read scope, and attaches nothing.
    pub attaching: Attaching,
    /// The surface's built bundle, served on this origin beside the session's
    /// routes (#716): `GET /` is its `index.html`, and any other `GET` no
    /// route answers is a file under it. The page then drives the session
    /// same-origin, with no proxy. `None` serves no page.
    pub ui: Option<std::path::PathBuf>,
    /// The operator's own server, whose models they may change between
    /// (#1182). `None` for a session that keeps the model it started with.
    pub own_server: Option<super::own_server::Own>,
    /// The folder of the person's own slash commands ([`super::slash`]).
    /// `None` reads the project's alone.
    pub slash: Option<std::path::PathBuf>,
    /// The PNGs of what an earlier session gives back, which an ask of this
    /// one may name as it names an upload.
    pub uploads: Vec<Upload>,
}

/// A Basic credential, `user:password` (D10). Only a digest of what a client
/// sends for it -- the base64 of `user:password` -- is kept, and it is never
/// printed.
#[derive(Clone, PartialEq, Eq)]
pub struct Credential([u8; 32]);

impl Credential {
    /// The credential `user:password`, or nothing when there is no `:`, the
    /// user is empty, or the text holds a control character, which no
    /// browser prompt produces. An empty password is the operator's call.
    #[must_use]
    pub fn basic(user_password: &str) -> Option<Self> {
        let usable = user_password
            .split_once(':')
            .is_some_and(|(user, _)| !user.is_empty())
            && !user_password.chars().any(char::is_control);
        usable.then(|| Self(sha256(base64(user_password.as_bytes()).as_bytes())))
    }

    /// Whether an `Authorization` value presents this credential. The
    /// scheme is compared without case; the token is hashed and all 32 bytes
    /// compared with no early exit, so how long this takes says nothing about
    /// how much of a guess was right.
    fn admits(&self, authorization: Option<&str>) -> bool {
        let Some((scheme, token)) = authorization.and_then(|value| value.split_once(' ')) else {
            return false;
        };
        let presented = sha256(token.trim_start().as_bytes());
        let differs = self
            .0
            .iter()
            .zip(presented)
            .fold(0_u8, |differs, (want, got)| differs | (want ^ got));
        scheme.eq_ignore_ascii_case("basic") && differs == 0
    }
}

impl fmt::Debug for Credential {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Credential(<redacted>)")
    }
}

/// Base64, standard alphabet, padded, no line breaks (RFC 4648 section 4):
/// what a browser sends a Basic credential as, and what an attached image's
/// `data:` URI carries (`client::wire`, #372). One encoder, here, where its
/// seeded fault and its RFC vectors already are.
pub(crate) fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let byte = |at: usize| usize::from(chunk.get(at).copied().unwrap_or(0));
        let group = (byte(0) << 16) | (byte(1) << 8) | byte(2);
        for sextet in 0..4 {
            if sextet <= chunk.len() {
                out.push(char::from(ALPHABET[(group >> (18 - 6 * sextet)) & 63]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The bytes that `text`, standard base64, spells: what [`base64`] was given.
pub(crate) fn unbase64(text: &str) -> Vec<u8> {
    let sextet = |spelled: u8| match spelled {
        b'A'..=b'Z' => Some(spelled - b'A'),
        b'a'..=b'z' => Some(spelled - b'a' + 26),
        b'0'..=b'9' => Some(spelled - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let sextets: Vec<u8> = text.bytes().filter_map(sextet).collect();
    let groups = sextets.chunks(4).flat_map(|group| {
        let of = |at: usize| u32::from(group.get(at).copied().unwrap_or(0));
        let bits = (of(0) << 18) | (of(1) << 12) | (of(2) << 6) | of(3);
        let [_, bytes @ ..] = bits.to_be_bytes();
        bytes.into_iter().take(group.len().saturating_sub(1))
    });
    groups.collect()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            heartbeat: Duration::from_secs(15),
            read_timeout: Duration::from_secs(10),
            write_timeout: Duration::from_secs(10),
            max_connections: 32,
            max_head: 16 * 1024,
            max_body: 1024 * 1024,
            allowed_origins: Vec::new(),
            credential: None,
            attaching: Attaching::default(),
            ui: None,
            own_server: None,
            slash: None,
            uploads: Vec::new(),
        }
    }
}

/// A running server. Dropping it stops it accepting; its open streams end at
/// their next heartbeat.
#[derive(Debug)]
pub struct Server {
    addr: SocketAddr,
    stopping: Arc<AtomicBool>,
    live: Arc<AtomicUsize>,
    accept: Option<JoinHandle<()>>,
}

impl Server {
    /// Stop accepting, and give the open streams up to `grace` to finish:
    /// an `/events` stream closes itself once it has delivered `ended`, so
    /// a page sees the session's last line before the process exits (#291).
    pub fn finish(self, grace: Duration) {
        let live = Arc::clone(&self.live);
        drop(self);
        let until = Instant::now() + grace;
        while live.load(Ordering::SeqCst) > 0 && Instant::now() < until {
            thread::sleep(Duration::from_millis(10));
        }
    }

    /// Serve `session` on `listener`.
    ///
    /// # Errors
    ///
    /// When the listener's address cannot be read, or the accepting thread
    /// cannot start.
    pub fn start<S: Streaming + 'static>(
        listener: TcpListener,
        session: Arc<Session<S>>,
        config: Config,
        render: Render,
    ) -> io::Result<Self> {
        let addr = TcpListener::local_addr(&listener)?;
        let stopping = Arc::new(AtomicBool::new(false));
        let live = Arc::new(AtomicUsize::new(0));
        let serving = Serving {
            opened: session.opened(),
            session,
            hosts: hosts_for(addr, &config.allowed_origins),
            uploads: Arc::new(Mutex::new(
                config
                    .uploads
                    .iter()
                    .map(|upload| (upload.file.sha256.clone(), upload.clone()))
                    .collect(),
            )),
            config,
            render,
            stopping: Arc::clone(&stopping),
            live: Arc::clone(&live),
            paths: Arc::default(),
        };
        let accept = thread::Builder::new()
            .name("diet-serve".to_owned())
            .spawn(move || serving.accept(&listener))?;
        Ok(Self {
            addr,
            stopping,
            live,
            accept: Some(accept),
        })
    }

    /// Where it listens.
    #[must_use]
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// How many connections are open now.
    #[must_use]
    pub fn connections(&self) -> usize {
        self.live.load(Ordering::SeqCst)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::SeqCst);
        // Wake the accept loop so it sees the flag. If the wake cannot be
        // sent, the loop is left to end with the process rather than joined:
        // a join on a loop nothing will wake is a hang.
        let woken = TcpStream::connect_timeout(&self.addr, Duration::from_secs(1)).is_ok();
        if let Some(accept) = self.accept.take()
            && woken
        {
            let _ = accept.join();
        }
    }
}

/// The `Host` values this server answers to: loopback at its own port, and
/// each allowed origin's host and port.
fn hosts_for(addr: SocketAddr, origins: &[String]) -> Vec<String> {
    let port = addr.port();
    // The bound address as a browser writes it (`[::1]:PORT` for IPv6), and
    // the loopback names.
    let mut hosts = vec![
        addr.to_string(),
        format!("127.0.0.1:{port}"),
        format!("localhost:{port}"),
    ];
    hosts.extend(
        origins
            .iter()
            .filter_map(|origin| origin.split_once("://").map(|(_, authority)| authority))
            .map(str::to_ascii_lowercase),
    );
    hosts
}

struct Serving<S: Streaming + 'static> {
    session: Arc<Session<S>>,
    opened: u64,
    hosts: Vec<String>,
    config: Config,
    render: Render,
    stopping: Arc<AtomicBool>,
    live: Arc<AtomicUsize>,
    /// What `/files` was posted this session, by digest (#513).
    uploads: Arc<Mutex<BTreeMap<String, Upload>>>,
    /// The project's files, as `/paths` last read them.
    paths: Arc<Paths>,
}

impl<S: Streaming + 'static> Clone for Serving<S> {
    fn clone(&self) -> Self {
        Self {
            session: Arc::clone(&self.session),
            opened: self.opened,
            hosts: self.hosts.clone(),
            config: self.config.clone(),
            render: self.render,
            stopping: Arc::clone(&self.stopping),
            live: Arc::clone(&self.live),
            uploads: Arc::clone(&self.uploads),
            paths: Arc::clone(&self.paths),
        }
    }
}

/// Counts a connection for as long as its thread holds it.
struct Live(Arc<AtomicUsize>);

impl Drop for Live {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A request's head, and whatever of its body arrived with it.
struct Request {
    method: String,
    path: String,
    query: String,
    headers: Vec<(String, String)>,
    early_body: Vec<u8>,
    /// When the whole request must have arrived.
    deadline: Instant,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

/// Why no request could be read.
enum Unread {
    /// The head passed the cap.
    TooLarge,
    /// The head was not HTTP.
    Malformed,
    /// The client went away, or took longer than the read timeout.
    Gone,
}

type Handler<S> = fn(&Serving<S>, &mut TcpStream, &Request);

/// Every route there is. Anything else, `OPTIONS` included, is `404`. A
/// path ending in `/` is a prefix: `/files/` answers `/files/<sha256>`.
fn routes<S: Streaming + 'static>() -> [(&'static str, &'static str, Handler<S>); 14] {
    [
        ("GET", "/events", Serving::<S>::events),
        ("GET", "/line/", Serving::<S>::line),
        ("GET", "/refill-preview", Serving::<S>::refill_preview),
        ("GET", "/wrap-preview/", Serving::<S>::wrap_preview),
        ("GET", "/state", Serving::<S>::state),
        ("GET", "/wait", Serving::<S>::wait),
        ("GET", "/memory", Serving::<S>::memory),
        ("GET", "/paths", Serving::<S>::paths),
        ("GET", "/slash-commands", Serving::<S>::slash_commands),
        ("POST", "/commands", Serving::<S>::command),
        ("POST", "/approve", Serving::<S>::approve),
        ("POST", "/files", Serving::<S>::upload),
        ("GET", "/files/", Serving::<S>::file),
        ("GET", "/models", Serving::<S>::models),
    ]
}

/// The reason phrase for each status this server sends.
const REASONS: &[(u16, &str)] = &[
    (200, "OK"),
    (400, "Bad Request"),
    (401, "Unauthorized"),
    (403, "Forbidden"),
    (404, "Not Found"),
    (409, "Conflict"),
    (410, "Gone"),
    (413, "Content Too Large"),
    (415, "Unsupported Media Type"),
    (500, "Internal Server Error"),
    (503, "Service Unavailable"),
];

impl<S: Streaming + 'static> Serving<S> {
    fn accept(&self, listener: &TcpListener) {
        for incoming in listener.incoming() {
            if self.stopping.load(Ordering::SeqCst) {
                return;
            }
            let Ok(mut stream) = incoming else {
                // Out of descriptors, most likely: every `accept` fails at
                // once until some are freed, so wait rather than spin.
                thread::sleep(Duration::from_millis(10));
                continue;
            };
            if self.live.load(Ordering::SeqCst) >= self.config.max_connections {
                let _ = stream.set_write_timeout(Some(self.config.write_timeout));
                respond(&mut stream, 503, &Value::Object(BTreeMap::new()));
                continue;
            }
            self.live.fetch_add(1, Ordering::SeqCst);
            let live = Live(Arc::clone(&self.live));
            let serving = self.clone();
            let spawned = thread::Builder::new()
                .name("diet-serve-conn".to_owned())
                .spawn(move || {
                    let _live = live;
                    serving.connection(stream);
                });
            // A refused thread drops its closure, and with it `live` and the
            // stream: the count goes back down and the client sees a close.
            drop(spawned);
        }
    }

    fn connection(&self, mut stream: TcpStream) {
        if stream
            .set_write_timeout(Some(self.config.write_timeout))
            .is_err()
        {
            return;
        }
        let deadline = Instant::now() + self.config.read_timeout;
        let request = match read_request(&mut stream, self.config.max_head, deadline) {
            Ok(request) => request,
            Err(Unread::TooLarge) => return respond(&mut stream, 413, &empty()),
            Err(Unread::Malformed) => return respond(&mut stream, 400, &empty()),
            Err(Unread::Gone) => return,
        };
        let host_allowed = request.header("host").is_some_and(|host| {
            self.hosts
                .iter()
                .any(|allowed| allowed.eq_ignore_ascii_case(host))
        });
        let origin_allowed = request.header("origin").is_none_or(|origin| {
            self.config
                .allowed_origins
                .iter()
                .any(|allowed| allowed == origin)
                // The page this server served (#716): its own origin, the
                // `Host` it was reached at -- checked above.
                || (self.config.ui.is_some()
                    && request
                        .header("host")
                        .is_some_and(|host| origin == format!("http://{host}")))
        });
        if !host_allowed || !origin_allowed {
            return respond(&mut stream, 403, &empty());
        }
        // A page on another origin this server admits (#719): every answer
        // tells its browser so, and its preflight is answered here, before
        // any credential, as a browser sends none on a preflight.
        let admitted = request.header("origin").filter(|origin| {
            self.config
                .allowed_origins
                .iter()
                .any(|allowed| allowed == origin)
        });
        let _cors = Cors::set(admitted);
        if request.method == "OPTIONS" && admitted.is_some() {
            return respond_preflight(&mut stream);
        }
        if let Some(credential) = &self.config.credential
            && !credential.admits(request.header("authorization"))
        {
            return respond_with(&mut stream, 401, CHALLENGE, &empty());
        }
        let route = routes::<S>().into_iter().find(|(method, path, _)| {
            *method == request.method
                && (*path == request.path
                    || (path.ends_with('/') && request.path.starts_with(path)))
        });
        match (route, self.config.ui.as_deref()) {
            (Some((_, _, handler)), _) => handler(self, &mut stream, &request),
            (None, Some(ui)) if request.method == "GET" => page(&mut stream, ui, &request.path),
            (None, _) => respond(&mut stream, 404, &empty()),
        }
        let _ = stream.shutdown(Shutdown::Both);
    }

    /// `GET /events`: replay from a sequence number, then tail.
    fn events(&self, stream: &mut TcpStream, request: &Request) {
        // Which lines, and whether to drop a call's confinement argv (#1037).
        let Some((kinds, elide)) = events_filter(&request.query) else {
            return respond(stream, 400, &empty());
        };
        // While the shadows are hidden (#1038), their forks stay off the live
        // operator's view, asked for or not; the log keeps them.
        let hidden = self.session.shadows_hidden();
        let first = match request.header("last-event-id") {
            Some(id) => match resume_after(id, self.opened) {
                Ok(seq) => match seq.checked_add(1) {
                    Some(first) => first,
                    None => return respond(stream, 400, &empty()),
                },
                Err(status) => return respond(stream, status, &empty()),
            },
            None => match from_query(&request.query) {
                Some(first) => first,
                None => return respond(stream, 400, &empty()),
            },
        };
        let head = format!(
            "HTTP/1.1 200 OK\r\n{}Content-Type: text/event-stream\r\n\
             Cache-Control: no-cache\r\nConnection: close\r\n\r\n",
            Cors::headers()
        );
        if stream.write_all(head.as_bytes()).is_err() {
            return;
        }
        let mut next = first;
        // The prompt this stream last showed: a waiting prompt is shown once
        // per stream, after the lines before it.
        let mut shown: Option<Prompt> = None;
        let mut patience = self.config.heartbeat;
        // Where the session has ended, a stream that is behind sends the rest
        // of the log first, and [`Server::finish`] waits for it.
        while !self.stopping.load(Ordering::SeqCst)
            || self.session.settlement() == Settlement::Ended
        {
            // Once ended, nothing more is logged (#291): a stream past the
            // last line, `ended`, is done, and closes -- at once, not after
            // a heartbeat, which a browser reconnecting after the close
            // would otherwise wait out.
            if self.session.settlement() == Settlement::Ended
                && self.session.events_from(next).is_empty()
            {
                return;
            }
            let (batch, prompt, decided) = self.session.wait_for(next, patience, shown.as_ref());
            let fresh = prompt.is_some() && prompt != shown;
            // The prompt this stream showed is over: `answered` when the
            // operator decided it (#389 5982826097 point 3), before the
            // call's own line.
            let answered = shown.as_ref().filter(|was| {
                prompt.as_ref() != Some(*was)
                    && decided
                        .as_ref()
                        .is_some_and(|(request, id)| *request == was.request && *id == was.id)
            });
            let mut out = String::new();
            if let Some(was) = answered {
                let _ = write!(out, "event: answered\ndata: {}\n\n", was.answered());
            }
            if batch.is_empty() && !fresh && answered.is_none() {
                out.push_str(":\n\n");
                patience = patience.saturating_mul(2).min(self.config.heartbeat);
            } else {
                patience = AFTER_A_LINE.min(self.config.heartbeat);
            }
            for logged in &batch {
                next = logged.seq + 1;
                // Left out while the shadows are hidden, and declared so: a
                // gapless reader (the page) reads on past the seq, where an
                // undeclared gap waits for a resume. Its `id:` is the line's,
                // so a resume from here starts after it.
                if hidden && matches!(logged.event, super::session::Event::Shadowed { .. }) {
                    let _ = write!(
                        out,
                        "event: skipped\nid: {}-{}\ndata: {{\"seq\":{}}}\n\n",
                        self.opened, logged.seq, logged.seq
                    );
                    continue;
                }
                if let Some(kinds) = &kinds
                    && !crate::formats::log::kind_of(&super::session::line_of(logged))
                        .is_some_and(|kind| kinds.contains(&kind))
                {
                    continue;
                }
                let data = if elide {
                    (self.render)(&elided(logged))
                } else {
                    (self.render)(logged)
                };
                // One letter at a time: a search for both looks at every letter
                // here, which takes a debug build long on a long line.
                debug_assert!(
                    !data.contains('\n') && !data.contains('\r'),
                    "a renderer broke an event across lines: {data:?}"
                );
                let _ = write!(out, "id: {}-{}\ndata: {data}\n\n", self.opened, logged.seq);
            }
            if let Some(waiting) = prompt.as_ref().filter(|_| fresh) {
                let _ = write!(out, "event: waiting\ndata: {}\n\n", waiting.render());
            }
            shown = prompt;
            if stream.write_all(out.as_bytes()).is_err() || stream.flush().is_err() {
                return;
            }
        }
    }

    /// `GET /line/<seq>`: one logged line whole (#1038); `404` for a seq
    /// the log has not reached, or a shadow's fork while the shadows are
    /// hidden; `400` for no number.
    fn line(&self, stream: &mut TcpStream, request: &Request) {
        let Ok(seq) = request
            .path
            .strip_prefix("/line/")
            .unwrap_or_default()
            .parse::<u64>()
        else {
            return respond(stream, 400, &empty());
        };
        match self.session.logged(seq) {
            Some(logged)
                if !(self.session.shadows_hidden()
                    && matches!(logged.event, super::session::Event::Shadowed { .. })) =>
            {
                respond(
                    stream,
                    200,
                    &Value::Object(super::session::line_value(&logged)),
                );
            }
            _ => respond(stream, 404, &empty()),
        }
    }

    /// `GET /refill-preview`: what the next refill would carry (#1038), as
    /// [`Session::refill_preview`] reads it; `404` with no working memory.
    fn refill_preview(&self, stream: &mut TcpStream, _request: &Request) {
        match self.session.refill_preview() {
            Some(preview) => respond(stream, 200, &preview),
            None => respond(stream, 404, &empty()),
        }
    }

    /// `GET /wrap-preview/<seq>`: what a wrap of that line's result would
    /// cost now (#1035), as [`Session::wrap_preview`] counts it.
    fn wrap_preview(&self, stream: &mut TcpStream, request: &Request) {
        let call = request.path.strip_prefix("/wrap-preview/");
        let tokens = call
            .and_then(|seq| seq.parse().ok())
            .and_then(|call| self.session.wrap_preview(call).ok());
        match tokens {
            Some(tokens) => {
                let answer = BTreeMap::from([("tokens".to_owned(), integer(tokens))]);
                respond(stream, 200, &Value::Object(answer));
            }
            None => respond(stream, 404, &empty()),
        }
    }

    /// `GET /state`: what the session is doing now (#756), as
    /// [`Session::status`] reads it.
    fn state(&self, stream: &mut TcpStream, _request: &Request) {
        respond(stream, 200, &self.session.status());
    }

    /// `GET /memory`: working memory as the session holds it (#756), the
    /// live entries, or every entry with `?all`; `400` for any other query.
    fn memory(&self, stream: &mut TcpStream, request: &Request) {
        let all = match request.query.as_str() {
            "" => false,
            "all" | "all=true" => true,
            _ => return respond(stream, 400, &empty()),
        };
        respond(stream, 200, &self.session.memory(all));
    }

    /// `GET /paths?like=<text>`: the project's files and folders whose path
    /// is like the text, as [`Paths::like`] orders them. `400` for any other
    /// query, `404` with no project folder, and `500` with the `reason` when
    /// the files could not be listed.
    fn paths(&self, stream: &mut TcpStream, request: &Request) {
        let typed = request.query.split('&');
        let typed = typed.map(|form| form.strip_prefix("like=").and_then(unescaped));
        let Some(typed) = typed.collect::<Option<Vec<String>>>() else {
            return respond(stream, 400, &empty());
        };
        if self.session.project().is_none() {
            return respond(stream, 404, &empty());
        }
        let (session, stopping) = (Arc::clone(&self.session), Arc::clone(&self.stopping));
        let found = self.paths.like(&typed, move || {
            let begun = Instant::now();
            session
                .project_files(&|| begun.elapsed() >= LISTED_FOR || stopping.load(Ordering::SeqCst))
        });
        match found {
            Ok(found) => {
                let paths = found.paths.into_iter().map(Value::String).collect();
                let mut answer = BTreeMap::from([("paths".to_owned(), Value::Array(paths))]);
                if let Some(missing) = found.missing {
                    let missing = Value::String(missing.tag().to_owned());
                    answer.insert("missing".to_owned(), missing);
                }
                respond(stream, 200, &Value::Object(answer));
            }
            Err(why) => {
                let why = BTreeMap::from([("reason".to_owned(), Value::String(why))]);
                respond(stream, 500, &Value::Object(why));
            }
        }
    }

    /// `GET /slash-commands`: what the person's own folder and the project's
    /// hold now ([`super::slash::read`]).
    fn slash_commands(&self, stream: &mut TcpStream, _request: &Request) {
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
        let held = super::slash::read(
            self.config.slash.as_deref(),
            self.session.project(),
            home.as_deref(),
        );
        let object = |fields: Vec<(&str, String)>| {
            let fields = fields.into_iter();
            Value::Object(
                fields
                    .map(|(key, value)| (key.to_owned(), Value::String(value)))
                    .collect(),
            )
        };
        let commands = held.commands.into_iter().map(|(name, command)| {
            let from = if command.project { "project" } else { "person" };
            let mut fields = vec![
                ("name", name),
                ("text", command.text),
                ("from", from.to_owned()),
            ];
            fields.extend(command.description.map(|text| ("description", text)));
            object(fields)
        });
        let left_out = held.left_out.into_iter();
        let left_out = left_out.map(|(file, why)| object(vec![("file", file), ("reason", why)]));
        let held = BTreeMap::from([
            ("commands".to_owned(), Value::Array(commands.collect())),
            ("left_out".to_owned(), Value::Array(left_out.collect())),
        ]);
        respond(stream, 200, &Value::Object(held));
    }

    /// `GET /wait?until=idle|<kind>&after=<seq>&timeout=<s>` (#756): the
    /// state once the session is idle, or once a line of that kind is
    /// logged after `after` (from the first line when absent), with that
    /// line as `event`; or, at `timeout` -- [`WAIT_DEFAULT`] when absent,
    /// at most [`WAIT_CAP`] -- the state as it is, `timed_out`. `400` for
    /// any other query.
    fn wait(&self, stream: &mut TcpStream, request: &Request) {
        let Some((until, after, patience)) = wait_query(&request.query) else {
            return respond(stream, 400, &empty());
        };
        let Some(mut next) = after.map_or(Some(0), |after| after.checked_add(1)) else {
            return respond(stream, 400, &empty());
        };
        let deadline = Instant::now() + patience;
        loop {
            let mut matched = None;
            if let Some(kind) = until {
                let hidden = self.session.shadows_hidden();
                for logged in self.session.events_from(next) {
                    next = logged.seq + 1;
                    // A hidden shadow is no line this view waits for (#1038).
                    if hidden && matches!(logged.event, super::session::Event::Shadowed { .. }) {
                        continue;
                    }
                    let line = super::session::line_value(&logged);
                    if line.get("kind") == Some(&Value::String(kind.to_owned())) {
                        matched = Some(line);
                        break;
                    }
                }
            }
            let Value::Object(mut status) = self.session.status() else {
                unreachable!("the status is an object");
            };
            let idle = status.get("idle") == Some(&Value::Boolean(true));
            let done = matched.is_some() || (until.is_none() && idle);
            let now = Instant::now();
            if done || now >= deadline || self.stopping.load(Ordering::SeqCst) {
                status.insert("timed_out".to_owned(), Value::Boolean(!done));
                if let Some(line) = matched {
                    status.insert("event".to_owned(), Value::Object(line));
                }
                return respond(stream, 200, &Value::Object(status));
            }
            let patience = (deadline - now).min(self.config.heartbeat);
            if until.is_none() {
                self.session.wait_until_idle(patience);
            } else {
                let _ = self.session.wait_from(next, patience);
            }
        }
    }

    /// `POST /commands`: one command, answered with what the session did.
    fn command(&self, stream: &mut TcpStream, request: &Request) {
        let Some(object) = self.posted(stream, request) else {
            return;
        };
        let Some(command) = Command::from_object(&object) else {
            return respond(stream, 400, &malformed(&object));
        };
        let (status, reply) = self.run(command);
        respond(stream, status, &Value::Object(reply));
    }

    /// `POST /approve`: the operator's answer to the prompt waiting on a
    /// call (#298 point 8). `200` when it answered it; `409` with the
    /// refusal's tag when it did not, and nothing is logged.
    fn approve(&self, stream: &mut TcpStream, request: &Request) {
        let Some(object) = self.posted(stream, request) else {
            return;
        };
        let (Some(Value::String(call)), Some(Value::String(scope)), 2) =
            (object.get("call"), object.get("scope"), object.len())
        else {
            return respond(stream, 400, &empty());
        };
        let Some(decision) = Decision::ALL
            .iter()
            .copied()
            .find(|decision| decision.tag() == scope)
        else {
            return respond(stream, 400, &empty());
        };
        match self.session.approve(call, decision) {
            // 204, as ruled (#389 5982826097 point 4): nothing to say.
            Ok(()) => respond_no_content(stream),
            Err(refusal) => respond(
                stream,
                409,
                &Value::Object(BTreeMap::from([(
                    "refused".to_owned(),
                    Value::String(refusal.tag().to_owned()),
                )])),
            ),
        }
    }

    /// `POST /files`: a PNG's raw bytes (#513), held for the session and,
    /// with a recording, copied beside it. `415` for a body that is not
    /// `image/png`, `400` without a length or the PNG signature, `413` past
    /// [`attach::MAX_BYTES`], `500` when the copy cannot be kept.
    fn upload(&self, stream: &mut TcpStream, request: &Request) {
        let png_body = request.header("content-type").is_some_and(|kind| {
            kind.split(';')
                .next()
                .is_some_and(|kind| kind.trim().eq_ignore_ascii_case(attach::MEDIA_TYPE))
        });
        if !png_body {
            // Answered, then its body read before the close (#731): one left
            // unread resets the connection, and the reply is lost.
            respond(stream, 415, &empty());
            return drained(stream, request);
        }
        let Some(length) = request
            .header("content-length")
            .and_then(|length| length.trim().parse::<u64>().ok())
        else {
            return respond(stream, 400, &empty());
        };
        let Some(length) = usize::try_from(length)
            .ok()
            .filter(|_| length <= attach::MAX_BYTES)
        else {
            // Read the declared body before answering: a close with it
            // unread can reset the connection, and a browser then sees a
            // failed fetch instead of the 413 (#515's review).
            drain(stream, &request.early_body, length, request.deadline);
            return respond(stream, 413, &empty());
        };
        let Some(body) = read_body(stream, &request.early_body, length, request.deadline) else {
            return;
        };
        match attach::uploaded(body, self.config.attaching.recording.as_deref()) {
            Ok(upload) => {
                let reply = BTreeMap::from([
                    (
                        "sha256".to_owned(),
                        Value::String(upload.file.sha256.clone()),
                    ),
                    ("bytes".to_owned(), integer(upload.file.bytes)),
                ]);
                self.uploads
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(upload.file.sha256.clone(), upload);
                respond(stream, 200, &Value::Object(reply));
            }
            Err((check, why)) => {
                let status = match check {
                    attach::Check::NotPng => 400,
                    attach::Check::TooLarge => 413,
                    _ => 500,
                };
                respond(
                    stream,
                    status,
                    &Value::Object(BTreeMap::from([
                        ("check".to_owned(), Value::String(check.tag().to_owned())),
                        ("reason".to_owned(), Value::String(why)),
                    ])),
                );
            }
        }
    }

    /// `GET /files/<sha256>`: a picture's bytes ([`Self::picture`]), else the changed
    /// lines of a turn's files, or `404`.
    fn file(&self, stream: &mut TcpStream, request: &Request) {
        let digest = request.path.strip_prefix("/files/").unwrap_or_default();
        if let Some(picture) = self.picture(digest) {
            return respond_bytes(stream, attach::MEDIA_TYPE, &picture.bytes);
        }
        let recording = self.config.attaching.recording.as_deref();
        let lines = recording
            .filter(|_| self.session.names_changed_lines(digest))
            .and_then(|recording| attach::recorded_as_is(recording, digest));
        match lines {
            Some(bytes) => respond_bytes(stream, "application/json", &bytes),
            None => respond(stream, 404, &empty()),
        }
    }

    /// The picture of `digest`: one that was posted to `/files`, else the
    /// recording's copy of it. A message had named that one by its path, or it
    /// came back from an earlier session.
    fn picture(&self, digest: &str) -> Option<Upload> {
        let posted = self
            .uploads
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(digest)
            .cloned();
        posted.or_else(|| {
            let recording = self.config.attaching.recording.as_deref()?;
            let bytes = attach::recorded(recording, digest)?;
            Some(Upload {
                file: attach::referenced(&bytes, attach::MEDIA_TYPE),
                bytes: Arc::new(bytes),
            })
        })
    }

    /// `GET /models`: the models that the session's server lists, or why it
    /// lists none ([`super::own_server::Own::listing`]); `404` for a session
    /// that keeps the model it started with.
    fn models(&self, stream: &mut TcpStream, _request: &Request) {
        match &self.config.own_server {
            Some(own) => respond_bytes(stream, "application/json", own.listing().as_bytes()),
            None => respond(stream, 404, &empty()),
        }
    }

    /// The operator's change of model (#1182), answered `409` with a sentence
    /// beside the tag where the model itself is why it is refused.
    fn model_changed(&self, model: &str) -> Result<(), (Rejected, Option<String>)> {
        let mut crowded = None;
        let changed = match &self.config.own_server {
            Some(own) => self.session.change_model(model, || {
                let window = own.window(model)?;
                crowded = window.and_then(|(window, _)| self.session.crowded_in(window));
                crowded
                    .as_ref()
                    .map_or(Ok(window), |_| Err(Refusal::TooLong))
            }),
            None => Err(self.session.refuse_another_model()),
        };
        changed.map_err(|rejection| {
            let why = match rejection {
                Rejected::Refused(Refusal::TooLong) if crowded.is_some() => crowded,
                Rejected::Refused(Refusal::ModelFixed) => Some(
                    "This session keeps the model that it started with. Only a session on the \
                     substrate `own-server`, a server that nobody registered, can change it."
                        .to_owned(),
                ),
                Rejected::Refused(Refusal::NoSuchModel) => Some(format!(
                    "The server lists no model named {model}, so the model was not changed."
                )),
                Rejected::Refused(Refusal::TangentOpen) => Some(format!(
                    "The conversation is longer than {model} can take, and it is not rebuilt \
                     while a tangent is open. End the tangent first, then change the model."
                )),
                Rejected::Refused(Refusal::TooLong) => Some(format!(
                    "The conversation is longer than {model} can take, and this session does not \
                     rebuild it for another model. Refill the context first, or take a model with \
                     a larger window."
                )),
                _ => None,
            };
            (rejection, why)
        })
    }

    /// The operator's change of effort (#1182), answered as a change of model
    /// is.
    fn effort_changed(&self, level: Option<&str>) -> Result<(), (Rejected, Option<String>)> {
        let changed = match &self.config.own_server {
            Some(_) => self.session.change_effort(level),
            None => Err(self.session.refuse_another_effort()),
        };
        changed.map_err(|rejection| {
            let why = matches!(rejection, Rejected::Refused(Refusal::EffortFixed)).then(|| {
                "This session keeps the effort that it started with. Only a session on the \
                 substrate `own-server`, a server that nobody registered, can change it."
                    .to_owned()
            });
            (rejection, why)
        })
    }

    /// A post's JSON object, or `None` once its refusal is answered: `415`
    /// naming the content type for a body that is not `application/json`,
    /// `400` for a length that is not one or a body that is not one object,
    /// `413` past the cap.
    fn posted(&self, stream: &mut TcpStream, request: &Request) -> Option<BTreeMap<String, Value>> {
        let json_body = request.header("content-type").is_some_and(|kind| {
            kind.split(';')
                .next()
                .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("application/json"))
        });
        if !json_body {
            // Named, so that it does not read as the `{}` a command that
            // was taken is answered with.
            respond(
                stream,
                415,
                &Value::Object(BTreeMap::from([(
                    "refused".to_owned(),
                    Value::String("content-type".to_owned()),
                )])),
            );
            drained(stream, request);
            return None;
        }
        let Some(length) = request
            .header("content-length")
            .and_then(|length| length.trim().parse::<usize>().ok())
        else {
            respond(stream, 400, &empty());
            return None;
        };
        if length > self.config.max_body {
            // Answered at once, decided on the length, then the body read
            // before the close (#731): a close with it unread can reset, and
            // the page then says "unreachable", not "too large".
            respond(stream, 413, &empty());
            drained(stream, request);
            return None;
        }
        let body = read_body(stream, &request.early_body, length, request.deadline)?;
        let object = std::str::from_utf8(&body)
            .ok()
            .and_then(|text| json::line(text.trim_end()).ok());
        if object.is_none() {
            respond(stream, 400, &empty());
        }
        object
    }

    /// An ask: its words and the uploads it names, attached and put to the
    /// session. `400` naming the file that cannot be attached; `409` with
    /// the session's refusal -- for an image the substrate cannot see
    /// (#815), naming the substrate, so the operator knows it was not the
    /// model that ignored it.
    fn asked(
        &self,
        text: &str,
        files: &[String],
        gap: Option<IdleGap>,
        (scoping, task): (bool, Option<String>),
    ) -> (u16, BTreeMap<String, Value>) {
        match self.attached(text, files) {
            Ok(mut attached) => {
                let words = std::mem::take(&mut attached.no_such_file);
                let asked = self.session.ask_for(attached, gap, (scoping, task));
                no_such_file(self.said(&asked.map(Said::Asked)), words)
            }
            Err(unattachable) => (400, unattached(&unattachable)),
        }
    }

    /// Something the operator said while a turn runs: its words and the
    /// uploads it names, as an ask's. Held, it is answered with its `steer`
    /// line's seq, which takes it back; with no turn running it is an ask,
    /// and answered as one.
    fn steered(&self, text: &str, files: &[String]) -> (u16, BTreeMap<String, Value>) {
        match self.attached(text, files) {
            Ok(mut attached) => {
                let words = std::mem::take(&mut attached.no_such_file);
                no_such_file(self.said(&self.session.steer(attached)), words)
            }
            Err(unattachable) => (400, unattached(&unattachable)),
        }
    }

    /// `text` with the uploads `files` names, as a user message.
    fn attached(&self, text: &str, files: &[String]) -> Result<attach::Attached, Unattachable> {
        self.uploads_named(files)
            .and_then(|uploads| attach::attached_with(text, &uploads, &self.config.attaching))
    }

    /// The answer to something the operator said, by what became of it.
    fn said(&self, said: &Result<Said, Rejected>) -> (u16, BTreeMap<String, Value>) {
        match said {
            Ok(Said::Held { seq, turn }) => (
                200,
                BTreeMap::from([
                    ("steer".to_owned(), integer(*seq)),
                    ("turn".to_owned(), integer(u64::from(*turn))),
                ]),
            ),
            Ok(Said::Asked(admitted)) => (
                200,
                BTreeMap::from([
                    ("seq".to_owned(), integer(admitted.seq)),
                    ("turn".to_owned(), integer(u64::from(admitted.turn))),
                ]),
            ),
            Err(Rejected::Refused(because)) => {
                let mut body = BTreeMap::from([(
                    "refused".to_owned(),
                    Value::String(because.tag().to_owned()),
                )]);
                if *because == Refusal::NoVision
                    && let Some(substrate) = self.session.blind()
                {
                    body.insert("substrate".to_owned(), Value::String(substrate));
                }
                (409, body)
            }
            Err(Rejected::NoSuchTurn(_) | Rejected::BadGap(_)) => (400, BTreeMap::new()),
            Err(Rejected::KeptAlready(_)) => unreachable!("an ask is no keep"),
        }
    }

    /// The pictures an ask's `files` names ([`Self::picture`]), in its order, or
    /// the first digest that is none.
    fn uploads_named(&self, files: &[String]) -> Result<Vec<Upload>, Unattachable> {
        files
            .iter()
            .map(|digest| {
                self.picture(digest).ok_or_else(|| Unattachable {
                    path: digest.clone(),
                    check: attach::Check::NotUploaded,
                    why: "no PNG with this digest was posted to /files in this session, and its \
                          recording holds none"
                        .to_owned(),
                })
            })
            .collect()
    }

    /// The operator's fork, keep (#1021) and pin: the fork's seq, to read its
    /// answer by, or the entry the keep or the pin wrote, by id; and an answer to a
    /// shadow's suggestion (#1031): accepted, the fork it fired.
    fn gesture(&self, command: Command) -> Result<BTreeMap<String, Value>, Rejected> {
        match command {
            // Posted while a turn runs (N4), it is queued: no line yet.
            Command::Fork(at, ask) => self.session.fork(at, &ask).map(|forking| match forking {
                Forking::Fired(fork) => BTreeMap::from([(
                    "fork".to_owned(),
                    Value::Integer(i64::try_from(fork).unwrap_or(i64::MAX)),
                )]),
                Forking::Queued => BTreeMap::from([("queued".to_owned(), Value::Boolean(true))]),
            }),
            Command::Keep(from, Span::Exact(span), tag) => self
                .session
                .keep(from, &span, tag.as_deref())
                .map(|entry| BTreeMap::from([("entry".to_owned(), Value::String(entry))])),
            // By anchors (#1038): the span it resolved to rides back.
            Command::Keep(from, Span::Anchored(start, end), tag) => self
                .session
                .keep_anchored(from, (&start, &end), tag.as_deref())
                .map(|(entry, span)| {
                    BTreeMap::from([
                        ("entry".to_owned(), Value::String(entry)),
                        ("span".to_owned(), Value::String(span)),
                    ])
                }),
            Command::Pin(text) => self
                .session
                .pin(&text)
                .map(|entry| BTreeMap::from([("entry".to_owned(), Value::String(entry))])),
            Command::Wrap(call, from, Some(span)) => self
                .session
                .wrap(call, from, &span)
                .map(|entry| BTreeMap::from([("entry".to_owned(), Value::String(entry))])),
            // No span (#1050): nothing kept, so no entry rides back.
            Command::Wrap(call, _, None) => self
                .session
                .wrap_without_span(call)
                .map(|()| BTreeMap::new()),
            Command::Suggestion(shadow, answer) => {
                self.session.suggestion(shadow, answer).map(|fork| {
                    fork.map_or_else(BTreeMap::new, |fork| {
                        BTreeMap::from([(
                            "fork".to_owned(),
                            Value::Integer(i64::try_from(fork).unwrap_or(i64::MAX)),
                        )])
                    })
                })
            }
            // #1050: accepted, the entry the change wrote or ruled on.
            Command::Correction(refused, answer) => {
                self.session.correction(refused, answer).map(|entry| {
                    entry.map_or_else(BTreeMap::new, |entry| {
                        BTreeMap::from([("entry".to_owned(), Value::String(entry))])
                    })
                })
            }
            Command::RetireEntry(id) => self.session.retire_entry(&id).map(|()| BTreeMap::new()),
            _ => unreachable!("only the operator's gestures"),
        }
    }

    #[allow(clippy::too_many_lines)] // one arm per command
    fn run(&self, command: Posted) -> (u16, BTreeMap<String, Value>) {
        let refused = |because: Refusal| {
            (
                409,
                BTreeMap::from([(
                    "refused".to_owned(),
                    Value::String(because.tag().to_owned()),
                )]),
            )
        };
        let Posted {
            command,
            gap,
            scoping,
            task,
            note,
        } = command;
        // Logged before the gesture's outcome, dropped if it is refused.
        if let Some((note, kind)) = note {
            self.session.carry_note(&note, kind);
        }
        let rejected = |rejection: Rejected| match rejection {
            Rejected::Refused(because) => refused(because),
            // Not a command the session could refuse, or a gap it could not
            // log: either way nothing was logged, and the request was wrong.
            Rejected::NoSuchTurn(_) | Rejected::BadGap(_) => (400, BTreeMap::new()),
            Rejected::KeptAlready(entry) => kept_already(entry),
        };
        let said = |changed: Result<(), (Rejected, Option<String>)>| match changed {
            Ok(()) => (200, BTreeMap::new()),
            Err((rejection, why)) => {
                let (status, mut body) = rejected(rejection);
                body.extend(why.map(|why| ("why".to_owned(), Value::String(why))));
                (status, body)
            }
        };
        match command {
            Command::Ask(text, files) => self.asked(&text, &files, gap, (scoping, task)),
            Command::Steer(text, files) => self.steered(&text, &files),
            Command::TakeBack(steer) => match self.session.take_back(steer) {
                Ok(()) => (200, BTreeMap::new()),
                Err(rejection) => rejected(rejection),
            },
            Command::ChangeModel(model) => said(self.model_changed(&model)),
            Command::ChangeEffort(level) => said(self.effort_changed(level.as_deref())),
            Command::Shell(command) => match self.session.shell(&command) {
                Ok(seq) => (200, BTreeMap::from([("shell".to_owned(), integer(seq))])),
                Err(rejection) => rejected(rejection),
            },
            Command::StopShell(shell) => match self.session.stop_shell(shell) {
                Ok(()) => (200, BTreeMap::new()),
                Err(rejection) => rejected(rejection),
            },
            Command::Undo(turn, wants) => match self.session.undo(turn, wants) {
                Ok(seq) => (200, BTreeMap::from([("undone".to_owned(), integer(seq))])),
                Err((rejection, way)) => {
                    let (status, mut body) = rejected(rejection);
                    body.extend(way.into_iter().flat_map(stands_in_the_way));
                    (status, body)
                }
            },
            Command::Grade(grade) => match self.session.grade(grade) {
                Ok(()) => (200, BTreeMap::new()),
                Err(rejection) => rejected(rejection),
            },
            Command::Cancel(turn) => match self.session.cancel(turn, gap) {
                Ok(()) => (200, BTreeMap::new()),
                Err(rejection) => rejected(rejection),
            },
            Command::DeclareMeditation(to) => {
                match self.session.declare_meditation_to(gap, to.as_deref()) {
                    Ok(()) => (200, BTreeMap::new()),
                    Err(rejection) => rejected(rejection),
                }
            }
            Command::End => match self.session.end(gap) {
                Ok(()) => (200, BTreeMap::new()),
                Err(rejection) => rejected(rejection),
            },
            Command::OpenTangent(id) => match self.session.open_tangent(&id) {
                Ok(()) => (200, BTreeMap::new()),
                Err(rejection) => rejected(rejection),
            },
            Command::CloseTangent(dispositions) => {
                match self.session.close_tangent(&dispositions) {
                    Ok(()) => (200, BTreeMap::new()),
                    Err(rejection) => rejected(rejection),
                }
            }
            // The operator's ruling on the model's phase proposal (#124).
            Command::RatifyPhase(call, choice) => match self.session.ratify_phase(&call, choice) {
                Ok(()) => (200, BTreeMap::new()),
                Err(rejection) => rejected(rejection),
            },
            // The operator's edit and flag of a working-memory entry (#150).
            Command::EditEntry(id, content) => match self.session.edit_entry(&id, &content) {
                Ok(()) => (200, BTreeMap::new()),
                Err(rejection) => rejected(rejection),
            },
            Command::FlagEntry(id, note) => match self.session.flag_entry(&id, &note) {
                Ok(()) => (200, BTreeMap::new()),
                Err(rejection) => rejected(rejection),
            },
            // The operator's gestures (#1021).
            command @ (Command::Fork(..)
            | Command::Keep(..)
            | Command::Pin(..)
            | Command::Suggestion(..)
            | Command::Wrap(..)
            | Command::Correction(..)
            | Command::RetireEntry(..)) => match self.gesture(command) {
                Ok(body) => (200, body),
                Err(rejection) => rejected(rejection),
            },
            // The operator's phase commands (#788).
            Command::StartPhase(phase) => match self.session.start_phase(&phase) {
                Ok(()) => (200, BTreeMap::new()),
                Err(rejection) => rejected(rejection),
            },
            Command::ProposePhase(to, meditate) => {
                match self.session.propose_phase(&to, meditate) {
                    Ok(()) => (200, BTreeMap::new()),
                    Err(rejection) => rejected(rejection),
                }
            }
            Command::MovePhase(to, meditate) => match self.session.move_phase(&to, meditate) {
                Ok(()) => (200, BTreeMap::new()),
                Err(rejection) => rejected(rejection),
            },
            // The operator's refill over a held meditation (#150's gate).
            Command::RefillAnyway => match self.session.refill_anyway() {
                Ok(()) => (200, BTreeMap::new()),
                Err(rejection) => rejected(rejection),
            },
            // The job the running call becomes (#614).
            Command::Background => match self.session.background() {
                Ok(job) => (
                    200,
                    BTreeMap::from([("job".to_owned(), Value::String(job))]),
                ),
                Err(rejection) => rejected(rejection),
            },
        }
    }
}

/// A command as posted, the idle gap it ended, if the surface sent one, and
/// for an ask whether the operator marked it a scoping question (#374):
/// `"scoping": true` on the post.
struct Posted {
    command: Command,
    gap: Option<IdleGap>,
    scoping: bool,
    /// For an ask, the task it asks or answers the grade of (#942).
    task: Option<String>,
    /// For an operator's gesture, the operator's note on it (#1037).
    note: Option<(String, CommandKind)>,
}

/// What a keep keeps (#1038): an exact span, or the span from a start
/// anchor through an end anchor.
enum Span {
    Exact(String),
    Anchored(String, String),
}

/// A command.
enum Command {
    /// The words, and the digests of the uploads it attaches (#513).
    Ask(String, Vec<String>),
    Cancel(u32),
    /// A meditation, and the phase to move to when one is named (#563).
    DeclareMeditation(Option<String>),
    End,
    /// Open a tangent under this id (#22).
    OpenTangent(String),
    /// Close the open tangent with these dispositions, by entry id (#22).
    CloseTangent(BTreeMap<String, crate::object::tangent::Disposition>),
    /// Move the running command to the background (#614).
    Background,
    /// Rule on the pending phase proposal its call names (#124).
    RatifyPhase(String, crate::drive::session::PhaseChoice),
    /// Correct the entry with this id to this content (#150).
    EditEntry(String, String),
    /// Flag the entry with this id with this note (#150).
    FlagEntry(String, String),
    /// Refill the held meditation anyway (#150's gate).
    RefillAnyway,
    /// Choose the starting phase, before the first ask (#788).
    StartPhase(String),
    /// Propose a phase move to the model (#788), and whether an accepted
    /// move meditates.
    ProposePhase(String, bool),
    /// Move the phase alone, through a meditation or not (#788).
    MovePhase(String, bool),
    /// A scenario runner's grade of the latest turn (#942).
    Grade(crate::drive::session::Grade),
    /// Keep this span of the logged line with this seq as an operator
    /// entry, with an optional tag (#1021).
    Keep(u64, Span, Option<String>),
    /// Pin this fact, the operator's own words, as an entry of theirs.
    Pin(String),
    /// Say this while a turn runs, with these uploads attached, by digest.
    Steer(String, Vec<String>),
    /// Take back what was said at the `steer` line with this seq.
    TakeBack(u64),
    /// Ask this model of the server's from the next request on (#1182).
    ChangeModel(String),
    /// Ask for this level of effort from the next request on, or for the
    /// server's own default (#1182).
    ChangeEffort(Option<String>),
    /// Run this command in the project folder.
    Shell(String),
    /// Stop the one whose `shell` line this is.
    StopShell(u64),
    /// Take this turn back, the last one (#1180).
    Undo(u32, Option<Wants>),
    /// Fork off the trunk at the logged line with this seq, or its end,
    /// asking this (#1021).
    Fork(Option<u64>, crate::drive::session::OperatorAsk),
    /// Answer the shadow at the `fork.shadowed` line with this seq (#1031).
    Suggestion(u64, crate::drive::session::SuggestionAnswer),
    /// Wrap the result of the `tool_call` line with the first seq, by the
    /// span from the line with the second (#1030).
    Wrap(u64, u64, Option<String>),
    /// Answer the correction at the `patch.refused` line with this seq
    /// (#1050).
    Correction(u64, crate::drive::session::SuggestionAnswer),
    /// Retire this entry of the operator's own (#1050).
    RetireEntry(String),
}

/// A command's word as a client written before #583's rename may send it,
/// in the current spelling: `declare-seam`, and a ruling's or an idle gap's
/// `seam`.
fn current(word: &str) -> &str {
    match word {
        "declare-seam" => "declare-meditation",
        "seam" => "meditation",
        // A phase ruling's move without a meditation, v7's word (#788).
        "continue" => "keep",
        other => other,
    }
}

impl Command {
    /// The operator's phase commands (#788), from their bodies.
    fn phase_command(kind: CommandKind, object: &BTreeMap<String, Value>) -> Option<Self> {
        match (
            kind,
            object.get("phase"),
            object.get("to"),
            object.get("meditate"),
        ) {
            (CommandKind::StartPhase, Some(Value::String(phase)), _, _) => {
                Some(Self::StartPhase(phase.clone()))
            }
            // Meditate-and-move, the suggested option, unless it says not.
            (CommandKind::ProposePhase, _, Some(Value::String(to)), None) => {
                Some(Self::ProposePhase(to.clone(), true))
            }
            (
                CommandKind::ProposePhase,
                _,
                Some(Value::String(to)),
                Some(Value::Boolean(meditate)),
            ) => Some(Self::ProposePhase(to.clone(), *meditate)),
            (CommandKind::MovePhase, _, Some(Value::String(to)), None) => {
                Some(Self::MovePhase(to.clone(), false))
            }
            (
                CommandKind::MovePhase,
                _,
                Some(Value::String(to)),
                Some(Value::Boolean(meditate)),
            ) => Some(Self::MovePhase(to.clone(), *meditate)),
            _ => None,
        }
    }

    /// A command from its body: `kind` names it, and every other key must be
    /// one that kind takes.
    #[allow(clippy::too_many_lines)]
    fn from_object(object: &BTreeMap<String, Value>) -> Option<Posted> {
        let kind = posted_kind(object)?;
        let takes = takes(kind);
        if object.keys().any(|key| !takes.contains(&key.as_str())) {
            return None;
        }
        let gap = match object.get("idle_gap") {
            None => None,
            Some(gap) => Some(idle_gap(gap)?),
        };
        // Only an ask takes the operator's mark (`takes`, above), and only as
        // a boolean.
        let scoping = match object.get("scoping") {
            None => false,
            Some(Value::Boolean(mark)) => *mark,
            Some(_) => return None,
        };
        // An ask's task (#942), and a grade's: text, never blank.
        let task = match object.get("task") {
            None => None,
            Some(Value::String(task)) if !task.trim().is_empty() => Some(task.clone()),
            Some(_) => return None,
        };
        let command = match kind {
            CommandKind::Ask | CommandKind::Steer => {
                let files = match object.get("files") {
                    None => Some(Vec::new()),
                    Some(Value::Array(files)) => files
                        .iter()
                        .map(|file| match file {
                            Value::String(digest) => Some(digest.clone()),
                            _ => None,
                        })
                        .collect(),
                    Some(_) => None,
                };
                match (object.get("text"), files) {
                    (Some(Value::String(text)), Some(files)) if kind == CommandKind::Steer => {
                        Some(Self::Steer(text.clone(), files))
                    }
                    (Some(Value::String(text)), Some(files)) => {
                        Some(Self::Ask(text.clone(), files))
                    }
                    _ => None,
                }
            }
            CommandKind::TakeBack => match object.get("steer") {
                Some(Value::Integer(seq)) => u64::try_from(*seq).ok().map(Self::TakeBack),
                _ => None,
            },
            CommandKind::ChangeModel => match object.get("model") {
                Some(Value::String(model)) if !model.trim().is_empty() => {
                    Some(Self::ChangeModel(model.clone()))
                }
                _ => None,
            },
            CommandKind::ChangeEffort => match object.get("effort") {
                None => Some(Self::ChangeEffort(None)),
                Some(Value::String(level)) if !level.trim().is_empty() => {
                    Some(Self::ChangeEffort(Some(level.trim().to_owned())))
                }
                Some(_) => None,
            },
            CommandKind::Shell => match object.get("command") {
                Some(Value::String(command)) => Some(Self::Shell(command.clone())),
                _ => None,
            },
            CommandKind::StopShell => match object.get("shell") {
                Some(Value::Integer(seq)) => u64::try_from(*seq).ok().map(Self::StopShell),
                _ => None,
            },
            CommandKind::Cancel | CommandKind::Undo => {
                let turn = match object.get("turn") {
                    Some(Value::Integer(turn)) => u32::try_from(*turn).ok()?,
                    _ => return None,
                };
                let wants = match object.get("files") {
                    None => None,
                    Some(Value::String(files)) if files == "back" => Some(Wants::Back),
                    Some(Value::String(files)) if files == "leave" => Some(Wants::Leave),
                    Some(_) => return None,
                };
                Some(match kind {
                    CommandKind::Undo => Self::Undo(turn, wants),
                    _ => Self::Cancel(turn),
                })
            }
            CommandKind::DeclareMeditation => match object.get("phase") {
                None => Some(Self::DeclareMeditation(None)),
                Some(Value::String(to)) => Some(Self::DeclareMeditation(Some(to.clone()))),
                Some(_) => None,
            },
            CommandKind::End => Some(Self::End),
            CommandKind::OpenTangent => match object.get("id") {
                Some(Value::String(id)) => Some(Self::OpenTangent(id.clone())),
                _ => None,
            },
            CommandKind::CloseTangent => match object.get("dispositions") {
                Some(Value::Object(ruled)) => ruled
                    .iter()
                    .map(|(id, word)| match word {
                        Value::String(word) => crate::object::tangent::Disposition::ALL
                            .iter()
                            .copied()
                            .find(|disposition| disposition.tag() == word)
                            .map(|disposition| (id.clone(), disposition)),
                        _ => None,
                    })
                    .collect::<Option<BTreeMap<_, _>>>()
                    .map(Self::CloseTangent),
                _ => None,
            },
            CommandKind::Background => Some(Self::Background),
            CommandKind::RatifyPhase => match (object.get("call"), object.get("choice")) {
                (Some(Value::String(call)), Some(Value::String(choice))) => {
                    let choice = current(choice);
                    crate::drive::session::PhaseChoice::ALL
                        .iter()
                        .copied()
                        .find(|candidate| candidate.tag() == choice)
                        .map(|choice| Self::RatifyPhase(call.clone(), choice))
                }
                _ => None,
            },
            CommandKind::EditEntry => {
                entry_and(object, "content").map(|(id, text)| Self::EditEntry(id, text))
            }
            CommandKind::StartPhase | CommandKind::ProposePhase | CommandKind::MovePhase => {
                Self::phase_command(kind, object)
            }
            CommandKind::FlagEntry => {
                entry_and(object, "note").map(|(id, text)| Self::FlagEntry(id, text))
            }
            CommandKind::RefillAnyway => Some(Self::RefillAnyway),
            CommandKind::Grade => grade_of(object, task.clone()).map(Self::Grade),
            CommandKind::Fork => {
                let at = match object.get("at") {
                    None => None,
                    Some(Value::Integer(at)) => Some(u64::try_from(*at).ok()?),
                    Some(_) => return None,
                };
                let ask = match (object.get("ask"), object.get("text")) {
                    (Some(Value::String(name)), None) => {
                        crate::drive::session::OperatorAsk::Pinned(name.clone())
                    }
                    (None, Some(Value::String(text))) => {
                        crate::drive::session::OperatorAsk::Text(text.clone())
                    }
                    _ => return None,
                };
                Some(Self::Fork(at, ask))
            }
            CommandKind::Wrap => {
                match (object.get("call"), object.get("from"), object.get("span")) {
                    (
                        Some(Value::Integer(call)),
                        Some(Value::Integer(from)),
                        Some(Value::String(span)),
                    ) => u64::try_from(*call)
                        .ok()
                        .zip(u64::try_from(*from).ok())
                        .map(|(call, from)| Self::Wrap(call, from, Some(span.clone()))),
                    // No span (#1050): the result is cleared, and nothing kept;
                    // its source is the call, named or not.
                    (Some(Value::Integer(call)), from, None) => {
                        let call = u64::try_from(*call).ok()?;
                        match from {
                            None => Some(Self::Wrap(call, call, None)),
                            Some(Value::Integer(from)) if u64::try_from(*from).ok()? == call => {
                                Some(Self::Wrap(call, call, None))
                            }
                            _ => None,
                        }
                    }
                    _ => None,
                }
            }
            CommandKind::Suggestion => {
                use crate::drive::session::SuggestionAnswer;
                let answer = match object.get("answer") {
                    Some(Value::String(word)) if word == "accept" => SuggestionAnswer::Accept,
                    Some(Value::String(word)) if word == "reject" => SuggestionAnswer::Reject,
                    _ => return None,
                };
                match object.get("shadow") {
                    Some(Value::Integer(shadow)) => u64::try_from(*shadow)
                        .ok()
                        .map(|shadow| Self::Suggestion(shadow, answer)),
                    _ => None,
                }
            }
            CommandKind::Correction => {
                use crate::drive::session::SuggestionAnswer;
                let answer = match object.get("answer") {
                    Some(Value::String(word)) if word == "accept" => SuggestionAnswer::Accept,
                    Some(Value::String(word)) if word == "reject" => SuggestionAnswer::Reject,
                    _ => return None,
                };
                match object.get("refused") {
                    Some(Value::Integer(refused)) => u64::try_from(*refused)
                        .ok()
                        .map(|refused| Self::Correction(refused, answer)),
                    _ => None,
                }
            }
            CommandKind::RetireEntry => match object.get("id") {
                Some(Value::String(id)) if !id.is_empty() => Some(Self::RetireEntry(id.clone())),
                _ => None,
            },
            CommandKind::Pin => match object.get("text") {
                Some(Value::String(text)) => Some(Self::Pin(text.clone())),
                _ => None,
            },
            CommandKind::Keep => {
                // An exact span, or a start and an end anchor (#1038): one
                // or the other, never both.
                let span = match (object.get("span"), object.get("start"), object.get("end")) {
                    (Some(Value::String(span)), None, None) => Span::Exact(span.clone()),
                    (None, Some(Value::String(start)), Some(Value::String(end))) => {
                        Span::Anchored(start.clone(), end.clone())
                    }
                    _ => return None,
                };
                let tag = match object.get("tag") {
                    None => None,
                    Some(Value::String(tag)) => Some(tag.clone()),
                    Some(_) => return None,
                };
                match object.get("from") {
                    Some(Value::Integer(from)) => u64::try_from(*from)
                        .ok()
                        .map(|from| Self::Keep(from, span, tag)),
                    _ => None,
                }
            }
        }?;
        // The operator's note on a gesture (#1037): text, never blank. A
        // flag's `note` is the flag itself, never a reason carried beside it.
        let note = match object.get("note") {
            None => None,
            _ if kind == CommandKind::FlagEntry => None,
            Some(Value::String(note)) if !note.trim().is_empty() => Some((note.clone(), kind)),
            Some(_) => return None,
        };
        Some(Posted {
            command,
            gap,
            scoping,
            task,
            note,
        })
    }
}

/// A runner's grade (#942): its task, its attempt from 1, its verdict,
/// `timed_out` only as `true`, and its check's sha256.
fn grade_of(
    object: &BTreeMap<String, Value>,
    task: Option<String>,
) -> Option<crate::drive::session::Grade> {
    let count = |key: &str| match object.get(key) {
        Some(Value::Integer(n)) if *n > 0 => u64::try_from(*n).ok(),
        _ => None,
    };
    let (attempt, attempts) = (count("attempt")?, count("attempts")?);
    if attempt > attempts {
        return None;
    }
    let right = match object.get("right") {
        Some(Value::Boolean(right)) => *right,
        _ => return None,
    };
    let timed_out = match object.get("timed_out") {
        None => false,
        Some(Value::Boolean(true)) => true,
        Some(_) => return None,
    };
    let check_sha256 = match object.get("check_sha256") {
        Some(Value::String(digest))
            if digest.len() == 64
                && digest
                    .bytes()
                    .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')) =>
        {
            digest.clone()
        }
        _ => return None,
    };
    Some(crate::drive::session::Grade {
        task: task?,
        attempt,
        attempts,
        right,
        timed_out,
        check_sha256,
    })
}

/// An operator edit's or flag's entry `id` and its `key`'s text (#150).
fn entry_and(object: &BTreeMap<String, Value>, key: &str) -> Option<(String, String)> {
    match (object.get("id"), object.get(key)) {
        (Some(Value::String(id)), Some(Value::String(text))) => Some((id.clone(), text.clone())),
        _ => None,
    }
}

/// An `idle_gap` object: exactly the log format's shape for one (Q4),
/// and nothing else. Durations are non-negative integers; `ended_by` is one
/// of its words; `opened_by` is a sequence number.
fn idle_gap(value: &Value) -> Option<IdleGap> {
    const KEYS: [&str; 7] = [
        "opened_by",
        "notice",
        "read",
        "compose",
        "away",
        "blocked",
        "ended_by",
    ];
    let Value::Object(gap) = value else {
        return None;
    };
    if gap.len() != KEYS.len() || gap.keys().any(|key| !KEYS.contains(&key.as_str())) {
        return None;
    }
    let count = |key: &str| match gap.get(key) {
        Some(Value::Integer(number)) => u64::try_from(*number).ok(),
        _ => None,
    };
    let ended_by = match gap.get("ended_by") {
        // An old client's `seam` too (#731), as its `declare-seam` is read.
        Some(Value::String(tag)) => GapEnd::ALL
            .iter()
            .copied()
            .find(|end| end.tag() == current(tag))?,
        _ => return None,
    };
    Some(IdleGap {
        opened_by: count("opened_by")?,
        notice: count("notice")?,
        read: count("read")?,
        compose: count("compose")?,
        away: count("away")?,
        blocked: count("blocked")?,
        ended_by,
    })
}

/// The command a posted body's `kind` names, a retired spelling read as its
/// current one.
fn posted_kind(object: &BTreeMap<String, Value>) -> Option<CommandKind> {
    let Some(Value::String(kind)) = object.get("kind") else {
        return None;
    };
    let kind = current(kind);
    CommandKind::ALL
        .iter()
        .copied()
        .find(|candidate| candidate.tag() == kind)
}

/// The keys a command of `kind` takes, `kind` among them.
#[allow(clippy::too_many_lines)]
fn takes(kind: CommandKind) -> &'static [&'static str] {
    // Any command may carry the idle gap it ended (#117, D13 (c)).
    match kind {
        CommandKind::Ask => &["kind", "text", "idle_gap", "scoping", "files", "task"],
        // Said while a turn runs, it ends no idle gap; nor does taking it
        // back.
        CommandKind::Steer => &["kind", "text", "files"],
        CommandKind::TakeBack => &["kind", "steer"],
        // Nor does a change of model or of effort: the next ask ends it.
        CommandKind::ChangeModel => &["kind", "model"],
        CommandKind::ChangeEffort => &["kind", "effort"],
        // Nor does a command of the operator's own, or a stop of one.
        CommandKind::Shell => &["kind", "command"],
        CommandKind::StopShell => &["kind", "shell"],
        // Nor does an undo: the gap that it comes in leaves with the turn.
        CommandKind::Undo => &["kind", "turn", "files"],
        CommandKind::Cancel => &["kind", "turn", "idle_gap"],
        CommandKind::DeclareMeditation => &["kind", "idle_gap", "phase"],
        CommandKind::End => &["kind", "idle_gap"],
        // No idle gap (#22): a tangent's open and close end none.
        CommandKind::OpenTangent => &["kind", "id"],
        CommandKind::CloseTangent => &["kind", "dispositions"],
        // #614: moving the running call ends no idle gap either; nor
        // does #150's refill-anyway, the held meditation being the one.
        CommandKind::Background | CommandKind::RefillAnyway => &["kind"],
        // #124: the proposal's call and the operator's choice; a ruling
        // ends no idle gap.
        CommandKind::RatifyPhase => &["kind", "call", "choice", "note"],
        // #150: the entry and the operator's text; an edit or a flag
        // ends no idle gap.
        CommandKind::EditEntry => &["kind", "id", "content", "note"],
        // #1050: so does the operator's retire of their own entry.
        CommandKind::FlagEntry | CommandKind::RetireEntry => &["kind", "id", "note"],
        // #788: the operator's phase commands; none ends an idle gap.
        CommandKind::StartPhase => &["kind", "phase", "note"],
        CommandKind::ProposePhase | CommandKind::MovePhase => &["kind", "to", "meditate", "note"],
        // #1021: the operator's keep ends no idle gap.
        CommandKind::Keep => &["kind", "from", "span", "start", "end", "tag", "note"],
        // Nor does their pin.
        CommandKind::Pin => &["kind", "text"],
        // #1021: the operator's fork ends no idle gap.
        CommandKind::Fork => &["kind", "at", "ask", "text", "note"],
        // #1031: the answer to a shadow's suggestion ends no idle gap.
        CommandKind::Suggestion => &["kind", "shadow", "answer", "note"],
        // #1030: the operator's wrap ends no idle gap.
        CommandKind::Wrap => &["kind", "call", "from", "span", "note"],
        // #1050: a correction's answer and a retire end no idle gap.
        CommandKind::Correction => &["kind", "refused", "answer", "note"],
        // #942: a runner's grade ends no idle gap.
        CommandKind::Grade => &[
            "kind",
            "task",
            "attempt",
            "attempts",
            "right",
            "timed_out",
            "check_sha256",
        ],
    }
}

/// The keys of a posted command that its kind does not take, in key order;
/// none when no known `kind` names it.
fn stray_keys(object: &BTreeMap<String, Value>) -> Vec<String> {
    let Some(kind) = posted_kind(object) else {
        return Vec::new();
    };
    let takes = takes(kind);
    object
        .keys()
        .filter(|key| !takes.contains(&key.as_str()))
        .cloned()
        .collect()
}

/// A malformed command's `400` body: `{"stray_keys": [...]}` naming each
/// key its kind does not take, or `{}` when every key is one it takes.
fn malformed(object: &BTreeMap<String, Value>) -> Value {
    let stray = stray_keys(object);
    if stray.is_empty() {
        return empty();
    }
    Value::Object(BTreeMap::from([(
        "stray_keys".to_owned(),
        Value::Array(stray.into_iter().map(Value::String).collect()),
    )]))
}

/// `answer` to something the operator said: once the session took it, with the
/// `words` of it that end in `.png` and name no file, when there are any.
fn no_such_file(
    (status, mut answer): (u16, BTreeMap<String, Value>),
    words: Vec<String>,
) -> (u16, BTreeMap<String, Value>) {
    if status == 200 && !words.is_empty() {
        let words = words.into_iter().map(Value::String).collect();
        answer.insert("no_such_file".to_owned(), Value::Array(words));
    }
    (status, answer)
}

/// A `400`'s body for an ask whose named PNG cannot be attached (#372):
/// `{"unattachable": {"path", "check", "reason"}}` -- the path as named, the
/// check it failed, one of [`attach::Check`]'s words, and a sentence. Nothing
/// was logged, copied or sent.
fn unattached(unattachable: &Unattachable) -> BTreeMap<String, Value> {
    BTreeMap::from([(
        "unattachable".to_owned(),
        Value::Object(BTreeMap::from([
            ("path".to_owned(), Value::String(unattachable.path.clone())),
            (
                "check".to_owned(),
                Value::String(unattachable.check.tag().to_owned()),
            ),
            ("reason".to_owned(), Value::String(unattachable.to_string())),
        ])),
    )])
}

fn empty() -> Value {
    Value::Object(BTreeMap::new())
}

fn integer(number: u64) -> Value {
    Value::Integer(i64::try_from(number).unwrap_or(i64::MAX))
}

/// Where a `Last-Event-ID` resumes: the sequence number it names, if it was
/// issued by this process. `400` for an id that is not `<opened>-<seq>`, and
/// `410` for one from another process's log.
fn resume_after(id: &str, opened: u64) -> Result<u64, u16> {
    let (process, seq) = id.trim().split_once('-').ok_or(400_u16)?;
    let process: u64 = process.parse().map_err(|_| 400_u16)?;
    let seq: u64 = seq.parse().map_err(|_| 400_u16)?;
    if process == opened { Ok(seq) } else { Err(410) }
}

/// How long the project's files are read for, at most: no answer waits for
/// all of it, and a folder that takes longer, such as the root of a disk, is
/// searched as far as it was read.
const LISTED_FOR: Duration = Duration::from_secs(30);

/// A part of an address as it was before it was escaped: each `%XX` its byte.
/// `None` when an escape is not one, or the bytes are not text.
pub(super) fn unescaped(value: &str) -> Option<String> {
    let mut parts = value.split('%');
    let mut bytes = parts.next()?.as_bytes().to_vec();
    for part in parts {
        let (byte, rest) = part.split_at_checked(2)?;
        bytes.push(u8::from_str_radix(byte, 16).ok()?);
        bytes.extend_from_slice(rest.as_bytes());
    }
    String::from_utf8(bytes).ok()
}

/// The `from` a first connection asks to start at: `0` when it names none,
/// and nothing when what it names is not a number.
/// A `/wait` with no `timeout` waits this long (#756).
pub const WAIT_DEFAULT: Duration = Duration::from_secs(30);

/// No `/wait` waits longer than this (#756): a caller loops, rather than
/// holding one request open.
pub const WAIT_CAP: Duration = Duration::from_secs(300);

/// `/wait`'s query (#756): `until` -- `None` for `idle`, else a log line's
/// kind -- then `after` and the patience, capped at [`WAIT_CAP`]. `None`
/// when `until` is missing or names no kind, a number does not parse, or a
/// key is unknown or repeated.
fn wait_query(query: &str) -> Option<(Option<&'static str>, Option<u64>, Duration)> {
    let mut until = None;
    let mut after = None;
    let mut timeout = None;
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        let (key, value) = pair.split_once('=')?;
        let slot_was_empty = match key {
            "until" => until
                .replace(if value == "idle" {
                    None
                } else {
                    Some(
                        crate::formats::log::Kind::ALL
                            .iter()
                            .map(|kind| kind.tag())
                            .find(|tag| *tag == value)?,
                    )
                })
                .is_none(),
            "after" => after.replace(value.parse::<u64>().ok()?).is_none(),
            "timeout" => timeout.replace(value.parse::<u64>().ok()?).is_none(),
            _ => return None,
        };
        if !slot_was_empty {
            return None;
        }
    }
    let patience = timeout.map_or(WAIT_DEFAULT, |seconds| {
        Duration::from_secs(seconds).min(WAIT_CAP)
    });
    Some((until?, after, patience))
}

/// `/events`'s filter (#1037): `kinds=` a comma-separated list of the
/// log's kinds, the only lines sent; `elide=confined`, each call's
/// confinement argv dropped. `None` for an empty or unknown kind, or any
/// other elision.
fn events_filter(query: &str) -> Option<(Option<BTreeSet<String>>, bool)> {
    let mut kinds = None;
    let mut elide = false;
    for pair in query.split('&') {
        if let Some(listed) = pair.strip_prefix("kinds=") {
            let known = |kind: &&str| {
                crate::formats::log::Kind::ALL
                    .iter()
                    .any(|candidate| candidate.tag() == *kind)
            };
            let listed: Vec<&str> = listed.split(',').collect();
            if listed.iter().any(|kind| kind.is_empty() || !known(kind)) {
                return None;
            }
            kinds = Some(listed.into_iter().map(str::to_owned).collect());
        } else if let Some(what) = pair.strip_prefix("elide=") {
            if what != "confined" {
                return None;
            }
            elide = true;
        }
    }
    Some((kinds, elide))
}

/// `logged` with a call's confinement argv dropped (#1037).
fn elided(logged: &Logged) -> Logged {
    let mut logged = logged.clone();
    if let super::session::Event::ToolCalled(line) = &mut logged.event {
        line.confined = None;
    }
    logged
}

fn from_query(query: &str) -> Option<u64> {
    let named = query.split('&').find_map(|pair| pair.strip_prefix("from="));
    named.map_or(Some(0), |from| from.parse().ok())
}

/// Read into `buffer`, giving up at `deadline` however the bytes trickle in.
fn read_by(stream: &mut TcpStream, buffer: &mut [u8], deadline: Instant) -> io::Result<usize> {
    let left = deadline
        .checked_duration_since(Instant::now())
        .filter(|left| !left.is_zero())
        .ok_or_else(|| io::Error::from(io::ErrorKind::TimedOut))?;
    stream.set_read_timeout(Some(left))?;
    stream.read(buffer)
}

/// Read a request head, up to `max_head` bytes, by `deadline`.
fn read_request(
    stream: &mut TcpStream,
    max_head: usize,
    deadline: Instant,
) -> Result<Request, Unread> {
    let mut buffer = Vec::new();
    let mut chunk = [0_u8; 4096];
    let end = loop {
        if let Some(end) = find(&buffer, b"\r\n\r\n") {
            break end;
        }
        if buffer.len() > max_head {
            return Err(Unread::TooLarge);
        }
        match read_by(stream, &mut chunk, deadline) {
            Ok(0) | Err(_) => return Err(Unread::Gone),
            Ok(read) => buffer.extend_from_slice(&chunk[..read]),
        }
    };
    if end > max_head {
        return Err(Unread::TooLarge);
    }
    let head = std::str::from_utf8(&buffer[..end]).map_err(|_| Unread::Malformed)?;
    let mut lines = head.split("\r\n");
    let mut first = lines.next().ok_or(Unread::Malformed)?.split(' ');
    let (Some(method), Some(target), Some(_version)) = (first.next(), first.next(), first.next())
    else {
        return Err(Unread::Malformed);
    };
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let headers = lines
        .map(|line| {
            line.split_once(':')
                .map(|(name, value)| (name.trim().to_owned(), value.trim().to_owned()))
                .ok_or(Unread::Malformed)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Request {
        method: method.to_owned(),
        path: path.to_owned(),
        query: query.to_owned(),
        headers,
        early_body: buffer[end + 4..].to_vec(),
        deadline,
    })
}

/// Read the rest of a body of `length` bytes by `deadline`. Nothing when the
/// client went away or the deadline passed.
fn read_body(
    stream: &mut TcpStream,
    early: &[u8],
    length: usize,
    deadline: Instant,
) -> Option<Vec<u8>> {
    let mut body = early.get(..length.min(early.len()))?.to_vec();
    let mut chunk = [0_u8; 4096];
    while body.len() < length {
        let want = (length - body.len()).min(chunk.len());
        match read_by(stream, &mut chunk[..want], deadline) {
            Ok(0) | Err(_) => return None,
            Ok(read) => body.extend_from_slice(&chunk[..read]),
        }
    }
    Some(body)
}

/// [`drain`] the body `request` declares, when it declares one.
fn drained(stream: &mut TcpStream, request: &Request) {
    if let Some(length) = request
        .header("content-length")
        .and_then(|length| length.trim().parse::<u64>().ok())
    {
        drain(stream, &request.early_body, length, request.deadline);
    }
}

/// Read and discard what is left of a body declared `length` long, of which
/// `early` arrived with the head, until it is all read, the client stops
/// sending, or `deadline` passes.
fn drain(stream: &mut TcpStream, early: &[u8], length: u64, deadline: Instant) {
    let mut left = length.saturating_sub(u64::try_from(early.len()).unwrap_or(u64::MAX));
    let mut chunk = [0_u8; 16384];
    while left > 0 {
        let want = usize::try_from(left).map_or(chunk.len(), |left| left.min(chunk.len()));
        match read_by(stream, chunk.get_mut(..want).unwrap_or_default(), deadline) {
            Ok(0) | Err(_) => return,
            Ok(read) => left = left.saturating_sub(u64::try_from(read).unwrap_or(u64::MAX)),
        }
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// What a `401` asks for: a browser that sees it prompts for the pair.
const CHALLENGE: &str = "WWW-Authenticate: Basic realm=\"diet\"\r\n";

/// Answer with `status` and a JSON body, and close.
fn respond(stream: &mut TcpStream, status: u16, body: &Value) {
    respond_with(stream, status, "", body);
}

/// The same, with `headers` -- each line ending in CRLF -- added.
/// `204 No Content`: a reply with no body at all.
fn respond_no_content(stream: &mut TcpStream) {
    let head = format!(
        "HTTP/1.1 204 No Content\r\n{}Connection: close\r\n\r\n",
        Cors::headers()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.flush();
    let _ = stream.shutdown(Shutdown::Write);
}

/// `GET path` from the surface's bundle at `ui` (#716): `/` is its
/// `index.html`, any other path the file it names under `ui`, by its
/// extension's media type. A path that is not plain names under `ui` -- an
/// empty, `.` or `..` segment, a backslash, or one that resolves outside it
/// -- and a file that is not there are `404`.
fn page(stream: &mut TcpStream, ui: &std::path::Path, path: &str) {
    let named = path.strip_prefix('/').unwrap_or(path);
    let named = if named.is_empty() {
        "index.html"
    } else {
        named
    };
    let plain = !named.contains('\\')
        && named
            .split('/')
            .all(|segment| !segment.is_empty() && segment != "." && segment != "..");
    let file = plain
        .then(|| ui.join(named))
        .and_then(|file| file.canonicalize().ok())
        .filter(|file| {
            ui.canonicalize()
                .is_ok_and(|root| file.starts_with(root) && file.is_file())
        });
    let Some(bytes) = file.as_ref().and_then(|file| std::fs::read(file).ok()) else {
        return respond(stream, 404, &empty());
    };
    let media_type = match file
        .as_ref()
        .and_then(|file| file.extension())
        .and_then(|extension| extension.to_str())
    {
        Some("html") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json" | "map") => "application/json",
        Some("wasm") => "application/wasm",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    };
    respond_bytes(stream, media_type, &bytes);
}

/// The CORS headers this connection's answers carry (#719): set at its
/// start for a page on another origin the server admits, and cleared when
/// its guard drops. A connection is served on a thread of its own, so the
/// headers are that thread's.
struct Cors;

thread_local! {
    static CORS: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

impl Cors {
    /// This connection's CORS headers: those of `origin`, or none. Cleared
    /// when the guard drops.
    fn set(origin: Option<&str>) -> Cors {
        CORS.with(|cors| {
            *cors.borrow_mut() = origin.map_or_else(String::new, |origin| {
                format!(
                    "Access-Control-Allow-Origin: {origin}\r\n\
                     Access-Control-Allow-Credentials: true\r\nVary: Origin\r\n"
                )
            });
        });
        Cors
    }

    /// The header lines, each ending in CRLF; empty for none.
    fn headers() -> String {
        CORS.with(|cors| cors.borrow().clone())
    }
}

impl Drop for Cors {
    fn drop(&mut self) {
        CORS.with(|cors| cors.borrow_mut().clear());
    }
}

/// `204` to an admitted origin's preflight (#719): the methods and headers
/// this server's routes take, beside the origin's CORS headers.
fn respond_preflight(stream: &mut TcpStream) {
    let head = format!(
        "HTTP/1.1 204 No Content\r\n{}Access-Control-Allow-Methods: GET, POST\r\n\
         Access-Control-Allow-Headers: content-type, authorization, last-event-id\r\n\
         Access-Control-Max-Age: 600\r\nConnection: close\r\n\r\n",
        Cors::headers()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.flush();
    let _ = stream.shutdown(Shutdown::Write);
}

/// `200` with `bytes` as `media_type`.
fn respond_bytes(stream: &mut TcpStream, media_type: &str, bytes: &[u8]) {
    let head = format!(
        "HTTP/1.1 200 OK\r\n{}Content-Type: {media_type}\r\nContent-Length: {}\r\n\
         Cache-Control: no-cache\r\nX-Content-Type-Options: nosniff\r\n\
         X-Frame-Options: DENY\r\nContent-Security-Policy: frame-ancestors 'none'\r\n\
         Connection: close\r\n\r\n",
        Cors::headers(),
        bytes.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(bytes);
    let _ = stream.flush();
    let _ = stream.shutdown(Shutdown::Write);
}

fn respond_with(stream: &mut TcpStream, status: u16, headers: &str, body: &Value) {
    let reason = REASONS
        .iter()
        .find(|(code, _)| *code == status)
        .map_or("", |(_, reason)| reason);
    let mut text = String::new();
    json::render(body, &mut text);
    let reply = format!(
        "HTTP/1.1 {status} {reason}\r\n{}{headers}Content-Type: application/json\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{text}",
        Cors::headers(),
        text.len()
    );
    let _ = stream.write_all(reply.as_bytes());
    let _ = stream.flush();
    let _ = stream.shutdown(Shutdown::Write);
}

/// What the refusal of an undo says beside its tag (#1180). With `not-rebuilt` that
/// is `why`. With `asks-first` it is what the operator has to know before: that the
/// files `by_command` would go back, and that they may have saved one of them while a
/// command ran; or that no file can go back. `all_stay` says why in a sentence, where
/// that is one reason for all. `left` names each that is known, with its own `why`
/// where it is not. `more` counts the ones that have no name here.
fn stands_in_the_way(way: InTheWay) -> BTreeMap<String, Value> {
    let (mut out, more) = match way {
        InTheWay::NotRebuilt(why) => (vec![("why", Value::String(why))], None),
        InTheWay::ByCommand(files, more) => {
            let files = files.into_iter().map(Value::String).collect();
            (vec![("by_command", Value::Array(files))], more)
        }
        InTheWay::NoFile(files) => {
            let left = files.left.into_iter().map(|file| {
                let why = file.why.map(|why| ("why", why.tag().to_owned()));
                let said = [("path", file.path)].into_iter().chain(why);
                let said = said.map(|(key, text)| (key.to_owned(), Value::String(text)));
                Value::Object(said.collect())
            });
            let left = ("left", Value::Array(left.collect()));
            let why = files.all_stay.map(|why| ("all_stay", Value::String(why)));
            (why.into_iter().chain([left]).collect(), files.left_more)
        }
    };
    out.extend(more.map(|more| ("more", integer(more))));
    let named = out.into_iter().map(|(key, value)| (key.to_owned(), value));
    named.collect()
}

/// A keep the operator made before (#1021): refused `restates`, naming the
/// entry that holds it.
fn kept_already(entry: String) -> (u16, BTreeMap<String, Value>) {
    (
        409,
        BTreeMap::from([
            (
                "refused".to_owned(),
                Value::String(Refusal::Restates.tag().to_owned()),
            ),
            ("entry".to_owned(), Value::String(entry)),
        ]),
    )
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::client::stream::{Canned, Gate, Step};
    use crate::client::stub::PATIENCE;
    use crate::client::transport::TransportFailure;
    use crate::drive::session::Event;
    use crate::drive::session::tests::{deltas, settled, template, wait_until};

    /// Every test's renderer: the sequence number, then the event's debug
    /// form, which has no raw line break in it.
    fn render(logged: &Logged) -> String {
        format!("{} {:?}", logged.seq, logged.event)
    }

    fn quick() -> Config {
        Config {
            heartbeat: Duration::from_millis(100),
            read_timeout: PATIENCE,
            write_timeout: PATIENCE,
            ..Config::default()
        }
    }

    fn serve(canned: Canned, config: Config) -> (Arc<Session<Canned>>, Server) {
        serve_rendered(canned, config, render)
    }

    fn serve_rendered(
        canned: Canned,
        config: Config,
        render: Render,
    ) -> (Arc<Session<Canned>>, Server) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback");
        let session = Arc::new(Session::open(canned, template()));
        let server = Server::start(listener, Arc::clone(&session), config, render)
            .expect("the server starts");
        (session, server)
    }

    fn host(server: &Server) -> String {
        format!("127.0.0.1:{}", server.addr().port())
    }

    /// A connection and what it has read. Every read gives up at one
    /// overall deadline, never on a per-read timeout: heartbeats reset a
    /// per-read timeout forever, and a reader built that way hangs instead
    /// of failing (R2c proposal, section 5; measured twice).
    struct Client {
        stream: TcpStream,
        read: String,
        closed: bool,
    }

    impl Client {
        fn send(server: &Server, raw: &str) -> Self {
            let mut stream = TcpStream::connect(server.addr()).expect("connects");
            stream
                .set_read_timeout(Some(Duration::from_millis(50)))
                .expect("a read timeout");
            stream
                .write_all(raw.as_bytes())
                .expect("the request is written");
            Self {
                stream,
                read: String::new(),
                closed: false,
            }
        }

        /// Read until `done` holds of everything read, the connection
        /// closes, or [`PATIENCE`] runs out. Returns whether `done` held.
        fn read_until(&mut self, done: impl Fn(&str) -> bool) -> bool {
            let give_up = Instant::now() + PATIENCE;
            let mut chunk = [0_u8; 16384];
            while !done(&self.read) && !self.closed && Instant::now() < give_up {
                match self.stream.read(&mut chunk) {
                    Ok(0) => self.closed = true,
                    Ok(read) => self.read.push_str(&String::from_utf8_lossy(&chunk[..read])),
                    Err(err)
                        if matches!(
                            err.kind(),
                            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                        ) => {}
                    Err(_) => self.closed = true,
                }
            }
            done(&self.read)
        }

        /// The whole reply of a request answered with a close.
        fn reply(mut self) -> String {
            self.read_until(|_| false);
            self.read
        }

        fn data(&self) -> Vec<String> {
            self.read
                .lines()
                .filter_map(|line| line.strip_prefix("data: "))
                .map(str::to_owned)
                .collect()
        }
    }

    fn status(reply: &str) -> u16 {
        reply
            .split(' ')
            .nth(1)
            .and_then(|code| code.parse().ok())
            .unwrap_or_else(|| panic!("not an HTTP reply: {reply:?}"))
    }

    fn body(reply: &str) -> &str {
        reply.split_once("\r\n\r\n").map_or("", |(_, body)| body)
    }

    fn events_request(server: &Server, query: &str, headers: &str) -> String {
        format!(
            "GET /events{query} HTTP/1.1\r\nHost: {}\r\n{headers}\r\n",
            host(server)
        )
    }

    fn post(server: &Server, json: &str, headers: &str) -> String {
        Client::send(
            server,
            &format!(
                "POST /commands HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\n\
                 Content-Length: {}\r\n{headers}\r\n{json}",
                host(server),
                json.len()
            ),
        )
        .reply()
    }

    fn asked(session: &Session<Canned>) -> usize {
        session
            .events_from(0)
            .iter()
            .filter(|logged| matches!(logged.event, Event::Asked { .. }))
            .count()
    }

    fn eventually(what: &str, done: impl Fn() -> bool) {
        let give_up = Instant::now() + PATIENCE;
        while !done() {
            assert!(Instant::now() < give_up, "gave up waiting for {what}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// #614: `background` takes nothing but its kind.
    #[test]
    fn a_background_command_takes_nothing_but_its_kind() {
        let read = |body: &str| {
            let object = crate::formats::record::json::line(body).expect("an object");
            Command::from_object(&object).map(|posted| posted.command)
        };
        assert!(matches!(
            read(r#"{"kind":"background"}"#),
            Some(Command::Background)
        ));
        assert!(read(r#"{"kind":"background","job":"bg_1"}"#).is_none());
        assert!(read(r#"{"kind":"background","idle_gap":{}}"#).is_none());
    }

    /// #22: `open-tangent` takes an id, `close-tangent` a map of entry ids to
    /// `keep`, `drop` or `park`; anything else, or an idle gap, is no command.
    #[test]
    fn the_tangent_commands_read_their_bodies_and_nothing_else() {
        use crate::object::tangent::Disposition;
        let read = |body: &str| {
            let object = crate::formats::record::json::line(body).expect("an object");
            Command::from_object(&object).map(|posted| posted.command)
        };
        assert!(matches!(
            read(r#"{"kind":"open-tangent","id":"t/1"}"#),
            Some(Command::OpenTangent(id)) if id == "t/1"
        ));
        let Some(Command::CloseTangent(ruled)) =
            read(r#"{"kind":"close-tangent","dispositions":{"a":"keep","b":"drop","c":"park"}}"#)
        else {
            panic!("a close");
        };
        assert_eq!(
            ruled.values().copied().collect::<Vec<_>>(),
            [Disposition::Keep, Disposition::Drop, Disposition::Park]
        );
        for refused in [
            r#"{"kind":"close-tangent","dispositions":{"a":"forget"}}"#,
            r#"{"kind":"open-tangent"}"#,
            r#"{"kind":"open-tangent","id":"t","idle_gap":{}}"#,
        ] {
            assert!(read(refused).is_none(), "{refused}");
        }
    }

    /// #583: a client written before the rename still works: the old
    /// `declare-seam` and a ruling's `seam` read as their meditation names.
    #[test]
    fn the_old_seam_spellings_are_read_as_their_meditation_names() {
        use crate::drive::session::PhaseChoice;
        let read = |body: &str| {
            let object = crate::formats::record::json::line(body).expect("an object");
            Command::from_object(&object).map(|posted| posted.command)
        };
        assert!(matches!(
            read(r#"{"kind":"declare-seam"}"#),
            Some(Command::DeclareMeditation(None))
        ));
        assert!(matches!(
            read(r#"{"kind":"ratify-phase","call":"call-p","choice":"seam"}"#),
            Some(Command::RatifyPhase(call, PhaseChoice::Meditation)) if call == "call-p"
        ));
    }

    /// REVIEW: a pre-rename surface declares a seam carrying the idle gap it
    /// ends, `ended_by: "seam"` (exercise App.tsx `gap.carry(command.kind)`).
    #[test]
    fn review_old_declare_seam_with_its_idle_gap_is_read() {
        let read = |body: &str| {
            let object = crate::formats::record::json::line(body).expect("an object");
            Command::from_object(&object).map(|posted| posted.command)
        };
        assert!(matches!(
            read(
                r#"{"kind":"declare-seam","idle_gap":{"opened_by":5,"notice":0,"read":10,"compose":0,"away":0,"blocked":0,"ended_by":"seam"}}"#
            ),
            Some(Command::DeclareMeditation(None))
        ));
    }

    /// #124: `ratify-phase` takes the proposal's call and a choice --
    /// `meditation`, `continue` or `stay`; anything else, or an idle gap, is no
    /// command.
    /// #788: the operator's phase commands read their phase, their move
    /// and, for a move alone, whether it meditates; nothing else.
    #[test]
    fn the_operators_phase_commands_read_their_moves_and_nothing_else() {
        let read = |body: &str| {
            let object = crate::formats::record::json::line(body).expect("an object");
            Command::from_object(&object).map(|posted| posted.command)
        };
        assert!(matches!(
            read(r#"{"kind":"start-phase","phase":"plan"}"#),
            Some(Command::StartPhase(phase)) if phase == "plan"
        ));
        assert!(matches!(
            read(r#"{"kind":"propose-phase","to":"build"}"#),
            Some(Command::ProposePhase(to, true)) if to == "build"
        ));
        assert!(matches!(
            read(r#"{"kind":"propose-phase","to":"build","meditate":false}"#),
            Some(Command::ProposePhase(to, false)) if to == "build"
        ));
        assert!(matches!(
            read(r#"{"kind":"move-phase","to":"build","meditate":true}"#),
            Some(Command::MovePhase(to, true)) if to == "build"
        ));
        assert!(matches!(
            read(r#"{"kind":"move-phase","to":"build"}"#),
            Some(Command::MovePhase(to, false)) if to == "build"
        ));
        for refused in [
            r#"{"kind":"start-phase"}"#,
            r#"{"kind":"propose-phase","to":"build","meditate":"yes"}"#,
            r#"{"kind":"move-phase","to":"build","meditate":"yes"}"#,
            r#"{"kind":"move-phase","to":7}"#,
        ] {
            assert!(read(refused).is_none(), "{refused}");
        }
    }

    #[test]
    fn the_phase_ruling_reads_its_call_and_choice_and_nothing_else() {
        use crate::drive::session::PhaseChoice;
        let read = |body: &str| {
            let object = crate::formats::record::json::line(body).expect("an object");
            Command::from_object(&object).map(|posted| posted.command)
        };
        for (word, choice) in [
            ("meditation", PhaseChoice::Meditation),
            ("keep", PhaseChoice::Keep),
            // #788: v7's word, read as `keep`.
            ("continue", PhaseChoice::Keep),
            ("stay", PhaseChoice::Stay),
        ] {
            assert!(matches!(
                read(&format!(r#"{{"kind":"ratify-phase","call":"call-p","choice":"{word}"}}"#)),
                Some(Command::RatifyPhase(call, ruled)) if call == "call-p" && ruled == choice
            ));
        }
        for refused in [
            r#"{"kind":"ratify-phase","call":"call-p","choice":"maybe"}"#,
            r#"{"kind":"ratify-phase","choice":"meditation"}"#,
            r#"{"kind":"ratify-phase","call":"call-p","choice":"meditation","idle_gap":{}}"#,
        ] {
            assert!(read(refused).is_none(), "{refused}");
        }
    }

    /// The operator's `pin` is their own words, as they wrote them, and
    /// nothing beside them.
    #[test]
    fn a_pin_reads_its_text_and_nothing_else() {
        let read = |body: &str| {
            let object = crate::formats::record::json::line(body).expect("an object");
            Command::from_object(&object).map(|posted| posted.command)
        };
        assert!(matches!(
            read(r#"{"kind":"pin","text":"The port is 5182.\nNever 5173."}"#),
            Some(Command::Pin(text)) if text == "The port is 5182.\nNever 5173."
        ));
        for refused in [
            r#"{"kind":"pin"}"#,
            r#"{"kind":"pin","text":7}"#,
            r#"{"kind":"pin","text":"x","from":7}"#,
        ] {
            assert!(read(refused).is_none(), "{refused}");
        }
    }

    /// A `steer` takes its words and the files an ask takes, and a
    /// `take-back` the line it names; neither takes an idle gap or a mark.
    #[test]
    fn a_steer_and_a_take_back_read_their_keys_and_nothing_else() {
        let read = |body: &str| {
            let object = crate::formats::record::json::line(body).expect("an object");
            Command::from_object(&object).map(|posted| posted.command)
        };
        assert!(matches!(
            read(r#"{"kind":"steer","text":"Use pnpm."}"#),
            Some(Command::Steer(text, files)) if text == "Use pnpm." && files.is_empty()
        ));
        assert!(matches!(
            read(r#"{"kind":"steer","text":"As here.","files":["ab"]}"#),
            Some(Command::Steer(_, files)) if files == ["ab"]
        ));
        assert!(matches!(
            read(r#"{"kind":"take-back","steer":6}"#),
            Some(Command::TakeBack(6))
        ));
        for refused in [
            r#"{"kind":"steer"}"#,
            r#"{"kind":"steer","text":"x","files":[7]}"#,
            r#"{"kind":"steer","text":"x","scoping":true}"#,
            r#"{"kind":"take-back"}"#,
            r#"{"kind":"take-back","steer":-1}"#,
            r#"{"kind":"take-back","steer":6,"text":"x"}"#,
        ] {
            assert!(read(refused).is_none(), "{refused}");
        }
    }

    /// A `change-model` takes the model's name, which is not blank, and
    /// nothing else (#1182).
    #[test]
    fn a_change_of_model_reads_a_name_and_nothing_else() {
        let read = |body: &str| {
            let object = crate::formats::record::json::line(body).expect("an object");
            Command::from_object(&object).map(|posted| posted.command)
        };
        assert!(matches!(
            read(r#"{"kind":"change-model","model":"my-model"}"#),
            Some(Command::ChangeModel(model)) if model == "my-model"
        ));
        for refused in [
            r#"{"kind":"change-model"}"#,
            r#"{"kind":"change-model","model":" "}"#,
            r#"{"kind":"change-model","model":7}"#,
            r#"{"kind":"change-model","model":"my-model","text":"x"}"#,
        ] {
            assert!(read(refused).is_none(), "{refused}");
        }
    }

    /// #1021: `keep` takes the line's seq, the span and an optional tag;
    /// `fork` an optional seq and exactly one of a pinned ask's name or the
    /// operator's words; a stray key, both asks or neither is no command.
    #[test]
    fn the_operators_keep_and_fork_read_their_line_and_ask_and_nothing_else() {
        use crate::drive::session::OperatorAsk;
        let read = |body: &str| {
            let object = crate::formats::record::json::line(body).expect("an object");
            Command::from_object(&object).map(|posted| posted.command)
        };
        assert!(matches!(
            read(r#"{"kind":"keep","from":7,"span":"two tables","tag":"schema"}"#),
            Some(Command::Keep(7, Span::Exact(span), Some(tag))) if span == "two tables" && tag == "schema"
        ));
        assert!(matches!(
            read(r#"{"kind":"keep","from":7,"span":"two tables"}"#),
            Some(Command::Keep(7, _, None))
        ));
        // #1038: by a start and an end anchor, never with a span too.
        assert!(matches!(
            read(r#"{"kind":"keep","from":7,"start":"two","end":"tables"}"#),
            Some(Command::Keep(7, Span::Anchored(start, end), None)) if start == "two" && end == "tables"
        ));
        for refused in [
            r#"{"kind":"keep","from":7,"span":"x","start":"a","end":"b"}"#,
            r#"{"kind":"keep","from":7,"start":"a"}"#,
            r#"{"kind":"keep","from":7,"end":"b"}"#,
        ] {
            assert!(read(refused).is_none(), "{refused}");
        }
        assert!(matches!(
            read(r#"{"kind":"fork","at":9,"ask":"GOTCHAS"}"#),
            Some(Command::Fork(Some(9), OperatorAsk::Pinned(name))) if name == "GOTCHAS"
        ));
        assert!(matches!(
            read(r#"{"kind":"fork","text":"Why two tables?"}"#),
            Some(Command::Fork(None, OperatorAsk::Text(text))) if text == "Why two tables?"
        ));
        for refused in [
            r#"{"kind":"keep","span":"x"}"#,
            r#"{"kind":"keep","from":-1,"span":"x"}"#,
            r#"{"kind":"keep","from":7,"span":"x","reason":"y"}"#,
            r#"{"kind":"fork"}"#,
            r#"{"kind":"fork","ask":"GOTCHAS","text":"x"}"#,
            r#"{"kind":"fork","at":"9","text":"x"}"#,
            r#"{"kind":"fork","text":"x","idle_gap":{}}"#,
        ] {
            assert!(read(refused).is_none(), "{refused}");
        }
    }

    /// #1037: every operator's gesture takes an optional `note`, text and
    /// never blank, carried with its kind; a command that is no gesture, or
    /// a blank note, is no command.
    #[test]
    fn a_gestures_note_is_read_with_its_kind_and_nothing_else_takes_one() {
        let read = |body: &str| {
            let object = crate::formats::record::json::line(body).expect("an object");
            Command::from_object(&object).map(|posted| posted.note)
        };
        for (body, kind) in [
            (
                r#"{"kind":"keep","from":7,"span":"x","note":"why"}"#,
                CommandKind::Keep,
            ),
            (
                r#"{"kind":"fork","text":"x","note":"why"}"#,
                CommandKind::Fork,
            ),
            (
                r#"{"kind":"wrap","call":6,"from":6,"span":"x","note":"why"}"#,
                CommandKind::Wrap,
            ),
            (
                r#"{"kind":"suggestion","shadow":12,"answer":"reject","note":"why"}"#,
                CommandKind::Suggestion,
            ),
            (
                r#"{"kind":"edit-entry","id":"d1","content":"x","note":"why"}"#,
                CommandKind::EditEntry,
            ),
            (
                r#"{"kind":"ratify-phase","call":"c","choice":"keep","note":"why"}"#,
                CommandKind::RatifyPhase,
            ),
            (
                r#"{"kind":"start-phase","phase":"plan","note":"why"}"#,
                CommandKind::StartPhase,
            ),
            (
                r#"{"kind":"propose-phase","to":"build","note":"why"}"#,
                CommandKind::ProposePhase,
            ),
            (
                r#"{"kind":"move-phase","to":"build","note":"why"}"#,
                CommandKind::MovePhase,
            ),
        ] {
            assert_eq!(read(body), Some(Some(("why".to_owned(), kind))), "{body}");
        }
        assert_eq!(read(r#"{"kind":"keep","from":7,"span":"x"}"#), Some(None));
        // A flag's `note` is the flag, not a reason beside it.
        assert_eq!(
            read(r#"{"kind":"flag-entry","id":"d1","note":"still true?"}"#),
            Some(None)
        );
        for refused in [
            r#"{"kind":"keep","from":7,"span":"x","note":" "}"#,
            r#"{"kind":"keep","from":7,"span":"x","note":3}"#,
            r#"{"kind":"ask","text":"x","note":"why"}"#,
            r#"{"kind":"end","note":"why"}"#,
        ] {
            assert_eq!(read(refused), None, "{refused}");
        }
    }

    /// #1030: a wrap names the `tool_call` line, the line its span comes
    /// from and the span; anything else, or an idle gap, is no command.
    /// #1050: a correction reads its refused line and its answer; a retire
    /// its entry; each nothing else.
    #[test]
    fn a_correction_and_a_retire_read_what_they_name_and_nothing_else() {
        use crate::drive::session::SuggestionAnswer;
        let read = |body: &str| {
            let object = crate::formats::record::json::line(body).expect("an object");
            Command::from_object(&object).map(|posted| posted.command)
        };
        assert!(matches!(
            read(r#"{"kind":"correction","refused":14,"answer":"accept"}"#),
            Some(Command::Correction(14, SuggestionAnswer::Accept))
        ));
        assert!(matches!(
            read(r#"{"kind":"correction","refused":14,"answer":"reject","note":"no"}"#),
            Some(Command::Correction(14, SuggestionAnswer::Reject))
        ));
        assert!(matches!(
            read(r#"{"kind":"retire-entry","id":"operator-9"}"#),
            Some(Command::RetireEntry(id)) if id == "operator-9"
        ));
        for refused in [
            r#"{"kind":"correction","refused":14}"#,
            r#"{"kind":"correction","answer":"accept"}"#,
            r#"{"kind":"correction","refused":14,"answer":"maybe"}"#,
            r#"{"kind":"correction","refused":-1,"answer":"accept"}"#,
            r#"{"kind":"retire-entry"}"#,
            r#"{"kind":"retire-entry","id":""}"#,
            r#"{"kind":"retire-entry","id":"x","content":"y"}"#,
        ] {
            assert!(read(refused).is_none(), "{refused}");
        }
    }

    #[test]
    fn a_wrap_reads_its_call_source_and_span_and_nothing_else() {
        let read = |body: &str| {
            let object = crate::formats::record::json::line(body).expect("an object");
            Command::from_object(&object).map(|posted| posted.command)
        };
        assert!(matches!(
            read(r#"{"kind":"wrap","call":6,"from":19,"span":"It holds a note."}"#),
            Some(Command::Wrap(6, 19, Some(span))) if span == "It holds a note."
        ));
        // No span (#1050): the call alone, or with itself as the source.
        for cleared in [
            r#"{"kind":"wrap","call":6}"#,
            r#"{"kind":"wrap","call":6,"from":6}"#,
        ] {
            assert!(
                matches!(read(cleared), Some(Command::Wrap(6, 6, None))),
                "{cleared}"
            );
        }
        for refused in [
            r#"{"kind":"wrap","call":6,"span":"x"}"#,
            r#"{"kind":"wrap","from":6,"span":"x"}"#,
            r#"{"kind":"wrap","call":6,"from":19}"#,
            r#"{"kind":"wrap","call":-1,"from":6,"span":"x"}"#,
            r#"{"kind":"wrap","call":6,"from":6,"span":"x","tag":"y"}"#,
            r#"{"kind":"wrap","call":6,"from":6,"span":"x","idle_gap":{}}"#,
        ] {
            assert!(read(refused).is_none(), "{refused}");
        }
    }

    /// #1031: an answer to a shadow's suggestion names its `fork.shadowed`
    /// line and `accept` or `reject`; anything else, or an idle gap, is no
    /// command.
    #[test]
    fn a_suggestions_answer_reads_its_shadow_and_answer_and_nothing_else() {
        use crate::drive::session::SuggestionAnswer;
        let read = |body: &str| {
            let object = crate::formats::record::json::line(body).expect("an object");
            Command::from_object(&object).map(|posted| posted.command)
        };
        assert!(matches!(
            read(r#"{"kind":"suggestion","shadow":12,"answer":"accept"}"#),
            Some(Command::Suggestion(12, SuggestionAnswer::Accept))
        ));
        assert!(matches!(
            read(r#"{"kind":"suggestion","shadow":12,"answer":"reject"}"#),
            Some(Command::Suggestion(12, SuggestionAnswer::Reject))
        ));
        for refused in [
            r#"{"kind":"suggestion","shadow":12}"#,
            r#"{"kind":"suggestion","answer":"accept"}"#,
            r#"{"kind":"suggestion","shadow":-1,"answer":"accept"}"#,
            r#"{"kind":"suggestion","shadow":12,"answer":"unanswered"}"#,
            r#"{"kind":"suggestion","shadow":12,"answer":"accept","idle_gap":{}}"#,
        ] {
            assert!(read(refused).is_none(), "{refused}");
        }
    }

    /// #150: `edit-entry` takes the entry and its new content, `flag-entry`
    /// the entry and the operator's note; a missing key, a stray one or an
    /// idle gap is no command.
    #[test]
    fn the_operators_edit_and_flag_read_their_entry_and_text_and_nothing_else() {
        let read = |body: &str| {
            let object = crate::formats::record::json::line(body).expect("an object");
            Command::from_object(&object).map(|posted| posted.command)
        };
        assert!(matches!(
            read(r#"{"kind":"edit-entry","id":"d1","content":"a tracker for one team"}"#),
            Some(Command::EditEntry(id, content)) if id == "d1" && content == "a tracker for one team"
        ));
        assert!(matches!(
            read(r#"{"kind":"flag-entry","id":"d1","note":"still true?"}"#),
            Some(Command::FlagEntry(id, note)) if id == "d1" && note == "still true?"
        ));
        for refused in [
            r#"{"kind":"edit-entry","id":"d1"}"#,
            r#"{"kind":"edit-entry","id":"d1","note":"x"}"#,
            r#"{"kind":"flag-entry","id":"d1","content":"x"}"#,
            r#"{"kind":"flag-entry","id":"d1","note":"x","idle_gap":{}}"#,
        ] {
            assert!(read(refused).is_none(), "{refused}");
        }
    }

    #[test]
    fn an_ask_over_http_streams_its_answer_to_a_reader_already_listening() {
        let (_session, server) = serve(Canned::new([deltas(&["Hel", "lo"])]), quick());
        let mut reader = Client::send(&server, &events_request(&server, "", ""));
        assert!(
            reader.read_until(|read| read.contains("Started")),
            "the reader never saw the session open: {:?}",
            reader.read
        );
        let reply = post(&server, r#"{"kind":"ask","text":"hi"}"#, "");
        assert_eq!(status(&reply), 200, "{reply}");
        assert_eq!(body(&reply), r#"{"seq":1,"turn":1}"#);
        assert!(
            reader.read_until(|read| read.contains("TurnSettled")),
            "the answer never reached the reader: {:?}",
            reader.read
        );
        let data = reader.data().join("\n");
        for piece in [r#"text: "Hel""#, r#"text: "lo""#, r#"text: "Hello""#] {
            assert!(data.contains(piece), "{piece} is not in {data}");
        }
    }

    /// #1037: `/events?kinds=` sends only those kinds of line, and
    /// `elide=confined` drops a call's confinement argv; an unknown kind or
    /// elision is `400`.
    #[test]
    fn a_reader_filters_events_by_kind_and_elides_the_confinement_argv() {
        use crate::drive::session::tests::{bash, looping, tools};
        use crate::drive::tool_loop::Decider;
        use crate::drive::tool_loop::tests::scratch;
        use crate::isolation::Confinement;
        let tree = scratch("serve-events-filter");
        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback");
        let session = Arc::new(Session::open_looping(
            Canned::new([vec![bash("call-1", "touch a")], deltas(&["ok"])]),
            looping(),
            None,
            tools(
                Confinement::Unconfined,
                &tree,
                &["touch"],
                None,
                Decider::Decline,
            ),
        ));
        let server = Server::start(listener, Arc::clone(&session), quick(), render)
            .expect("the server starts");
        session.ask("go", None).expect("accepted");
        wait_until(&session, "the turn", settled);
        let read = |query: &str| {
            let mut reader = Client::send(&server, &events_request(&server, query, ""));
            reader.read_until(|read| read.contains("TurnSettled"));
            reader.data()
        };
        let all = read("?from=0");
        assert!(
            all.iter()
                .any(|data| data.contains("ToolCalled") && data.contains("confined: Some")),
            "{all:?}"
        );
        let few = read("?from=0&kinds=tool_call,turn.settled");
        assert!(!few.is_empty());
        assert!(
            few.iter()
                .all(|data| data.contains("ToolCalled") || data.contains("TurnSettled")),
            "{few:?}"
        );
        let elided = read("?from=0&kinds=tool_call,turn.settled&elide=confined");
        assert!(
            elided
                .iter()
                .any(|data| data.contains("ToolCalled") && data.contains("confined: None")),
            "{elided:?}"
        );
        for bad in [
            "?from=0&kinds=nonsense",
            "?from=0&kinds=",
            "?from=0&elide=argv",
        ] {
            let reply = Client::send(&server, &events_request(&server, bad, "")).reply();
            assert_eq!(status(&reply), 400, "{bad}: {reply}");
        }
        let _ = std::fs::remove_dir_all(&tree);
    }

    #[test]
    fn a_late_reader_replays_from_zero_then_tails() {
        let (session, server) = serve(Canned::new([deltas(&["one"]), deltas(&["two"])]), quick());
        session.ask("first", None).expect("accepted");
        wait_until(&session, "the first turn to settle", settled);
        let so_far = session.events_from(0).len();

        let mut reader = Client::send(&server, &events_request(&server, "?from=0", ""));
        assert!(
            reader.read_until(|read| { read.matches("data: ").count() >= so_far }),
            "the late reader did not get the log so far: {:?}",
            reader.read
        );
        assert!(
            reader.data()[0].starts_with("0 Started"),
            "{:?}",
            reader.data()
        );

        session.ask("second", None).expect("accepted");
        assert!(
            reader.read_until(|read| read.contains("turn: 2, reason")),
            "the reader did not go on to tail: {:?}",
            reader.read
        );

        let mut from_three = Client::send(&server, &events_request(&server, "?from=3", ""));
        assert!(from_three.read_until(|read| read.contains("data: ")));
        assert!(
            from_three.data()[0].starts_with("3 "),
            "{:?}",
            from_three.data()
        );
    }

    #[test]
    fn a_reader_resuming_after_an_id_of_this_process_starts_at_the_next() {
        let (session, server) = serve(Canned::new([deltas(&["one"])]), quick());
        session.ask("first", None).expect("accepted");
        wait_until(&session, "the turn to settle", settled);
        let resume = format!("Last-Event-ID: {}-2\r\n", session.opened());
        // The header wins over the query, which is what a browser sends when
        // it reconnects: the same URL, plus the last id it saw.
        let mut reader = Client::send(&server, &events_request(&server, "?from=0", &resume));
        assert!(reader.read_until(|read| read.contains("data: ")));
        assert!(reader.data()[0].starts_with("3 "), "{:?}", reader.data());
        assert!(
            reader
                .read
                .contains(&format!("id: {}-3\n", session.opened())),
            "{:?}",
            reader.read
        );
    }

    #[test]
    fn a_resume_from_another_processs_log_is_410() {
        let (session, server) = serve(Canned::new([]), quick());
        let foreign = format!("Last-Event-ID: {}-2\r\n", session.opened() + 1);
        let reply = Client::send(&server, &events_request(&server, "", &foreign)).reply();
        assert_eq!(status(&reply), 410, "{reply}");
        assert!(!reply.contains("data: "), "{reply}");
    }

    #[test]
    fn a_malformed_last_event_id_is_400() {
        let (session, server) = serve(Canned::new([]), quick());
        // The last of these is well formed and this process's own, but no
        // event follows the largest sequence number there is.
        let past_the_end = format!("{}-{}", session.opened(), u64::MAX);
        for id in ["20", "abc-2", "1-x", past_the_end.as_str()] {
            let header = format!("Last-Event-ID: {id}\r\n");
            let reply = Client::send(&server, &events_request(&server, "", &header)).reply();
            assert_eq!(status(&reply), 400, "{id}: {reply}");
        }
    }

    #[test]
    fn a_cross_site_simple_post_is_415_and_never_reaches_the_log() {
        let (session, server) = serve(Canned::new([deltas(&["x"])]), quick());
        let json = r#"{"kind":"ask","text":"sent by another site"}"#;
        let reply = Client::send(
            &server,
            &format!(
                "POST /commands HTTP/1.1\r\nHost: {}\r\nContent-Type: text/plain;charset=UTF-8\r\n\
                 Content-Length: {}\r\n\r\n{json}",
                host(&server),
                json.len()
            ),
        )
        .reply();
        assert_eq!(status(&reply), 415, "{reply}");
        assert_eq!(body(&reply), r#"{"refused":"content-type"}"#);
        // The preflight a browser would send first has no route.
        let preflight = Client::send(
            &server,
            &format!(
                "OPTIONS /commands HTTP/1.1\r\nHost: {}\r\n\r\n",
                host(&server)
            ),
        )
        .reply();
        assert_eq!(status(&preflight), 404, "{preflight}");
        assert_eq!(asked(&session), 0, "a cross-site post reached the log");
    }

    #[test]
    fn base64_matches_rfc4648() {
        // RFC 4648 section 10's test vectors.
        for (plain, encoded) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(plain.as_bytes()), encoded, "{plain:?}");
            assert_eq!(unbase64(encoded), plain.as_bytes(), "{encoded:?}");
        }
        let every: Vec<u8> = (0..=u8::MAX).collect();
        assert_eq!(unbase64(&base64(&every)), every);
    }

    /// #716: with the surface's bundle, `GET /` is its page and `GET` of a
    /// file under it is that file, typed; a path that leaves it is `404`;
    /// and the page drives the session from serve's own origin, with no
    /// `--allow-origin` -- which, without the bundle, is refused. Under a
    /// credential the page asks for it as every route does, so a browser
    /// prompts once and sends it with the page's own calls.
    #[test]
    fn the_surfaces_bundle_is_served_on_its_own_origin_and_drives_the_session() {
        let root = std::env::temp_dir().join(format!(
            "diet-ui-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| since.as_nanos())
        ));
        let ui = root.join("ui");
        std::fs::create_dir_all(ui.join("assets")).expect("the bundle");
        std::fs::write(ui.join("index.html"), "<html>the page</html>").expect("a page");
        std::fs::write(ui.join("assets/app.js"), "export {};").expect("a script");
        std::fs::write(root.join("secret.txt"), "not served").expect("a file beside it");
        let get = |server: &Server, path: &str, extra: &str| {
            Client::send(
                server,
                &format!(
                    "GET {path} HTTP/1.1\r\nHost: {}\r\n{extra}\r\n",
                    host(server)
                ),
            )
            .reply()
        };
        let ask = r#"{"kind":"ask","text":"hi"}"#;
        let post = |server: &Server, extra: &str| {
            Client::send(
                server,
                &format!(
                    "POST /commands HTTP/1.1\r\nHost: {0}\r\nOrigin: http://{0}\r\n\
                     Content-Type: application/json\r\nContent-Length: {1}\r\n{extra}\r\n{ask}",
                    host(server),
                    ask.len()
                ),
            )
            .reply()
        };

        let config = Config {
            ui: Some(ui.clone()),
            ..quick()
        };
        let (session, server) = serve(Canned::new([deltas(&["ok"])]), config);
        let page = get(&server, "/", "");
        assert_eq!(status(&page), 200, "{page}");
        // No other site may frame it (#731): on loopback with no auth file,
        // a framing page could overlay clicks on approve or end.
        assert!(page.contains("X-Frame-Options: DENY\r\n"), "{page}");
        assert!(
            page.contains("Content-Security-Policy: frame-ancestors 'none'\r\n"),
            "{page}"
        );
        assert!(
            page.contains("Content-Type: text/html; charset=utf-8\r\n"),
            "{page}"
        );
        assert!(page.ends_with("<html>the page</html>"), "{page}");
        let script = get(&server, "/assets/app.js", "");
        assert!(
            script.contains("Content-Type: text/javascript; charset=utf-8\r\n"),
            "{script}"
        );
        for outside in ["/../secret.txt", "/assets/../../secret.txt", "/nowhere.js"] {
            assert_eq!(status(&get(&server, outside, "")), 404, "{outside}");
        }
        let driven = post(&server, "");
        assert_eq!(status(&driven), 200, "{driven}");
        wait_until(&session, "the turn", settled);
        assert_eq!(asked(&session), 1);

        // Without the bundle: no page, and its origin drives nothing.
        let (bare, server) = serve(Canned::new([deltas(&["ok"])]), quick());
        assert_eq!(status(&get(&server, "/", "")), 404);
        assert_eq!(status(&post(&server, "")), 403);
        assert_eq!(asked(&bare), 0);

        // Under a credential, the page asks for it as every route does.
        let config = Config {
            ui: Some(ui),
            credential: Credential::basic("author:s3cret"),
            ..quick()
        };
        let (_, server) = serve(Canned::new([deltas(&["ok"])]), config);
        let challenged = get(&server, "/", "");
        assert_eq!(status(&challenged), 401, "{challenged}");
        assert!(challenged.contains("WWW-Authenticate: Basic realm=\"diet\""));
        let admitted = get(
            &server,
            "/",
            &format!("Authorization: Basic {}\r\n", base64(b"author:s3cret")),
        );
        assert_eq!(status(&admitted), 200, "{admitted}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_wrong_credential_is_401_on_every_route() {
        let config = Config {
            credential: Credential::basic("author:s3cret"),
            ..quick()
        };
        assert!(
            !format!("{config:?}").contains(&base64(b"author:s3cret")),
            "the credential was printed"
        );
        let (session, server) = serve(Canned::new([deltas(&["ok"])]), config);
        let ask = r#"{"kind":"ask","text":"hi"}"#;
        let request = |method: &str, path: &str, authorization: &str| {
            format!(
                "{method} {path} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\n\
                 Content-Length: {}\r\n{authorization}\r\n{ask}",
                host(&server),
                ask.len()
            )
        };
        let wrong = [
            String::new(),
            format!("Authorization: Basic {}\r\n", base64(b"author:guess")),
            format!("Authorization: Bearer {}\r\n", base64(b"author:s3cret")),
            format!("Authorization: Basic{}\r\n", base64(b"author:s3cret")),
            "Authorization: Basic\r\n".to_owned(),
        ];
        let mut paths: Vec<(&str, &str)> = routes::<Canned>()
            .iter()
            .map(|(method, path, _)| (*method, *path))
            .collect();
        paths.push(("GET", "/nowhere"));
        for (method, path) in &paths {
            for authorization in &wrong {
                let reply = Client::send(&server, &request(method, path, authorization)).reply();
                assert_eq!(
                    status(&reply),
                    401,
                    "{method} {path} with {authorization:?}: {reply}"
                );
                assert!(
                    reply.contains("\r\nWWW-Authenticate: Basic realm=\"diet\"\r\n"),
                    "{reply}"
                );
            }
        }
        assert_eq!(asked(&session), 0, "a refused request reached the session");

        // D17 comes first: a rebound host is refused as such, with no
        // challenge that would have a browser prompt a page's visitor.
        let rebound = Client::send(
            &server,
            &format!(
                "GET /events?from=0 HTTP/1.1\r\nHost: rebound.example:{}\r\n\r\n",
                server.addr().port()
            ),
        )
        .reply();
        assert_eq!(status(&rebound), 403, "{rebound}");
        assert!(!rebound.contains("WWW-Authenticate"), "{rebound}");

        // The right pair, with the scheme in any case, is admitted.
        let right = format!("Authorization: basic {}\r\n", base64(b"author:s3cret"));
        let reply = Client::send(&server, &request("POST", "/commands", &right)).reply();
        assert_eq!(status(&reply), 200, "{reply}");
        assert_eq!(asked(&session), 1);
        let mut reader = Client::send(
            &server,
            &events_request(&server, "?from=0", &right.replace("basic", "BASIC")),
        );
        assert!(
            reader.read_until(|read| read.contains("Asked")),
            "{}",
            reader.read
        );
        assert_eq!(status(&reader.read), 200, "{}", reader.read);
    }

    #[test]
    fn a_credential_is_a_user_password_pair_with_no_control_character() {
        let credential = Credential::basic("author:s3cret").expect("a usable pair");
        assert_eq!(format!("{credential:?}"), "Credential(<redacted>)");
        assert!(
            Credential::basic("author:").is_some(),
            "an empty password is the author's call"
        );
        for unusable in [
            "",
            "author",
            ":",
            ":s3cret",
            "author:s3cret\n",
            "author:s3\r\ncret",
        ] {
            assert!(
                Credential::basic(unusable).is_none(),
                "{unusable:?} was accepted"
            );
        }
    }

    #[test]
    fn a_request_for_a_rebound_host_name_is_403() {
        let (session, server) = serve(Canned::new([deltas(&["x"])]), quick());
        session.ask("private", None).expect("accepted");
        wait_until(&session, "the turn to settle", settled);
        let rebound = format!(
            "GET /events?from=0 HTTP/1.1\r\nHost: rebound.example:{}\r\n\r\n",
            server.addr().port()
        );
        let reply = Client::send(&server, &rebound).reply();
        assert_eq!(status(&reply), 403, "{reply}");
        assert!(
            !reply.contains("data: "),
            "a rebound host read the log: {reply}"
        );

        // No Host at all is not a host this server answers to either.
        let hostless = Client::send(&server, "GET /events?from=0 HTTP/1.1\r\n\r\n").reply();
        assert_eq!(status(&hostless), 403, "{hostless}");
        assert!(
            !hostless.contains("data: "),
            "a request with no host read the log"
        );
    }

    /// #719: a page on another origin the server admits -- the native
    /// shell's webview -- may drive it across origins: its preflight is
    /// answered, before any credential, as a browser sends none on one; and
    /// every answer to it says the origin is allowed. A foreign origin's
    /// preflight is `403`, and a request with no `Origin` carries no CORS
    /// header.
    #[test]
    fn an_admitted_origin_drives_the_session_across_origins() {
        const SHELL: &str = "tauri://localhost";
        let config = Config {
            allowed_origins: vec![SHELL.to_owned()],
            credential: Credential::basic("author:s3cret"),
            ..quick()
        };
        let (session, server) = serve(Canned::new([deltas(&["x"])]), config);
        let preflight = |origin: &str| {
            Client::send(
                &server,
                &format!(
                    "OPTIONS /commands HTTP/1.1\r\nHost: {}\r\nOrigin: {origin}\r\n\
                     Access-Control-Request-Method: POST\r\n\
                     Access-Control-Request-Headers: content-type, authorization\r\n\r\n",
                    host(&server)
                ),
            )
            .reply()
        };
        let answered = preflight(SHELL);
        assert_eq!(status(&answered), 204, "{answered}");
        let head = answered.to_ascii_lowercase();
        assert!(
            head.contains(&format!("access-control-allow-origin: {SHELL}")),
            "{answered}"
        );
        assert!(
            head.contains("access-control-allow-methods: get, post"),
            "{answered}"
        );
        assert!(head.contains("content-type"), "{answered}");
        assert!(head.contains("authorization"), "{answered}");
        assert!(
            head.contains("access-control-allow-credentials: true"),
            "{answered}"
        );
        assert_eq!(status(&preflight("http://elsewhere.example")), 403);
        let json = r#"{"kind":"ask","text":"hi"}"#;
        let reply = post(
            &server,
            json,
            &format!("Origin: {SHELL}\r\nAuthorization: Basic YXV0aG9yOnMzY3JldA==\r\n"),
        );
        assert_eq!(status(&reply), 200, "{reply}");
        assert!(
            reply
                .to_ascii_lowercase()
                .contains(&format!("access-control-allow-origin: {SHELL}")),
            "{reply}"
        );
        assert!(
            reply.to_ascii_lowercase().contains("vary: origin"),
            "{reply}"
        );
        assert_eq!(asked(&session), 1);
        let mut events = Client::send(
            &server,
            &events_request(
                &server,
                "?from=0",
                &format!("Origin: {SHELL}\r\nAuthorization: Basic YXV0aG9yOnMzY3JldA==\r\n"),
            ),
        );
        events.read_until(|read| read.contains("data: "));
        assert!(
            events
                .read
                .to_ascii_lowercase()
                .contains(&format!("access-control-allow-origin: {SHELL}")),
            "{}",
            events.read
        );
        let plain = post(
            &server,
            json,
            "Authorization: Basic YXV0aG9yOnMzY3JldA==\r\n",
        );
        assert!(
            !plain
                .to_ascii_lowercase()
                .contains("access-control-allow-origin"),
            "{plain}"
        );
    }

    #[test]
    fn a_foreign_origin_is_403_and_never_reaches_the_log() {
        let config = Config {
            allowed_origins: vec!["http://localhost:5173".to_owned()],
            ..quick()
        };
        let (session, server) = serve(Canned::new([deltas(&["x"])]), config);
        let json = r#"{"kind":"ask","text":"hi"}"#;
        let reply = post(&server, json, "Origin: http://elsewhere.example\r\n");
        assert_eq!(status(&reply), 403, "{reply}");
        assert_eq!(asked(&session), 0, "a foreign origin reached the log");

        // What a development proxy forwards: the page's origin, and its host.
        let proxied = Client::send(
            &server,
            &format!(
                "POST /commands HTTP/1.1\r\nHost: localhost:5173\r\n\
                 Origin: http://localhost:5173\r\nContent-Type: application/json\r\n\
                 Content-Length: {}\r\n\r\n{json}",
                json.len()
            ),
        )
        .reply();
        assert_eq!(status(&proxied), 200, "{proxied}");
        assert_eq!(asked(&session), 1);
    }

    /// A writer whose bytes the test can read while the session holds it.
    #[derive(Clone, Default)]
    struct Shared(Arc<std::sync::Mutex<Vec<u8>>>);

    impl Shared {
        fn text(&self) -> String {
            String::from_utf8(
                self.0
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .clone(),
            )
            .expect("text")
        }
    }

    impl io::Write for Shared {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn the_written_log_is_every_line_rendered_as_it_is_appended() {
        let session = Session::open(Canned::new([deltas(&["Hel", "lo"])]), template());
        let written = Shared::default();
        write_through(
            &session,
            crate::drive::session::render,
            written.clone(),
            |why| panic!("{why}"),
        );
        session.ask("one", None).expect("accepted");
        wait_until(&session, "the turn to settle", settled);
        assert_eq!(session.end(None), Ok(()));
        let expected: String = session
            .events_from(0)
            .iter()
            .map(|logged| crate::drive::session::render(logged) + "\n")
            .collect();
        assert_eq!(written.text(), expected);
    }

    #[test]
    fn an_appended_line_is_written_before_its_append_returns() {
        // #230, ruled: no signal handler; the log's write is the appending
        // thread's own, so a line a command was answered for is in the file
        // when the answer goes out, and a kill can tear only the line being
        // written. Red against the tee thread this replaced, 5 runs of 5.
        let session = Session::open(Canned::new([deltas(&["Hel", "lo"])]), template());
        let written = Shared::default();
        write_through(
            &session,
            crate::drive::session::render,
            written.clone(),
            |why| panic!("{why}"),
        );
        let admitted = session.ask("one", None).expect("accepted");
        let held = written.text();
        let asked = session.events_from(admitted.seq);
        let line = crate::drive::session::render(&asked[0]);
        assert!(
            held.contains(&line),
            "the ask's line, when ask returned: {held}"
        );
    }

    #[test]
    fn a_failed_log_write_is_handed_over_once_and_nothing_follows_it() {
        struct Refusing(Arc<std::sync::Mutex<u32>>);
        impl io::Write for Refusing {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                *self
                    .0
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) += 1;
                Err(io::Error::other("full"))
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let session = Session::open(Canned::new([deltas(&["Hel", "lo"])]), template());
        let tries = Arc::new(std::sync::Mutex::new(0));
        let failures = Arc::new(std::sync::Mutex::new(Vec::new()));
        let told = Arc::clone(&failures);
        write_through(
            &session,
            crate::drive::session::render,
            Refusing(Arc::clone(&tries)),
            move |why| {
                told.lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(why.to_string());
            },
        );
        session.ask("one", None).expect("accepted");
        wait_until(&session, "the turn to settle", settled);
        assert_eq!(
            (
                *tries
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner),
                failures
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .clone()
            ),
            (1, vec!["full".to_owned()])
        );
    }

    #[test]
    fn a_failure_after_the_writers_names_what_they_emptied() {
        // The `serve` binary's message for a failure after its writers start,
        // `Server::start`'s among them, which cannot be made to fail from
        // outside the process (#264, ruled (i)).
        let mut emptied = Emptied::default();
        assert_eq!(emptied.named("why".to_owned()), "why");
        emptied.push("the previous record at r".to_owned());
        emptied.push("the previous log at l".to_owned());
        assert_eq!(
            emptied.named("the server did not start: x".to_owned()),
            "the server did not start: x; already emptied before this failure: the previous \
             record at r, the previous log at l"
        );
    }

    #[test]
    fn every_data_line_is_one_log_line_and_its_id_is_opened_and_seq() {
        let gate = Gate::new();
        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback");
        let session = Arc::new(Session::open(
            Canned::new([
                deltas(&["Hel", "lo"]),
                vec![Step::Delta("par".to_owned()), Step::Hold(gate.clone())],
                vec![Step::Fail(TransportFailure::Connect("refused".to_owned()))],
                vec![Step::Reject(503, "busy".to_owned())],
            ]),
            template(),
        ));
        let server = Server::start(
            listener,
            Arc::clone(&session),
            quick(),
            crate::drive::session::render,
        )
        .expect("the server starts");
        // Every way a turn ends that a canned transport can play (a crash
        // needs a transport that panics; `drive::session` covers it), and
        // every refusal a session in these states gives.
        session.ask("one", None).expect("accepted");
        wait_until(&session, "the first turn to settle", settled);
        let _ = session.declare_meditation(None);
        session.ask("two", None).expect("accepted");
        assert!(gate.wait_for_a_waiter());
        let _ = session.ask("while the second is in flight", None);
        assert_eq!(session.cancel(2, None), Ok(()));
        for turn in 2..=4_usize {
            if turn > 2 {
                session.ask("again", None).expect("accepted");
            }
            wait_until(&session, "the turn to settle", |log| {
                log.iter()
                    .filter(|logged| matches!(logged.event, Event::TurnSettled { .. }))
                    .count()
                    == turn
                    && settled(log)
            });
        }
        let _ = session.cancel(1, None);
        assert_eq!(session.end(None), Ok(()));
        let _ = session.ask("after the end", None);
        let log = session.events_from(0);

        let mut reader = Client::send(&server, &events_request(&server, "?from=0", ""));
        assert!(
            reader.read_until(|read| { read.matches("data: ").count() >= log.len() }),
            "{:?}",
            reader.read
        );
        let ids: Vec<&str> = reader
            .read
            .lines()
            .filter_map(|line| line.strip_prefix("id: "))
            .collect();
        let data = reader.data();
        assert_eq!(ids.len(), data.len());
        for (id, line) in ids.iter().zip(&data) {
            let read = crate::formats::log::line(line)
                .unwrap_or_else(|why| panic!("{line} is not a log line: {why}"));
            assert_eq!(*id, format!("{}-{}", session.opened(), read.seq), "{line}");
        }
        let document = data.join("\n") + "\n";
        crate::formats::log::parse(&document).expect("the stream is a log the format reads");
    }

    #[test]
    fn a_stream_opened_after_ended_past_its_last_line_closes_at_once() {
        // #315's review: a browser reconnecting after the close asks from
        // past `ended`; it is closed at once, not after a heartbeat.
        let (session, server) = serve(
            Canned::new([]),
            Config {
                heartbeat: PATIENCE * 2,
                ..quick()
            },
        );
        assert_eq!(session.end(None), Ok(()));
        let past = session.events_from(0).len();
        let mut client = Client::send(
            &server,
            &events_request(&server, &format!("?from={past}"), ""),
        );
        client.read_until(|_| false);
        assert!(client.closed, "{}", client.read);
    }

    #[test]
    fn after_ended_the_written_log_is_sealed_byte_for_byte() {
        // #291, ruled: after `ended` every command is refused and writes
        // nothing -- the log file is the same bytes before and after.
        let session = Session::open(Canned::new([deltas(&["one"])]), template());
        let written = Shared::default();
        write_through(
            &session,
            crate::drive::session::render,
            written.clone(),
            |why| panic!("{why}"),
        );
        session.ask("go", None).expect("accepted");
        wait_until(&session, "the turn to settle", settled);
        assert_eq!(session.end(None), Ok(()));
        let sealed = written.text();
        assert!(session.ask("too late", None).is_err());
        assert!(session.cancel(1, None).is_err());
        assert!(session.declare_meditation(None).is_err());
        assert!(session.end(None).is_err());
        assert_eq!(written.text(), sealed);
    }

    #[test]
    fn an_events_stream_closes_itself_once_it_has_delivered_ended() {
        // #291: a page following the log sees `ended`, then the stream ends,
        // while the server itself keeps running -- the close is the stream's
        // own, not the server's stop.
        let (session, server) = serve(Canned::new([]), quick());
        let mut client = Client::send(&server, &events_request(&server, "?from=0", ""));
        assert!(client.read_until(|read| { read.contains("Started") }));
        assert_eq!(session.end(None), Ok(()));
        client.read_until(|_| false);
        assert!(
            client.closed,
            "the stream stayed open after ended: {}",
            client.read
        );
        assert!(client.read.contains("to: Ended"), "{}", client.read);
        drop(server);
    }

    /// A page that is behind when the session ends and the server stops still
    /// gets the log to its last line, `ended` (#291).
    #[test]
    fn a_stream_that_is_behind_when_the_server_stops_still_delivers_ended() {
        let (session, server) = serve(Canned::new([deltas(&["one"])]), quick());
        // As far behind as it can be: half of its request has come by then.
        let request = events_request(&server, "?from=0", "");
        let (half, rest) = request.split_at(request.len() / 2);
        let mut reader = Client::send(&server, half);
        eventually("the reader to connect", || server.connections() == 1);
        session.ask("go", None).expect("accepted");
        wait_until(&session, "the turn to settle", settled);
        assert_eq!(session.end(None), Ok(()));
        drop(server);
        reader.stream.write_all(rest.as_bytes()).expect("the rest");
        reader.read_until(|_| false);
        assert!(reader.closed, "the stream stayed open after ended");
        assert!(reader.read.contains("to: Ended"), "{}", reader.read);
    }

    /// While a turn runs, an ask is refused `in-flight` and a steer is
    /// taken, answered with its line's seq, by which it is taken back. With
    /// no turn running a steer is an ask, and answered as one.
    #[test]
    fn a_steer_over_http_is_held_taken_back_or_an_ask() {
        let gate = Gate::new();
        let (session, server) = serve(
            Canned::new([
                vec![
                    Step::Delta("Hel".to_owned()),
                    Step::Hold(gate.clone()),
                    Step::Delta("lo".to_owned()),
                ],
                deltas(&["With pnpm."]),
            ]),
            quick(),
        );
        assert_eq!(
            status(&post(&server, r#"{"kind":"ask","text":"a"}"#, "")),
            200
        );
        assert!(gate.wait_for_a_waiter());
        let refused = post(&server, r#"{"kind":"ask","text":"b"}"#, "");
        assert_eq!(body(&refused), r#"{"refused":"in-flight"}"#);
        let held = post(&server, r#"{"kind":"steer","text":"use pnpm"}"#, "");
        assert_eq!(status(&held), 200, "{held}");
        let said: serde_json::Value = serde_json::from_str(body(&held)).expect("an object");
        assert_eq!(said["turn"], 1, "{said}");
        let back = format!(r#"{{"kind":"take-back","steer":{}}}"#, said["steer"]);
        assert_eq!(status(&post(&server, &back, "")), 200);
        let again = post(&server, &back, "");
        assert_eq!(body(&again), r#"{"refused":"nothing-held"}"#);
        gate.open();
        wait_until(&session, "the turn to settle", settled);
        let asked = post(&server, r#"{"kind":"steer","text":"use pnpm"}"#, "");
        let said: serde_json::Value = serde_json::from_str(body(&asked)).expect("an object");
        assert_eq!(said["turn"], 2, "{said}");
        assert!(said.get("steer").is_none(), "an ask: {said}");
        wait_until(&session, "turn two", |log| {
            log.iter().any(|logged| {
                matches!(&logged.event, Event::Answered { text, .. } if text == "With pnpm.")
            })
        });
    }

    /// A `change-effort` takes a level, which is not blank, or none for the
    /// server's own default (#1182).
    #[test]
    fn a_change_of_effort_reads_a_level_or_none() {
        let read = |body: &str| {
            let object = crate::formats::record::json::line(body).expect("an object");
            match Command::from_object(&object).map(|posted| posted.command) {
                Some(Command::ChangeEffort(level)) => Some(level),
                _ => None,
            }
        };
        let level = |text: &str| Some(Some(text.to_owned()));
        assert_eq!(
            read(r#"{"kind":"change-effort","effort":"low"}"#),
            level("low")
        );
        assert_eq!(
            read(r#"{"kind":"change-effort","effort":" xhigh "}"#),
            level("xhigh")
        );
        assert_eq!(read(r#"{"kind":"change-effort"}"#), Some(None));
        for refused in [
            r#"{"kind":"change-effort","effort":" "}"#,
            r#"{"kind":"change-effort","effort":3}"#,
            r#"{"kind":"change-effort","effort":"low","model":"m"}"#,
        ] {
            assert_eq!(read(refused), None, "{refused}");
        }
    }

    /// An `undo` names a turn, and what the operator wants of the files, and nothing
    /// else (#1180). It is answered with its line, or with why it is refused.
    #[test]
    fn an_undo_names_its_turn_and_is_answered_with_its_line() {
        let (session, server) = serve(Canned::new([deltas(&["Yes."])]), quick());
        for bad in [
            r#"{"kind":"undo"}"#,
            r#"{"kind":"undo","turn":"1"}"#,
            r#"{"kind":"undo","turn":-1}"#,
            r#"{"kind":"undo","turn":1,"files":"some"}"#,
            r#"{"kind":"undo","turn":1,"files":true}"#,
        ] {
            assert_eq!(status(&post(&server, bad, "")), 400, "{bad}");
        }
        let stray = post(&server, r#"{"kind":"undo","turn":1,"idle_gap":{}}"#, "");
        assert_eq!(body(&stray), r#"{"stray_keys":["idle_gap"]}"#);
        for (files, wants) in [
            ("", None),
            (r#","files":"back""#, Some(Wants::Back)),
            (r#","files":"leave""#, Some(Wants::Leave)),
        ] {
            let object = json::line(&format!(r#"{{"kind":"undo","turn":1{files}}}"#));
            let posted = Command::from_object(&object.expect("an object"));
            let command = posted.map(|posted| posted.command);
            let Some(Command::Undo(1, said)) = command else {
                panic!("no undo of turn 1: {files}");
            };
            assert_eq!(said, wants);
        }
        let undo = r#"{"kind":"undo","turn":1}"#;
        let refused = post(&server, undo, "");
        assert_eq!(status(&refused), 409, "{refused}");
        assert_eq!(body(&refused), r#"{"refused":"nothing-to-undo"}"#);
        assert_eq!(
            status(&post(&server, r#"{"kind":"ask","text":"a"}"#, "")),
            200
        );
        wait_until(&session, "the turn to settle", settled);
        let undone = post(&server, undo, "");
        assert_eq!(status(&undone), 200, "{undone}");
        let last = session.events_from(0).last().map(|logged| logged.seq);
        let said: serde_json::Value = serde_json::from_str(body(&undone)).expect("an object");
        assert_eq!(said, serde_json::json!({"undone": last}));
    }

    /// What an undo asks first stands beside its tag: the files that the operator may
    /// have saved, or that no file can go back and why, for all of them or for each.
    #[test]
    fn what_stands_in_the_way_of_an_undo_is_said_beside_its_tag() {
        use crate::formats::log;
        let said = |way| {
            let mut body = String::new();
            json::render(&Value::Object(stands_in_the_way(way)), &mut body);
            serde_json::from_str::<serde_json::Value>(&body).expect("an object")
        };
        let files = || vec!["a".to_owned(), "b".to_owned()];
        assert_eq!(
            said(InTheWay::ByCommand(files(), Some(3))),
            serde_json::json!({"by_command": ["a", "b"], "more": 3})
        );
        let left = |path, why| log::LeftFile { path, why };
        let no_file = |all_stay: Option<&str>, own| {
            InTheWay::NoFile(Box::new(log::UndoneFiles {
                all_stay: all_stay.map(str::to_owned),
                left: files().into_iter().map(|path| left(path, own)).collect(),
                ..log::UndoneFiles::default()
            }))
        };
        assert_eq!(
            said(no_file(Some("It is late."), None)),
            serde_json::json!({"all_stay": "It is late.", "left": [{"path": "a"}, {"path": "b"}]})
        );
        let ignored = |path| serde_json::json!({"path": path, "why": "ignored"});
        assert_eq!(
            said(no_file(None, Some(log::FileStays::Ignored))),
            serde_json::json!({"left": [ignored("a"), ignored("b")]})
        );
        assert_eq!(
            said(InTheWay::NotRebuilt("it is lost".to_owned())),
            serde_json::json!({"why": "it is lost"})
        );
    }

    /// A session that is not on the operator's own server keeps the effort that
    /// it started with, and says so in a sentence (#1182).
    #[test]
    fn a_session_on_any_other_server_keeps_its_effort_and_says_so() {
        let (session, server) = serve(Canned::new([]), quick());
        let refused = post(&server, r#"{"kind":"change-effort","effort":"low"}"#, "");
        assert_eq!(status(&refused), 409, "{refused}");
        let said: serde_json::Value = serde_json::from_str(body(&refused)).expect("an object");
        assert_eq!(said["refused"], "effort-fixed", "{said}");
        let why = said["why"].as_str().expect("a sentence");
        assert!(
            why.starts_with("This session keeps the effort that it started with. "),
            "{why}"
        );
        assert!(matches!(
            session.events_from(0).last().map(|logged| &logged.event),
            Some(Event::Refused {
                command: CommandKind::ChangeEffort,
                because: Refusal::EffortFixed,
                ..
            })
        ));
    }

    /// A session that is not on the operator's own server has no list of
    /// models, and a change of model is refused in a sentence and logged
    /// (#1182).
    #[test]
    fn a_session_on_any_other_server_keeps_its_model_and_says_so() {
        let (session, server) = serve(Canned::new([]), quick());
        assert_eq!(get_json(&server, "/models").0, 404);
        let refused = post(
            &server,
            r#"{"kind":"change-model","model":"another-model"}"#,
            "",
        );
        assert_eq!(status(&refused), 409, "{refused}");
        let said: serde_json::Value = serde_json::from_str(body(&refused)).expect("an object");
        assert_eq!(said["refused"], "model-fixed", "{said}");
        let why = said["why"].as_str().expect("a sentence");
        assert!(
            why.starts_with("This session keeps the model that it started with. "),
            "{why}"
        );
        assert!(matches!(
            session.events_from(0).last().map(|logged| &logged.event),
            Some(Event::Refused {
                command: CommandKind::ChangeModel,
                because: Refusal::ModelFixed,
                ..
            })
        ));
    }

    /// A session on a server that nobody registered answers with what that
    /// server lists, and changes to a model of the list. A name that is not in
    /// it is refused in a sentence that repeats the name. A list that fails
    /// leaves the last one standing, and the window that it gave. This session
    /// keeps no working memory to rebuild its context from, so a model that has
    /// no room for the conversation is refused too.
    #[test]
    fn a_session_on_an_own_server_lists_its_models_and_changes_to_one() {
        use crate::client::stub::{Act, Stub};
        let listed = || {
            Act::Answer(
                r#"{"data":[{"id":"a-model"},{"id":"small-model","max_model_len":16384},{"id":"tiny-model","max_model_len":1}]}"#
                    .to_owned(),
            )
        };
        let stub = Stub::serving(vec![
            listed(),
            listed(),
            listed(),
            Act::Status(503, "busy".to_owned()),
            Act::Hangup,
            Act::Hangup,
        ])
        .expect("loopback");
        let endpoint = crate::client::transport::Endpoint::parse(&stub.url()).expect("an endpoint");
        let transport = crate::client::stream::HttpStream::new(endpoint);
        let own = super::super::own_server::Own::new(transport, None, None);
        let config = Config {
            own_server: Some(own),
            ..quick()
        };
        let (session, server) = serve(Canned::new([]), config);
        assert_eq!(
            get_json(&server, "/models"),
            (
                200,
                serde_json::json!({"ok": true, "models": [
                    {"id": "a-model", "context": null, "session": 128_000},
                    {"id": "small-model", "context": 16384, "session": 16384},
                    {"id": "tiny-model", "context": 1, "session": 1},
                ]})
            )
        );
        let change = |model: &str| {
            let command = format!(r#"{{"kind":"change-model","model":"{model}"}}"#);
            let reply = post(&server, &command, "");
            (status(&reply), body(&reply).to_owned())
        };
        assert_eq!(change("small-model"), (200, "{}".to_owned()));
        assert_eq!(
            change("no-model"),
            (
                409,
                r#"{"refused":"no-such-model","why":"The server lists no model named no-model, so the model was not changed."}"#
                    .to_owned()
            )
        );
        assert_eq!(change("a-model"), (200, "{}".to_owned()));
        assert_eq!(change("small-model"), (200, "{}".to_owned()));
        assert_eq!(
            change("tiny-model"),
            (
                409,
                r#"{"refused":"too-long","why":"The conversation is longer than tiny-model can take, and this session does not rebuild it for another model. Refill the context first, or take a model with a larger window."}"#
                    .to_owned()
            )
        );
        let changed: Vec<(String, u64, &str)> = session
            .events_from(0)
            .into_iter()
            .filter_map(|logged| match logged.event {
                Event::ModelChanged {
                    to,
                    window,
                    window_by,
                    ..
                } => Some((to, window, window_by)),
                _ => None,
            })
            .collect();
        assert_eq!(
            changed,
            [
                ("small-model".to_owned(), 16_384, "reported"),
                // Nothing was read in the window of the one before it.
                ("a-model".to_owned(), 128_000, "kept"),
                ("small-model".to_owned(), 16_384, "reported"),
            ]
        );
    }

    #[test]
    fn a_refused_command_is_409_with_its_tag_and_is_in_the_log() {
        let gate = Gate::new();
        let (session, server) = serve(
            Canned::new([vec![
                Step::Delta("Hel".to_owned()),
                Step::Hold(gate.clone()),
            ]]),
            quick(),
        );
        assert_eq!(
            status(&post(&server, r#"{"kind":"ask","text":"a"}"#, "")),
            200
        );
        assert!(gate.wait_for_a_waiter());
        let again = post(&server, r#"{"kind":"ask","text":"b"}"#, "");
        assert_eq!(status(&again), 409, "{again}");
        assert_eq!(body(&again), r#"{"refused":"in-flight"}"#);
        let meditation = post(&server, r#"{"kind":"declare-meditation"}"#, "");
        assert_eq!(status(&meditation), 409, "{meditation}");
        assert_eq!(body(&meditation), r#"{"refused":"in-flight"}"#);

        gate.open();
        wait_until(&session, "the turn to settle", settled);
        assert_eq!(status(&post(&server, r#"{"kind":"end"}"#, "")), 200);
        let late = post(&server, r#"{"kind":"ask","text":"c"}"#, "");
        assert_eq!(status(&late), 409, "{late}");
        assert_eq!(body(&late), r#"{"refused":"ended"}"#);

        let refusals = session
            .events_from(0)
            .iter()
            .filter(|logged| matches!(logged.event, Event::Refused { .. }))
            .count();
        // The two before `end` are logged; the one after is answered and not
        // logged, so `ended` stays the log's last line (#291).
        assert_eq!(
            refusals, 2,
            "a refusal answered over HTTP before the end is not in the log"
        );
    }

    #[test]
    fn a_cancel_over_http_reaches_a_call_blocked_mid_answer() {
        // Held, and never opened by this test: only the cancel can wake it.
        let gate = Gate::new();
        let (session, server) = serve(
            Canned::new([vec![
                Step::Delta("Hel".to_owned()),
                Step::Hold(gate.clone()),
            ]]),
            quick(),
        );
        assert_eq!(
            status(&post(&server, r#"{"kind":"ask","text":"a"}"#, "")),
            200
        );
        assert!(gate.wait_for_a_waiter());
        let reply = post(&server, r#"{"kind":"cancel","turn":1}"#, "");
        assert_eq!(status(&reply), 200, "{reply}");
        let log = wait_until(&session, "the stopped turn to settle", settled);
        assert!(
            log.iter()
                .any(|logged| matches!(logged.event, Event::Cancelled { .. })),
            "{log:#?}"
        );
    }

    #[test]
    fn a_reader_that_leaves_is_let_go() {
        let (_session, server) = serve(Canned::new([]), quick());
        let mut reader = Client::send(&server, &events_request(&server, "", ""));
        assert!(reader.read_until(|read| read.contains("Started")));
        assert_eq!(server.connections(), 1);
        drop(reader);
        // Only a write shows that a reader left, and with nothing to send the
        // only write is the heartbeat.
        eventually("the stream's thread to let the reader go", || {
            server.connections() == 0
        });
    }

    #[test]
    fn a_comment_follows_the_last_line_at_once_and_the_next_ones_at_growing_waits() {
        // What a client's network stack holds back comes out with one of them,
        // however long the history was that they follow.
        let config = Config {
            heartbeat: PATIENCE * 2,
            ..quick()
        };
        let (_session, server) = serve(Canned::new([]), config);
        let began = Instant::now();
        let mut reader = Client::send(&server, &events_request(&server, "", ""));
        assert!(
            reader.read_until(|read| read.contains("Started") && read.ends_with("\n\n:\n\n")),
            "{}",
            reader.read
        );
        // The next three come 50, 150 and 350 ms after it. With one wait for
        // all, the last of them would come after 150.
        assert!(
            reader.read_until(|read| read.matches("\n:\n").count() >= 4),
            "{}",
            reader.read
        );
        assert!(
            began.elapsed() >= Duration::from_millis(350),
            "{:?}",
            began.elapsed()
        );
    }

    #[test]
    fn a_reader_that_reads_nothing_does_not_keep_another_clients_ask_from_being_answered() {
        let config = Config {
            read_timeout: PATIENCE * 2,
            ..quick()
        };
        let (_session, server) = serve(Canned::new([deltas(&["x"])]), config);
        // Connected, and silent: its thread waits for a request that does not
        // come.
        let _silent = TcpStream::connect(server.addr()).expect("connects");
        let json = r#"{"kind":"ask","text":"hi"}"#;
        let mut other = Client::send(
            &server,
            &format!(
                "POST /commands HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\n\
                 Content-Length: {}\r\n\r\n{json}",
                host(&server),
                json.len()
            ),
        );
        assert!(
            other.read_until(|read| read.contains("\r\n\r\n")),
            "one silent connection kept another from being answered"
        );
        assert_eq!(status(&other.read), 200, "{}", other.read);
    }

    #[test]
    fn a_reader_that_stops_reading_is_let_go_within_the_write_timeout() {
        let config = Config {
            write_timeout: Duration::from_millis(200),
            ..quick()
        };
        // Long lines fill the socket. They are not rendered from long events,
        // which would take longer than the rest of this.
        let pieces: Vec<Step> = (0..200).map(|_| Step::Delta("x".to_owned())).collect();
        let (session, server) =
            serve_rendered(Canned::new([pieces]), config, |_| "x".repeat(64 * 1024));
        // Asks for the stream, then never reads a byte of it.
        let _stalled = Client::send(&server, &events_request(&server, "", ""));
        eventually("the reader to connect", || server.connections() == 1);
        session.ask("fill the socket", None).expect("accepted");
        wait_until(&session, "the turn to settle", settled);
        eventually(
            "the stream's thread to give up on a reader that stopped",
            || server.connections() == 0,
        );
    }

    #[test]
    fn a_client_that_sends_half_a_request_is_let_go_within_the_read_timeout() {
        let config = Config {
            read_timeout: Duration::from_millis(200),
            ..quick()
        };
        let (_session, server) = serve(Canned::new([]), config);
        let mut half = Client::send(&server, "GET /ev");
        half.read_until(|_| false);
        assert!(half.closed, "the server kept waiting on half a request");
        eventually("the connection to be let go", || server.connections() == 0);
    }

    #[test]
    fn a_client_that_trickles_a_request_is_let_go_at_one_deadline_for_the_whole_of_it() {
        let config = Config {
            read_timeout: Duration::from_millis(300),
            ..quick()
        };
        let (_session, server) = serve(Canned::new([]), config);
        let mut stream = TcpStream::connect(server.addr()).expect("connects");
        let (gone, let_go) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            // A head that never ends, a byte every 50 ms: each read is quick,
            // and the request as a whole never arrives.
            let give_up = Instant::now() + PATIENCE;
            let mut head = b"GET /events HTTP/1.1\r\nX: "
                .iter()
                .chain(std::iter::repeat(&b'a'));
            while Instant::now() < give_up {
                let byte = *head.next().expect("endless");
                if stream.write_all(&[byte]).is_err() {
                    let _ = gone.send(());
                    return;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        assert!(
            let_go.recv_timeout(PATIENCE).is_ok(),
            "a client trickling bytes was never let go"
        );
    }

    #[test]
    fn a_head_past_its_cap_is_413() {
        let config = Config {
            max_head: 1024,
            ..quick()
        };
        let (_session, server) = serve(Canned::new([]), config);
        let head = format!(
            "GET /events HTTP/1.1\r\nHost: {}\r\nX: {}",
            host(&server),
            "a".repeat(2048)
        );
        let mut client = Client::send(&server, &head);
        assert!(
            client.read_until(|read| read.contains("\r\n\r\n")),
            "no answer to a head past the cap: {:?}",
            client.read
        );
        assert_eq!(status(&client.read), 413, "{}", client.read);
    }

    #[test]
    fn a_body_trickled_in_is_held_to_the_same_deadline_as_its_head() {
        let config = Config {
            read_timeout: Duration::from_millis(300),
            ..quick()
        };
        let (session, server) = serve(Canned::new([]), config);
        let mut stream = TcpStream::connect(server.addr()).expect("connects");
        let head = format!(
            "POST /commands HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\n\
             Content-Length: 1000\r\n\r\n",
            host(&server)
        );
        stream
            .write_all(head.as_bytes())
            .expect("the head is written");
        let (gone, let_go) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            // The head arrived whole; the body comes a byte every 50 ms.
            let give_up = Instant::now() + PATIENCE;
            while Instant::now() < give_up {
                if stream.write_all(b" ").is_err() {
                    let _ = gone.send(());
                    return;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        assert!(
            let_go.recv_timeout(PATIENCE).is_ok(),
            "a client trickling a body was never let go"
        );
        assert_eq!(asked(&session), 0);
    }

    #[test]
    fn a_whole_head_past_its_cap_is_413_even_when_it_arrives_in_one_read() {
        let config = Config {
            max_head: 1024,
            ..quick()
        };
        let (_session, server) = serve(Canned::new([]), config);
        // Terminated, and under one read's size, so the head is found before
        // the running cap is ever consulted: only the check on the head
        // itself can refuse it.
        let head = format!(
            "GET /events HTTP/1.1\r\nHost: {}\r\nX: {}\r\n\r\n",
            host(&server),
            "a".repeat(2048)
        );
        let reply = Client::send(&server, &head).reply();
        assert_eq!(status(&reply), 413, "{reply}");
    }

    #[test]
    fn a_server_bound_on_ipv6_loopback_answers_the_host_a_browser_sends_it() {
        let listener = TcpListener::bind("[::1]:0").expect("IPv6 loopback");
        let session = Arc::new(Session::open(Canned::new([]), template()));
        let server = Server::start(listener, Arc::clone(&session), quick(), render)
            .expect("the server starts");
        let request = format!(
            "GET /events HTTP/1.1\r\nHost: [::1]:{}\r\n\r\n",
            server.addr().port()
        );
        let mut reader = Client::send(&server, &request);
        assert!(
            reader.read_until(|read| read.contains("Started")),
            "{:?}",
            reader.read
        );
        assert_eq!(status(&reader.read), 200);
    }

    #[test]
    fn a_request_past_its_cap_is_413_before_it_is_read_whole() {
        let config = Config {
            max_body: 1024,
            read_timeout: PATIENCE * 2,
            ..quick()
        };
        let (session, server) = serve(Canned::new([]), config);
        // The head announces more than the cap and no body follows: a server
        // that read before it checked would wait for it.
        let mut client = Client::send(
            &server,
            &format!(
                "POST /commands HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\n\
                 Content-Length: 2048\r\n\r\n",
                host(&server)
            ),
        );
        assert!(
            client.read_until(|read| read.contains("\r\n\r\n")),
            "no answer before the body arrived"
        );
        assert_eq!(status(&client.read), 413, "{}", client.read);
        assert_eq!(asked(&session), 0);
    }

    #[test]
    fn a_connection_past_the_cap_is_503() {
        let config = Config {
            max_connections: 2,
            ..quick()
        };
        let (_session, server) = serve(Canned::new([]), config);
        let _first = Client::send(&server, &events_request(&server, "", ""));
        let _second = Client::send(&server, &events_request(&server, "", ""));
        eventually("two readers to connect", || server.connections() == 2);
        let third = Client::send(&server, &events_request(&server, "", "")).reply();
        assert_eq!(status(&third), 503, "{third}");
    }

    #[test]
    fn a_command_carrying_its_idle_gap_logs_it_and_a_bad_one_is_400() {
        let (session, server) = serve(Canned::new([deltas(&["one"]), deltas(&["two"])]), quick());
        assert_eq!(
            status(&post(&server, r#"{"kind":"ask","text":"a"}"#, "")),
            200
        );
        let log = wait_until(&session, "the turn to settle", settled);
        let settling = log
            .iter()
            .find(|logged| matches!(logged.event, Event::TurnSettled { .. }))
            .map(|logged| logged.seq)
            .expect("the turn settled");
        let before = log.len();
        let gap = |extra: &str| {
            format!(
                r#"{{"kind":"ask","text":"b","idle_gap":{{"opened_by":{settling},"notice":1,"read":2,"compose":3,"away":0,"blocked":0,"ended_by":"ask"{extra}}}}}"#
            )
        };
        // Content in the gap, a duration that is not a count, a word that is
        // not one of `ended_by`'s, a gap that cites something else: each is
        // not the v0 shape (or not a gap the session can log), and nothing
        // is logged for it.
        for bad in [
            gap(r#","text":"what I was about to type""#),
            gap("").replace(r#""read":2"#, r#""read":-2"#),
            gap("").replace(r#""ended_by":"ask""#, r#""ended_by":"timeout""#),
            gap("").replace(&format!(r#""opened_by":{settling}"#), r#""opened_by":1"#),
        ] {
            let reply = post(&server, &bad, "");
            assert_eq!(status(&reply), 400, "{bad}: {reply}");
            assert_eq!(session.events_from(0).len(), before, "{bad} left a line");
        }

        let reply = post(&server, &gap(""), "");
        assert_eq!(status(&reply), 200, "{reply}");
        let log = session.events_from(0);
        assert!(
            matches!(log[before].event, Event::IdleGap(IdleGap { opened_by, .. }) if opened_by == settling),
            "the gap is not the line before the ask: {log:#?}"
        );
        assert!(matches!(
            log[before + 1].event,
            Event::Asked { turn: 2, .. }
        ));
    }

    /// A command carrying a key its kind does not take is `400`, and the
    /// reply names each such key, so a driver sees what to drop: a `note`
    /// on a cancel or a declared meditation, which take none.
    #[test]
    fn a_command_with_a_key_its_kind_does_not_take_is_400_naming_the_key() {
        let (session, server) = serve(Canned::new([]), quick());
        for (json, stray) in [
            (
                r#"{"kind":"cancel","note":"why"}"#,
                r#"{"stray_keys":["note"]}"#,
            ),
            (
                r#"{"kind":"declare-meditation","note":"why"}"#,
                r#"{"stray_keys":["note"]}"#,
            ),
            (
                r#"{"kind":"ask","text":"x","also":1,"zed":2}"#,
                r#"{"stray_keys":["also","zed"]}"#,
            ),
        ] {
            let reply = post(&server, json, "");
            assert_eq!(status(&reply), 400, "{json}: {reply}");
            assert_eq!(body(&reply), stray, "{json}");
        }
        assert_eq!(session.events_from(0).len(), 1, "nothing was logged");
    }

    #[test]
    fn a_malformed_command_is_400_and_not_logged() {
        let (session, server) = serve(Canned::new([]), quick());
        for json in [
            r#"{"kind":"ask"}"#,
            r#"{"kind":"ask","text":"x","also":1}"#,
            r#"{"kind":"launch"}"#,
            r#"{"kind":"cancel","turn":"one"}"#,
            // A turn that was never admitted: not a stop the session can
            // refuse, so it is not a command.
            r#"{"kind":"cancel","turn":5}"#,
            "not json",
        ] {
            let reply = post(&server, json, "");
            assert_eq!(status(&reply), 400, "{json}: {reply}");
        }
        let log = session.events_from(0);
        assert_eq!(log.len(), 1, "a malformed command was logged: {log:#?}");
    }

    /// Point 8 over HTTP: the loop's prompt is an `event: waiting` on
    /// `/events`, not a log line; `POST /approve` answers it, and a refused
    /// answer is `409` with its tag.
    #[test]
    #[allow(clippy::too_many_lines)]
    fn a_waiting_prompt_is_shown_on_events_and_answered_by_post_approve() {
        use crate::drive::session::tests::{bash, lines, looping, tools};
        use crate::drive::tool_loop::Decider;
        use crate::drive::tool_loop::tests::scratch;
        use crate::isolation::Confinement;
        let tree = scratch("serve-approve");
        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback");
        let session = Arc::new(Session::open_looping(
            Canned::new([vec![bash("call-1", "touch a")], deltas(&["ok"])]),
            looping(),
            None,
            tools(Confinement::Unconfined, &tree, &[], None, Decider::Operator),
        ));
        let server = Server::start(listener, Arc::clone(&session), quick(), render)
            .expect("the server starts");
        let approve = |json: &str| {
            Client::send(
                &server,
                &format!(
                    "POST /approve HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\n\
                     Content-Length: {}\r\n\r\n{json}",
                    host(&server),
                    json.len()
                ),
            )
            .reply()
        };
        assert_eq!(
            body(&approve(r#"{"call":"call-1","scope":"once"}"#)),
            r#"{"refused":"nothing-waiting"}"#
        );
        let mut reader = Client::send(&server, &events_request(&server, "", ""));
        assert_eq!(
            status(&post(&server, r#"{"kind":"ask","text":"go"}"#, "")),
            200
        );
        assert!(
            reader.read_until(|read| read.contains("event: waiting")),
            "no prompt was shown: {}",
            reader.read
        );
        let shown = reader
            .read
            .split("event: waiting\ndata: ")
            .nth(1)
            .and_then(|rest| rest.split('\n').next())
            .expect("the prompt's data line");
        // The wire shape #400's surface reads (`exercise/src/drive/http.ts`,
        // `#waiting`; ruled at #389 5982826097 point 2, with `shape` added so
        // the surface shows what a standing approval covers): exactly these
        // keys.
        let prompt: serde_json::Value = serde_json::from_str(shown).expect("JSON");
        assert_eq!(
            prompt,
            serde_json::json!({
                "request": prompt["request"].as_u64().expect("a request number"),
                "id": "call-1",
                "command": "touch a",
                "cwd": "~/git/a-worktree",
                "reason": "not_approved",
                "segments": [{
                    "text": "touch a",
                    "shape": "touch",
                    "program": "touch",
                    "verdict": "prompt",
                    "why": "not_approved",
                }],
            })
        );
        let logged = session.events_from(0).len();
        assert_eq!(
            reader.data().len(),
            logged + 1,
            "every log line, and the prompt beside them"
        );

        assert_eq!(
            status(&approve(r#"{"call":"call-1","scope":"always"}"#)),
            400
        );
        assert_eq!(status(&approve(r#"{"call":"call-1"}"#)), 400);
        let other = approve(r#"{"call":"call-2","scope":"once"}"#);
        assert_eq!(
            (status(&other), body(&other)),
            (409, r#"{"refused":"stale"}"#)
        );
        let taken = approve(r#"{"call":"call-1","scope":"once"}"#);
        assert_eq!((status(&taken), body(&taken)), (204, ""), "{taken}");
        // `answered {request, id}` once decided, before the call's line.
        assert!(
            reader.read_until(
                |read| read.contains("\"kind\":\"tool_call\"") || read.contains("ToolCalled")
            ),
            "{}",
            reader.read
        );
        let answered = reader
            .read
            .split("event: answered\ndata: ")
            .nth(1)
            .and_then(|rest| rest.split('\n').next())
            .expect("the answered event");
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(answered).expect("JSON"),
            serde_json::json!({"request": prompt["request"], "id": "call-1"})
        );
        let (before, after) = reader.read.split_once("event: answered").expect("answered");
        assert!(!before.contains("ToolCalled") && after.contains("ToolCalled"));
        let log = wait_until(&session, "the turn to settle", settled);
        let [line] = lines(&log).try_into().expect("one line");
        assert_eq!(
            line.approval.map(|a| a.scope),
            Some(crate::formats::log::ApprovalScope::Once)
        );
        assert!(tree.join("a").exists());
        let _ = std::fs::remove_dir_all(&tree);
    }

    // -----------------------------------------------------------------------
    // `GET /state` and `GET /wait` (#756)
    // -----------------------------------------------------------------------

    /// `GET <path>` on `server`, answered as JSON: the status and the body.
    fn get_json(server: &Server, path: &str) -> (u16, serde_json::Value) {
        let reply = Client::send(
            server,
            &format!("GET {path} HTTP/1.1\r\nHost: {}\r\n\r\n", host(server)),
        )
        .reply();
        let parsed = serde_json::from_str(body(&reply)).unwrap_or(serde_json::Value::Null);
        (status(&reply), parsed)
    }

    /// A session interviewing under `scoping` whose meditations `shape_it`
    /// configures, served with the log's own renderer, answering `acts`.
    fn serve_interviewing(
        acts: Vec<Vec<Step>>,
        shape_it: impl FnOnce(&mut crate::meditation::policy::Served),
    ) -> (Arc<Session<Canned>>, Server) {
        use crate::drive::session::tests::interviewing;
        let mut interview = interviewing(&[crate::formats::log::Warrant::Scoping]);
        shape_it(&mut interview.meditations);
        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback");
        let session = Arc::new(Session::open_with(
            Canned::new(acts),
            template(),
            None,
            None,
            None,
            Some(interview),
        ));
        let server = Server::start(
            listener,
            Arc::clone(&session),
            quick(),
            crate::drive::session::render,
        )
        .expect("the server starts");
        (session, server)
    }

    /// #1038: `GET /line/<seq>` answers one logged line whole; a seq the
    /// log has not reached is `404`, and one that is no number `400`.
    #[test]
    fn a_line_is_read_whole_by_its_seq() {
        let (session, server) = serve_interviewing(vec![deltas(&["The port is 5182."])], |_| {});
        session.ask("which port?", None).expect("accepted");
        wait_until(&session, "the turn", settled);
        let (code, line) = get_json(&server, "/line/0");
        assert_eq!(code, 200);
        assert_eq!(line["kind"], "session.start", "{line}");
        assert_eq!(line["seq"], 0);
        let answered = session
            .events_from(0)
            .iter()
            .find(|logged| matches!(logged.event, Event::Answered { .. }))
            .map(|logged| logged.seq)
            .expect("an answer");
        let (code, line) = get_json(&server, &format!("/line/{answered}"));
        assert_eq!(code, 200);
        assert_eq!(line["text"], "The port is 5182.", "{line}");
        assert_eq!(get_json(&server, "/line/999999").0, 404);
        assert_eq!(get_json(&server, "/line/x").0, 400);
    }

    /// #1038: `GET /refill-preview` answers the render the next refill
    /// would carry, its tokens and the entries in it, before the operator
    /// rules on a meditation; a session with no working memory has none.
    #[test]
    fn a_refill_preview_shows_what_the_next_refill_would_carry() {
        let (session, server) = serve_interviewing(vec![deltas(&["The port is 5182."])], |_| {});
        session.ask("which port?", None).expect("accepted");
        let log = wait_until(&session, "the turn", settled);
        let answered = log
            .iter()
            .find(|logged| matches!(logged.event, Event::Answered { .. }))
            .map(|logged| logged.seq)
            .expect("an answer");
        let entry = session.keep(answered, "port is 5182", None).expect("kept");
        let (code, preview) = get_json(&server, "/refill-preview");
        assert_eq!(code, 200, "{preview}");
        assert!(
            preview["render"]
                .as_str()
                .is_some_and(|render| render.contains("port is 5182")),
            "{preview}"
        );
        assert!(
            preview["tokens"].as_u64().is_some_and(|tokens| tokens > 0),
            "{preview}"
        );
        assert_eq!(preview["entries"], serde_json::json!([entry]));
        let (_bare, plain) = serve(Canned::new([]), quick());
        assert_eq!(get_json(&plain, "/refill-preview").0, 404);
    }

    /// A pin over HTTP answers its entry's id, as a keep does; one the
    /// operator pinned already is refused `restates`, naming the entry that
    /// holds it, and one with no words `empty`.
    #[test]
    fn a_pin_over_http_answers_its_entry() {
        let (session, server) = serve_interviewing(vec![deltas(&["Noted."])], |_| {});
        let pinned = post(&server, r#"{"kind":"pin","text":"use pnpm"}"#, "");
        assert!(pinned.starts_with("HTTP/1.1 200"), "{pinned}");
        let (_, memory) = get_json(&server, "/memory");
        let entry = memory["entries"][0]["id"].as_str().expect("an id");
        assert!(
            pinned.ends_with(&format!(r#"{{"entry":"{entry}"}}"#)),
            "{pinned}"
        );
        assert_eq!(memory["entries"][0]["pinned"], true, "{memory}");
        let again = post(&server, r#"{"kind":"pin","text":"use pnpm"}"#, "");
        assert!(again.starts_with("HTTP/1.1 409"), "{again}");
        assert!(
            again.contains(r#""refused":"restates""#) && again.contains(entry),
            "{again}"
        );
        let empty = post(&server, r#"{"kind":"pin","text":" "}"#, "");
        assert!(empty.contains(r#""refused":"empty""#), "{empty}");
        drop(session);
    }

    /// #1086: `/refill-preview` is the next refill's render, byte for byte:
    /// the meditation logs the same render, and the trunk's request carries
    /// it, then the asks the preview names (N3) -- frame 2, with no legend line (the maintainer's ruling,
    /// 2026-11-09).
    #[test]
    fn the_refill_preview_is_the_next_refills_render_byte_for_byte() {
        let (session, server) = serve_interviewing(vec![deltas(&["The port is 5182."])], |_| {});
        session.ask("which port?", None).expect("accepted");
        let log = wait_until(&session, "the turn", settled);
        let answered = log
            .iter()
            .find(|logged| matches!(logged.event, Event::Answered { .. }))
            .map(|logged| logged.seq)
            .expect("an answer");
        session.keep(answered, "port is 5182", None).expect("kept");
        let (code, preview) = get_json(&server, "/refill-preview");
        assert_eq!(code, 200, "{preview}");
        let previewed = preview["render"].as_str().expect("a render").to_owned();
        assert!(previewed.contains("frame_version: 2\n"), "{previewed}");
        assert!(
            !previewed.contains("A line with no source"),
            "no legend line (the maintainer's ruling, 2026-11-09): {previewed}"
        );
        session.declare_meditation(None).expect("a meditation");
        let rendered = session
            .events_from(0)
            .iter()
            .rev()
            .find_map(|logged| match &logged.event {
                Event::Meditated { render, .. } => Some(render.clone()),
                _ => None,
            })
            .expect("the meditation's render");
        assert_eq!(rendered, previewed);
        // The operator's asks it compacts away ride after the render (N3), as
        // the preview names them.
        let asks = preview["asks"].as_str().expect("the asks").to_owned();
        assert!(asks.contains("which port?"), "{asks}");
        assert_eq!(
            session.trunk().last(),
            Some(&crate::meditation::render::refill_message(&format!(
                "{previewed}{asks}"
            )))
        );
    }

    /// The audit of 2026-11-11 (`refill-preview-not-the-refill-with-tools`):
    /// with tools on, the preview is the refill -- its render ends with the
    /// working-directory line, its `outputs` are the section a refill under
    /// `reference` carries, and its `refill` is the message the model is sent.
    #[test]
    fn with_tools_on_the_refill_preview_is_the_refill() {
        use crate::drive::session::tests::{bash, interviewing, looping, tools};
        use crate::drive::tool_loop::Decider;
        use crate::drive::tool_loop::tests::scratch;
        use crate::isolation::Confinement;
        let tree = scratch("serve-preview-with-tools");
        std::fs::write(tree.join("notes.md"), "port 5182 is free\n").expect("a note");
        let mut interview = interviewing(&[]);
        interview.meditations.outputs = crate::formats::log::MeditationToolOutputs::Reference;
        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback");
        let session = Arc::new(Session::open_with(
            Canned::new([
                vec![bash("call-1", "cat notes.md")],
                deltas(&["The port is 5182."]),
            ]),
            looping(),
            None,
            Some(tools(
                Confinement::Unconfined,
                &tree,
                &["cat"],
                None,
                Decider::Decline,
            )),
            None,
            Some(interview),
        ));
        let server = Server::start(listener, Arc::clone(&session), quick(), render)
            .expect("the server starts");
        session.ask("which port?", None).expect("accepted");
        let log = wait_until(&session, "the turn", settled);
        let answered = log
            .iter()
            .find(|logged| matches!(logged.event, Event::Answered { .. }))
            .map(|logged| logged.seq)
            .expect("an answer");
        session.keep(answered, "port is 5182", None).expect("kept");
        // A file changed since the session opened (N5): counted from the
        // worktree, whoever wrote it.
        std::fs::write(tree.join("report.txt"), "done\n").expect("a report");
        let (code, preview) = get_json(&server, "/refill-preview");
        assert_eq!(code, 200, "{preview}");
        let previewed = preview["render"].as_str().expect("a render");
        assert!(
            previewed.ends_with(
                "\n\nYou changed these files since the session started: report.txt (new).\n\nYou are in ~/git/a-worktree."
            ),
            "the changed-files line, then the working directory: {previewed}"
        );
        session.declare_meditation(None).expect("a meditation");
        let (render, outputs) = wait_until(&session, "the meditation", |log| {
            log.iter()
                .any(|logged| matches!(logged.event, Event::Meditated { .. }))
        })
        .iter()
        .find_map(|logged| match &logged.event {
            Event::Meditated {
                render, outputs, ..
            } => Some((render.clone(), outputs.clone())),
            _ => None,
        })
        .expect("the meditation");
        let (outputs, _) = outputs.expect("a refill under `reference` carries the call's output");
        assert_eq!(
            preview["render"].as_str(),
            Some(render.as_str()),
            "{preview}"
        );
        assert_eq!(
            preview["outputs"].as_str(),
            Some(outputs.as_str()),
            "{preview}"
        );
        assert_eq!(
            preview["refill"].as_str(),
            session
                .trunk()
                .last()
                .map(|message| message.content.as_str()),
            "{preview}"
        );
        let _ = std::fs::remove_dir_all(&tree);
    }

    /// #1038: while the shadows are hidden, `/events` and `/line/<seq>`
    /// leave `fork.shadowed` out of the live operator's view; the log keeps
    /// it.
    #[test]
    fn hidden_shadows_stay_off_events_and_line() {
        use crate::drive::session::tests::{bash, interviewing, looping, tools};
        use crate::drive::tool_loop::Decider;
        use crate::drive::tool_loop::tests::scratch;
        use crate::isolation::Confinement;
        let tree = scratch("serve-hidden-shadows");
        let mut interview = interviewing(&[]);
        interview.shadow = vec![crate::formats::log::Warrant::Trouble];
        interview.shadow_step = crate::drive::warrants::StepWarrants {
            trouble: true,
            ..crate::drive::warrants::StepWarrants::DEFAULTS
        };
        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback");
        let session = Arc::new(Session::open_with(
            Canned::new([
                vec![bash("call-1", "cat missing.md")],
                deltas(&["It is missing."]),
            ]),
            looping(),
            None,
            Some(tools(
                Confinement::Unconfined,
                &tree,
                &["cat"],
                None,
                Decider::Decline,
            )),
            None,
            Some(interview),
        ));
        let server = Server::start(listener, Arc::clone(&session), quick(), render)
            .expect("the server starts");
        session.ask("look", None).expect("accepted");
        let log = wait_until(&session, "the turn", settled);
        let shadow = log
            .iter()
            .find(|logged| matches!(logged.event, Event::Shadowed { .. }))
            .map(|logged| logged.seq)
            .expect("the log keeps the shadow");
        let mut reader = Client::send(&server, &events_request(&server, "?from=0", ""));
        reader.read_until(|read| read.contains("TurnSettled"));
        assert!(
            !reader.data().iter().any(|data| data.contains("Shadowed")),
            "{:?}",
            reader.data()
        );
        // Left out, and declared so: a gapless reader (the page) reads on
        // past it, where an undeclared gap waits for a resume.
        let declared = format!("-{shadow}\ndata: {{\"seq\":{shadow}}}\n\n");
        assert!(
            reader
                .read
                .split("event: skipped\nid: ")
                .skip(1)
                .any(|event| event.starts_with(|c: char| c.is_ascii_digit())
                    && event.contains(&declared)
                    && !event[..event.find(&declared).unwrap_or(0)].contains('\n')),
            "the shadow at {shadow} is declared skipped: {}",
            reader.read
        );
        let mut asked = Client::send(
            &server,
            &events_request(&server, "?from=0&kinds=fork.shadowed", ""),
        );
        // A comment follows the last line that there is to send.
        assert!(asked.read_until(|read| read.contains("\n:\n")));
        assert!(
            !asked.data().iter().any(|data| data.contains("Shadowed")),
            "not even asked for"
        );
        assert_eq!(get_json(&server, &format!("/line/{shadow}")).0, 404);
        let _ = std::fs::remove_dir_all(&tree);
    }

    /// #756: a fresh session is idle at once -- `/state` says so, and a
    /// wait for idle returns without waiting; a bad query is `400`.
    #[test]
    fn a_fresh_session_is_idle_and_a_wait_for_idle_returns_at_once() {
        let (_session, server) = serve(Canned::new([]), quick());
        let (code, state) = get_json(&server, "/state");
        assert_eq!(code, 200);
        assert_eq!(
            state,
            serde_json::json!({
                "session": "running",
                "settlement": "awaiting",
                "in_flight": {"forks": [], "audits": [], "queued": 0, "warming": false},
                "shells": 0,
                "mcp_servers": 0,
                "meditation": {"state": "none"},
                "last_seq": state["last_seq"],
                "idle": true,
            })
        );
        // One that waited would not have answered yet when this gives up.
        let (code, waited) = get_json(&server, "/wait?until=idle&timeout=300");
        assert_eq!(code, 200);
        assert_eq!(waited["idle"], true);
        assert_eq!(waited["timed_out"], false);
        for bad in [
            "/wait",
            "/wait?until=nonsense",
            "/wait?until=idle&timeout=soon",
            "/wait?until=idle&after=-1",
        ] {
            assert_eq!(get_json(&server, bad).0, 400, "{bad}");
        }
    }

    /// #756: a refused command shows in `/state` with its `because`.
    #[test]
    fn the_last_refusal_shows_in_state_with_its_because() {
        let (_session, server) = serve(Canned::new([]), quick());
        let reply = post(&server, r#"{"kind":"background"}"#, "");
        assert_eq!(status(&reply), 409, "{reply}");
        let (_, state) = get_json(&server, "/state");
        assert_eq!(state["refusal"]["command"], "background", "{state}");
        assert_eq!(state["refusal"]["because"], "nothing-running");
        assert!(state["refusal"]["seq"].is_u64());
    }

    /// #756's first case: `idle` waits for the gap's fork, not only for
    /// `turn.settled`. While the fork's call is held the turn has settled
    /// but the session is not idle, and a wait for idle times out -- it
    /// returns, with `timed_out`, rather than hanging; once the fork
    /// settles a wait for idle returns idle.
    #[test]
    fn idle_waits_for_the_fork_not_only_turn_settled_and_a_timeout_returns() {
        use crate::drive::session::tests::{DECIDED, SCOPED};
        let gate = Gate::new();
        let (session, server) = serve_interviewing(
            vec![
                deltas(&[SCOPED]),
                vec![Step::Hold(gate.clone()), Step::Delta(DECIDED.to_owned())],
            ],
            |_| {},
        );
        let reply = post(
            &server,
            r#"{"kind":"ask","text":"what are we building?","scoping":true}"#,
            "",
        );
        assert_eq!(status(&reply), 200, "{reply}");
        assert!(gate.wait_for_a_waiter());
        let (_, state) = get_json(&server, "/state");
        assert_eq!(state["turn"]["number"], 1);
        assert_eq!(state["turn"]["state"], "settled");
        assert_eq!(state["turn"]["reason"], "final");
        assert_eq!(
            state["in_flight"]["forks"].as_array().map(Vec::len),
            Some(1)
        );
        assert_eq!(state["idle"], false, "{state}");
        let (code, waited) = get_json(&server, "/wait?until=idle&timeout=1");
        assert_eq!(code, 200);
        assert_eq!(waited["timed_out"], true, "{waited}");
        assert_eq!(waited["idle"], false);
        let opener = {
            let gate = gate.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(200));
                gate.open();
            })
        };
        let (_, waited) = get_json(&server, "/wait?until=idle&timeout=30");
        opener.join().expect("the opener");
        assert_eq!(waited["timed_out"], false, "{waited}");
        assert_eq!(waited["idle"], true);
        assert_eq!(waited["in_flight"]["forks"], serde_json::json!([]));
        assert!(
            session
                .events_from(0)
                .iter()
                .any(|logged| matches!(logged.event, Event::ForkSettled { .. }))
        );
    }

    /// #756: `idle` waits for a meditation's audit too: while its call is
    /// held the meditation is `capturing` and the audit in flight.
    #[test]
    fn idle_waits_for_a_meditations_audit() {
        use crate::drive::session::tests::{DECIDED, SCOPED};
        let gate = Gate::new();
        let (_session, server) = serve_interviewing(
            vec![
                deltas(&[SCOPED]),
                deltas(&[DECIDED]),
                vec![
                    Step::Hold(gate.clone()),
                    Step::Delta("1. KEEP\n2. KEEP\n3. KEEP\n".to_owned()),
                ],
            ],
            |meditations| meditations.audit = true,
        );
        let reply = post(
            &server,
            r#"{"kind":"ask","text":"what are we building?","scoping":true}"#,
            "",
        );
        assert_eq!(status(&reply), 200, "{reply}");
        let (_, waited) = get_json(&server, "/wait?until=idle&timeout=30");
        assert_eq!(waited["idle"], true, "{waited}");
        let reply = post(&server, r#"{"kind":"declare-meditation"}"#, "");
        assert_eq!(status(&reply), 200, "{reply}");
        assert!(gate.wait_for_a_waiter());
        let (_, state) = get_json(&server, "/state");
        assert_eq!(state["meditation"]["state"], "capturing", "{state}");
        assert_eq!(
            state["in_flight"]["audits"].as_array().map(Vec::len),
            Some(1)
        );
        assert_eq!(state["idle"], false);
        let (_, waited) = get_json(&server, "/wait?until=idle&timeout=1");
        assert_eq!(waited["timed_out"], true);
        gate.open();
        let (_, waited) = get_json(&server, "/wait?until=idle&timeout=30");
        assert_eq!(waited["idle"], true, "{waited}");
        assert_eq!(waited["meditation"]["state"], "none");
        assert_eq!(waited["in_flight"]["audits"], serde_json::json!([]));
    }

    /// #756: `until=meditation.held` returns the hold -- its line as the
    /// `event`, and the state held, naming the entry left unaddressed.
    #[test]
    fn a_wait_until_meditation_held_returns_the_hold() {
        use crate::drive::session::tests::{DECIDED, SCOPED};
        let (session, server) = serve_interviewing(
            vec![
                deltas(&[SCOPED]),
                deltas(&[DECIDED]),
                deltas(&["1. KEEP\n2. KEEP\n"]),
                deltas(&["nothing to say"]),
            ],
            |meditations| {
                meditations.audit = true;
                meditations.reconcile_gate = crate::meditation::policy::ReconcileGate::Refuse;
            },
        );
        let reply = post(
            &server,
            r#"{"kind":"ask","text":"what are we building?","scoping":true}"#,
            "",
        );
        assert_eq!(status(&reply), 200, "{reply}");
        let (_, waited) = get_json(&server, "/wait?until=idle&timeout=30");
        assert_eq!(waited["idle"], true, "{waited}");
        let after = waited["last_seq"].as_u64().expect("a seq");
        session
            .flag_entry("interview-t1-0", "still so?")
            .expect("a flag");
        let reply = post(&server, r#"{"kind":"declare-meditation"}"#, "");
        assert_eq!(status(&reply), 200, "{reply}");
        let (code, waited) = get_json(
            &server,
            &format!("/wait?until=meditation.held&after={after}&timeout=30"),
        );
        assert_eq!(code, 200);
        assert_eq!(waited["timed_out"], false, "{waited}");
        assert_eq!(waited["event"]["kind"], "meditation.held");
        assert_eq!(
            waited["event"]["unaddressed"],
            serde_json::json!(["interview-t1-0"])
        );
        assert!(waited["event"]["seq"].as_u64() > Some(after));
        assert_eq!(
            waited["meditation"],
            serde_json::json!({"state": "held", "unaddressed": ["interview-t1-0"]})
        );
        // A kind already past `after` is not waited for again.
        let (_, again) = get_json(
            &server,
            &format!(
                "/wait?until=meditation.held&after={}&timeout=1",
                waited["event"]["seq"]
            ),
        );
        assert_eq!(again["timed_out"], true);
        assert!(again.get("event").is_none(), "{again}");
    }

    /// #756: a pending approval shows in `/state`, in `waiting`'s own shape,
    /// and the turn is `awaiting-approval`; once answered, the wait for idle
    /// returns with none.
    #[test]
    fn a_pending_approval_shows_in_state() {
        use crate::drive::session::tests::{bash, looping, tools};
        use crate::drive::tool_loop::Decider;
        use crate::drive::tool_loop::tests::scratch;
        use crate::isolation::Confinement;
        let tree = scratch("serve-state-approval");
        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback");
        let session = Arc::new(Session::open_looping(
            Canned::new([vec![bash("call-1", "touch a")], deltas(&["ok"])]),
            looping(),
            None,
            tools(Confinement::Unconfined, &tree, &[], None, Decider::Operator),
        ));
        let server = Server::start(listener, Arc::clone(&session), quick(), render)
            .expect("the server starts");
        assert_eq!(
            status(&post(&server, r#"{"kind":"ask","text":"go"}"#, "")),
            200
        );
        eventually("the prompt", || session.waiting().is_some());
        let (_, state) = get_json(&server, "/state");
        assert_eq!(state["turn"]["state"], "awaiting-approval", "{state}");
        assert_eq!(state["approval"]["id"], "call-1");
        assert_eq!(state["approval"]["command"], "touch a");
        assert_eq!(state["idle"], false);
        let approve = r#"{"call":"call-1","scope":"once"}"#;
        let taken = Client::send(
            &server,
            &format!(
                "POST /approve HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\n\
                 Content-Length: {}\r\n\r\n{approve}",
                host(&server),
                approve.len()
            ),
        )
        .reply();
        assert_eq!(status(&taken), 204, "{taken}");
        let (_, waited) = get_json(&server, "/wait?until=idle&timeout=30");
        assert_eq!(waited["idle"], true, "{waited}");
        assert!(waited.get("approval").is_none(), "{waited}");
        let _ = std::fs::remove_dir_all(&tree);
    }

    /// `GET /paths` answers the project's files and folders whose path is
    /// like what was typed, as a browser escapes it, best first, and logs
    /// nothing. Any other query is `400`, and a session with no project
    /// folder answers `404`.
    #[test]
    fn paths_answers_the_projects_files_like_what_was_typed() {
        use crate::drive::session::tests::{looping, tools};
        use crate::drive::tool_loop::Decider;
        use crate::drive::tool_loop::tests::scratch;
        use crate::isolation::Confinement;
        let tree = scratch("serve-paths");
        for file in ["src/main.rs", "src/été.md", "my notes/a b.md"] {
            let at = tree.join(file);
            std::fs::create_dir_all(at.parent().expect("a folder")).expect("a dir");
            std::fs::write(at, "").expect("written");
        }
        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback");
        let session = Arc::new(Session::open_looping(
            Canned::new([]),
            looping(),
            None,
            tools(Confinement::Unconfined, &tree, &[], None, Decider::Decline),
        ));
        let server = Server::start(listener, Arc::clone(&session), quick(), render)
            .expect("the server starts");
        let logged = session.events_from(0).len();
        let found = |typed: &str| {
            let (code, found) = get_json(&server, &format!("/paths?like={typed}"));
            assert_eq!(code, 200, "{typed}: {found}");
            found["paths"].clone()
        };
        assert_eq!(found("main"), serde_json::json!(["src/main.rs"]));
        assert_eq!(found("%C3%A9t%C3%A9"), serde_json::json!(["src/été.md"]));
        // The same letters as the page sends them, in both their forms.
        assert_eq!(
            found("E%CC%81t&like=%C3%89t"),
            serde_json::json!(["src/été.md"])
        );
        assert_eq!(found("a%20b"), serde_json::json!(["my notes/a b.md"]));
        assert_eq!(found("src%2F").as_array().map(Vec::len), Some(3));
        assert_eq!(found("zzz"), serde_json::json!([]));
        for bad in [
            "",
            "?like",
            "?of=main",
            "?like=%C3",
            "?like=%2",
            "?like=%zz",
        ] {
            assert_eq!(get_json(&server, &format!("/paths{bad}")).0, 400, "{bad}");
        }
        assert_eq!(session.events_from(0).len(), logged, "nothing is logged");
        let (_session, folderless) = serve(Canned::new([]), quick());
        assert_eq!(get_json(&folderless, "/paths?like=main").0, 404);
        let _ = std::fs::remove_dir_all(&tree);
    }

    /// A command of the operator's own answers with its line's `seq`, runs in
    /// the project folder, and is stopped by that `seq`. A session with no
    /// project folder refuses it, and one that is malformed or carries a key
    /// it does not take is `400`.
    #[test]
    fn a_command_of_the_operators_runs_and_stops_over_http() {
        use crate::drive::session::tests::{looping, tools};
        use crate::drive::tool_loop::Decider;
        use crate::drive::tool_loop::tests::scratch;
        use crate::isolation::Confinement;
        let tree = scratch("serve-shell");
        std::fs::write(tree.join("notes.md"), "a note\n").expect("written");
        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback");
        let session = Arc::new(Session::open_looping(
            Canned::new([]),
            looping(),
            None,
            tools(Confinement::Unconfined, &tree, &[], None, Decider::Decline),
        ));
        let server = Server::start(listener, Arc::clone(&session), quick(), render)
            .expect("the server starts");
        let send = |server: &Server, json: &str| {
            let reply = post(server, json, "");
            (status(&reply), body(&reply).to_owned())
        };
        let ended = |seq: u64| {
            let (_, state) = get_json(
                &server,
                &format!("/wait?until=shell.ended&after={seq}&timeout=30"),
            );
            state["event"].clone()
        };
        let (code, answer) = send(&server, r#"{"kind":"shell","command":"cat notes.md"}"#);
        assert_eq!((code, answer.as_str()), (200, r#"{"shell":1}"#));
        let event = ended(1);
        assert_eq!(event["shell"], 1, "{event}");
        assert_eq!(event["exit"], 0, "{event}");
        assert_eq!(event["shown"], "a note\n", "{event}");
        let (_, answer) = send(&server, r#"{"kind":"shell","command":"sleep 60"}"#);
        assert_eq!(answer, r#"{"shell":3}"#);
        let running = || get_json(&server, "/state").1["shells"].clone();
        assert_eq!(running(), 1);
        let stop = r#"{"kind":"stop-shell","shell":3}"#;
        assert_eq!(send(&server, stop).0, 200);
        assert_eq!(ended(3)["outcome"], "stopped");
        assert_eq!(running(), 0);
        assert_eq!(
            send(&server, stop),
            (409, r#"{"refused":"nothing-running"}"#.to_owned())
        );
        for bad in [
            r#"{"kind":"shell"}"#,
            r#"{"kind":"shell","command":7}"#,
            r#"{"kind":"shell","command":"ls","cwd":"/"}"#,
            r#"{"kind":"stop-shell"}"#,
        ] {
            assert_eq!(send(&server, bad).0, 400, "{bad}");
        }
        let (_session, folderless) = serve(Canned::new([]), quick());
        assert_eq!(
            send(&folderless, r#"{"kind":"shell","command":"ls"}"#),
            (409, r#"{"refused":"no-commands"}"#.to_owned())
        );
        let _ = std::fs::remove_dir_all(&tree);
    }

    /// #1035: `GET /wrap-preview/<seq>` answers how many tokens stand after a
    /// call's result, which a wrap of it has the server read again. It is
    /// `404` for any other line, and once a wrap of that result waits.
    #[test]
    fn a_wrap_preview_answers_what_the_server_would_read_again() {
        use crate::drive::session::tests::{bash, looping, tools};
        use crate::drive::tool_loop::Decider;
        use crate::drive::tool_loop::tests::scratch;
        use crate::isolation::Confinement;
        let tree = scratch("serve-wrap-preview");
        std::fs::write(tree.join("notes.md"), "a note\n").expect("written");
        let said = "It holds a note, and nothing else.";
        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback");
        let session = Arc::new(Session::open_looping(
            Canned::new([vec![bash("call-1", "cat notes.md")], deltas(&[said])]),
            looping(),
            None,
            tools(
                Confinement::Unconfined,
                &tree,
                &["cat"],
                None,
                Decider::Decline,
            ),
        ));
        let server = Server::start(listener, Arc::clone(&session), quick(), render)
            .expect("the server starts");
        post(&server, r#"{"kind":"ask","text":"What does it hold?"}"#, "");
        let (_, state) = get_json(&server, "/wait?until=idle&timeout=30");
        assert_eq!(state["idle"], true, "{state}");
        let (_, called) = get_json(&server, "/wait?until=tool_call&after=0&timeout=30");
        let call = called["event"]["seq"].as_u64().expect("the call's line");
        let preview = || get_json(&server, &format!("/wrap-preview/{call}"));
        assert_eq!(preview(), (200, serde_json::json!({"tokens": 9})));
        for no_result in ["/wrap-preview/1", "/wrap-preview/99", "/wrap-preview/x"] {
            assert_eq!(get_json(&server, no_result).0, 404, "{no_result}");
        }
        let wrap = format!(r#"{{"kind":"wrap","call":{call}}}"#);
        assert_eq!(status(&post(&server, &wrap, "")), 200);
        assert_eq!(preview().0, 404);
        let _ = std::fs::remove_dir_all(&tree);
    }

    /// `GET /slash-commands` answers a person's own commands and the
    /// project's as their files say now, and names the files left out. With
    /// no project folder there are the person's alone. It logs nothing.
    #[test]
    fn slash_commands_answers_what_the_files_say_now() {
        use crate::drive::session::tests::{looping, tools};
        use crate::drive::tool_loop::Decider;
        use crate::drive::tool_loop::tests::scratch;
        use crate::isolation::Confinement;
        let (tree, own) = (scratch("serve-slash"), scratch("serve-slash-own"));
        let write = |at: std::path::PathBuf, text: &str| {
            std::fs::create_dir_all(at.parent().expect("a folder")).expect("a dir");
            std::fs::write(at, text).expect("written");
        };
        let ship = tree.join(".opencode/commands/ship.md");
        write(ship.clone(), "---\ndescription: Ship it\n---\nShip $1.");
        write(own.join("commands/commit.md"), "Commit it.");
        write(tree.join(".opencode/commands/bad.md"), "---\n");
        let config = || Config {
            slash: Some(own.clone()),
            ..quick()
        };
        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback");
        let session = Arc::new(Session::open_looping(
            Canned::new([]),
            looping(),
            None,
            tools(Confinement::Unconfined, &tree, &[], None, Decider::Decline),
        ));
        let server = Server::start(listener, Arc::clone(&session), config(), render)
            .expect("the server starts");
        let logged = session.events_from(0).len();
        let commit = serde_json::json!({"name": "commit", "text": "Commit it.", "from": "person"});
        let (code, held) = get_json(&server, "/slash-commands");
        assert_eq!(code, 200);
        assert_eq!(
            held["commands"],
            serde_json::json!([commit, {
                "name": "ship",
                "description": "Ship it",
                "text": "Ship $1.",
                "from": "project",
            }])
        );
        assert_eq!(held["left_out"][0]["file"], ".opencode/commands/bad.md");
        assert_eq!(held["left_out"].as_array().map(Vec::len), Some(1));
        write(ship, "Ship all of it.");
        let (_, held) = get_json(&server, "/slash-commands");
        assert_eq!(held["commands"][1]["text"], "Ship all of it.");
        assert_eq!(session.events_from(0).len(), logged, "nothing is logged");
        let (_session, folderless) = serve(Canned::new([]), config());
        let (code, held) = get_json(&folderless, "/slash-commands");
        assert_eq!(
            (code, &held["commands"]),
            (200, &serde_json::json!([commit]))
        );
        let _ = std::fs::remove_dir_all(&tree);
        let _ = std::fs::remove_dir_all(&own);
    }

    /// #756: `GET /memory` is working memory as serve holds it, in the
    /// object's own dump shape: the live entries, the operator's pending
    /// edit and flag on theirs, with `?all` the voided one too; any other
    /// query is `400`, and nothing is logged.
    #[test]
    fn memory_answers_the_sessions_own_object() {
        use crate::drive::session::tests::{DECIDED, SCOPED};
        let (session, server) =
            serve_interviewing(vec![deltas(&[SCOPED]), deltas(&[DECIDED])], |_| {});
        let reply = post(
            &server,
            r#"{"kind":"ask","text":"what are we building?","scoping":true}"#,
            "",
        );
        assert_eq!(status(&reply), 200, "{reply}");
        let (_, waited) = get_json(&server, "/wait?until=idle&timeout=30");
        assert_eq!(waited["idle"], true, "{waited}");
        session
            .flag_entry("interview-t1-0", "still so?")
            .expect("a flag");
        session
            .edit_entry("interview-t1-1", "decision: the operator's version")
            .expect("an edit");
        let logged = session.events_from(0).len();
        let (code, memory) = get_json(&server, "/memory");
        assert_eq!(code, 200);
        let entries = memory["entries"].as_array().expect("entries").clone();
        let ids: Vec<&str> = entries
            .iter()
            .map(|entry| entry["id"].as_str().expect("an id"))
            .collect();
        assert_eq!(ids.len(), 3, "{memory}");
        assert!(!ids.contains(&"interview-t1-1"), "{memory}");
        assert!(entries.iter().all(|entry| entry["state"] == "live"));
        let flagged = &entries[ids
            .iter()
            .position(|id| *id == "interview-t1-0")
            .expect("t1-0")];
        assert_eq!(
            flagged["operator"],
            serde_json::json!([{"kind": "flag", "note": "still so?"}])
        );
        let theirs = entries
            .iter()
            .find(|entry| entry["content"] == "decision: the operator's version")
            .expect("the operator's entry");
        assert_eq!(theirs["operator"], serde_json::json!([{"kind": "edit"}]));
        assert_eq!(theirs["supersedes"], "interview-t1-1");
        assert_eq!(theirs["provenances"][0]["lane"], "operator");
        // The object's own dump, entry for entry, past the operator's marks.
        let dumped: Vec<serde_json::Value> = session
            .product()
            .lines()
            .map(|line| {
                serde_json::from_str(line.split_once('\t').map_or(line, |(_, rest)| rest))
                    .expect("JSON")
            })
            .filter(|entry: &serde_json::Value| entry["state"] == "live")
            .collect();
        let unmarked: Vec<serde_json::Value> = entries
            .iter()
            .map(|entry| {
                let mut entry = entry.clone();
                entry.as_object_mut().expect("an object").remove("operator");
                entry
            })
            .collect();
        assert_eq!(unmarked, dumped);
        let (_, every) = get_json(&server, "/memory?all");
        let voided = every["entries"]
            .as_array()
            .expect("entries")
            .iter()
            .find(|entry| entry["id"] == "interview-t1-1")
            .expect("the voided entry")
            .clone();
        assert_eq!(voided["state"], "voided");
        assert_eq!(every["entries"].as_array().map(Vec::len), Some(4));
        assert_eq!(get_json(&server, "/memory?all=no").0, 400);
        assert_eq!(session.events_from(0).len(), logged, "nothing logged");
    }

    // -----------------------------------------------------------------------
    // the capture gap's fork, served (#374)
    // -----------------------------------------------------------------------

    /// A trunk answer that reports the warm turn-2 capture's counts
    /// (`e7051ef`), so the projection can write its turn row.
    fn timed(text: &str) -> Vec<Step> {
        vec![
            Step::Delta(text.to_owned()),
            Step::Timings(crate::client::stream::Timings {
                prompt_n: Some(18),
                cache_n: Some(160),
                predicted_n: Some(66),
                ..crate::client::stream::Timings::default()
            }),
        ]
    }

    /// The record a served log projects to, validated: its fork rows off
    /// turn 1, and each capture row's entries.
    fn projected(lines: &[crate::formats::log::Line]) -> (usize, Vec<u32>) {
        use crate::drive::projection::{self, Engine};
        use crate::drive::session::tests::regime;
        use crate::formats::record::{self, Event as Row, Record};

        let projected = projection::project(lines, &regime(), Some(Engine::Commit("e7051ef")))
            .expect("projected");
        let rendered = record::render(&Record {
            events: projected.events.clone(),
        });
        record::parse(&rendered).unwrap_or_else(|why| panic!("{why:?}\n{rendered}"));
        let fork_rows = projected
            .events
            .iter()
            .filter(|row| matches!(row, Row::Fork { of_turn: 1, .. }))
            .count();
        let captures: Vec<u32> = projected
            .events
            .iter()
            .filter_map(|row| match row {
                Row::Capture { entries, .. } => Some(*entries),
                _ => None,
            })
            .collect();
        (fork_rows, captures)
    }

    /// #374's definition of done, against a stub engine that answers the
    /// interview with three decisions: an ask posted `"scoping": true` fires
    /// one fork in its gap and a plain ask after it fires none; `/events`
    /// carries the fork, its call, its settling and its three `patch` lines
    /// as log lines; the served log is one `diet check-log` accepts; the
    /// projection writes one fork row and one capture of three entries; and
    /// side calls per ask -- the receipt's count of `fork` lines -- is 1 for
    /// the scoping turn.
    #[test]
    fn a_scoping_ask_over_http_fires_one_fork_whose_three_patches_project_to_one_capture() {
        use crate::drive::session::tests::{DECIDED, SCOPED, interviewing};
        use crate::formats::log::{self, Event as Line};

        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback");
        let session = Arc::new(Session::open_with(
            Canned::new([timed(SCOPED), deltas(&[DECIDED]), timed("Sure.")]),
            template(),
            None,
            None,
            None,
            Some(interviewing(&[log::Warrant::Scoping])),
        ));
        let server = Server::start(
            listener,
            Arc::clone(&session),
            quick(),
            crate::drive::session::render,
        )
        .expect("the server starts");
        let mut reader = Client::send(&server, &events_request(&server, "?from=0", ""));
        let reply = post(
            &server,
            r#"{"kind":"ask","text":"what are we building?","scoping":true}"#,
            "",
        );
        assert_eq!(status(&reply), 200, "{reply}");
        wait_until(&session, "the fork to settle", |log| {
            settled(log)
                && log
                    .iter()
                    .any(|logged| matches!(logged.event, Event::ForkSettled { .. }))
        });
        let reply = post(&server, r#"{"kind":"ask","text":"thanks"}"#, "");
        assert_eq!(status(&reply), 200, "{reply}");
        let whole = wait_until(&session, "turn 2 to settle", |log| {
            settled(log)
                && log
                    .iter()
                    .any(|logged| matches!(logged.event, Event::TurnSettled { turn: 2, .. }))
        });
        assert!(
            reader.read_until(|read| {
                read.lines()
                    .filter(|line| line.starts_with("data: "))
                    .count()
                    >= whole.len()
            }),
            "the stream fell short of the log: {:?}",
            reader.read
        );
        let document: String = reader
            .data()
            .iter()
            .map(|data| data.clone() + "\n")
            .collect();
        // `diet check-log`'s own reader.
        log::project(&document).unwrap_or_else(|why| panic!("{why}\n{document}"));
        let lines = log::parse(&document).expect("the served log reads");
        let forks: Vec<u32> = lines
            .iter()
            .filter_map(|line| match &line.event {
                Line::Fork { of_turn, .. } => Some(*of_turn),
                _ => None,
            })
            .collect();
        assert_eq!(forks, [1], "one fork, after the scoping turn: {document}");
        let patched = lines
            .iter()
            .filter(|line| matches!(line.event, Line::Patch { .. }))
            .count();
        assert_eq!(patched, 3, "{document}");
        let asks = lines
            .iter()
            .filter(|line| matches!(line.event, Line::Ask { .. }))
            .count();
        assert_eq!(asks, 2);

        let (fork_rows, captures) = projected(&lines);
        assert_eq!(fork_rows, 1);
        assert_eq!(captures, [3]);

        // The mark is an ask's, and a boolean: anything else is 400, logged
        // nowhere.
        for malformed in [
            r#"{"kind":"ask","text":"x","scoping":"yes"}"#,
            r#"{"kind":"end","scoping":true}"#,
        ] {
            assert_eq!(status(&post(&server, malformed, "")), 400, "{malformed}");
        }
        assert_eq!(session.events_from(0).len(), whole.len());
    }

    // -----------------------------------------------------------------------
    // the operator's PNG (#372, the loop half)
    // -----------------------------------------------------------------------

    /// A stub engine's reply, captured off a live server: what each turn of
    /// the attachment tests is answered with.
    const REPLY: &[u8] =
        include_bytes!("../../client/fixtures/llama-server-e7051ef-reasoning-stream.http");

    /// A session on a stub engine serving `replies` copies of [`REPLY`],
    /// served with `attaching`, its log written through to `log` when one is
    /// named.
    fn serve_attaching(
        replies: usize,
        attaching: crate::drive::attach::Attaching,
        log: Option<&std::path::Path>,
    ) -> (
        Arc<Session<crate::client::stream::HttpStream>>,
        Server,
        crate::client::stub::Stub,
    ) {
        use crate::client::stream::HttpStream;
        use crate::client::stub::{Act, Stub};
        use crate::client::transport::Endpoint;

        let stub = Stub::serving(vec![Act::Raw(REPLY.to_vec()); replies]).expect("loopback");
        let transport = HttpStream::new(Endpoint::parse(&stub.url()).expect("the stub's URL"));
        let session = Arc::new(Session::open(transport, template()));
        if let Some(log) = log {
            let file = std::fs::File::create(log).expect("the log");
            write_through(&session, crate::drive::session::render, file, |why| {
                panic!("the log could not be written: {why}")
            });
        }
        let server = Server::start(
            TcpListener::bind("127.0.0.1:0").expect("loopback"),
            Arc::clone(&session),
            Config {
                attaching,
                ..quick()
            },
            crate::drive::session::render,
        )
        .expect("the server starts");
        (session, server, stub)
    }

    fn ask_json(text: &str) -> String {
        let mut out = String::new();
        json::render(
            &Value::Object(BTreeMap::from([
                ("kind".to_owned(), Value::String("ask".to_owned())),
                ("text".to_owned(), Value::String(text.to_owned())),
            ])),
            &mut out,
        );
        out
    }

    fn turns_settled<S: Streaming + 'static>(session: &Session<S>, turns: usize) {
        wait_until(session, "the turns to settle", |log| {
            settled(log)
                && log
                    .iter()
                    .filter(|logged| matches!(logged.event, Event::TurnSettled { .. }))
                    .count()
                    == turns
        });
    }

    /// #372's loop half, end to end against a stub engine: the operator
    /// names a PNG in the worktree; the engine receives the ask as
    /// `[image_url, text]` with the file's data URI; the `ask` line names the
    /// copy by reference; the copy is the file's bytes; `diet check-log`'s
    /// reader takes the log; and the next request's head -- the digest the
    /// log records -- still carries the image.
    #[test]
    fn an_operators_png_is_sent_as_an_image_part_logged_by_reference_and_copied() {
        use crate::drive::attach::{
            Attaching,
            tests::{confinement_for, png},
        };
        use crate::drive::tool_loop::tests::scratch;
        use crate::formats::log::{self, Event as Line, RecordedFile};

        let tree = scratch("attach-serve-tree");
        let recording = scratch("attach-serve-recording");
        let bytes = png("the operator's screenshot");
        std::fs::write(tree.join("shot.png"), &bytes).expect("the screenshot");
        let sha256 = crate::digest::sha256_hex(&bytes);
        let data_uri = format!("data:image/png;base64,{}", base64(&bytes));
        let log_path = recording.join("session.jsonl");
        let (session, server, stub) = serve_attaching(
            2,
            Attaching {
                policy: Some(crate::isolation::Policy::merged_usr()),
                worktree: Some(tree.clone()),
                confinement: confinement_for(&crate::isolation::Policy::merged_usr()),
                recording: Some(recording.clone()),
            },
            Some(&log_path),
        );

        let asked = "what is wrong in `shot.png`?";
        let reply = post(&server, &ask_json(asked), "");
        assert_eq!(status(&reply), 200, "{reply}");
        turns_settled(&session, 1);
        let reply = post(&server, &ask_json("and then?"), "");
        assert_eq!(status(&reply), 200, "{reply}");
        turns_settled(&session, 2);
        let heads: Vec<String> = session
            .events_from(0)
            .iter()
            .filter_map(|logged| match &logged.event {
                Event::Requested { head_sha256, .. } => Some(head_sha256.clone()),
                _ => None,
            })
            .collect();
        drop(server);
        drop(session);

        // What the engine received.
        let received = stub.received();
        assert_eq!(received.len(), 2);
        let first: serde_json::Value = serde_json::from_str(&received[0]).expect("JSON");
        assert_eq!(
            first["messages"][1]["content"],
            serde_json::json!([
                {"type": "image_url", "image_url": {"url": data_uri}},
                {"type": "text", "text": asked},
            ]),
            "{}",
            received[0]
        );

        // The log: the reference, never the bytes, on the ask that named it.
        let document = std::fs::read_to_string(&log_path).expect("the log");
        log::project(&document).unwrap_or_else(|why| panic!("{why}\n{document}"));
        assert!(!document.contains(&base64(&bytes)), "inlined: {document}");
        let asks: Vec<Option<Vec<RecordedFile>>> = log::parse(&document)
            .expect("the log reads")
            .into_iter()
            .filter_map(|line| match line.event {
                Line::Ask { files, .. } => Some(files),
                _ => None,
            })
            .collect();
        assert_eq!(
            asks,
            [
                Some(vec![RecordedFile {
                    path: format!("files/{sha256}"),
                    sha256: sha256.clone(),
                    media_type: "image/png".to_owned(),
                    bytes: bytes.len() as u64,
                }]),
                None,
            ]
        );

        // The copy, where the reference says, relative to the log.
        assert_eq!(
            std::fs::read(recording.join("files").join(&sha256)).expect("the copy"),
            bytes
        );

        // The image stays on the trunk: the second request's head -- the
        // opening of what went out, before the new ask -- carries it, and is
        // what the log recorded.
        let second = &received[1];
        let tail = second
            .find(r#",{"role":"user","content":"and then?"}"#)
            .expect("the second ask is the last message");
        let head = &second[..tail];
        assert!(
            head.contains(&data_uri),
            "the image left the trunk: {second}"
        );
        assert_eq!(heads[1], crate::digest::sha256_hex(head.as_bytes()));

        let _ = std::fs::remove_dir_all(&tree);
        let _ = std::fs::remove_dir_all(&recording);
    }

    /// The record of a session the operator's image rode in (#372, the head
    /// rebuild; #458's review NB2): projected with the recording's directory,
    /// every trunk head is rebuilt and verified -- the image enters a head
    /// from the next trunk request on, the image turn's own head hashing every
    /// message but the last (#471's review, NB2); projected without, each
    /// head is named unattributed with the reason, never silently wrong.
    #[test]
    fn a_head_the_operators_image_rode_in_is_rebuilt_from_the_recording() {
        use crate::drive::attach::{
            Attaching,
            tests::{confinement_for, png},
        };
        use crate::drive::projection;
        use crate::drive::tool_loop::tests::scratch;

        let tree = scratch("rebuild-serve-tree");
        let recording = scratch("rebuild-serve-recording");
        std::fs::write(tree.join("shot.png"), png("the operator's screenshot"))
            .expect("the screenshot");
        let log_path = recording.join("session.jsonl");
        let (session, server, _stub) = serve_attaching(
            2,
            Attaching {
                policy: Some(crate::isolation::Policy::merged_usr()),
                worktree: Some(tree.clone()),
                confinement: confinement_for(&crate::isolation::Policy::merged_usr()),
                recording: Some(recording.clone()),
            },
            Some(&log_path),
        );
        for (turn, asked) in [(1, "what is wrong in `shot.png`?"), (2, "and then?")] {
            let reply = post(&server, &ask_json(asked), "");
            assert_eq!(status(&reply), 200, "{reply}");
            turns_settled(&session, turn);
        }
        let lines: Vec<_> = session
            .events_from(0)
            .iter()
            .map(crate::drive::session::line_of)
            .collect();
        drop(server);
        drop(session);
        let regime = crate::drive::session::tests::regime();
        let unrebuilt = |projected: &projection::Projection| -> Vec<String> {
            projected
                .unspellable
                .iter()
                .filter(|u| u.kind == "request" && u.why.contains("could not be rebuilt"))
                .map(|u| u.why.clone())
                .collect()
        };

        let with =
            projection::project_in(&lines, &regime, None, Some(&recording)).expect("projected");
        assert_eq!(unrebuilt(&with), Vec::<String>::new());

        let without = projection::project(&lines, &regime, None).expect("projected");
        let named = unrebuilt(&without);
        assert_eq!(named.len(), 2, "{named:?}");
        assert!(
            named[0].contains("turn 1's attachment: no recording directory"),
            "{named:?}"
        );

        let _ = std::fs::remove_dir_all(&tree);
        let _ = std::fs::remove_dir_all(&recording);
    }

    /// With no `--log` or `--record`, the PNG is attached and sent, nothing
    /// is copied, and the `ask` line names no file.
    #[test]
    fn with_no_recording_an_operators_png_is_sent_and_nothing_is_copied() {
        use crate::drive::attach::{
            Attaching,
            tests::{confinement_for, png},
        };
        use crate::drive::tool_loop::tests::scratch;

        let tree = scratch("attach-serve-unrecorded");
        let bytes = png("unrecorded");
        std::fs::write(tree.join("shot.png"), &bytes).expect("the screenshot");
        let (session, server, stub) = serve_attaching(
            1,
            Attaching {
                policy: Some(crate::isolation::Policy::merged_usr()),
                worktree: Some(tree.clone()),
                confinement: confinement_for(&crate::isolation::Policy::merged_usr()),
                recording: None,
            },
            None,
        );
        let reply = post(&server, &ask_json("see shot.png"), "");
        assert_eq!(status(&reply), 200, "{reply}");
        turns_settled(&session, 1);
        let lines: Vec<_> = session
            .events_from(0)
            .iter()
            .map(crate::drive::session::line_of)
            .collect();
        drop(server);
        drop(session);
        let received = stub.received();
        assert_eq!(received.len(), 1);
        assert!(
            received[0].contains(&format!("data:image/png;base64,{}", base64(&bytes))),
            "{}",
            received[0]
        );
        assert!(
            lines.iter().any(|line| matches!(
                line.event,
                crate::formats::log::Event::Ask { files: None, .. }
            )),
            "{lines:?}"
        );
        let held: Vec<_> = std::fs::read_dir(&tree)
            .expect("the tree")
            .map(|entry| entry.expect("an entry").file_name())
            .collect();
        assert_eq!(held, ["shot.png"], "something was copied into the tree");
        let _ = std::fs::remove_dir_all(&tree);
    }

    /// A named file outside the read scope, inside a secret, or not a PNG:
    /// `400` naming the path and the check, and nothing logged, copied or sent.
    #[test]
    fn an_ask_naming_a_png_that_fails_a_check_is_400_and_nothing_is_logged_or_sent() {
        use crate::drive::attach::{
            Attaching,
            tests::{confinement_for, png},
        };
        use crate::drive::tool_loop::tests::scratch;

        let tree = scratch("attach-serve-refused-tree");
        let outside = scratch("attach-serve-refused-outside");
        let recording = scratch("attach-serve-refused-recording");
        let secret = outside.join("readable/keys");
        let mut policy = crate::isolation::Policy::merged_usr();
        policy
            .readable
            .push(outside.join("readable").to_string_lossy().into_owned());
        policy.secrets.push(secret.to_string_lossy().into_owned());
        std::fs::create_dir_all(&secret).expect("the secret's directory");
        std::fs::write(outside.join("away.png"), png("away")).expect("written");
        std::fs::write(secret.join("key.png"), png("key")).expect("written");
        std::fs::write(tree.join("text.png"), b"plain text").expect("written");
        // Links in the tree, each judged where it leads (#461 F1, F5).
        std::os::unix::fs::symlink(secret.join("key.png"), tree.join("to-key.png"))
            .expect("a link");
        std::os::unix::fs::symlink(outside.join("away.png"), tree.join("to-away.png"))
            .expect("a link");
        let (session, server, stub) = serve_attaching(
            1,
            Attaching {
                confinement: confinement_for(&policy),
                policy: Some(policy),
                worktree: Some(tree.clone()),
                recording: Some(recording.clone()),
            },
            None,
        );
        for (path, check) in [
            (
                outside.join("away.png").display().to_string(),
                "outside-read-scope",
            ),
            (secret.join("key.png").display().to_string(), "secret"),
            ("text.png".to_owned(), "not-png"),
            ("to-key.png".to_owned(), "secret"),
            ("to-away.png".to_owned(), "outside-read-scope"),
        ] {
            let reply = post(&server, &ask_json(&format!("look at {path}")), "");
            assert_eq!(status(&reply), 400, "{path}: {reply}");
            let refused = json::line(body(&reply)).expect("a JSON object");
            let Some(Value::Object(unattachable)) = refused.get("unattachable") else {
                panic!("{path}: {reply}");
            };
            assert_eq!(
                (unattachable.get("path"), unattachable.get("check")),
                (
                    Some(&Value::String(path.clone())),
                    Some(&Value::String(check.to_owned()))
                ),
                "{reply}"
            );
        }
        assert_eq!(session.events_from(0).len(), 1, "something was logged");
        assert!(!recording.join("files").exists(), "something was copied");
        drop(server);
        drop(session);
        assert!(stub.received().is_empty(), "something was sent");
        for dir in [&tree, &outside, &recording] {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    /// A message that names no file goes as it stands, whether it starts a turn
    /// or is said while one runs. The answer says which of its words name none.
    #[test]
    fn a_message_that_names_no_file_goes_and_its_answer_says_so() {
        use crate::drive::attach::Attaching;

        let (session, server, stub) = serve_attaching(3, Attaching::default(), None);
        for (kind, text, words) in [
            ("ask", "save it as icon.png, please", &["icon.png"][..]),
            ("steer", "or as b.png or c.png", &["b.png", "c.png"]),
            ("steer", "with a frame", &[]),
        ] {
            let said = ask_json(text).replace("\"ask\"", &format!("\"{kind}\""));
            let reply = post(&server, &said, "");
            assert_eq!(status(&reply), 200, "{reply}");
            let answer = json::line(body(&reply)).expect("a JSON object");
            let named = answer.get("no_such_file");
            let expected = words.iter().map(|word| Value::String((*word).to_owned()));
            let expected = (!words.is_empty()).then(|| Value::Array(expected.collect()));
            assert_eq!(named, expected.as_ref(), "{reply}");
        }
        let as_it_stands = session.events_from(0).into_iter().any(|logged| {
            matches!(logged.event, Event::Asked { text, files, .. }
                if text == "save it as icon.png, please" && files.is_empty())
        });
        assert!(as_it_stands, "with no picture");
        drop(server);
        drop(session);
        drop(stub);
    }

    // -----------------------------------------------------------------------
    // a PNG posted to /files (#513)
    // -----------------------------------------------------------------------

    /// One request, its whole reply as bytes: a PNG's body is not text. It says
    /// that nothing more comes, so a server that reads on, to a length that the
    /// body does not have, does not wait for the rest.
    fn exchange(server: &Server, head: &str, body: &[u8]) -> Vec<u8> {
        let mut stream = TcpStream::connect(server.addr()).expect("connects");
        stream
            .set_read_timeout(Some(PATIENCE))
            .expect("a read timeout");
        stream.write_all(head.as_bytes()).expect("the head");
        stream.write_all(body).expect("the body");
        let _ = stream.shutdown(Shutdown::Write);
        let mut reply = Vec::new();
        let _ = stream.read_to_end(&mut reply);
        reply
    }

    fn upload_png(server: &Server, bytes: &[u8], kind: &str) -> String {
        let head = format!(
            "POST /files HTTP/1.1\r\nHost: {}\r\nContent-Type: {kind}\r\n\
             Content-Length: {}\r\n\r\n",
            host(server),
            bytes.len()
        );
        String::from_utf8_lossy(&exchange(server, &head, bytes)).into_owned()
    }

    fn get_file(server: &Server, digest: &str) -> Vec<u8> {
        let head = format!(
            "GET /files/{digest} HTTP/1.1\r\nHost: {}\r\n\r\n",
            host(server)
        );
        exchange(server, &head, &[])
    }

    fn ask_files_json(text: &str, files: &[&str]) -> String {
        let mut out = String::new();
        json::render(
            &Value::Object(BTreeMap::from([
                ("kind".to_owned(), Value::String("ask".to_owned())),
                ("text".to_owned(), Value::String(text.to_owned())),
                (
                    "files".to_owned(),
                    Value::Array(
                        files
                            .iter()
                            .map(|file| Value::String((*file).to_owned()))
                            .collect(),
                    ),
                ),
            ])),
            &mut out,
        );
        out
    }

    /// #815 end to end: on a substrate whose served configuration takes no
    /// images, an ask naming an uploaded PNG is refused `409`, `no-vision`,
    /// naming the substrate, logged, and never sent; the words alone go.
    #[test]
    fn an_image_ask_to_a_substrate_without_vision_is_409_no_vision_and_never_sent() {
        use crate::client::stream::HttpStream;
        use crate::client::stub::{Act, Stub};
        use crate::client::transport::Endpoint;
        use crate::drive::attach::tests::png;

        let stub = Stub::serving(vec![Act::Raw(REPLY.to_vec())]).expect("loopback");
        let transport = HttpStream::new(Endpoint::parse(&stub.url()).expect("the stub's URL"));
        let session =
            Arc::new(Session::open(transport, template()).without_vision("a-text-only-substrate"));
        let server = Server::start(
            TcpListener::bind("127.0.0.1:0").expect("loopback"),
            Arc::clone(&session),
            quick(),
            crate::drive::session::render,
        )
        .expect("the server starts");
        let bytes = png("the page's screenshot");
        let sha256 = crate::digest::sha256_hex(&bytes);
        assert_eq!(status(&upload_png(&server, &bytes, "image/png")), 200);
        let reply = post(
            &server,
            &ask_files_json("what is on the page?", &[&sha256]),
            "",
        );
        assert_eq!(status(&reply), 409, "{reply}");
        assert_eq!(
            json::line(body(&reply)).expect("a JSON object"),
            BTreeMap::from([
                ("refused".to_owned(), Value::String("no-vision".to_owned())),
                (
                    "substrate".to_owned(),
                    Value::String("a-text-only-substrate".to_owned())
                ),
            ])
        );
        assert!(session.events_from(0).iter().any(|logged| matches!(
            logged.event,
            Event::Refused {
                because: Refusal::NoVision,
                ..
            }
        )));
        assert!(stub.received().is_empty(), "nothing was sent");
        let reply = post(&server, &ask_json("what is on the page?"), "");
        assert_eq!(status(&reply), 200, "the words alone go: {reply}");
    }

    /// A picture that was never posted here is attached by its digest all the same
    /// where the recording holds it: one that a message had named by its path, sent
    /// once more, or one that came back from an earlier session (#1214). One that
    /// it does not hold is named in the refusal.
    #[test]
    fn a_message_attaches_a_picture_that_the_recording_holds() {
        use crate::drive::attach::{Attaching, tests::png, uploaded};
        use crate::drive::tool_loop::tests::scratch;

        let recording = scratch("held-serve-recording");
        let bytes = png("the page's screenshot");
        let held = uploaded(bytes.clone(), Some(&recording))
            .expect("kept")
            .file;
        let attaching = Attaching {
            recording: Some(recording.clone()),
            ..Attaching::default()
        };
        let (session, server, stub) = serve_attaching(1, attaching, None);
        let gone = "0".repeat(64);
        let reply = post(&server, &ask_files_json("and this?", &[&gone]), "");
        assert_eq!(status(&reply), 400, "{reply}");
        assert!(reply.contains(&gone), "{reply}");
        let reply = post(&server, &ask_files_json("and this?", &[&held.sha256]), "");
        assert_eq!(status(&reply), 200, "{reply}");
        turns_settled(&session, 1);
        assert!(session.events_from(0).iter().any(|logged| matches!(
            &logged.event,
            Event::Asked { files, .. } if files == std::slice::from_ref(&held)
        )));
        drop(server);
        drop(session);
        let received = stub.received();
        assert!(received[0].contains(&base64(&bytes)), "{}", received[0]);
        std::fs::remove_dir_all(&recording).expect("tidied");
    }

    /// #513 end to end against a stub engine, with no regimen (an upload is
    /// the operator's bytes, not a read of the disk): the PNG posted to
    /// `/files` is answered with its digest and length, copied beside the
    /// log, read back byte for byte from `GET /files/<sha256>`, and an ask
    /// naming it reaches the engine as `[image_url, text]` and is logged by
    /// reference.
    #[test]
    fn a_png_posted_to_files_is_read_back_and_attached_by_its_digest() {
        use crate::drive::attach::{Attaching, tests::png};
        use crate::drive::tool_loop::tests::scratch;
        use crate::formats::log::{self, Event as Line, RecordedFile};

        let recording = scratch("files-serve-recording");
        let bytes = png("the page's screenshot");
        let sha256 = crate::digest::sha256_hex(&bytes);
        let log_path = recording.join("session.jsonl");
        let (session, server, stub) = serve_attaching(
            1,
            Attaching {
                recording: Some(recording.clone()),
                ..Attaching::default()
            },
            Some(&log_path),
        );

        let reply = upload_png(&server, &bytes, "image/png");
        assert_eq!(status(&reply), 200, "{reply}");
        assert_eq!(
            json::line(body(&reply)).expect("a JSON object"),
            BTreeMap::from([
                ("sha256".to_owned(), Value::String(sha256.clone())),
                ("bytes".to_owned(), integer(bytes.len() as u64)),
            ])
        );
        assert_eq!(
            std::fs::read(recording.join("files").join(&sha256)).expect("the copy"),
            bytes
        );
        let read_back = get_file(&server, &sha256);
        let (head, tail) =
            read_back.split_at(find(&read_back, b"\r\n\r\n").expect("a reply head") + 4);
        let head = String::from_utf8_lossy(head);
        assert!(head.starts_with("HTTP/1.1 200 "), "{head}");
        assert!(head.contains("Content-Type: image/png\r\n"), "{head}");
        assert_eq!(tail, bytes.as_slice());
        // A text that the recording keeps is served only where a line names it as
        // the changed lines of a turn (#1180).
        let text = attach::kept_whole(&recording, b"{}", "application/json").expect("kept");
        let refused = get_file(&server, &text.sha256);
        assert!(refused.starts_with(b"HTTP/1.1 404 "), "{refused:?}");

        let reply = post(
            &server,
            &ask_files_json("what is wrong here?", &[&sha256]),
            "",
        );
        assert_eq!(status(&reply), 200, "{reply}");
        turns_settled(&session, 1);
        drop(server);
        drop(session);

        let received = stub.received();
        assert_eq!(received.len(), 1);
        let first: serde_json::Value = serde_json::from_str(&received[0]).expect("JSON");
        assert_eq!(
            first["messages"][1]["content"],
            serde_json::json!([
                {"type": "image_url", "image_url": {"url": format!("data:image/png;base64,{}", base64(&bytes))}},
                {"type": "text", "text": "what is wrong here?"},
            ]),
            "{}",
            received[0]
        );
        let document = std::fs::read_to_string(&log_path).expect("the log");
        log::project(&document).unwrap_or_else(|why| panic!("{why}\n{document}"));
        let asks: Vec<Option<Vec<RecordedFile>>> = log::parse(&document)
            .expect("the log reads")
            .into_iter()
            .filter_map(|line| match line.event {
                Line::Ask { files, .. } => Some(files),
                _ => None,
            })
            .collect();
        assert_eq!(
            asks,
            [Some(vec![RecordedFile {
                path: format!("files/{sha256}"),
                sha256,
                media_type: "image/png".to_owned(),
                bytes: bytes.len() as u64,
            }])]
        );
        let _ = std::fs::remove_dir_all(&recording);
    }

    /// With no recording the upload is held in memory: read back, attached
    /// and sent, nothing copied, and the `ask` line still names it -- digest,
    /// media type, length -- so a page draws it from `GET /files/<sha256>`
    /// whether or not the session records.
    #[test]
    fn with_no_recording_an_upload_is_held_attached_and_named_on_the_ask() {
        use crate::drive::attach::{Attaching, tests::png};
        use crate::formats::log::{Event as Line, RecordedFile};

        let bytes = png("held");
        let sha256 = crate::digest::sha256_hex(&bytes);
        let (session, server, stub) = serve_attaching(1, Attaching::default(), None);
        assert_eq!(status(&upload_png(&server, &bytes, "image/png")), 200);
        assert!(get_file(&server, &sha256).ends_with(&bytes));
        let reply = post(&server, &ask_files_json("see this", &[&sha256]), "");
        assert_eq!(status(&reply), 200, "{reply}");
        turns_settled(&session, 1);
        let asks: Vec<Option<Vec<RecordedFile>>> = session
            .events_from(0)
            .iter()
            .map(crate::drive::session::line_of)
            .filter_map(|line| match line.event {
                Line::Ask { files, .. } => Some(files),
                _ => None,
            })
            .collect();
        drop(server);
        drop(session);
        assert!(
            stub.received()[0].contains(&format!("data:image/png;base64,{}", base64(&bytes))),
            "the image was not sent"
        );
        assert_eq!(
            asks,
            [Some(vec![RecordedFile {
                path: format!("files/{sha256}"),
                sha256,
                media_type: "image/png".to_owned(),
                bytes: bytes.len() as u64,
            }])]
        );
    }

    /// The refusals: a body without the PNG signature `400`, past the cap
    /// `413` (decided on the length, before the body is read), not
    /// `image/png` `415`, a digest never uploaded `404` to read and `400`
    /// to ask with (logging nothing, sending nothing), and `files` that is
    /// not a list of strings `400`.
    #[test]
    fn files_refuses_what_is_not_a_png_or_past_the_cap_and_an_ask_naming_no_upload() {
        use crate::drive::attach::{Attaching, MAX_BYTES, tests::png};
        use crate::drive::tool_loop::tests::scratch;

        let recording = scratch("files-serve-refused");
        let (session, server, stub) = serve_attaching(
            1,
            Attaching {
                recording: Some(recording.clone()),
                ..Attaching::default()
            },
            None,
        );
        let reply = upload_png(&server, b"plain text", "image/png");
        assert_eq!(status(&reply), 400, "{reply}");
        assert!(body(&reply).contains(r#""check":"not-png""#), "{reply}");
        let reply = upload_png(&server, &png("typed"), "application/octet-stream");
        assert_eq!(status(&reply), 415, "{reply}");
        let over = format!(
            "POST /files HTTP/1.1\r\nHost: {}\r\nContent-Type: image/png\r\n\
             Content-Length: {}\r\n\r\n",
            host(&server),
            MAX_BYTES + 1
        );
        assert_eq!(
            status(&String::from_utf8_lossy(&exchange(&server, &over, &[]))),
            413
        );
        assert!(!recording.join("files").exists(), "something was copied");

        let never = crate::digest::sha256_hex(b"never posted");
        assert_eq!(
            status(&String::from_utf8_lossy(&get_file(&server, &never))),
            404
        );
        assert_eq!(
            status(&String::from_utf8_lossy(&get_file(&server, ""))),
            404
        );
        let reply = post(&server, &ask_files_json("look", &[&never]), "");
        assert_eq!(status(&reply), 400, "{reply}");
        let refused = json::line(body(&reply)).expect("a JSON object");
        let Some(Value::Object(unattachable)) = refused.get("unattachable") else {
            panic!("{reply}");
        };
        assert_eq!(
            (unattachable.get("path"), unattachable.get("check")),
            (
                Some(&Value::String(never.clone())),
                Some(&Value::String("not-uploaded".to_owned()))
            ),
            "{reply}"
        );
        for malformed in [
            r#"{"kind":"ask","text":"x","files":"abc"}"#,
            r#"{"kind":"ask","text":"x","files":[1]}"#,
            r#"{"kind":"end","files":[]}"#,
        ] {
            assert_eq!(status(&post(&server, malformed, "")), 400, "{malformed}");
        }
        assert_eq!(session.events_from(0).len(), 1, "something was logged");
        drop(server);
        drop(session);
        assert!(stub.received().is_empty(), "something was sent");
        let _ = std::fs::remove_dir_all(&recording);
    }

    /// A PNG the operator attached by path in a recorded session was never
    /// posted to `/files`; `GET /files/<sha256>` answers it from the
    /// recording's copy, so the live page draws it (#514's review). A copy
    /// whose bytes are not its name's digest, and a name that is not a
    /// digest, are `404`.
    #[test]
    fn files_answers_a_path_attached_png_from_the_recordings_copy() {
        use crate::drive::attach::{
            Attaching,
            tests::{confinement_for, png},
        };
        use crate::drive::tool_loop::tests::scratch;

        let tree = scratch("files-serve-path-tree");
        let recording = scratch("files-serve-path-recording");
        let bytes = png("on disk");
        std::fs::write(tree.join("shot.png"), &bytes).expect("the screenshot");
        let sha256 = crate::digest::sha256_hex(&bytes);
        let (session, server, _stub) = serve_attaching(
            1,
            Attaching {
                policy: Some(crate::isolation::Policy::merged_usr()),
                worktree: Some(tree.clone()),
                confinement: confinement_for(&crate::isolation::Policy::merged_usr()),
                recording: Some(recording.clone()),
            },
            None,
        );
        let reply = post(&server, &ask_json("see shot.png"), "");
        assert_eq!(status(&reply), 200, "{reply}");
        turns_settled(&session, 1);
        assert!(get_file(&server, &sha256).ends_with(&bytes));

        let forged = crate::digest::sha256_hex(b"something else");
        std::fs::write(recording.join("files").join(&forged), png("not that"))
            .expect("a forged copy");
        for name in [forged.as_str(), "../shot.png", "SHOT"] {
            assert_eq!(
                status(&String::from_utf8_lossy(&get_file(&server, name))),
                404,
                "{name}"
            );
        }
        drop(server);
        drop(session);
        let _ = std::fs::remove_dir_all(&tree);
        let _ = std::fs::remove_dir_all(&recording);
    }

    /// #731: a command past the cap, and an upload that is not a PNG, are
    /// answered `413` and `415` after their bodies are read, never a reset --
    /// the page shows "too large", not "unreachable". Each round sends the
    /// whole body, then reads the reply.
    #[test]
    fn a_command_past_the_cap_and_a_non_png_upload_are_drained_and_answered() {
        use crate::drive::attach::Attaching;

        let (_session, server, _stub) = serve_attaching(0, Attaching::default(), None);
        let body = vec![b'x'; 2 * 1024 * 1024];
        for (path, kind, want) in [
            ("/commands", "application/json", 413),
            ("/files", "text/plain", 415),
        ] {
            for round in 0..10 {
                let head = format!(
                    "POST {path} HTTP/1.1\r\nHost: {}\r\nContent-Type: {kind}\r\n\
                     Content-Length: {}\r\n\r\n",
                    host(&server),
                    body.len()
                );
                let mut stream = TcpStream::connect(server.addr()).expect("connects");
                stream
                    .set_read_timeout(Some(PATIENCE))
                    .expect("a read timeout");
                stream.write_all(head.as_bytes()).expect("the head");
                stream
                    .write_all(&body)
                    .unwrap_or_else(|why| panic!("{path} round {round}: refused: {why}"));
                let mut reply = Vec::new();
                stream.read_to_end(&mut reply).unwrap_or_else(|why| {
                    panic!("{path} round {round}: the reply was lost: {why}")
                });
                assert_eq!(
                    status(&String::from_utf8_lossy(&reply)),
                    want,
                    "{path} round {round}"
                );
            }
        }
    }

    /// An upload past the cap whose body is actually sent is answered `413`
    /// after the body is read and discarded, never a reset: closing with it
    /// unread made a browser see a failed fetch (#515's review, 7 of 30 at
    /// 17 MiB). Each round sends the whole body, then reads the reply.
    #[test]
    fn an_upload_past_the_cap_is_drained_and_answered_413() {
        use crate::drive::attach::{Attaching, MAX_BYTES};

        let (_session, server, _stub) = serve_attaching(0, Attaching::default(), None);
        let body = vec![0_u8; usize::try_from(MAX_BYTES + 1024 * 1024).expect("fits")];
        for round in 0..10 {
            let head = format!(
                "POST /files HTTP/1.1\r\nHost: {}\r\nContent-Type: image/png\r\n\
                 Content-Length: {}\r\n\r\n",
                host(&server),
                body.len()
            );
            let mut stream = TcpStream::connect(server.addr()).expect("connects");
            stream
                .set_read_timeout(Some(PATIENCE))
                .expect("a read timeout");
            stream.write_all(head.as_bytes()).expect("the head");
            stream
                .write_all(&body)
                .unwrap_or_else(|why| panic!("round {round}: the body was refused: {why}"));
            let mut reply = Vec::new();
            stream
                .read_to_end(&mut reply)
                .unwrap_or_else(|why| panic!("round {round}: the reply was lost: {why}"));
            assert_eq!(
                status(&String::from_utf8_lossy(&reply)),
                413,
                "round {round}"
            );
        }
    }
}
