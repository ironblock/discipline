//! `diet-drive serve` on a model server nobody registered, as a program: no
//! `--regimen`, no `--head`, no registry entry of the server's own.
//!
//! The server is a stand-in on loopback that reads each request and answers
//! it as one kind of server would: vLLM, which ignores a field it does not
//! know and reports its window, or a hosted API, which refuses one, asks for
//! a key and reports none. Its model is a script: it calls `write`, then
//! `bash`, then says that it is done.
//!
//! **Every test here has `drive` in its name**, as in `drive_serve_cli.rs`.

use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use diet::client::stub::PATIENCE;
use serde_json::{Value, json};

const DRIVE: &str = env!("CARGO_BIN_EXE_diet-drive");

/// An address where nobody answers. The system gives this port to nobody who
/// asks for any, so no other test has a server there. One that was bound and
/// let go could be another's a moment later.
const NOBODY: &str = "127.0.0.1:9";
const DIET: &str = env!("CARGO_BIN_EXE_diet");

/// `author:s3cret`, as a browser sends it (base64).
const AUTHOR: &str = "Authorization: Basic YXV0aG9yOnMzY3JldA==\r\n";

/// One request a stand-in read: its line, its headers and its body.
#[derive(Debug, Clone)]
struct Asked {
    head: String,
    body: String,
}

impl Asked {
    /// Its body's JSON; `null` for a request with none.
    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or(Value::Null)
    }
}

/// What a stand-in answers: a status, a content type and a body.
type Answered = (u16, &'static str, String);

/// A model server standing in for the operator's own.
struct StandIn {
    address: SocketAddr,
    asked: Arc<Mutex<Vec<Asked>>>,
}

impl StandIn {
    /// One that answers each request with `answer`, for as long as the test
    /// runs.
    fn answering(answer: impl Fn(&Asked) -> Answered + Send + 'static) -> Self {
        Self::answering_under(None, answer)
    }

    /// The same, over TLS under `tls` when it is given.
    fn answering_under(
        tls: Option<Arc<rustls::ServerConfig>>,
        answer: impl Fn(&Asked) -> Answered + Send + 'static,
    ) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback");
        let address = TcpListener::local_addr(&listener).expect("an address");
        let asked = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&asked);
        let serve = move |stream: &mut dyn ReadWrite| {
            if let Some(request) = request_on(stream) {
                kept.lock().expect("the requests").push(request.clone());
                let _ = stream.write_all(rendered(&answer(&request)).as_bytes());
                let _ = stream.flush();
            }
        };
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                match &tls {
                    None => serve(&mut stream),
                    Some(config) => {
                        let session = rustls::ServerConnection::new(Arc::clone(config))
                            .expect("a TLS session");
                        let mut stream = rustls::StreamOwned::new(session, stream);
                        serve(&mut stream);
                        stream.conn.send_close_notify();
                        let _ = stream.flush();
                    }
                }
            }
        });
        Self { address, asked }
    }

    /// The chat requests it was sent, in order.
    fn chats(&self) -> Vec<Value> {
        self.asked
            .lock()
            .expect("the requests")
            .iter()
            .filter(|asked| asked.head.starts_with("POST "))
            .map(Asked::json)
            .collect()
    }

    /// The heads of every request it was sent, in order.
    fn heads(&self) -> Vec<String> {
        self.asked
            .lock()
            .expect("the requests")
            .iter()
            .map(|asked| asked.head.clone())
            .collect()
    }
}

/// A stream a stand-in answers on, plain or under TLS.
trait ReadWrite: Read + Write {}
impl<T: Read + Write> ReadWrite for T {}

/// A certificate for `name` that nobody signed but itself: the server's
/// configuration, and the certificate as a system's store holds one.
fn certified(name: &str) -> (Arc<rustls::ServerConfig>, String) {
    let made = rcgen::generate_simple_self_signed(vec![name.to_owned()]).expect("a certificate");
    let der = made.cert.der().to_vec();
    let key = rustls::pki_types::PrivatePkcs8KeyDer::from(made.key_pair.serialize_der());
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .expect("versions")
    .with_no_client_auth()
    .with_single_cert(vec![der.clone().into()], key.into())
    .expect("a server configuration");
    let pem = format!(
        "-----BEGIN CERTIFICATE-----\n{}\n-----END CERTIFICATE-----\n",
        base64(&der)
    );
    (Arc::new(config), pem)
}

/// Standard base64, padded (RFC 4648, section 4).
fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    bytes
        .chunks(3)
        .flat_map(|chunk| {
            let all = chunk
                .iter()
                .chain([0, 0].iter())
                .take(3)
                .fold(0_u32, |all, byte| (all << 8) | u32::from(*byte));
            (0..4).map(move |at| {
                if at > chunk.len() {
                    '='
                } else {
                    char::from(LETTERS[(all >> (18 - 6 * at)) as usize & 63])
                }
            })
        })
        .collect()
}

/// One request off `stream`, read whole by its `Content-Length`.
fn request_on(stream: &mut (impl Read + ?Sized)) -> Option<Asked> {
    let mut bytes = Vec::new();
    let mut chunk = [0_u8; 16 * 1024];
    loop {
        let count = stream.read(&mut chunk).ok().filter(|count| *count > 0)?;
        bytes.extend_from_slice(&chunk[..count]);
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let Some((head, body)) = text.split_once("\r\n\r\n") else {
            continue;
        };
        let length = head
            .lines()
            .find_map(|line| line.strip_prefix("Content-Length: "))
            .and_then(|length| length.parse::<usize>().ok())
            .unwrap_or(0);
        if body.len() >= length {
            return Some(Asked {
                head: head.to_owned(),
                body: body.to_owned(),
            });
        }
    }
}

fn rendered((status, kind, body): &Answered) -> String {
    format!(
        "HTTP/1.1 {status} S\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    )
}

/// A JSON answer.
fn answer_json(status: u16, body: &Value) -> Answered {
    (status, "application/json", body.to_string())
}

/// The command that a message asks the scripted model to run, after `run: `.
fn asked_to_run(request: &Value) -> Option<String> {
    request["messages"].as_array()?.iter().find_map(|message| {
        let text = match &message["content"] {
            Value::Array(parts) => parts.last()?["text"].as_str()?,
            content => content.as_str()?,
        };
        text.split_once("run: ")
            .map(|(_, command)| command.to_owned())
    })
}

/// The scripted model's next step, streamed: `write` first, then `bash`,
/// then an answer, counted by the tool results it has been shown. Its
/// thinking goes in `thinking`, and its counts are sent when asked for.
fn next_step(request: &Value, thinking: &str) -> Answered {
    let seen = request["messages"]
        .as_array()
        .map_or(0, |all| all.iter().filter(|m| m["role"] == "tool").count());
    let call = |id: &str, name: &str, arguments: Value| {
        json!({"tool_calls": [{"index": 0, "id": id, "type": "function",
            "function": {"name": name, "arguments": arguments.to_string()}}]})
    };
    let (delta, stopped) = match seen {
        0 => (
            call(
                "call-1",
                "write",
                json!({"path": "made/by-write.txt", "content": "written\n"}),
            ),
            "tool_calls",
        ),
        1 => (
            call(
                "call-2",
                "bash",
                json!({"command": asked_to_run(request).unwrap_or_else(|| {
                    "cat made/by-write.txt && echo ran > made/by-bash.txt".to_owned()
                })}),
            ),
            "tool_calls",
        ),
        _ => (json!({"content": "Both files are there."}), "stop"),
    };
    let choice = |delta: &Value, stopped: Option<&str>| json!({"choices": [{"index": 0, "delta": delta, "finish_reason": stopped}]});
    let mut events = vec![
        choice(&json!({"role": "assistant", "content": ""}), None),
        choice(&json!({thinking: format!("step {seen}: go on")}), None),
        choice(&delta, None),
        choice(&json!({}), Some(stopped)),
    ];
    if request["stream_options"]["include_usage"] == true {
        events.push(
            json!({"choices": [], "usage": {"prompt_tokens": 1200 + 100 * seen,
            "completion_tokens": 20, "total_tokens": 1220 + 100 * seen}}),
        );
    }
    streamed(&events)
}

/// `events`, as a stream carries them.
fn streamed(events: &[Value]) -> Answered {
    let mut body = String::new();
    for event in events {
        let _ = write!(body, "data: {event}\n\n");
    }
    body.push_str("data: [DONE]\n\n");
    (200, "text/event-stream", body)
}

/// vLLM, as far as these tests go: it ignores a field it does not know,
/// thinks in `reasoning`, and reports the window it serves.
fn like_vllm(asked: &Asked) -> Answered {
    if asked.head.starts_with("GET /v1/models ") {
        return answer_json(
            200,
            &json!({"object": "list", "data": [
                {"id": "my-model", "object": "model", "owned_by": "vllm", "max_model_len": 65536}]}),
        );
    }
    if !asked.head.starts_with("POST /v1/chat/completions ") {
        return answer_json(404, &json!({"detail": "Not Found"}));
    }
    let request = asked.json();
    if request["model"] != "my-model" {
        return answer_json(
            404,
            &json!({"error": {"message": format!("The model `{}` does not exist.",
                request["model"].as_str().unwrap_or_default()),
                "type": "NotFoundError", "param": "model", "code": 404}}),
        );
    }
    next_step(&request, "reasoning")
}

/// A hosted API, as far as these tests go: it asks for a key, lists its
/// models with no window, and refuses a field it does not know, the output
/// cap under its old name among them.
fn like_a_hosted_api(asked: &Asked) -> Answered {
    let refused = |message: String| {
        answer_json(
            400,
            &json!({"error": {"message": message, "type": "invalid_request_error"}}),
        )
    };
    if !asked.head.contains("Authorization: Bearer sk-test-key") {
        return answer_json(
            401,
            &json!({"error": {"message": "Incorrect API key provided.",
                "type": "invalid_request_error", "code": "invalid_api_key"}}),
        );
    }
    if asked.head.starts_with("GET /api/v1/models ") {
        return answer_json(200, &json!({"data": [{"id": "my-model"}, {"id": "other"}]}));
    }
    if !asked.head.starts_with("POST /api/v1/chat/completions ") {
        return answer_json(404, &json!({"error": {"message": "Not found"}}));
    }
    let request = asked.json();
    let known = [
        "model",
        "messages",
        "tools",
        "stream",
        "max_completion_tokens",
    ];
    for field in request.as_object().into_iter().flat_map(|all| all.keys()) {
        if field == "max_tokens" {
            return refused(
                "Unsupported parameter: 'max_tokens' is not supported with this model. Use \
                 'max_completion_tokens' instead."
                    .to_owned(),
            );
        }
        if !known.contains(&field.as_str()) {
            return refused(format!("Unrecognized request argument supplied: {field}"));
        }
    }
    next_step(&request, "reasoning_content")
}

/// A gateway in front of five models, as far as these tests go. It asks for
/// a key. A request that is longer than the model's window is refused, at four
/// characters a token. `quiet-model` and `strict-model` do not report theirs,
/// and `strict-model` refuses the field that `my-model` thinks in. The question
/// before a rebuild is answered with one row.
fn like_a_gateway(asked: &Asked) -> Answered {
    let refused =
        |status: u16, message: String| answer_json(status, &json!({"error": {"message": message}}));
    if !asked.head.contains("Authorization: Bearer sk-test-key") {
        return refused(401, "Incorrect API key provided.".to_owned());
    }
    if asked.head.starts_with("GET /v1/models ") {
        return answer_json(
            200,
            &json!({"data": [{"id": "my-model", "max_model_len": 65536},
                {"id": "small-model", "max_model_len": 16384}, {"id": "strict-model"},
                {"id": "quiet-model"}, {"id": "tiny-model", "max_model_len": 4096}]}),
        );
    }
    let request = asked.json();
    let window = match request["model"].as_str() {
        Some("my-model" | "strict-model") => 65_536,
        Some("quiet-model") => 32_768,
        Some("small-model") => 16_384,
        Some("tiny-model") => 4_096,
        _ => return refused(404, "The model does not exist.".to_owned()),
    };
    let tokens = asked.body.len() / 4;
    if tokens > window {
        return refused(
            400,
            format!(
                "This model's maximum context length is {window} tokens. However, your messages \
                 resulted in {tokens} tokens."
            ),
        );
    }
    if request["model"] == "strict-model" && asked.body.contains("\"reasoning\":") {
        return refused(400, "Unrecognized field: reasoning".to_owned());
    }
    let messages = request["messages"].as_array().expect("messages");
    let last = messages.last().expect("a message")["content"].to_string();
    let choice = |delta: &Value, stopped: Option<&str>| json!({"choices": [{"index": 0, "delta": delta, "finish_reason": stopped}]});
    let mut events = if last.contains("found = ") {
        vec![
            choice(
                &json!({"content": "found = the port is 5182\nsee = none\nthen = none"}),
                None,
            ),
            choice(&json!({}), Some("stop")),
        ]
    } else {
        let (_, _, body) = next_step(&request, "reasoning");
        body.lines()
            .filter_map(|line| serde_json::from_str(line.strip_prefix("data: ")?).ok())
            .filter(|event: &Value| event.get("usage").is_none())
            .collect()
    };
    events.push(json!({"choices": [], "usage": {"prompt_tokens": tokens,
        "completion_tokens": 20, "total_tokens": tokens + 20}}));
    streamed(&events)
}

/// A directory of its own, removed when dropped.
struct Dir(PathBuf);

impl Dir {
    fn new(what: &str) -> Self {
        static MADE: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "diet-own-server-{what}-{}-{}",
            std::process::id(),
            MADE.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a directory");
        Self(dir)
    }

    fn at(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What one session needs beside its server: a worktree, and a directory
/// for its credential, key, log and record that no command writes in.
struct Desk {
    tree: Dir,
    kept: Dir,
}

impl Desk {
    fn new() -> Self {
        let desk = Self {
            tree: Dir::new("tree"),
            kept: Dir::new("kept"),
        };
        std::fs::write(desk.kept.at("auth"), "author:s3cret\n").expect("the credential");
        desk
    }

    /// The flags every session here starts with, `endpoint` its server.
    fn flags(&self, endpoint: &str, more: &[&str]) -> Vec<String> {
        let own = |text: &str| text.to_owned();
        [
            own("serve"),
            own("--endpoint"),
            own(endpoint),
            own("--model"),
            own("my-model"),
            own("--worktree"),
            self.tree.0.to_string_lossy().into_owned(),
            own("--auth-file"),
            self.kept.at("auth"),
        ]
        .into_iter()
        .chain(more.iter().map(|flag| own(flag)))
        .collect()
    }

    /// The binary, given only what the machine's own settings cannot change.
    fn command(&self, args: &[String]) -> Command {
        let mut command = Command::new(DRIVE);
        for name in diet::client::proxy::VARIABLES {
            command.env_remove(name);
        }
        command
            .env_remove("DIET_SANDBOX_SECRETS")
            .env_remove("SSL_CERT_FILE")
            .env_remove("SSL_CERT_DIR")
            .env_remove("XDG_CONFIG_HOME")
            .env_remove("OPENCODE_CONFIG_DIR")
            .env("XDG_STATE_HOME", self.kept.at("state"))
            .args(args);
        command
    }
}

/// A running `diet-drive serve`, stopped when dropped.
struct Served {
    child: Child,
    /// Its first line on stdout.
    announced: Value,
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Served {
    fn start(desk: &Desk, endpoint: &str, more: &[&str]) -> Self {
        Self::start_with(desk, endpoint, more, &[])
    }

    /// The same, with `env` set in its environment.
    fn start_with(desk: &Desk, endpoint: &str, more: &[&str], env: &[(&str, &str)]) -> Self {
        let mut command = desk.command(&desk.flags(endpoint, more));
        command.envs(env.iter().copied());
        Self::announced_by(command)
    }

    /// The one that `command` starts, once it has announced itself.
    fn announced_by(mut command: Command) -> Self {
        let mut child = command
            .stdout(Stdio::piped())
            .spawn()
            .expect("diet-drive starts");
        let stdout = child.stdout.take().expect("stdout is piped");
        let (line, first) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut said = String::new();
            let _ = reader.read_line(&mut said);
            let _ = line.send(said);
            let _ = std::io::copy(&mut reader, &mut std::io::sink());
        });
        let Ok(first) = first.recv_timeout(PATIENCE) else {
            let _ = child.kill();
            panic!("diet-drive serve did not announce itself");
        };
        Self {
            child,
            announced: serde_json::from_str(&first)
                .unwrap_or_else(|why| panic!("{first:?} is not JSON: {why}")),
        }
    }

    fn address(&self) -> &str {
        self.announced["listening"]
            .as_str()
            .unwrap_or_else(|| panic!("it did not start: {}", self.announced))
    }

    /// `GET path`, with the credential: the JSON it answers.
    fn get(&self, path: &str) -> Value {
        let address = self.address();
        let mut stream = TcpStream::connect(address).expect("connects");
        let request = format!("GET {path} HTTP/1.1\r\nHost: {address}\r\n{AUTHOR}\r\n");
        stream
            .write_all(request.as_bytes())
            .expect("the request is written");
        let mut reply = String::new();
        let _ = stream.read_to_string(&mut reply);
        let (_, body) = reply.split_once("\r\n\r\n").expect("a body");
        serde_json::from_str(body).unwrap_or_else(|why| panic!("{reply}: {why}"))
    }

    /// `POST /commands`, with the credential: the reply.
    fn command(&self, command: &Value) -> String {
        self.post(
            "commands",
            "application/json",
            command.to_string().as_bytes(),
        )
    }

    /// `POST` to `route`, with the credential: the reply.
    fn post(&self, route: &str, kind: &str, body: &[u8]) -> String {
        let address = self.address();
        let mut stream = TcpStream::connect(address).expect("connects");
        let head = format!(
            "POST /{route} HTTP/1.1\r\nHost: {address}\r\n{AUTHOR}\
             Content-Type: {kind}\r\nConnection: close\r\n\
             Content-Length: {}\r\n\r\n",
            body.len()
        );
        stream
            .write_all(&[head.as_bytes(), body].concat())
            .expect("the request is written");
        let mut reply = String::new();
        let _ = stream.read_to_string(&mut reply);
        reply
    }

    /// Ask `text`, then every logged line of the log at `log` once the turn
    /// has settled and the session waits again.
    fn ask(&self, text: &str, log: &str) -> Vec<Value> {
        let settled = |lines: &[Value]| {
            lines
                .iter()
                .filter(|line| line["kind"] == "settlement" && line["to"] == "awaiting")
                .count()
        };
        let before = settled(&logged(log));
        let reply = self.command(&json!({"kind": "ask", "text": text}));
        assert!(reply.starts_with("HTTP/1.1 200 "), "{reply}");
        logged_once(log, |lines| settled(lines) > before)
    }

    /// End the session: its exit code, once its record is written.
    fn end(self) -> Option<i32> {
        let reply = self.command(&json!({"kind": "end"}));
        assert!(reply.starts_with("HTTP/1.1 200 "), "{reply}");
        self.ends()
    }

    /// Its exit code, once it has exited by itself.
    fn ends(mut self) -> Option<i32> {
        let give_up = Instant::now() + PATIENCE;
        while Instant::now() < give_up {
            if let Some(exited) = self.child.try_wait().expect("the child is waited on") {
                return exited.code();
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        None
    }
}

/// The log at `path` once `done` says that it holds what is waited for.
fn logged_once(path: &str, done: impl Fn(&[Value]) -> bool) -> Vec<Value> {
    let give_up = Instant::now() + PATIENCE;
    loop {
        let lines = logged(path);
        if done(&lines) {
            return lines;
        }
        assert!(Instant::now() < give_up, "it never came: {lines:#?}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The whole lines of the log at `path`, as JSON.
fn logged(path: &str) -> Vec<Value> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .split_inclusive('\n')
        .filter(|line| line.ends_with('\n'))
        .map(|line| serde_json::from_str(line).unwrap_or_else(|why| panic!("{line}: {why}")))
        .collect()
}

/// Whether this host can run the built-in regimen's sandbox. Where
/// `DIET_REQUIRE_SANDBOX` is set it must.
fn sandboxed() -> bool {
    let policy = diet::isolation::Policy::merged_usr();
    match diet::isolation::open(&policy) {
        Ok(_) => true,
        Err(why) => {
            assert!(
                std::env::var_os("DIET_REQUIRE_SANDBOX").is_none(),
                "the sandbox must open here: {why}"
            );
            eprintln!("not run: no sandbox opens on this host ({why})");
            false
        }
    }
}

/// The tool calls of `lines`, by name, with their outcomes.
fn calls(lines: &[Value]) -> Vec<(String, String)> {
    let word = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    lines
        .iter()
        .filter(|line| line["kind"] == "tool_call")
        .map(|line| (word(&line["name"]), word(&line["outcome"])))
        .collect()
}

/// The two files the scripted model makes, as they stand in `tree`.
fn made(tree: &Path) -> (Option<String>, Option<String>) {
    let read = |name: &str| std::fs::read_to_string(tree.join("made").join(name)).ok();
    (read("by-write.txt"), read("by-bash.txt"))
}

/// A person with a model server of their own, a folder and nothing else: the
/// model writes a file and runs a command in the folder, and the session is
/// logged and recorded.
#[test]
fn a_drive_server_with_no_regimen_and_no_head_works_in_the_worktree_on_a_server_nobody_registered()
{
    if !sandboxed() {
        return;
    }
    let server = StandIn::answering(like_vllm);
    let desk = Desk::new();
    let (log, record) = (desk.kept.at("session.log"), desk.kept.at("record.jsonl"));
    let session = Served::start(
        &desk,
        &format!("http://{}/v1", server.address),
        &["--log", &log, "--record", &record],
    );
    // Nothing about the server is declared, and the first line says so; the
    // window is the one that it reports.
    let first = &session.announced;
    assert_eq!(first["substrate"], "own-server", "{first}");
    assert_eq!(first["server_facts"], "undeclared", "{first}");
    assert_eq!(first["context_window"], 65_536, "{first}");
    assert_eq!(first["context_window_from"], "reported", "{first}");

    let lines = session.ask("make the files", &log);
    assert_eq!(
        calls(&lines),
        [
            ("write".to_owned(), "ran".to_owned()),
            ("bash".to_owned(), "ran".to_owned())
        ],
        "{lines:#?}"
    );
    assert_eq!(
        made(&desk.tree.0),
        (Some("written\n".to_owned()), Some("ran\n".to_owned()))
    );
    assert!(
        lines
            .iter()
            .any(|line| line["kind"] == "turn.settled" && line["reason"] == "final"),
        "{lines:#?}"
    );
    let start = &lines[0];
    assert_eq!(start["model"], "my-model", "{start}");
    assert_eq!(start["serving"]["dialect"], "openai-compatible", "{start}");
    assert_eq!(start["levers"]["approval"], "none", "{start}");
    assert_eq!(start["levers"]["meditation_interview"], "on", "{start}");

    // What the server was sent: the tools, the built-in head, and nothing
    // that it has to know to ignore.
    let sent = server.chats();
    assert_eq!(sent.len(), 3, "one request a step: {sent:#?}");
    for request in &sent {
        let fields: Vec<&str> = request
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            fields,
            [
                "max_tokens",
                "messages",
                "model",
                "stream",
                "stream_options",
                "tools"
            ],
            "{request}"
        );
        assert!(
            request["max_tokens"]
                .as_u64()
                .is_some_and(|cap| cap < 65_536),
            "the cap fits the window: {request}"
        );
    }
    let head = sent[0]["messages"][0]["content"]
        .as_str()
        .expect("a system message");
    assert!(
        head.starts_with("You are a coding assistant working with a person."),
        "{head}"
    );
    assert!(sent[0]["messages"][1]["content"].is_string(), "{}", sent[0]);
    // The model's thinking goes back where it came from.
    assert_eq!(
        sent[2]["messages"][2]["reasoning"], "step 0: go on",
        "{}",
        sent[2]
    );
    assert!(
        sent[2]["messages"][2].get("reasoning_content").is_none(),
        "{}",
        sent[2]
    );

    assert_eq!(session.end(), Some(0));
    the_record_reads_and_names_the_model(&record);
}

/// The record at `record` is one that `diet` reads, and it names the model
/// that was asked, which its substrate's entry cannot.
fn the_record_reads_and_names_the_model(record: &str) {
    let checked = Command::new(DIET)
        .args(["check-record", record])
        .output()
        .expect("diet runs");
    assert_eq!(
        checked.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&checked.stdout)
    );
    let started: Value = serde_json::from_str(
        std::fs::read_to_string(record)
            .expect("the record")
            .lines()
            .next()
            .expect("a start row"),
    )
    .expect("JSON");
    let substrate = &started["regime"]["substrates"][0];
    assert_eq!(substrate["id"], "own-server", "{started}");
    assert_eq!(substrate["weights"]["model_id"], "my-model", "{started}");
}

/// `diet` or `diet-drive` with `args`: what it printed, and its exit code.
fn ran(program: &str, args: &[&str]) -> (String, Option<i32>) {
    let out = Command::new(program).args(args).output().expect("it runs");
    let said = [out.stdout, out.stderr].concat();
    (
        String::from_utf8_lossy(&said).into_owned(),
        out.status.code(),
    )
}

/// The model of the record at `record`'s one substrate, and each move of the
/// model that a row of it names. `diet` reads the record.
fn models_recorded(record: &str) -> (String, Vec<(String, String)>) {
    let (said, code) = ran(DIET, &["check-record", record]);
    assert_eq!(code, Some(0), "{said}");
    let rows: Vec<Value> = std::fs::read_to_string(record)
        .expect("the record")
        .lines()
        .map(|line| serde_json::from_str(line).expect("JSON"))
        .collect();
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let moved = rows
        .iter()
        .filter_map(|row| row["diff"].as_array())
        .flatten()
        .filter(|delta| delta["kind"] == "model_changed")
        .map(|delta| (text(&delta["was"]), text(&delta["now"])))
        .collect();
    let named = &rows[0]["regime"]["substrates"][0]["weights"]["model_id"];
    (text(named), moved)
}

/// A session behind [`like_a_gateway`], its log and its record on `desk`, with
/// `more` flags.
fn behind_the_gateway(desk: &Desk, server: &StandIn, more: &[&str]) -> Served {
    let key = desk.kept.at("key");
    std::fs::write(&key, "sk-test-key\n").expect("the key");
    let (log, record) = (desk.kept.at("session.log"), desk.kept.at("record.jsonl"));
    let endpoint = format!("http://{}/v1", server.address);
    let flags = ["--key-file", &key, "--log", &log, "--record", &record];
    let last = |flag: &str| more.contains(&flag);
    let flags: Vec<&str> = flags
        .chunks(2)
        .filter(|pair| !last(pair[0]))
        .flatten()
        .chain(more)
        .copied()
        .collect();
    Served::start(desk, &endpoint, &flags)
}

/// The operator's change to `model`: the reply.
fn change(session: &Served, model: &str) -> String {
    session.command(&json!({"kind": "change-model", "model": model}))
}

/// A person picks another of their server's models between two messages. The
/// list is asked with the session's own key, and the page is not shown it. The
/// next request goes to the new model with the whole conversation, and the
/// thinking that the new model refuses costs one request. The log says what
/// changed. A name that the server does not list changes nothing.
#[test]
fn a_drive_servers_change_of_model_applies_to_the_next_request_and_is_logged() {
    if !sandboxed() {
        return;
    }
    let server = StandIn::answering(like_a_gateway);
    let desk = Desk::new();
    let log = desk.kept.at("session.log");
    let session = behind_the_gateway(&desk, &server, &[]);
    session.ask("make the files", &log);
    let listed = session.get("/models");
    let of = |id: &str, context: Option<u64>| json!({"id": id, "context": context, "session": context.unwrap_or(128_000)});
    assert_eq!(
        listed,
        json!({"ok": true, "models": [
            of("my-model", Some(65_536)),
            of("small-model", Some(16_384)),
            of("strict-model", None),
            of("quiet-model", None),
            of("tiny-model", Some(4_096)),
        ]})
    );
    assert!(!listed.to_string().contains("sk-test-key"), "{listed}");
    let refused = change(&session, "strict-mode");
    assert!(refused.starts_with("HTTP/1.1 409 "), "{refused}");
    assert!(
        refused.contains("\"refused\":\"no-such-model\""),
        "{refused}"
    );
    for _ in 0..2 {
        let reply = change(&session, "strict-model");
        assert!(reply.starts_with("HTTP/1.1 200 "), "{reply}");
    }
    let lines = session.ask("are they there?", &log);
    let changed: Vec<[Value; 4]> = lines
        .iter()
        .filter(|line| line["kind"] == "model.changed")
        .map(|line| ["from", "to", "window", "window_by"].map(|key| line[key].clone()))
        .collect();
    let once = [
        json!("my-model"),
        json!("strict-model"),
        json!(65_536),
        json!("kept"),
    ];
    assert_eq!(changed, [once]);
    let sent = server.chats();
    let models: Vec<&str> = sent.iter().filter_map(|to| to["model"].as_str()).collect();
    assert_eq!(models[..3], ["my-model"; 3]);
    assert_eq!(models[3..], ["strict-model"; 2]);
    // The refused request held the thinking, and the next one everything else.
    let without = |request: &Value| {
        let mut messages = request["messages"].as_array().expect("messages").clone();
        for message in &mut messages {
            message.as_object_mut().expect("one").remove("reasoning");
        }
        messages
    };
    assert_ne!(sent[3]["messages"], json!(without(&sent[3])));
    assert_eq!(sent[4]["messages"], json!(without(&sent[3])));
    let before = without(&sent[2]);
    assert_eq!(without(&sent[4])[..before.len()], before[..]);
    // What it refused, it is not sent again.
    let lines = session.ask("and now?", &log);
    assert_eq!(server.chats().len(), 6);
    assert!(
        lines
            .iter()
            .filter(|line| line["kind"] == "turn.settled")
            .all(|line| line["reason"] == "final"),
        "{lines:#?}"
    );
}

/// The record of a session that asked two models names both, and the request
/// at which the one gave way to the other: as the session writes it at its
/// end, and as `diet-drive record` writes it from the log. `diet` reads each.
#[test]
fn a_drive_servers_record_of_two_models_projects_and_checks() {
    if !sandboxed() {
        return;
    }
    let server = StandIn::answering(like_a_gateway);
    let desk = Desk::new();
    let (log, record) = (desk.kept.at("session.log"), desk.kept.at("record.jsonl"));
    let session = behind_the_gateway(&desk, &server, &[]);
    session.ask("make the files", &log);
    for model in ["small-model", "strict-model"] {
        let reply = change(&session, model);
        assert!(reply.starts_with("HTTP/1.1 200 "), "{reply}");
    }
    session.ask("are they there?", &log);
    assert_eq!(session.end(), Some(0));
    let (said, code) = ran(DIET, &["check-log", &log]);
    assert_eq!(code, Some(0), "{said}");
    // Nothing was sent to `small-model`, so neither record names it.
    let both = (
        "my-model, strict-model".to_owned(),
        vec![("my-model".to_owned(), "strict-model".to_owned())],
    );
    assert_eq!(models_recorded(&record), both);
    let offline = desk.kept.at("offline.jsonl");
    let regimen = concat!(env!("CARGO_MANIFEST_DIR"), "/drive/own-server.toml");
    let from_the_log = ["record", "--log", &log, "--regimen", regimen];
    let (said, code) = ran(DRIVE, &[&from_the_log[..], &["--out", &offline]].concat());
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(models_recorded(&offline), both);
}

/// A conversation that a smaller model cannot hold: the context is rebuilt
/// before the first request that the model is sent. The model that read the
/// conversation answers the question before the rebuild, so what it knew is
/// kept, and no request is longer than the window of the model it asks. While
/// a tangent is open nothing is rebuilt, so the change waits for its end. A
/// session carried from there goes on with the model that its start names.
#[test]
fn a_drive_servers_conversation_is_rebuilt_for_a_model_with_a_smaller_window() {
    if !sandboxed() {
        return;
    }
    let server = StandIn::answering(like_a_gateway);
    let desk = Desk::new();
    let log = desk.kept.at("session.log");
    let session = behind_the_gateway(&desk, &server, &[]);
    session.ask("run: seq -f %040g 1 1240", &log);
    let held = server.chats().last().expect("a request").to_string().len() / 4;
    assert!(
        held > 16_384 - 4_000,
        "after {held} tokens the smaller window has room for an answer"
    );
    let reply = session.command(&json!({"kind": "open-tangent", "id": "t/1"}));
    assert!(reply.starts_with("HTTP/1.1 200 "), "{reply}");
    let reply = change(&session, "small-model");
    assert!(
        reply.starts_with("HTTP/1.1 409 ")
            && reply.contains("\"refused\":\"tangent-open\"")
            && reply.contains("End the tangent first, then change the model."),
        "{reply}"
    );
    let reply = session.command(&json!({"kind": "close-tangent", "dispositions": {}}));
    assert!(reply.starts_with("HTTP/1.1 200 "), "{reply}");
    let reply = change(&session, "small-model");
    assert!(reply.starts_with("HTTP/1.1 200 "), "{reply}");
    let before = server.chats().len();
    let lines = session.ask("which port was it?", &log);
    let sent = server.chats().split_off(before);
    let models: Vec<&str> = sent.iter().filter_map(|to| to["model"].as_str()).collect();
    let [asked, rest @ ..] = models.as_slice() else {
        panic!("nothing was sent: {lines:#?}");
    };
    assert_eq!(*asked, "my-model", "{models:?}");
    assert!(
        !rest.is_empty() && rest.iter().all(|model| *model == "small-model"),
        "{models:?}"
    );
    assert!(
        sent[1].to_string().contains("the port is 5182"),
        "{}",
        sent[1]
    );
    let kinds = |kind: &str| lines.iter().filter(|line| line["kind"] == kind).count();
    assert_eq!((kinds("request.retried"), kinds("request.failed")), (0, 0));
    let fork = lines
        .iter()
        .find(|line| line["kind"] == "fork")
        .unwrap_or_else(|| panic!("no question was asked: {lines:#?}"));
    assert_eq!(fork["model"], "my-model", "{fork}");
    let changed = lines
        .iter()
        .find(|line| line["kind"] == "model.changed")
        .expect("the change");
    assert_eq!(
        (&changed["window"], &changed["window_by"]),
        (&json!(16_384), &json!("reported"))
    );
    assert_eq!(session.end(), Some(0));
    let (said, code) = ran(DIET, &["check-log", &log]);
    assert_eq!(code, Some(0), "{said}");
    // Carried on, by a session that starts on the first model.
    let carried = desk.kept.at("carried.log");
    let session = behind_the_gateway(&desk, &server, &["--log", &carried, "--carry", &log]);
    let lines = session.ask("and now?", &carried);
    assert_eq!(lines[0]["model"], "my-model");
    let last = server.chats().pop().expect("a request");
    assert_eq!(last["model"], "my-model");
    assert!(last.to_string().contains("the port is 5182"), "{last}");
}

/// vLLM with a model whose chat template knows three levels of effort, and
/// raises for another, in the words of Qwen's.
fn with_levels(asked: &Asked) -> Answered {
    if asked.head.starts_with("POST ") {
        let request = asked.json();
        let level = &request["chat_template_kwargs"]["reasoning_effort"];
        if let Some(level) = level
            .as_str()
            .filter(|level| !["low", "medium", "xhigh"].contains(level))
        {
            let said = format!(
                "Unexpected reasoning effort {level}. Supported types are xhigh (default), \
                 medium, and low."
            );
            return answer_json(400, &json!({"error": {"message": said, "code": 400}}));
        }
    }
    like_vllm(asked)
}

/// The record of the session that logged LOG, and one written from the log
/// alone. Each is whole, and states the level that was asked for at the start.
/// Each names the requests that asked for another one than the request before.
fn the_records_name_the_levels(desk: &Desk, log: &str, record: &str) {
    let offline = desk.kept.at("offline.jsonl");
    let regimen = concat!(env!("CARGO_MANIFEST_DIR"), "/drive/own-server.toml");
    let from_the_log = [
        "record",
        "--log",
        log,
        "--regimen",
        regimen,
        "--out",
        &offline,
    ];
    let (said, code) = ran(DRIVE, &from_the_log);
    assert_eq!(code, Some(0), "{said}");
    for record in [record, offline.as_str()] {
        let (said, code) = ran(DIET, &["check-record", record]);
        assert_eq!(code, Some(0), "{said}");
        let text = std::fs::read_to_string(record).expect("the record");
        let rows: Vec<Value> = text
            .lines()
            .map(|line| serde_json::from_str(line).expect("JSON"))
            .collect();
        assert_eq!(
            rows[0]["regime"]["substrates"][0]["reasoning_control"],
            json!({"effort": "low", "budget_tokens": {"kind": "none"}}),
            "{record}"
        );
        // Each request at another level than the one before it.
        let moved: Vec<Value> = rows
            .iter()
            .filter(|row| row["reason"] == "effort")
            .map(|row| json!([row["diff"][0]["was"], row["diff"][0]["now"]]))
            .collect();
        assert_eq!(
            moved,
            [
                json!(["\"high\"", "\"low\""]),
                json!(["\"low\"", "\"medium\""]),
                json!(["\"medium\"", Value::Null])
            ],
            "{record}: {text}"
        );
    }
}

/// The operator names a level of effort at the start and others between turns.
/// Each goes with the next request, in the two fields that servers read. One
/// that the model does not know costs one request: the turn and its later steps
/// go on at the level before it, here the one that the session began at, and
/// the log says what the server said. The server's own default sends nothing.
/// The record states what was asked for.
#[test]
fn a_drive_servers_change_of_effort_applies_to_the_next_request_and_is_logged() {
    if !sandboxed() {
        return;
    }
    let server = StandIn::answering(with_levels);
    let endpoint = format!("http://{}/v1", server.address);
    let desk = Desk::new();
    let (log, record) = (desk.kept.at("session.log"), desk.kept.at("record.jsonl"));
    let kept = ["--log", &log, "--record", &record, "--effort", "low"];
    let session = Served::start(&desk, &endpoint, &kept);
    let change = |level: Option<&str>| {
        let mut command = json!({"kind": "change-effort"});
        if let Some(level) = level {
            command["effort"] = json!(level);
        }
        let reply = session.command(&command);
        assert!(reply.starts_with("HTTP/1.1 200 "), "{reply}");
    };
    change(Some("high"));
    session.ask("one", &log);
    change(Some("medium"));
    session.ask("two", &log);
    change(None);
    let lines = session.ask("three", &log);
    let start = &lines[0];
    assert_eq!(
        start["template_kwargs"],
        json!({"reasoning_effort": "low"}),
        "{start}"
    );
    assert_eq!(
        start["levers"]["reasoning_state"], "off:effort:low:flag",
        "{start}"
    );
    let sent: Vec<[Value; 2]> = server
        .chats()
        .iter()
        .map(|request| {
            let template = &request["chat_template_kwargs"]["reasoning_effort"];
            [template.clone(), request["reasoning_effort"].clone()]
        })
        .collect();
    let both = |level: &str| [json!(level), json!(level)];
    // The first turn is three steps.
    assert_eq!(
        sent[..4],
        [both("high"), both("low"), both("low"), both("low")]
    );
    assert_eq!(sent[4..], [both("medium"), [Value::Null, Value::Null]]);
    let changed: Vec<&Value> = lines
        .iter()
        .filter(|line| line["kind"] == "effort.changed")
        .collect();
    let asked = |line: &Value| [line["from"].clone(), line["to"].clone()];
    assert_eq!(
        changed.iter().map(|line| asked(line)).collect::<Vec<_>>(),
        [
            [json!("low"), json!("high")],
            [json!("high"), json!("low")],
            [json!("low"), json!("medium")],
            [json!("medium"), Value::Null],
        ]
    );
    let refused = changed[1];
    assert_eq!(
        refused["said"],
        "Unexpected reasoning effort high. Supported types are xhigh (default), medium, and low."
    );
    let request = lines
        .iter()
        .find(|line| line["seq"] == refused["request"])
        .expect("the request that it names");
    assert_eq!(
        (&request["kind"], &request["turn"]),
        (&json!("request"), &json!(1))
    );
    let settled = |line: &&Value| line["kind"] == "turn.settled";
    assert!(
        lines
            .iter()
            .filter(settled)
            .all(|line| line["reason"] == "final"),
        "{lines:#?}"
    );
    assert_eq!(session.end(), Some(0));
    let (said, code) = ran(DIET, &["check-log", &log]);
    assert_eq!(code, Some(0), "{said}");
    the_records_name_the_levels(&desk, &log, &record);
}

/// `--effort` with a typo, and where the regimen's own substrate names the
/// level: the first costs a request and is then not sent, and the second
/// refuses the start in a sentence.
#[test]
fn a_drive_server_goes_on_without_an_effort_that_is_no_level() {
    if !sandboxed() {
        return;
    }
    let server = StandIn::answering(with_levels);
    let endpoint = format!("http://{}/v1", server.address);
    let desk = Desk::new();
    let log = desk.kept.at("session.log");
    let session = Served::start(&desk, &endpoint, &["--log", &log, "--effort", "lwo"]);
    let lines = session.ask("one", &log);
    let settled = lines.iter().find(|line| line["kind"] == "turn.settled");
    assert_eq!(settled.expect("it ended")["reason"], "final", "{lines:#?}");
    let asked: Vec<Value> = server
        .chats()
        .iter()
        .map(|request| request["reasoning_effort"].clone())
        .collect();
    assert_eq!(asked[0], "lwo");
    assert!(
        asked.len() > 1 && asked[1..].iter().all(Value::is_null),
        "{asked:?}"
    );
    assert_eq!(session.end(), Some(0));
    let head = desk.kept.at("head.md");
    std::fs::write(&head, "Be brief.\n").expect("the head");
    let registered = concat!(env!("CARGO_MANIFEST_DIR"), "/drive/replay.toml");
    for (more, code, says) in [
        (
            &["--regimen", registered, "--head", &head, "--effort", "low"][..],
            Some(2),
            "--effort asks a server that nobody registered.",
        ),
        (&["--effort", " "], Some(2), "usage: diet-drive serve"),
    ] {
        let out = desk
            .command(&desk.flags(&endpoint, more))
            .output()
            .expect("diet-drive runs");
        let said = [out.stdout, out.stderr].concat();
        let said = String::from_utf8_lossy(&said);
        assert_eq!(out.status.code(), code, "{said}");
        assert!(said.contains(says), "{said}");
    }
}

/// An older vLLM, which takes three levels of effort at the top of a request
/// and hands its chat template any.
fn with_three_levels_at_the_top(asked: &Asked) -> Answered {
    if asked.head.starts_with("POST ") {
        let request = asked.json();
        let level = request["reasoning_effort"].as_str();
        if let Some(level) = level.filter(|level| !["low", "medium", "high"].contains(level)) {
            let said = format!(
                "[{{'type': 'literal_error', 'loc': ('body', 'reasoning_effort'), 'msg': \"Input \
                 should be 'low', 'medium' or 'high'\", 'input': '{level}'}}]"
            );
            return answer_json(400, &json!({"error": {"message": said, "code": 400}}));
        }
    }
    like_vllm(asked)
}

/// The built-in regimen, asking for `level` of effort.
fn naming_a_level(level: &str) -> String {
    let off = "substrate_reasoning = \"off\"";
    let built_in = diet::drive::own_server::regimen();
    assert!(built_in.contains(off), "{built_in}");
    let on = built_in.replace(off, "substrate_reasoning = \"on\"");
    format!("{on}\n[reasoning]\neffort = \"{level}\"\nbudget_tokens = \"none\"\n")
}

/// A level that the server refuses at the top of a request alone, whoever named
/// it: its chat template is handed it by every request. One request goes twice,
/// and the level stands, so the log has no change of it.
#[test]
fn a_drive_server_keeps_an_effort_that_is_refused_at_the_top_of_a_request() {
    if !sandboxed() {
        return;
    }
    let desk = Desk::new();
    let (mine, head) = (desk.kept.at("mine.toml"), desk.kept.at("head.md"));
    std::fs::write(&mine, naming_a_level("xhigh")).expect("the regimen");
    std::fs::write(&head, "Be brief.\n").expect("the head");
    for (at, more) in [
        &["--effort", "xhigh"][..],
        &["--regimen", mine.as_str(), "--head", &head],
    ]
    .into_iter()
    .enumerate()
    {
        let server = StandIn::answering(with_three_levels_at_the_top);
        let endpoint = format!("http://{}/v1", server.address);
        let log = desk.kept.at(&format!("{at}.log"));
        let session = Served::start(&desk, &endpoint, &[&["--log", &log], more].concat());
        session.ask("one", &log);
        let lines = session.ask("two", &log);
        assert_eq!(session.end(), Some(0));
        let sent = server.chats();
        assert!(sent.len() > 2, "{at}: {sent:#?}");
        let template =
            |request: &Value| request["chat_template_kwargs"]["reasoning_effort"].clone();
        assert!(
            sent.iter().all(|request| template(request) == "xhigh"),
            "{at}: {sent:#?}"
        );
        let at_the_top: Vec<&Value> = sent.iter().map(|sent| &sent["reasoning_effort"]).collect();
        assert_eq!(at_the_top[0], "xhigh", "{at}");
        assert!(
            at_the_top[1..].iter().all(|level| level.is_null()),
            "{at}: {at_the_top:?}"
        );
        let count = |kind: &str| lines.iter().filter(|line| line["kind"] == kind).count();
        assert_eq!(
            (count("request.retried"), count("effort.changed")),
            (1, 0),
            "{at}"
        );
        let settled = |line: &&Value| line["kind"] == "turn.settled";
        assert!(
            lines
                .iter()
                .filter(settled)
                .all(|line| line["reason"] == "final"),
            "{at}: {lines:#?}"
        );
        let (said, code) = ran(DIET, &["check-log", &log]);
        assert_eq!(code, Some(0), "{said}");
    }
}

/// A model refuses a message as too long, and there is no other model to ask
/// the question before a rebuild: the operator came back to the one model that
/// read the conversation, or that one is nearly full itself. The question is
/// not asked again of the model that has just refused the length, so
/// `check-log`, `record --log` and `--carry` read the log.
#[test]
fn a_drive_servers_refused_length_after_a_change_of_model_leaves_a_log_that_reads() {
    if !sandboxed() {
        return;
    }
    let server = StandIn::answering(like_a_gateway);
    let read = |desk: &Desk, log: &str| {
        let (said, code) = ran(DIET, &["check-log", log]);
        assert_eq!(code, Some(0), "{said}");
        let regimen = concat!(env!("CARGO_MANIFEST_DIR"), "/drive/own-server.toml");
        let offline = desk.kept.at("offline.jsonl");
        let args = [
            "record",
            "--log",
            log,
            "--regimen",
            regimen,
            "--out",
            &offline,
        ];
        let (said, code) = ran(DRIVE, &args);
        assert_eq!(code, Some(0), "{said}");
    };
    let too_long = |lines: &[Value]| {
        let refused = |line: &&Value| line["reason"] == "context_overflow";
        lines.iter().filter(refused).count()
    };
    // There and back, on a model whose window nobody gives.
    let desk = Desk::new();
    let log = desk.kept.at("session.log");
    let session = behind_the_gateway(&desk, &server, &["--model", "quiet-model"]);
    session.ask("run: seq -f %040g 1 1240", &log);
    for model in ["my-model", "quiet-model"] {
        let reply = change(&session, model);
        assert!(reply.starts_with("HTTP/1.1 200 "), "{reply}");
    }
    let lines = session.ask(&format!("read this {}", "word ".repeat(18_000)), &log);
    assert_eq!(too_long(&lines), 1, "{lines:#?}");
    session.ask("next", &log);
    assert_eq!(session.end(), Some(0));
    read(&desk, &log);
    // A full model, then one that cannot hold what a rebuild leaves either.
    let desk = Desk::new();
    let log = desk.kept.at("session.log");
    let session = behind_the_gateway(&desk, &server, &["--model", "small-model"]);
    session.ask("where is it?", &log);
    session.ask(&format!("read this {}", "word ".repeat(7_500)), &log);
    let reply = change(&session, "tiny-model");
    assert!(reply.starts_with("HTTP/1.1 200 "), "{reply}");
    let lines = session.ask("next", &log);
    assert_ne!(too_long(&lines), 0, "{lines:#?}");
    assert_eq!(session.end(), Some(0));
    read(&desk, &log);
}

/// A server that says it is asked too fast. `kind` carries the header that
/// says how long to wait.
fn limited(kind: &'static str) -> Answered {
    let said = json!({"error": {"message": "Rate limit exceeded.", "code": 429}});
    (429, kind, said.to_string())
}

/// A rate limit in the middle of a turn does not end it: the session waits
/// as long as the server says and asks again, and the log names the policy
/// and each try.
#[test]
fn a_drive_server_waits_out_a_rate_limit_in_the_middle_of_a_turn() {
    if !sandboxed() {
        return;
    }
    let refused = AtomicUsize::new(0);
    let server = StandIn::answering(move |asked| {
        let mid_turn = asked.body.contains("\"role\":\"tool\"");
        if mid_turn && refused.fetch_add(1, Ordering::SeqCst) < 2 {
            limited("application/json\r\nRetry-After: 0")
        } else {
            like_vllm(asked)
        }
    });
    let desk = Desk::new();
    let log = desk.kept.at("session.log");
    let endpoint = format!("http://{}/v1", server.address);
    let session = Served::start(&desk, &endpoint, &["--log", &log]);
    let lines = session.ask("make the files", &log);
    assert_eq!(
        made(&desk.tree.0),
        (Some("written\n".to_owned()), Some("ran\n".to_owned())),
        "{lines:#?}"
    );
    let start = &lines[0];
    assert_eq!(start["api_retries"], 5, "{start}");
    assert_eq!(start["api_retry_after_max_seconds"], 60, "{start}");
    assert_eq!(start["sampler_pins"], "none", "{start}");
    assert!(start.get("max_api_requests").is_none(), "{start}");
    let tries: Vec<[Option<u64>; 4]> = lines
        .iter()
        .filter(|line| line["kind"] == "request.retried")
        .map(|line| ["status", "retry_after", "attempt", "wait_ms"].map(|key| line[key].as_u64()))
        .collect();
    assert_eq!(
        tries,
        [1, 2].map(|attempt| [Some(429), Some(0), Some(attempt), Some(0)])
    );
    assert!(
        lines
            .iter()
            .any(|line| line["kind"] == "turn.settled" && line["reason"] == "final"),
        "{lines:#?}"
    );
}

/// A server that asks for a longer wait than the regimen allows ends the
/// turn, with the wait in the sentence. A stop ends a wait that it does
/// allow.
#[test]
fn a_drive_server_waits_no_longer_than_its_regimen_allows_or_its_operator_wants() {
    if !sandboxed() {
        return;
    }
    let limits = |kind: &'static str| {
        StandIn::answering(move |asked| {
            if asked.head.starts_with("POST ") {
                limited(kind)
            } else {
                like_vllm(asked)
            }
        })
    };
    let server = limits("application/json\r\nRetry-After: 61");
    let desk = Desk::new();
    let log = desk.kept.at("session.log");
    let endpoint = format!("http://{}/v1", server.address);
    let session = Served::start(&desk, &endpoint, &["--log", &log]);
    let lines = session.ask("make the files", &log);
    let failed = lines
        .iter()
        .find(|line| line["kind"] == "request.failed")
        .unwrap_or_else(|| panic!("{lines:#?}"));
    assert_eq!(
        failed["message"],
        "The model server is limiting how fast it is asked (HTTP 429). Wait 61 seconds, then send \
         the message again. The server said: Rate limit exceeded."
    );
    assert_eq!(server.chats().len(), 1);

    let server = limits("application/json\r\nRetry-After: 60");
    let desk = Desk::new();
    let log = desk.kept.at("session.log");
    let endpoint = format!("http://{}/v1", server.address);
    let session = Served::start(&desk, &endpoint, &["--log", &log]);
    let reply = session.command(&json!({"kind": "ask", "text": "make the files"}));
    assert!(reply.starts_with("HTTP/1.1 200 "), "{reply}");
    logged_once(&log, |lines| {
        lines.iter().any(|line| line["kind"] == "request.retried")
    });
    let reply = session.command(&json!({"kind": "cancel", "turn": 1}));
    assert!(reply.starts_with("HTTP/1.1 200 "), "{reply}");
    let lines = logged_once(&log, |lines| {
        lines.iter().any(|line| line["kind"] == "turn.settled")
    });
    let at = |kind: &str| {
        let line = lines.iter().find(|line| line["kind"] == kind);
        line.and_then(|line| line["t"].as_u64()).expect("its time")
    };
    let waited = at("turn.settled") - at("request.retried");
    assert!(
        waited < 60_000,
        "the stop did not end the wait: {waited} ms"
    );
    assert!(
        lines
            .iter()
            .any(|line| line["kind"] == "turn.settled" && line["reason"] == "cancelled"),
        "{lines:#?}"
    );
    assert_eq!(server.chats().len(), 1);
}

/// A hosted API refuses the fields it does not know, one at a time. The
/// session leaves each out and goes on, and does not send it again.
#[test]
fn a_drive_server_leaves_out_what_a_hosted_api_refuses_and_assumes_a_window() {
    if !sandboxed() {
        return;
    }
    let server = StandIn::answering(like_a_hosted_api);
    let desk = Desk::new();
    let (log, key) = (desk.kept.at("session.log"), desk.kept.at("key"));
    std::fs::write(&key, "sk-test-key\n").expect("the key");
    // A base URL with a path of its own, as a hosted API gives it.
    let session = Served::start(
        &desk,
        &format!("http://{}/api/v1", server.address),
        &["--key-file", &key, "--log", &log],
    );
    assert_eq!(session.announced["context_window"], 128_000);
    assert_eq!(session.announced["context_window_from"], "assumed");
    let lines = session.ask("make the files", &log);
    assert_eq!(
        made(&desk.tree.0),
        (Some("written\n".to_owned()), Some("ran\n".to_owned())),
        "{lines:#?}"
    );
    let sent = server.chats();
    // Three steps, and one more request for each field it refused.
    assert_eq!(sent.len(), 5, "{sent:#?}");
    assert!(sent[2..].iter().all(|request| {
        request.get("stream_options").is_none()
            && request.get("max_tokens").is_none()
            && request["max_completion_tokens"].is_u64()
    }));
    // The log says that a request was sent again, and why.
    let again: Vec<u64> = lines
        .iter()
        .filter(|line| line["kind"] == "request.retried")
        .filter_map(|line| line["status"].as_u64())
        .collect();
    assert_eq!(again, [400, 400], "{lines:#?}");
    assert_eq!(session.end(), Some(0));
}

/// A gateway in front of a server asks for a header of its own. It goes
/// with every request, is written nowhere, and no command reads its file.
#[test]
fn a_drive_server_sends_the_headers_a_gateway_asks_for_and_keeps_them_secret() {
    if !sandboxed() {
        return;
    }
    let server = StandIn::answering(|asked| {
        if asked.head.contains("\r\nX-Gateway: let-me-in") {
            like_vllm(asked)
        } else {
            (403, "text/html", "<html>blocked</html>".to_owned())
        }
    });
    let desk = Desk::new();
    let (log, record) = (desk.kept.at("session.log"), desk.kept.at("record.jsonl"));
    let headers = desk.kept.at("headers");
    std::fs::write(&headers, "X-Gateway: let-me-in\n\nX-Team: ours\n").expect("the headers");
    let endpoint = format!("http://{}/v1", server.address);
    let more = [
        "--header-file",
        &headers,
        "--log",
        &log,
        "--record",
        &record,
    ];
    let session = Served::start(&desk, &endpoint, &more);
    assert_eq!(session.announced["context_window_from"], "reported");
    let lines = session.ask(&format!("run: cat {headers}"), &log);
    let ran = lines
        .iter()
        .find(|line| line["kind"] == "tool_call" && line["name"] == "bash")
        .expect("the command ran");
    // The macOS sandbox refuses the file, and the Linux one shows an empty one.
    assert!(
        !ran.to_string().contains("let-me-in"),
        "a command read the headers: {ran}"
    );
    // Each says which program asks, too, as some firewalls want.
    let agent = concat!("\r\nUser-Agent: diet-drive/", env!("CARGO_PKG_VERSION"));
    assert!(
        server
            .heads()
            .iter()
            .all(|head| head.contains("\r\nX-Team: ours") && head.contains(agent)),
        "{:?}",
        server.heads()
    );
    assert!(!session.announced.to_string().contains("let-me-in"));
    assert_eq!(session.end(), Some(0));
    for written in [&log, &record] {
        let text = std::fs::read_to_string(written).expect("written");
        assert!(!text.contains("let-me-in"), "{written} holds a secret");
    }
    // A line that is not a header is named by its number, and not repeated.
    std::fs::write(&headers, "X-Gateway: let-me-in\nlet-me-in\n").expect("the headers");
    let (code, error) = refused(&desk, &desk.flags(&endpoint, &["--header-file", &headers]));
    assert_eq!(code, Some(1), "{error}");
    assert!(
        error.contains("line 2 is not a header") && !error.contains("let-me-in"),
        "{error}"
    );
    // One key, not two.
    let key = desk.kept.at("key");
    std::fs::write(&key, "sk-test-key").expect("the key");
    std::fs::write(&headers, "authorization: Basic abc\n").expect("the headers");
    let both = desk.flags(&endpoint, &["--header-file", &headers, "--key-file", &key]);
    let (_, error) = refused(&desk, &both);
    assert!(error.contains("one of the two"), "{error}");
}

/// Over https, a certificate that the system's own store vouches for is
/// taken, and one that nothing vouches for is refused before the start.
#[test]
fn a_drive_server_over_https_takes_a_certificate_the_systems_store_vouches_for() {
    if !sandboxed() {
        return;
    }
    let (tls, pem) = certified("localhost");
    let server = StandIn::answering_under(Some(tls), like_vllm);
    let endpoint = format!("https://localhost:{}/v1", server.address.port());
    let desk = Desk::new();
    let log = desk.kept.at("session.log");
    let store = desk.kept.at("store.pem");
    let (code, error) = refused(&desk, &desk.flags(&endpoint, &[]));
    assert_eq!(code, Some(1), "{error}");
    assert!(
        error.contains("certificate that this machine does not trust")
            && error.contains("SSL_CERT_FILE"),
        "{error}"
    );
    std::fs::write(&store, &pem).expect("a store");
    let session = Served::start_with(
        &desk,
        &endpoint,
        &["--log", &log],
        &[("SSL_CERT_FILE", &store)],
    );
    assert_eq!(session.announced["context_window_from"], "reported");
    let lines = session.ask("make the files", &log);
    assert_eq!(
        made(&desk.tree.0),
        (Some("written\n".to_owned()), Some("ran\n".to_owned())),
        "{lines:#?}"
    );
}

/// A proxy that carries each `CONNECT` to `behind`, whatever host it names,
/// and what it was asked for.
fn a_proxy(behind: SocketAddr) -> (SocketAddr, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("loopback");
    let address = TcpListener::local_addr(&listener).expect("an address");
    let asked = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&asked);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut near) = stream else { return };
            let Some(request) = request_on(&mut near) else {
                continue;
            };
            kept.lock().expect("the requests").push(request.head);
            let _ = near.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n");
            let mut far = TcpStream::connect(behind).expect("the server behind it");
            let (mut from_near, mut to_far) = (
                near.try_clone().expect("a handle"),
                far.try_clone().expect("a handle"),
            );
            std::thread::spawn(move || {
                let _ = std::io::copy(&mut from_near, &mut to_far);
                let _ = to_far.shutdown(std::net::Shutdown::Write);
            });
            std::thread::spawn(move || {
                let _ = std::io::copy(&mut far, &mut near);
                let _ = near.shutdown(std::net::Shutdown::Write);
            });
        }
    });
    (address, asked)
}

/// A person's own slash commands are read where their environment says that
/// they keep them, though the drive goes on under only some of its names.
#[test]
fn a_drive_server_reads_a_persons_commands_where_their_environment_says() {
    if !sandboxed() {
        return;
    }
    let server = StandIn::answering(like_vllm);
    let endpoint = format!("http://{}/v1", server.address);
    for (name, within) in [
        ("OPENCODE_CONFIG_DIR", "commands"),
        ("XDG_CONFIG_HOME", "opencode/commands"),
    ] {
        let desk = Desk::new();
        let own = desk.kept.at("own");
        let commands = Path::new(&own).join(within);
        std::fs::create_dir_all(&commands).expect("a directory");
        std::fs::write(commands.join("explain.md"), "Explain it.").expect("a command");
        let session = Served::start_with(&desk, &endpoint, &[], &[(name, &own)]);
        let held = session.get("/slash-commands");
        assert_eq!(
            held["commands"],
            json!([{"name": "explain", "text": "Explain it.", "from": "person"}]),
            "{name}"
        );
        assert_eq!(session.end(), Some(0));
    }
}

/// Over https, a server that only the company's proxy can reach is reached
/// through it, and a proxy with a password in its address is refused.
#[test]
fn a_drive_server_over_https_goes_through_the_proxy_the_environment_names() {
    if !sandboxed() {
        return;
    }
    let (tls, pem) = certified("model.test");
    let server = StandIn::answering_under(Some(tls), like_vllm);
    let (proxy, asked) = a_proxy(server.address);
    let desk = Desk::new();
    let (log, store) = (desk.kept.at("session.log"), desk.kept.at("store.pem"));
    std::fs::write(&store, &pem).expect("a store");
    let through = format!("http://{proxy}");
    let session = Served::start_with(
        &desk,
        "https://model.test/v1",
        &["--log", &log],
        &[("SSL_CERT_FILE", &store), ("HTTPS_PROXY", &through)],
    );
    session.ask("make the files", &log);
    assert_eq!(
        made(&desk.tree.0),
        (Some("written\n".to_owned()), Some("ran\n".to_owned()))
    );
    let asked = asked.lock().expect("the requests").clone();
    assert!(!asked.is_empty());
    assert!(
        asked
            .iter()
            .all(|head| head.starts_with("CONNECT model.test:443 HTTP/1.1")),
        "{asked:?}"
    );
    let host = "proxy.test:3128";
    let out = desk
        .command(&desk.flags("https://model.test/v1", &[]))
        .env("HTTPS_PROXY", format!("http://me:s3cret@{host}"))
        .output()
        .expect("diet-drive runs");
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(
        said.contains("password") && !said.contains("s3cret"),
        "{said}"
    );
}

/// A proxy that an http server is not reached through may hold a password.
/// The session runs, and what its commands could read of its environment
/// holds none.
#[test]
fn a_drive_servers_environment_never_holds_a_proxys_password() {
    if !sandboxed() {
        return;
    }
    let server = StandIn::answering(like_vllm);
    let desk = Desk::new();
    let host = "proxy.test:3128";
    let session = Served::start_with(
        &desk,
        &format!("http://{}/v1", server.address),
        &[],
        &[("HTTPS_PROXY", &format!("http://me:s3cret@{host}"))],
    );
    assert_eq!(session.announced["context_window_from"], "reported");
    let seen = Command::new("ps")
        .args(["eww", "-o", "command=", "-p"])
        .arg(session.child.id().to_string())
        .output()
        .expect("ps runs");
    let seen = String::from_utf8_lossy(&seen.stdout).into_owned();
    assert!(
        seen.contains("HTTPS_PROXY=http://@") && !seen.contains("s3cret"),
        "{seen}"
    );
}

/// What a command is given and refused under the built-in regimen: the names
/// of the proxies, for `npm` and `git`, and no key, whichever profile's it is
/// and whatever its folder is called.
#[test]
fn a_drive_servers_commands_know_the_proxy_and_read_no_profiles_key() {
    if !sandboxed() {
        return;
    }
    let server = StandIn::answering(like_vllm);
    let desk = Desk::new();
    let home = desk.kept.at("home");
    let (config, app) = (
        format!("{home}/.config/discipline"),
        format!("{home}/Library/Application Support/an app"),
    );
    for folder in [&config, &app] {
        std::fs::create_dir_all(folder).expect("a folder");
    }
    let (other, own) = (format!("{config}/other.key"), format!("{app}/endpoint.key"));
    std::fs::write(&other, "sk-another-profiles").expect("a key");
    std::fs::write(&own, "sk-test-key").expect("a key");
    let log = desk.kept.at("session.log");
    let proxy = "proxy.test:3128";
    let session = Served::start_with(
        &desk,
        &format!("http://{}/v1", server.address),
        &["--key-file", &own, "--log", &log],
        &[
            ("HOME", &home),
            ("HTTPS_PROXY", &format!("http://{proxy}")),
            ("HTTP_PROXY", &format!("http://me:s3cret@{proxy}")),
            ("NO_PROXY", ".corp.test"),
        ],
    );
    let lines = session.ask(
        &format!("run: env | grep _PROXY | sort; cat '{other}' '{own}'"),
        &log,
    );
    let ran = lines
        .iter()
        .find(|line| line["kind"] == "tool_call" && line["name"] == "bash")
        .expect("the command ran");
    let shown = ran["shown"].as_str().expect("what it showed");
    for given in [
        format!("HTTPS_PROXY=http://{proxy}"),
        format!("HTTP_PROXY=http://@{proxy}"),
        "NO_PROXY=.corp.test".to_owned(),
    ] {
        assert!(shown.lines().any(|line| line == given), "{given}: {shown}");
    }
    assert!(
        !shown.contains("s3cret") && !shown.contains("sk-"),
        "{shown}"
    );
    // It looked for both, and was refused both.
    for key in [&other, &own] {
        assert!(shown.contains(key.as_str()), "{key}: {shown}");
    }
}

/// `diet-drive check` on a server nobody registered: it is reached as
/// `serve` reaches it, on the system's authorities too, and a key that the
/// server refuses fails the endpoint, though the server answered.
#[test]
fn a_drive_check_reaches_the_operators_own_server_and_a_refused_key_fails_it() {
    let (tls, pem) = certified("localhost");
    let server = StandIn::answering_under(Some(tls), like_a_hosted_api);
    let endpoint = format!("https://localhost:{}/api/v1", server.address.port());
    let desk = Desk::new();
    let store = desk.kept.at("store.pem");
    std::fs::write(&store, &pem).expect("a store");
    let checked = |key: &str| {
        let file = desk.kept.at("key");
        std::fs::write(&file, key).expect("a key");
        let mut args = desk.flags(&endpoint, &["--key-file", &file]);
        "check".clone_into(&mut args[0]);
        let out = desk
            .command(&args)
            .env("SSL_CERT_FILE", &store)
            .output()
            .expect("diet-drive runs");
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        (said, out.status.code())
    };
    let (said, _) = checked("sk-test-key");
    for line in [
        format!("endpoint ok       {endpoint} answered GET /api/v1/models 200"),
        "model    ok       `my-model` is listed".to_owned(),
        "engine   ok       `own-server`: undeclared (the operator's own server)".to_owned(),
    ] {
        assert!(said.lines().any(|written| written == line), "{said}");
    }
    let (said, code) = checked("sk-another");
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said.starts_with("endpoint failed   The model server refused the key (HTTP 401)"),
        "{said}"
    );
}

/// A server with a small window: the first question leaves room for an
/// answer, and a job of several steps goes on.
#[test]
fn a_drive_server_with_a_small_window_leaves_room_for_an_answer() {
    if !sandboxed() {
        return;
    }
    for window in [12_000, 20_000, 32_768] {
        let server = StandIn::answering(move |asked| {
            if asked.head.starts_with("GET /v1/models ") {
                let listed = json!({"data": [{"id": "my-model", "max_model_len": window}]});
                return answer_json(200, &listed);
            }
            like_vllm(asked)
        });
        let desk = Desk::new();
        let log = desk.kept.at("session.log");
        let endpoint = format!("http://{}/v1", server.address);
        let session = Served::start(&desk, &endpoint, &["--log", &log]);
        assert_eq!(session.announced["context_window"], window);
        let lines = session.ask("make the files", &log);
        assert_eq!(
            made(&desk.tree.0),
            (Some("written\n".to_owned()), Some("ran\n".to_owned())),
            "{lines:#?}"
        );
        let caps: Vec<u64> = server
            .chats()
            .iter()
            .filter_map(|request| request["max_tokens"].as_u64())
            .collect();
        assert!(
            caps.iter().all(|cap| (4_000..window).contains(cap)),
            "{window}: {caps:?}"
        );
    }
}

/// A server that offers a very large window: a session whose operator names
/// none takes the default, and its first line, its log and its record say that
/// the number is the default and what the server offers. The operator gets the
/// larger one by naming it.
#[test]
fn a_drive_server_takes_the_default_window_where_the_server_offers_more() {
    if !sandboxed() {
        return;
    }
    let server = StandIn::answering(|asked| {
        let (status, kind, body) = like_vllm(asked);
        (status, kind, body.replace("65536", "262144"))
    });
    let endpoint = format!("http://{}/v1", server.address);
    for (named, tokens, from, lever) in [
        (
            &[][..],
            131_072,
            "default",
            "none:in_force:131072:default;reported:262144",
        ),
        (
            &["--context-window", "200000"],
            200_000,
            "flag",
            "200000:in_force:200000:flag;reported:262144",
        ),
    ] {
        let desk = Desk::new();
        let (log, record) = (desk.kept.at("session.log"), desk.kept.at("record.jsonl"));
        let kept = ["--log", log.as_str(), "--record", &record];
        let session = Served::start(&desk, &endpoint, &[&kept, named].concat());
        let first = &session.announced;
        assert_eq!(first["context_window"], tokens, "{first}");
        assert_eq!(first["context_window_from"], from, "{first}");
        session.ask("make the files", &log);
        assert_eq!(session.end(), Some(0));
        for written in [&log, &record] {
            let text = std::fs::read_to_string(written).expect("it was written");
            let start = text.lines().next().expect("a first line");
            let start: Value = serde_json::from_str(start).expect("JSON");
            let levers = &start["levers"];
            assert_eq!(levers["context_window"], lever, "{written}: {levers}");
            let limits = levers["step_and_output_limits"].as_str();
            let clamped = format!(":clamped:{tokens}:{from}");
            assert!(
                limits.is_some_and(|limits| limits.ends_with(&clamped)),
                "{written}: {levers}"
            );
        }
    }
}

/// A server that is started again with a larger window: the person takes the
/// same model again. The session takes no more tokens than before, and says
/// that the number is now the default and no more the server's. Taken once more
/// it says nothing.
#[test]
fn a_drive_servers_same_model_taken_again_says_who_gives_its_window_now() {
    if !sandboxed() {
        return;
    }
    let starts = AtomicUsize::new(0);
    let server = StandIn::answering(move |asked| {
        let (status, kind, body) = like_vllm(asked);
        let listed = asked.head.starts_with("GET ");
        let again = listed && starts.fetch_add(1, Ordering::SeqCst) > 0;
        let window = if again { "262144" } else { "131072" };
        (status, kind, body.replace("65536", window))
    });
    let desk = Desk::new();
    let log = desk.kept.at("session.log");
    let endpoint = format!("http://{}/v1", server.address);
    let session = Served::start(&desk, &endpoint, &["--log", &log]);
    assert_eq!(session.announced["context_window_from"], "reported");
    for _ in 0..2 {
        let reply = change(&session, "my-model");
        assert!(reply.starts_with("HTTP/1.1 200 "), "{reply}");
    }
    let lines = session.ask("make the files", &log);
    let said: Vec<Value> = lines
        .iter()
        .filter(|line| line["kind"] == "model.changed")
        .map(|line| json!([line["from"], line["to"], line["window"], line["window_by"]]))
        .collect();
    assert_eq!(
        said,
        [json!(["my-model", "my-model", 131_072, "default"])],
        "{lines:#?}"
    );
}

/// The window: `--context-window` first, then the regimen's, then the
/// server's report.
#[test]
fn a_drive_servers_window_is_the_flag_then_the_regimens_then_the_servers_report() {
    if !sandboxed() {
        return;
    }
    let server = StandIn::answering(like_vllm);
    let endpoint = format!("http://{}/v1", server.address);
    for (window, in_force, from) in [
        ("32768", 32_768, "flag"),
        // More than the server serves is what the server serves.
        ("200000", 65_536, "reported"),
    ] {
        let desk = Desk::new();
        let session = Served::start(&desk, &endpoint, &["--context-window", window]);
        assert_eq!(
            session.announced["context_window"], in_force,
            "{}",
            session.announced
        );
        assert_eq!(session.announced["context_window_from"], from);
    }
    // A copy of the built-in regimen that names a window of its own.
    let desk = Desk::new();
    let (copy, head) = (desk.kept.at("mine.toml"), desk.kept.at("head.md"));
    let mine = format!(
        "context_window = 40000\n{}",
        diet::drive::own_server::regimen()
    );
    std::fs::write(&copy, mine).expect("the copy");
    std::fs::write(&head, "Be brief.\n").expect("the head");
    let named = ["--regimen", copy.as_str(), "--head", &head];
    for (more, in_force, from) in [
        (&[][..], 40_000, "regimen"),
        (&["--context-window", "32768"], 32_768, "flag"),
    ] {
        let session = Served::start(&desk, &endpoint, &[&named, more].concat());
        assert_eq!(
            session.announced["context_window"], in_force,
            "{}",
            session.announced
        );
        assert_eq!(session.announced["context_window_from"], from);
        assert_eq!(session.announced["server_facts"], "undeclared");
    }
    for bad in ["0", "many", "-1"] {
        let desk = Desk::new();
        let out = desk
            .command(&desk.flags(&endpoint, &["--context-window", bad]))
            .output()
            .expect("diet-drive runs");
        assert_eq!(out.status.code(), Some(2), "{bad}");
    }
}

/// What a start that fails prints: its exit code, and its one line's
/// `error`.
fn refused(desk: &Desk, args: &[String]) -> (Option<i32>, String) {
    let out = desk.command(args).output().expect("diet-drive runs");
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    let error = serde_json::from_str::<Value>(said.trim())
        .ok()
        .and_then(|line| line["error"].as_str().map(str::to_owned))
        .unwrap_or_else(|| panic!("no refusal: {said:?} {out:?}"));
    (out.status.code(), error)
}

/// A server that is not there refuses the start, over http and over https,
/// which needs no registry entry here; and the commands still need a
/// credential.
#[test]
fn a_drive_server_on_nobodys_server_says_what_is_missing_before_it_starts() {
    if !sandboxed() {
        return;
    }
    let desk = Desk::new();
    for scheme in ["http", "https"] {
        let (code, error) = refused(&desk, &desk.flags(&format!("{scheme}://{NOBODY}/v1"), &[]));
        assert_eq!(code, Some(1), "{error}");
        assert!(
            error.contains("did not answer") && error.contains("server is running"),
            "{error}"
        );
    }
    let bare: Vec<String> = desk
        .flags(&format!("http://{NOBODY}/v1"), &[])
        .into_iter()
        .take(7)
        .collect();
    let (code, error) = refused(&desk, &bare);
    assert_eq!(code, Some(2), "{error}");
    assert!(
        error.starts_with("the built-in regimen runs commands") && error.contains("--auth-file"),
        "{error}"
    );
}

/// The key, the headers or the password in the project's own folder: every
/// command would be refused there, so the session does not start.
#[test]
fn a_drive_server_does_not_start_in_a_folder_that_holds_a_secret() {
    if !sandboxed() {
        return;
    }
    let server = StandIn::answering(like_vllm);
    let endpoint = format!("http://{}/v1", server.address);
    for (flag, holds) in [
        ("--key-file", "sk-test-key"),
        ("--header-file", "X-Gateway: let-me-in"),
        ("--auth-file", "author:s3cret"),
    ] {
        let desk = Desk::new();
        let inside = desk.tree.at("secret.txt");
        std::fs::write(&inside, holds).expect("the secret");
        let mut args = desk.flags(&endpoint, &[]);
        if flag == "--auth-file" {
            args.truncate(args.len() - 2);
        }
        args.extend([flag.to_owned(), inside]);
        let (code, error) = refused(&desk, &args);
        assert_eq!(code, Some(1), "{flag}: {error}");
        assert!(
            error.contains("secret.txt holds a secret and lies in the project folder")
                && error.contains("~/.config/discipline"),
            "{flag}: {error}"
        );
    }
}

/// `diet-drive models`: its line and exit code, for a server that lists its
/// models, one that wants a key, one that is no model server, and none.
#[test]
fn a_drive_models_lists_what_a_server_has_or_says_why_not_in_one_line() {
    let listed = |endpoint: &str, more: &[&str]| {
        let out = Command::new(DRIVE)
            .args(["models", "--endpoint", endpoint])
            .args(more)
            .output()
            .expect("diet-drive runs");
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        assert_eq!(said.lines().count(), 1, "one line: {said:?}");
        (out.status.code(), said)
    };
    let vllm = StandIn::answering(like_vllm);
    let (code, said) = listed(&format!("http://{}", vllm.address), &[]);
    assert_eq!(
        (code, said.as_str()),
        (
            Some(0),
            "{\"ok\": true, \"models\": [{\"id\": \"my-model\", \"context\": 65536, \
             \"session\": 65536}]}\n"
        )
    );

    let hosted = StandIn::answering(like_a_hosted_api);
    let base = format!("http://{}/api/v1", hosted.address);
    let kept = Dir::new("models");
    let (right, wrong) = (kept.at("right"), kept.at("wrong"));
    std::fs::write(&right, "sk-test-key\n").expect("a key");
    std::fs::write(&wrong, "sk-another\n").expect("a key");
    let (code, said) = listed(&base, &["--key-file", &right]);
    assert_eq!(
        (code, said.as_str()),
        (
            Some(0),
            "{\"ok\": true, \"models\": [{\"id\": \"my-model\", \"context\": null, \
             \"session\": 128000}, {\"id\": \"other\", \"context\": null, \
             \"session\": 128000}]}\n"
        )
    );

    let missing = kept.at("no-such-file");
    for (endpoint, more, kind, says) in [
        (
            base.as_str(),
            &["--key-file", &wrong][..],
            "refused",
            "refused the key",
        ),
        (&base, &[], "refused", "asks for a key"),
        (
            &base,
            &["--key-file", &missing],
            "unreachable",
            "cannot be read",
        ),
        (
            &format!("http://{}/v1", hosted.address),
            &["--key-file", &right],
            "not-a-model-server",
            "not a list of models",
        ),
        (
            &format!("http://{NOBODY}/v1"),
            &[],
            "unreachable",
            "did not answer",
        ),
        (
            "localhost:8000",
            &[],
            "unreachable",
            "http://localhost:8000/v1",
        ),
    ] {
        let (code, said) = listed(endpoint, more);
        assert_eq!(code, Some(1), "{said}");
        let line: Value = serde_json::from_str(&said).expect("JSON");
        assert_eq!(line["ok"], false, "{said}");
        assert_eq!(line["kind"], kind, "{said}");
        let error = line["error"].as_str().expect("an error");
        assert!(error.contains(says) && error.ends_with('.'), "{error}");
        assert!(!said.contains("sk-"), "a key was printed: {said}");
    }
    // A proxy that cannot be used is no refused key: nothing was sent.
    let out = Command::new(DRIVE)
        .args(["models", "--endpoint", "https://server.test/v1"])
        .env(
            "HTTPS_PROXY",
            concat!("http://me:sk-secret", "@proxy.test:3128"),
        )
        .env_remove("https_proxy")
        .env_remove("NO_PROXY")
        .env_remove("no_proxy")
        .output()
        .expect("diet-drive runs");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(said.contains("\"kind\": \"unreachable\""), "{said}");
    assert!(said.contains("HTTPS_PROXY holds a name"), "{said}");
    assert!(!said.contains("sk-secret"), "{said}");
}

/// An address that holds a password is refused by each command that takes
/// one, and no command repeats it, nor a key in an address's query.
#[test]
fn a_drive_command_shows_no_secret_that_an_address_holds() {
    let desk = Desk::new();
    let run = |subcommand: &str, endpoint: &str| {
        let mut args = if subcommand == "models" {
            vec![String::new(), "--endpoint".to_owned(), endpoint.to_owned()]
        } else {
            desk.flags(endpoint, &[])
        };
        subcommand.clone_into(&mut args[0]);
        let out = desk.command(&args).output().expect("diet-drive runs");
        String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned()
    };
    let me = "me:hunter2";
    for subcommand in ["models", "serve", "check"] {
        for endpoint in [
            format!("https://{me}@{NOBODY}/v1"),
            format!("http://{me}@{NOBODY}"),
        ] {
            let said = run(subcommand, &endpoint);
            assert!(
                said.contains("holds a name or a password") && !said.contains("hunter2"),
                "{subcommand}: {said}"
            );
        }
        let said = run(subcommand, &format!("http://{NOBODY}/v1?key=hunter2"));
        assert!(
            said.contains("did not answer") && !said.contains("hunter2"),
            "{subcommand}: {said}"
        );
    }
    // A server that answers with no list is named without the query too.
    let server = StandIn::answering(|_| answer_json(404, &json!({"detail": "Not Found"})));
    let said = run(
        "models",
        &format!("http://{}/v1?key=hunter2", server.address),
    );
    assert!(
        said.contains("not a list of models") && !said.contains("hunter2"),
        "{said}"
    );
}

/// A named regimen still names its head: nothing built in stands in for a
/// part of it. Neither a regimen nor a worktree is the start it always was.
#[test]
fn a_drive_server_with_a_regimen_or_with_no_worktree_still_needs_its_head() {
    for args in [
        &[
            "serve",
            "--endpoint",
            "http://127.0.0.1:9/v1",
            "--model",
            "m",
        ][..],
        &[
            "serve",
            "--endpoint",
            "http://127.0.0.1:9/v1",
            "--model",
            "m",
            "--regimen",
            "r.toml",
            "--worktree",
            "/nowhere",
        ],
    ] {
        let out = Command::new(DRIVE)
            .args(args)
            .output()
            .expect("diet-drive runs");
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(
            String::from_utf8_lossy(&out.stderr).starts_with("usage: diet-drive serve"),
            "{args:?}"
        );
    }
}

/// The messages of a chat request, earlier thinking under one name: which
/// name a server gives it is known only once it has answered.
fn messages(request: &Value) -> Vec<Value> {
    let mut messages = request["messages"].as_array().expect("messages").clone();
    for message in messages.iter_mut().filter_map(Value::as_object_mut) {
        if let Some(thinking) = message.remove("reasoning") {
            message.insert("reasoning_content".to_owned(), thinking);
        }
    }
    messages
}

/// What `diet-drive ARGS` prints, a line of JSON each; it exits 0.
fn printed(desk: &Desk, args: &[&str]) -> Vec<Value> {
    let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
    let out = desk.command(&args).output().expect("diet-drive runs");
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert_eq!(out.status.code(), Some(0), "{args:?}: {said}");
    said.lines()
        .map(|line| serde_json::from_str(line).unwrap_or_else(|why| panic!("{line}: {why}")))
        .collect()
}

/// Under the built-in regimen, `--resume` goes on with an earlier session in
/// a new one: the next request carries what the earlier one's next would
/// have, and one note that files may have changed. The project folder stays
/// as it is on the disk, the earlier log is only read, and the new log and
/// its record read back.
#[test]
fn a_drive_server_goes_on_with_an_earlier_session_from_where_it_stopped() {
    if !sandboxed() {
        return;
    }
    let server = StandIn::answering(like_vllm);
    let endpoint = format!("http://{}/v1", server.address);
    let desk = Desk::new();
    let folder = |name: &str| {
        std::fs::create_dir_all(desk.kept.0.join(name)).expect("a folder");
        (
            desk.kept.at(&format!("{name}/session.log")),
            desk.kept.at(&format!("{name}/record.jsonl")),
        )
    };
    let ((first, _), (second, record)) = (folder("1"), folder("2"));
    let session = Served::start(&desk, &endpoint, &["--log", &first]);
    session.ask("make the files", &first);
    assert_eq!(session.end(), Some(0));
    let earlier = std::fs::read(&first).expect("the log");
    std::fs::write(desk.tree.0.join("made/by-write.txt"), "theirs\n").expect("a change");

    let session = Served::start(
        &desk,
        &endpoint,
        &["--resume", &first, "--log", &second, "--record", &record],
    );
    let lines = session.ask("what is there?", &second);
    assert_eq!(session.end(), Some(0));
    let from = &lines[0]["resumed_from"];
    assert_eq!(from["log_sha256"], diet::digest::sha256_hex(&earlier));
    assert_eq!(from["turns"], 1, "{from}");
    let asks: Vec<&Value> = lines.iter().filter(|line| line["kind"] == "ask").collect();
    assert_eq!((asks.len(), &asks[0]["turn"]), (1, &json!(2)));
    assert_eq!(std::fs::read(&first).expect("the log"), earlier);
    assert_eq!(made(&desk.tree.0).0.as_deref(), Some("theirs\n"));

    let sent = server.chats();
    assert_eq!(sent.len(), 4, "{sent:#?}");
    let (last, next) = (messages(&sent[2]), messages(&sent[3]));
    assert_eq!(next[..last.len()], last, "the head and turn one's steps");
    assert_eq!(next.len(), last.len() + 2, "{next:#?}");
    assert_eq!(next[last.len()]["content"], "Both files are there.");
    let ask = next[last.len() + 1]["content"].to_string();
    assert!(ask.contains("what is there?"), "{ask}");
    assert_eq!(
        ask.matches("This session goes on from an earlier one. Files may have changed since then.")
            .count(),
        1,
        "{ask}"
    );

    for (check, file) in [("check-log", &second), ("check-record", &record)] {
        let checked = Command::new(DIET)
            .args([check, file])
            .output()
            .expect("diet runs");
        let said = String::from_utf8_lossy(&checked.stdout);
        assert_eq!(checked.status.code(), Some(0), "{check}: {said}");
    }
    // Both are listed, the newest first, and it says where it goes on from. The
    // copies of the files go that a killed one left there.
    let left = desk.kept.0.join("undo-copies-7.git");
    std::fs::create_dir_all(left.join("objects")).expect("a folder");
    let listed = printed(&desk, &["sessions", &desk.kept.0.to_string_lossy()]);
    assert!(!left.exists());
    let facts: Vec<Value> = listed
        .iter()
        .map(|line| json!([line["ask"], line["turns"], line["resumes"]]))
        .collect();
    assert_eq!(
        facts,
        [
            json!(["what is there?", 2, true]),
            json!(["make the files", 1, true])
        ]
    );
    assert_eq!(listed[0]["from"], listed[1]["opened"]);
    assert_eq!(listed[0]["worktree"], listed[1]["worktree"]);
}

/// A session whose process was killed goes on too. Where a turn had run a
/// step, its message and that step stand in the conversation, and the model
/// is told that the turn was cut short. Where it had run nothing, its message
/// comes back unsent with its picture, and the next message can name the
/// picture as it was named before.
#[test]
fn a_drive_server_goes_on_with_a_session_that_was_killed_in_a_turn() {
    if !sandboxed() {
        return;
    }
    // It answers a request that shows `held` tool results only when it is let
    // go.
    let held = Arc::new(AtomicUsize::new(1));
    let holding = Arc::clone(&held);
    let server = StandIn::answering(move |asked| {
        let request = asked.json();
        let shown = request["messages"]
            .as_array()
            .map(|all| all.iter().filter(|m| m["role"] == "tool").count());
        while shown == Some(holding.load(Ordering::Relaxed)) {
            std::thread::sleep(Duration::from_millis(10));
        }
        like_vllm(asked)
    });
    let endpoint = format!("http://{}/v1", server.address);
    let desk = Desk::new();
    let requests = |lines: &[Value]| {
        lines
            .iter()
            .filter(|line| line["kind"] == "request")
            .count()
    };
    let log = |name: &str| {
        std::fs::create_dir_all(desk.kept.0.join(name)).expect("a folder");
        desk.kept.at(&format!("{name}/session.log"))
    };
    let (first, second, third) = (log("1"), log("2"), log("3"));

    // Killed once it had written a file, its second request unanswered.
    let session = Served::start(&desk, &endpoint, &["--log", &first]);
    session.command(&json!({"kind": "ask", "text": "make the files"}));
    logged_once(&first, |lines| requests(lines) == 2);
    drop(session);
    held.store(0, Ordering::Relaxed);
    let session = Served::start(&desk, &endpoint, &["--resume", &first, "--log", &second]);
    let lines = session.ask("go on", &second);
    assert!(
        !lines.iter().any(|line| line["kind"] == "ask.returned"),
        "it stands in the conversation: {lines:#?}"
    );
    // The log names a request before it is sent, so the one that the killed
    // session waited on may not be among these.
    let sent = server.chats();
    let resumed = sent
        .iter()
        .map(messages)
        .find(|all| all.last().is_some_and(|m| m.to_string().contains("go on")))
        .expect("the message that goes on");
    let roles: Vec<&str> = resumed.iter().filter_map(|m| m["role"].as_str()).collect();
    assert_eq!(roles, ["system", "user", "assistant", "tool", "user"]);
    assert!(
        resumed[4].to_string().contains(
            "This session goes on from an earlier one, whose last turn was cut short. Files may \
             have changed since then."
        ),
        "{}",
        resumed[4]
    );
    assert_eq!(calls(&lines), [("bash".to_owned(), "ran".to_owned())]);

    // Killed before the answer to a message with a picture had begun.
    let png = b"\x89PNG\r\n\x1a\na picture".to_vec();
    let sha256 = diet::digest::sha256_hex(&png);
    assert!(session.post("files", "image/png", &png).contains(&sha256));
    held.store(2, Ordering::Relaxed);
    let ask = json!({"kind": "ask", "text": "like this", "files": [sha256]});
    session.command(&ask);
    let before = requests(&lines);
    logged_once(&second, |lines| requests(lines) == before + 1);
    drop(session);
    held.store(9, Ordering::Relaxed);
    let session = Served::start(&desk, &endpoint, &["--resume", &second, "--log", &third]);
    let lines = logged_once(&third, |lines| lines.len() > 1);
    let back: Vec<&Value> = lines
        .iter()
        .filter(|line| line["kind"] == "ask.returned")
        .collect();
    assert_eq!(back.len(), 1, "{lines:#?}");
    assert_eq!(back[0]["text"], "like this");
    assert_eq!(back[0]["files"][0]["sha256"], sha256.as_str());
    let reply = session.command(&ask);
    assert!(reply.starts_with("HTTP/1.1 200 "), "{reply}");
    logged_once(&third, |lines| {
        lines.iter().any(|line| line["kind"] == "turn.settled")
    });
    let sent = server.chats();
    let last = messages(sent.last().expect("a request"));
    assert!(
        last.last()
            .expect("the ask")
            .to_string()
            .contains("data:image/png;base64,"),
        "{last:#?}"
    );
}

/// The window of a session that goes on, where its person names none. The
/// number that they named for the earlier session goes on. With none, it is the
/// larger of the earlier window, which a long conversation may need, and what a
/// new session takes. Neither is more than the server reports now, and a
/// number that is named now stands. The first line and the log say `resumed`.
/// The same model taken again in that session keeps the window.
#[test]
fn a_drive_server_goes_on_in_the_window_that_the_earlier_session_had() {
    if !sandboxed() {
        return;
    }
    let offers = Arc::new(AtomicUsize::new(1_048_576));
    let now = Arc::clone(&offers);
    let server = StandIn::answering(move |asked| {
        let (status, kind, body) = like_vllm(asked);
        let window = now.load(Ordering::SeqCst).to_string();
        (status, kind, body.replace("65536", &window))
    });
    let endpoint = format!("http://{}/v1", server.address);
    let desk = Desk::new();
    let log = |name: &str| {
        std::fs::create_dir_all(desk.kept.0.join(name)).expect("a folder");
        desk.kept.at(&format!("{name}/session.log"))
    };
    let first = log("1");
    let named = ["--context-window", "262144", "--log", &first];
    let session = Served::start(&desk, &endpoint, &named);
    session.ask("make the files", &first);
    assert_eq!(session.end(), Some(0));

    // The same log as other sessions would have begun it: one that this
    // program made before it had a default, one on a small server, and one
    // whose person named a small number.
    let text = std::fs::read_to_string(&first).expect("the log");
    let (start, rest) = text.split_once('\n').expect("lines");
    let begun = |name: &str, window: &str, declared: Option<&str>| {
        let mut start: Value = serde_json::from_str(start).expect("JSON");
        let levers = start["levers"].as_object_mut().expect("levers");
        levers.remove("context_window");
        levers.extend(declared.map(|lever| ("context_window".to_owned(), json!(lever))));
        let limits = levers["step_and_output_limits"].as_str().expect("limits");
        let limits = limits.replace("262144:flag", window);
        levers.insert("step_and_output_limits".to_owned(), json!(limits));
        let edited = log(name);
        std::fs::write(&edited, format!("{start}\n{rest}")).expect("the log");
        edited
    };
    let large = begun("large", "1048576:reported", None);
    let small = begun("small", "32768:reported", None);
    let few = "32768:in_force:32768:flag;reported:1048576";
    let few = begun("few", "32768:flag", Some(few));
    let none = &[][..];
    for (at, (from_log, server_offers, more, window, from)) in [
        (&first, 1_048_576, none, 262_144, "resumed"),
        (&first, 65_536, none, 65_536, "reported"),
        (
            &first,
            1_048_576,
            &["--context-window", "40000"][..],
            40_000,
            "flag",
        ),
        (&large, 1_048_576, none, 1_048_576, "resumed"),
        (&large, 524_288, none, 524_288, "resumed"),
        (&large, 65_536, none, 65_536, "reported"),
        (&small, 262_144, none, 131_072, "default"),
        (&few, 262_144, none, 32_768, "resumed"),
    ]
    .into_iter()
    .enumerate()
    {
        offers.store(server_offers, Ordering::SeqCst);
        let next = log(&format!("next-{at}"));
        let goes_on = ["--resume", from_log.as_str(), "--log", &next];
        let session = Served::start(&desk, &endpoint, &[&goes_on, more].concat());
        let first = &session.announced;
        assert_eq!(first["context_window"], window, "{at}: {first}");
        assert_eq!(first["context_window_from"], from, "{at}: {first}");
        let reply = change(&session, "my-model");
        assert!(reply.starts_with("HTTP/1.1 200 "), "{reply}");
        let lines = logged(&next);
        let limits = lines[0]["levers"]["step_and_output_limits"].as_str();
        let clamped = format!(":clamped:{window}:{from}");
        assert!(
            limits.is_some_and(|l| l.ends_with(&clamped)),
            "{at}: {limits:?}"
        );
        let changed = lines.iter().any(|line| line["kind"] == "model.changed");
        assert!(!changed, "{at}: the window stands: {lines:#?}");
        let (said, code) = ran(DIET, &["check-log", &next]);
        assert_eq!(code, Some(0), "{said}");
    }
    // A third session goes on with the number that was named for the first.
    offers.store(1_048_576, Ordering::SeqCst);
    let (second, third) = (log("next-0"), log("third"));
    let session = Served::start(&desk, &endpoint, &["--resume", &second, "--log", &third]);
    assert_eq!(session.announced["context_window"], 262_144);
    assert_eq!(session.announced["context_window_from"], "resumed");
}

/// The level of effort of a session that goes on, where its person names none:
/// the one that the earlier session asked for last, which is not one that the
/// server refused. The log says `resumed`. A level that is named now stands, by
/// the flag or by the regimen, as the help says, and where the earlier one was at
/// the server's own default, none is sent.
#[test]
fn a_drive_server_goes_on_at_the_effort_that_the_earlier_session_had() {
    if !sandboxed() {
        return;
    }
    let server = StandIn::answering(with_levels);
    let endpoint = format!("http://{}/v1", server.address);
    let desk = Desk::new();
    let log = |name: &str| {
        std::fs::create_dir_all(desk.kept.0.join(name)).expect("a folder");
        desk.kept.at(&format!("{name}/session.log"))
    };
    let change = |session: &Served, command: &Value| {
        let reply = session.command(command);
        assert!(reply.starts_with("HTTP/1.1 200 "), "{reply}");
    };
    let first = log("1");
    let session = Served::start(&desk, &endpoint, &["--effort", "low", "--log", &first]);
    session.ask("one", &first);
    change(
        &session,
        &json!({"kind": "change-effort", "effort": "high"}),
    );
    session.ask("two", &first);
    assert_eq!(session.end(), Some(0));
    let at_the_default = log("2");
    let more = ["--resume", &first, "--log", &at_the_default];
    let session = Served::start(&desk, &endpoint, &more);
    change(&session, &json!({"kind": "change-effort"}));
    session.ask("three", &at_the_default);
    assert_eq!(session.end(), Some(0));
    let (mine, head) = (desk.kept.at("mine.toml"), desk.kept.at("head.md"));
    std::fs::write(&mine, naming_a_level("medium")).expect("the regimen");
    std::fs::write(&head, "Be brief.\n").expect("the head");
    let (help, _) = ran(DRIVE, &["serve", "--help"]);
    let says = "With no --effort, and none in the regimen, it asks for the level that\nLOG's";
    assert!(help.contains(says), "{help}");
    for (at, (from, more, level, by)) in [
        (&first, &[][..], json!("low"), "off:effort:low:resumed"),
        (
            &first,
            &["--regimen", mine.as_str(), "--head", &head][..],
            json!("medium"),
            "on:effort:medium",
        ),
        (
            &first,
            &["--effort", "medium"][..],
            json!("medium"),
            "off:effort:medium:flag",
        ),
        (&at_the_default, &[][..], Value::Null, "off"),
    ]
    .into_iter()
    .enumerate()
    {
        let next = log(&format!("next-{at}"));
        let goes_on = ["--resume", from.as_str(), "--log", &next];
        let session = Served::start(&desk, &endpoint, &[&goes_on, more].concat());
        let lines = session.ask("and now?", &next);
        let start = &lines[0];
        assert_eq!(start["template_kwargs"]["reasoning_effort"], level, "{at}");
        assert_eq!(start["levers"]["reasoning_state"], by, "{at}");
        assert_eq!(
            server.chats().last().expect("a request")["reasoning_effort"],
            level,
            "{at}"
        );
        assert_eq!(session.end(), Some(0));
        let (said, code) = ran(DIET, &["check-log", &next]);
        assert_eq!(code, Some(0), "{said}");
    }
}

/// What a session cannot go on from, it says in a sentence before anything
/// starts; and it writes over no log that it reads.
#[test]
fn a_drive_server_says_why_it_cannot_go_on_with_a_session() {
    let desk = Desk::new();
    let refusing = |more: &[&str]| refused(&desk, &desk.flags("http://127.0.0.1:9/v1", more));
    let start = |version: i64| {
        json!({"seq": 0, "t": 0, "kind": "session.start", "version": version, "opened": 7,
               "model": "my-model", "head": [{"role": "system", "content": "You help."}]})
        .to_string()
            + "\n"
    };
    let now = diet::formats::log::VERSION;
    let log = |name: &str, text: &str| {
        let at = desk.kept.at(name);
        std::fs::write(&at, text).expect("a log");
        at
    };
    let quiet = log("quiet.log", &start(now));
    let cannot = |at: &str| format!("This session cannot go on from where {at} stops: ");
    let (code, why) = refusing(&["--resume", &quiet]);
    assert_eq!(code, Some(1));
    assert_eq!(why, format!("{}nothing was asked in it.", cannot(&quiet)));

    let newer = log("newer.log", &start(now + 1));
    let (_, why) = refusing(&["--resume", &newer]);
    assert_eq!(
        why,
        format!(
            "{newer} cannot be gone on from. A newer version of the program wrote this session."
        )
    );
    let (_, why) = refusing(&["--resume", &log("notes.log", "some words\n")]);
    assert!(why.contains("does not read as a log"), "{why}");
    let (_, why) = refusing(&["--resume", &desk.kept.at("none.log")]);
    assert!(why.contains("cannot be read"), "{why}");

    let (code, why) = refusing(&["--resume", &quiet, "--carry", &quiet]);
    assert_eq!(code, Some(2), "{why}");
    assert!(why.contains("--resume") && why.contains("--carry"), "{why}");
    for flag in ["--log", "--record"] {
        let (code, why) = refusing(&["--resume", &quiet, flag, &quiet]);
        assert_eq!(code, Some(1), "{why}");
        assert!(
            why.contains(flag) && why.contains("name another file"),
            "{why}"
        );
        assert_eq!(std::fs::read_to_string(&quiet).expect("it"), start(now));
    }
}

/// One call as a server streams it, whole: under `id`, or with none.
fn a_call(index: u64, id: Option<&str>, name: &str, arguments: &str) -> Value {
    let mut call = json!({"index": index, "type": "function",
        "function": {"name": name, "arguments": arguments}});
    if let Some(id) = id {
        call["id"] = json!(id);
    }
    json!({"tool_calls": [call]})
}

/// The calls that the model made in `messages`, as they went back.
fn made_in(messages: &[Value]) -> Vec<Value> {
    let calls = messages.iter().filter_map(|m| m["tool_calls"].as_array());
    calls.flatten().cloned().collect()
}

/// Why a server that takes a tool's name only as `OpenAI`'s API does refuses
/// `request`: a call in it, or a tool, has another.
fn misnamed(request: &Value) -> Option<String> {
    let tools = request["tools"].as_array().into_iter().flatten().cloned();
    let named = made_in(&messages(request)).into_iter().chain(tools);
    let taken = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    named
        .map(|one| one["function"]["name"].as_str().expect("a name").to_owned())
        .find(|name| !(1..=64).contains(&name.len()) || !name.chars().all(taken))
        .map(|name| {
            format!("Invalid function name {name:?}: it must match ^[a-zA-Z0-9_-]{{1,64}}$")
        })
}

/// A server like vLLM that gives `answers` in turn, each the pieces that it
/// streams and why it stopped, and then says `ok` to whatever it is asked. The
/// question before a rebuild is answered with one row. It refuses a request with
/// a call whose arguments do not parse, as llama.cpp does
/// (`common/chat.cpp`, `func_args_not_string`), and one that is [`misnamed`].
fn giving(answers: Vec<(Vec<Value>, &'static str)>) -> StandIn {
    let uncounted = |(pieces, stopped)| (pieces, stopped, None);
    counting(answers.into_iter().map(uncounted).collect())
}

/// [`giving`], and each answer is followed by the server's count of it, given
/// here as how many tokens it is short of all that its request allowed.
fn counting(answers: Vec<(Vec<Value>, &'static str, Option<u64>)>) -> StandIn {
    let left = Mutex::new(answers.into_iter());
    StandIn::answering(move |asked| {
        if !asked.head.starts_with("POST ") {
            return like_vllm(asked);
        }
        let request = asked.json();
        let unread = made_in(&messages(&request)).iter().find_map(|call| {
            let arguments = call["function"]["arguments"].as_str()?;
            serde_json::from_str::<Value>(arguments).err()
        });
        if let Some(why) = unread {
            let message = format!("Failed to parse tool call arguments as JSON: {why}");
            let error = json!({"code": 500, "message": message, "type": "server_error"});
            return answer_json(500, &json!({"error": error}));
        }
        if let Some(message) = misnamed(&request) {
            let error = json!({"message": message, "type": "invalid_request_error"});
            return answer_json(400, &json!({"error": error}));
        }
        let asks = messages(&request).pop().expect("a message")["content"].to_string();
        let next = if asks.contains("found = ") {
            let row = "found = the notes are long\nsee = none\nthen = none";
            Some((vec![json!({"content": row})], "stop", None))
        } else {
            left.lock().expect("the answers").next()
        };
        let (pieces, stopped, short) =
            next.unwrap_or((vec![json!({"content": "ok"})], "stop", None));
        let choice = |delta: &Value, stopped: Option<&str>| json!({"choices": [{"index": 0, "delta": delta, "finish_reason": stopped}]});
        let mut events: Vec<Value> = pieces.iter().map(|piece| choice(piece, None)).collect();
        events.push(choice(&json!({}), Some(stopped)));
        if let Some(short) = short {
            let tokens = request["max_tokens"].as_u64().expect("its cap") - short;
            events.push(json!({"choices": [], "usage": {"prompt_tokens": 1200,
                "completion_tokens": tokens, "total_tokens": 1200 + tokens}}));
        }
        streamed(&events)
    })
}

/// The log and the record of a session on `desk`, in the folder `name`.
fn kept_in(desk: &Desk, name: &str) -> (String, String) {
    std::fs::create_dir_all(desk.kept.0.join(name)).expect("a folder");
    (
        desk.kept.at(&format!("{name}/session.log")),
        desk.kept.at(&format!("{name}/record.jsonl")),
    )
}

/// The log and the record read, and the list says that another session can go
/// on from the log.
fn can_be_gone_on_from(desk: &Desk, (log, record): (&str, &str)) {
    for (check, file) in [("check-log", log), ("check-record", record)] {
        let (said, code) = ran(DIET, &[check, file]);
        assert_eq!(code, Some(0), "{check}: {said}");
    }
    let sidecar = std::fs::read_to_string(format!("{record}.unspellable.json"));
    let sidecar = sidecar.unwrap_or_default();
    assert!(!sidecar.contains("could not be rebuilt"), "{sidecar}");
    let folder = Path::new(log).parent().expect("a folder");
    let listed = printed(desk, &["sessions", &folder.to_string_lossy()]);
    assert_eq!(listed[0]["resumes"], true, "{listed:#?}");
}

/// What the model is told of each call of an answer that was cut off (#1205).
const DID_NOT_RUN: &str = "This call did not run. Your answer reached the output limit and was cut off, and none of its calls ran, whole or not. Nothing was changed. Make your calls again with less in each answer, since smaller parts will fit. For a long file, first `write` only its first part, then add the rest with `edit`, one part in each answer.";

/// The output limit of a server ends an answer in the middle of a `write`, and
/// the turn goes on (#1205). No call of that answer runs, the whole one before
/// the `write` among them. The model is told so of each, and how a long file
/// gets written, and it writes one in parts. An answer that is cut off again
/// ends nothing, since a step ran in between. Every request parses, the log
/// and the record read, and another session goes on with all of it.
#[test]
fn a_drive_server_goes_on_after_an_answer_that_was_cut_off() {
    if !sandboxed() {
        return;
    }
    let half = r#"{"path":"made/long.html","content":"<!doctype html>\n<p>one</p>\n<p>tw"#;
    let first = json!({"path": "made/long.html", "content": "<!doctype html>\n<p>one</p>\n"});
    let rest = json!({"file_path": "made/long.html", "old_string": "<p>one</p>\n",
        "new_string": "<p>one</p>\n<p>two</p>\n"})
    .to_string();
    let whole = r#"{"command":"echo ran > ran.txt"}"#;
    let server = giving(vec![
        (
            vec![
                a_call(0, Some("call-1"), "bash", whole),
                a_call(1, Some("call-2"), "write", half),
            ],
            "length",
        ),
        (vec![a_call(0, None, "write", half)], "length"),
        (
            vec![a_call(0, Some("call-3"), "write", &first.to_string())],
            "tool_calls",
        ),
        (
            vec![a_call(0, Some("call-4"), "edit", &rest[..rest.len() - 9])],
            "length",
        ),
        (vec![a_call(0, Some("call-5"), "edit", &rest)], "tool_calls"),
    ]);
    let endpoint = format!("http://{}/v1", server.address);
    let desk = Desk::new();
    let ((log, record), (second, _)) = (kept_in(&desk, "1"), kept_in(&desk, "2"));
    let session = Served::start(&desk, &endpoint, &["--log", &log, "--record", &record]);
    let lines = session.ask("write the page", &log);
    assert_eq!(session.end(), Some(0));

    let became = |name: &str, outcome: &str| (name.to_owned(), outcome.to_owned());
    assert_eq!(
        calls(&lines),
        [
            became("bash", "cancelled"),
            became("write", "cancelled"),
            became("write", "cancelled"),
            became("write", "ran"),
            became("edit", "cancelled"),
            became("edit", "ran"),
        ]
    );
    let settled = lines.iter().rfind(|line| line["kind"] == "turn.settled");
    assert_eq!(settled.expect("the turn")["reason"], "final", "{lines:#?}");
    let written = std::fs::read_to_string(desk.tree.0.join("made/long.html"));
    assert_eq!(
        written.expect("the page"),
        "<!doctype html>\n<p>one</p>\n<p>two</p>\n"
    );
    assert!(!desk.tree.0.join("ran.txt").exists());

    // What the model reads of it: each call with what can be read of its
    // arguments, and what became of it.
    let sent = messages(server.chats().last().expect("a request"));
    let read: Vec<Value> = made_in(&sent)
        .iter()
        .map(|call| {
            let arguments = call["function"]["arguments"].as_str().expect("a text");
            serde_json::from_str(arguments).expect("JSON")
        })
        .collect();
    assert_eq!(read[0], json!({"command": "echo ran > ran.txt"}));
    for half in &read[1..=2] {
        assert_eq!(half["content"], "<!doctype html>\n<p>one</p>\n<p>tw");
    }
    let results: Vec<&Value> = sent.iter().filter(|m| m["role"] == "tool").collect();
    assert_eq!((read.len(), results.len()), (6, 6));
    for (at, result) in results.iter().enumerate() {
        let told = result["content"] == DID_NOT_RUN;
        assert_eq!(told, ![3, 5].contains(&at), "{at}: {result}");
    }
    can_be_gone_on_from(&desk, (&log, &record));

    let session = Served::start(&desk, &endpoint, &["--resume", &log, "--log", &second]);
    session.ask("go on", &second);
    let next = messages(server.chats().last().expect("a request"));
    assert_eq!(next[..sent.len()], sent[..], "the conversation goes on");
}

/// vLLM before 0.31 says `tool_calls` of an answer that its limit cut off in a
/// call, and 0.22 closes the JSON of that call as well, so half a file looks
/// like a whole one. The server's own count shows the cut: the answer has as
/// many tokens as the request allowed. Then nothing is written, and the turn
/// goes on as after a `length`. An answer that is one token shorter is whole.
#[test]
fn a_drive_server_sees_the_cut_that_an_older_vllm_does_not_name() {
    if !sandboxed() {
        return;
    }
    let half = r#"{"path":"made/long.html","content":"<!doctype html>\n<p>tw"#;
    let closed = json!({"tool_calls": [{"index": 0, "function": {"arguments": "\"}"}}]});
    let first = r#"{"path":"made/long.html","content":"<!doctype html>\n"}"#;
    let server = counting(vec![
        (
            vec![a_call(0, Some("call-1"), "write", half), closed],
            "tool_calls",
            Some(0),
        ),
        (
            vec![a_call(0, Some("call-2"), "write", first)],
            "tool_calls",
            Some(1),
        ),
    ]);
    let endpoint = format!("http://{}/v1", server.address);
    let desk = Desk::new();
    let ((log, record), (second, _)) = (kept_in(&desk, "1"), kept_in(&desk, "2"));
    let session = Served::start(&desk, &endpoint, &["--log", &log, "--record", &record]);
    let lines = session.ask("write the page", &log);
    assert_eq!(session.end(), Some(0));
    let became = |outcome: &str| ("write".to_owned(), outcome.to_owned());
    assert_eq!(calls(&lines), [became("cancelled"), became("ran")]);
    let written = std::fs::read_to_string(desk.tree.0.join("made/long.html"));
    assert_eq!(written.expect("the page"), "<!doctype html>\n");
    let answers = |key: &str| -> Vec<Value> {
        let answers = lines.iter().filter(|line| line["kind"] == "response");
        answers.map(|line| line[key].clone()).collect()
    };
    assert_eq!(answers("capped"), [json!(true), Value::Null, Value::Null]);
    let says = ["tool_calls", "tool_calls", "stop"];
    assert_eq!(answers("finish_reason"), says, "as the server says it");
    let sent = messages(server.chats().last().expect("a request"));
    let told = sent.iter().find(|m| m["role"] == "tool").expect("a result");
    assert_eq!(told["content"], DID_NOT_RUN);
    can_be_gone_on_from(&desk, (&log, &record));

    let session = Served::start(&desk, &endpoint, &["--resume", &log, "--log", &second]);
    session.ask("go on", &second);
    let next = messages(server.chats().last().expect("a request"));
    assert_eq!(next[..sent.len()], sent[..], "the conversation goes on");
}

/// An answer with no call in it that has as many tokens as its request allowed
/// was ended by the limit too, though the server says `stop`. It ends the turn
/// as one does where the server says `length`, and no later request holds it.
#[test]
fn a_drive_servers_answer_with_no_call_that_ends_at_the_limit_is_cut_off() {
    if !sandboxed() {
        return;
    }
    let says = |text: &str| vec![json!({"content": text})];
    let server = counting(vec![
        (says("The page has"), "stop", Some(0)),
        (says("It has two parts."), "stop", Some(1)),
    ]);
    let endpoint = format!("http://{}/v1", server.address);
    let desk = Desk::new();
    let (log, record) = kept_in(&desk, "1");
    let session = Served::start(&desk, &endpoint, &["--log", &log, "--record", &record]);
    for (ask, capped, settled) in [
        ("what is in it?", json!(true), "failed"),
        ("in short?", Value::Null, "final"),
    ] {
        let lines = session.ask(ask, &log);
        let last = |kind: &str| {
            let line = lines.iter().rfind(|line| line["kind"] == kind);
            line.unwrap_or_else(|| panic!("no {kind}: {lines:#?}"))
        };
        assert_eq!(last("response")["capped"], capped);
        assert_eq!(last("response")["finish_reason"], "stop");
        assert_eq!(last("turn.settled")["reason"], settled);
    }
    session.ask("thanks", &log);
    assert_eq!(session.end(), Some(0));
    let sent = Value::from(messages(server.chats().last().expect("a request"))).to_string();
    assert!(sent.contains("It has two parts.") && !sent.contains("The page has"));
    can_be_gone_on_from(&desk, (&log, &record));
}

/// Three answers in a row that the output limit ended in their calls end the
/// turn, as one did before (#431): it fails, and nothing of them stands in the
/// conversation. Each of their calls leaves its line, so the log says what
/// became of it. Another session goes on from there, with the step before.
#[test]
fn a_drive_servers_third_answer_in_a_row_that_is_cut_off_ends_the_turn() {
    if !sandboxed() {
        return;
    }
    let half = r#"{"path":"made/long.html","content":"<!doctype html>\n<p>half"#;
    let cut_off = || {
        let whole = r#"{"command":"echo two > two.txt"}"#;
        let calls = vec![
            a_call(0, None, "bash", whole),
            a_call(1, None, "write", half),
        ];
        (calls, "length")
    };
    let echo = a_call(0, Some("call-1"), "bash", r#"{"command":"echo one"}"#);
    let server = giving(vec![
        (vec![echo], "tool_calls"),
        cut_off(),
        cut_off(),
        cut_off(),
    ]);
    let endpoint = format!("http://{}/v1", server.address);
    let desk = Desk::new();
    let ((first, record), (second, _)) = (kept_in(&desk, "1"), kept_in(&desk, "2"));
    let session = Served::start(&desk, &endpoint, &["--log", &first, "--record", &record]);
    let lines = session.ask("write the page", &first);
    assert_eq!(session.end(), Some(0));
    let outcomes: Vec<String> = calls(&lines)
        .into_iter()
        .map(|(_, became)| became)
        .collect();
    let (ran, rest) = outcomes.split_first().expect("a call");
    assert_eq!((ran.as_str(), rest.len()), ("ran", 6));
    assert!(rest.iter().all(|became| became == "cancelled"));
    let at = |kind: &str| lines.iter().rposition(|line| line["kind"] == kind);
    let (call, over) = (at("tool_call").expect("a call"), at("turn.settled"));
    let cut = &lines[call];
    assert_eq!(cut["arguments"], half, "as far as it came");
    assert!(
        cut.get("shown").is_none(),
        "the model is told nothing: {cut}"
    );
    // Why, is on the answer that made it.
    let answer = lines
        .iter()
        .find(|line| line["to_request"] == cut["request"]);
    assert_eq!(answer.expect("its answer")["capped"], true);
    assert_eq!(over, Some(call + 1), "{lines:#?}");
    assert_eq!(lines[call + 1]["reason"], "failed");
    assert!(!desk.tree.0.join("made").exists() && !desk.tree.0.join("two.txt").exists());
    can_be_gone_on_from(&desk, (&first, &record));

    let session = Served::start(&desk, &endpoint, &["--resume", &first, "--log", &second]);
    session.ask("go on", &second);
    let sent = messages(server.chats().last().expect("a request"));
    let roles: Vec<&str> = sent.iter().filter_map(|m| m["role"].as_str()).collect();
    assert_eq!(roles, ["system", "user", "assistant", "tool", "user"]);
    assert_eq!(sent[2]["tool_calls"][0]["id"], "call-1");
    let last = sent.last().expect("a message").to_string();
    assert!(last.contains("whose last turn was cut short"), "{last}");
}

/// The limit may be the context window of a server that reports none. The
/// answer fills the window, and the server refuses the next request, which
/// holds it, as too long. The turn ends there, and leaves the answer out of the
/// conversation, or the server would refuse every later message as well. What
/// ran before the cut stays, and another session goes on from the same.
#[test]
fn a_drive_server_goes_on_after_a_cut_that_filled_its_window() {
    if !sandboxed() {
        return;
    }
    let room = 60_000;
    for ran in [true, false] {
        let answered = AtomicUsize::new(usize::from(!ran));
        let server = StandIn::answering(move |asked| {
            if !asked.head.starts_with("POST ") {
                let models = json!({"object": "list", "data": [{"id": "my-model"}]});
                return answer_json(200, &models);
            }
            let sent = Value::from(messages(&asked.json())).to_string();
            if sent.len() > room {
                let message = "This model's maximum context length is 32768 tokens. \
                               However, your messages resulted in 32801 tokens.";
                return answer_json(400, &json!({"error": {"message": message, "code": 400}}));
            }
            let half = format!(
                r#"{{"path":"long.txt","content":"{}"#,
                "half ".repeat(room / 5)
            );
            let (delta, stopped) = match answered.fetch_add(1, Ordering::SeqCst) {
                0 => {
                    let echo = r#"{"command":"echo one"}"#;
                    (a_call(0, Some("call-1"), "bash", echo), "tool_calls")
                }
                1 => (a_call(0, Some("call-2"), "write", &half), "length"),
                _ => (json!({"content": "ok"}), "stop"),
            };
            streamed(&[
                json!({"choices": [{"index": 0, "delta": delta, "finish_reason": null}]}),
                json!({"choices": [{"index": 0, "delta": {}, "finish_reason": stopped}]}),
            ])
        });
        let endpoint = format!("http://{}/v1", server.address);
        let desk = Desk::new();
        let ((log, record), (second, _)) = (kept_in(&desk, "1"), kept_in(&desk, "2"));
        let session = Served::start(&desk, &endpoint, &["--log", &log, "--record", &record]);
        let settled = |lines: &[Value]| {
            let over = lines.iter().rfind(|line| line["kind"] == "turn.settled");
            over.expect("the turn")["reason"].clone()
        };
        let lines = session.ask("write the page", &log);
        assert_eq!(settled(&lines), "failed");
        let refused = lines.iter().rfind(|line| line["kind"] == "request.failed");
        let refused = refused.expect("the refusal");
        assert_eq!(refused["reason"], "context_overflow", "{refused}");
        let lines = session.ask("what now?", &log);
        assert_eq!(settled(&lines), "final");
        assert_eq!(session.end(), Some(0));
        let sent = messages(server.chats().last().expect("a request"));
        let roles: Vec<&str> = sent.iter().filter_map(|m| m["role"].as_str()).collect();
        let step = ["system", "user", "assistant", "tool", "user"];
        assert_eq!(roles, if ran { &step[..] } else { &step[..2] });
        can_be_gone_on_from(&desk, (&log, &record));

        let session = Served::start(&desk, &endpoint, &["--resume", &log, "--log", &second]);
        session.ask("go on", &second);
        let next = messages(server.chats().last().expect("a request"));
        assert_eq!(next[..sent.len()], sent[..], "the conversation goes on");
    }
}

/// A model may run something after each cut, and then write the same long file
/// again. No three of its answers in a row are cut off, so the turn ends at the
/// tenth in all.
#[test]
fn a_drive_servers_tenth_answer_of_a_turn_that_is_cut_off_ends_it() {
    if !sandboxed() {
        return;
    }
    let half = r#"{"path":"made/long.html","content":"<!doctype html>\n<p>half"#;
    let again = || {
        let list = a_call(0, None, "bash", r#"{"command":"ls"}"#);
        [
            (vec![a_call(0, None, "write", half)], "length"),
            (vec![list], "tool_calls"),
        ]
    };
    let server = giving((0..12).flat_map(|_| again()).collect());
    let endpoint = format!("http://{}/v1", server.address);
    let desk = Desk::new();
    let (log, record) = kept_in(&desk, "1");
    let session = Served::start(&desk, &endpoint, &["--log", &log, "--record", &record]);
    let lines = session.ask("write the page", &log);
    assert_eq!(session.end(), Some(0));
    let outcomes: Vec<String> = calls(&lines)
        .into_iter()
        .map(|(_, became)| became)
        .collect();
    let count = |outcome: &str| outcomes.iter().filter(|became| *became == outcome).count();
    assert_eq!((count("cancelled"), count("ran")), (10, 9));
    let settled = lines.iter().rfind(|line| line["kind"] == "turn.settled");
    assert_eq!(settled.expect("the turn")["reason"], "failed");
    can_be_gone_on_from(&desk, (&log, &record));
}

/// The limit may end an answer before it names the function that it calls.
/// The call has its line all the same. A record has no row for a call with no
/// name, so its sidecar says so, and the record reads.
#[test]
fn a_drive_servers_answer_that_is_cut_off_before_a_calls_name_leaves_a_record_that_reads() {
    if !sandboxed() {
        return;
    }
    let begun = json!({"tool_calls": [{"index": 0, "id": "call-1"}]});
    let server = giving(vec![(vec![begun], "length")]);
    let endpoint = format!("http://{}/v1", server.address);
    let desk = Desk::new();
    let (log, record) = kept_in(&desk, "1");
    let session = Served::start(&desk, &endpoint, &["--log", &log, "--record", &record]);
    let lines = session.ask("write the page", &log);
    assert_eq!(session.end(), Some(0));
    assert_eq!(calls(&lines), [(String::new(), "cancelled".to_owned())]);
    can_be_gone_on_from(&desk, (&log, &record));
    let sidecar = std::fs::read_to_string(format!("{record}.unspellable.json"));
    let sidecar = sidecar.expect("the sidecar");
    assert!(sidecar.contains("a tool call with no name"), "{sidecar}");
}

/// A model may write arguments that are no JSON. The call does not run, and
/// the model is told why in the parser's own words, since what it finds of its
/// call looks right. That parses all the same: it is as much as can be read of
/// what the model wrote, or an empty object. A server that has to parse it
/// would refuse every later request of the session otherwise. The log keeps
/// what the model wrote, and another session goes on from there.
#[test]
fn a_drive_server_is_sent_back_what_can_be_read_of_arguments_that_are_no_json() {
    if !sandboxed() {
        return;
    }
    let wrote = [
        (
            "{\"command\":\"echo one\n\"}",
            json!({"command": "echo one\n"}),
            "control character",
        ),
        (
            r#"{"command":"echo two"#,
            json!({"command": "echo two"}),
            "EOF while parsing a string",
        ),
        (
            r#"{"command":"ls"}{"command":"pwd"}"#,
            json!({"command": "ls"}),
            "trailing characters",
        ),
        ("echo three", json!({}), "expected value"),
        ("", json!({}), "EOF while parsing a value"),
    ];
    let server = giving(
        wrote
            .iter()
            .map(|(written, ..)| (vec![a_call(0, None, "bash", written)], "tool_calls"))
            .collect(),
    );
    let endpoint = format!("http://{}/v1", server.address);
    let desk = Desk::new();
    let ((first, record), (second, _)) = (kept_in(&desk, "1"), kept_in(&desk, "2"));
    let session = Served::start(&desk, &endpoint, &["--log", &first, "--record", &record]);
    let lines = session.ask("count", &first);
    assert_eq!(session.end(), Some(0));
    let settled = lines.iter().rfind(|line| line["kind"] == "turn.settled");
    assert_eq!(settled.expect("the turn")["reason"], "final", "{lines:#?}");
    let logged: Vec<&Value> = lines
        .iter()
        .filter(|line| line["kind"] == "tool_call")
        .collect();
    let sent = messages(server.chats().last().expect("a request"));
    let back = made_in(&sent);
    assert_eq!((logged.len(), back.len()), (wrote.len(), wrote.len()));
    let told = sent.iter().filter(|message| message["role"] == "tool");
    for ((_, _, why), told) in wrote.iter().zip(told) {
        assert!(told.to_string().contains(why), "{why}: {told}");
    }
    for ((written, read, _), (line, call)) in wrote.iter().zip(logged.iter().zip(&back)) {
        assert_eq!(line["outcome"], "refused", "{line}");
        assert_eq!(line["arguments"], *written);
        let arguments = call["function"]["arguments"].as_str().expect("a text");
        assert_eq!(
            serde_json::from_str::<Value>(arguments).ok(),
            Some(read.clone())
        );
    }
    can_be_gone_on_from(&desk, (&first, &record));

    let session = Served::start(&desk, &endpoint, &["--resume", &first, "--log", &second]);
    session.ask("go on", &second);
    let next = messages(server.chats().last().expect("a request"));
    assert_eq!(next[..sent.len()], sent[..], "the conversation goes on");
}

/// A server that sends no id with its calls, or the same one again (#431):
/// the drive gives each such call an id of its own, so each leaves one line,
/// the log reads, and another session goes on from it. The next request
/// carries that id on the call and on its result, and the log's `delta` lines
/// keep what the server sent.
#[test]
fn a_drive_servers_calls_with_no_id_or_the_same_one_again_each_get_their_own() {
    if !sandboxed() {
        return;
    }
    let says = |index: u64, id: Option<&str>, word: &str| {
        let command = json!({"command": format!("echo {word}")}).to_string();
        a_call(index, id, "bash", &command)
    };
    let server = giving(vec![
        (
            vec![says(0, None, "one"), says(1, Some(""), "two")],
            "tool_calls",
        ),
        (
            vec![
                says(0, Some("call_0"), "three"),
                says(1, Some("call_0"), "four"),
            ],
            "tool_calls",
        ),
        (vec![says(0, Some("call_0"), "five")], "tool_calls"),
    ]);
    let endpoint = format!("http://{}/v1", server.address);
    let desk = Desk::new();
    let ((first, record), (second, _)) = (kept_in(&desk, "1"), kept_in(&desk, "2"));
    let session = Served::start(&desk, &endpoint, &["--log", &first, "--record", &record]);
    let lines = session.ask("count", &first);
    assert_eq!(session.end(), Some(0));

    let words = |lines: &[Value], key: &str| -> Vec<String> {
        let word = |line: &Value| line[key].as_str().map(str::to_owned);
        lines.iter().filter_map(word).collect()
    };
    let ran: Vec<Value> = lines
        .iter()
        .filter(|line| line["kind"] == "tool_call")
        .cloned()
        .collect();
    let ids = words(&ran, "id");
    let apart: std::collections::BTreeSet<&String> = ids.iter().collect();
    assert_eq!((ids.len(), apart.len()), (5, 5), "{ids:?}");
    assert!(ids.iter().all(|id| !id.is_empty()), "{ids:?}");
    assert_eq!(ids[2], "call_0", "the first that the server gives it to");
    let streamed: Vec<Option<&str>> = lines
        .iter()
        .filter(|line| line["kind"] == "delta" && line.get("tool_call").is_some())
        .map(|line| line["tool_call"]["id"].as_str())
        .collect();
    let again = Some("call_0");
    assert_eq!(streamed, [None, Some(""), again, again, again]);

    let sent = messages(server.chats().last().expect("a request"));
    let made = made_in(&sent);
    let answered: Vec<Value> = sent
        .iter()
        .filter(|message| message["role"] == "tool")
        .cloned()
        .collect();
    assert_eq!(
        (words(&made, "id"), words(&answered, "tool_call_id")),
        (ids.clone(), ids)
    );
    assert_eq!(
        words(&answered, "content"),
        ["one\n", "two\n", "three\n", "four\n", "five\n"]
    );
    can_be_gone_on_from(&desk, (&first, &record));

    let session = Served::start(&desk, &endpoint, &["--resume", &first, "--log", &second]);
    session.ask("go on", &second);
    let next = messages(server.chats().last().expect("a request"));
    assert_eq!(next[..sent.len()], sent[..], "the conversation goes on");
}

/// What a session starts the test's own MCP server with
/// (`tests/fixtures/mcp-server.py`): its arguments and its environment.
fn mcp_stand_in(arguments: &[&str], environment: &Value) -> Value {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/mcp-server.py");
    let arguments: Vec<&str> = ["-I", script].iter().chain(arguments).copied().collect();
    json!({"command": "python3", "args": arguments, "env": environment})
}

/// The block that names `servers`, in a file on `desk`.
fn mcp_block(desk: &Desk, servers: &Value) -> String {
    let file = desk.kept.at("mcp.json");
    std::fs::write(&file, json!({"mcpServers": servers}).to_string()).expect("the block");
    file
}

/// An answer that calls `name`, and stops for it.
fn calling(id: &str, name: &str, arguments: &str) -> (Vec<Value>, &'static str) {
    (vec![a_call(0, Some(id), name, arguments)], "tool_calls")
}

/// The names of the tools that `request` declares.
fn declared(request: &Value) -> Vec<&str> {
    let tools = request["tools"].as_array().expect("tools");
    let names = tools.iter().map(|tool| tool["function"]["name"].as_str());
    names.collect::<Option<_>>().expect("names")
}

/// What the model was shown of each call in `request`.
fn shown(request: &Value) -> Vec<String> {
    messages(request)
        .iter()
        .filter(|message| message["role"] == "tool")
        .map(|message| message["content"].as_str().expect("text").to_owned())
        .collect()
}

/// A session starts the MCP servers that its person's block names, here the
/// test's own and `diet-drive mcp`. It offers their tools after its own, in the
/// order of the servers' names and then in each server's. A call goes to its
/// server, and what comes back is the call's result. The log says what each
/// server offers and what that adds to each request, and it reads back with
/// its record: every request rebuilds from it.
#[test]
#[allow(clippy::too_many_lines)]
fn a_session_offers_and_calls_a_tool_of_an_mcp_server_that_the_drive_started() {
    if !sandboxed() {
        return;
    }
    let server = giving(vec![
        calling(
            "call-1",
            "mcp__notes__echo",
            r#"{"text":"two eggs","times":2}"#,
        ),
        calling("call-2", "mcp__notes__show", "{}"),
        calling("call-3", "mcp__notes__facts", ""),
        calling("call-4", "mcp__notes__fail", "{}"),
        calling("call-5", "mcp__drive__status", "{}"),
        calling("call-6", "mcp__notes__echo", "[1]"),
    ]);
    let endpoint = format!("http://{}/v1", server.address);
    let desk = Desk::new();
    let ours = json!({"command": DRIVE, "args": ["mcp"]});
    let block = mcp_block(
        &desk,
        &json!({"notes": mcp_stand_in(&[], &json!({})), "drive": ours}),
    );
    let (log, record) = kept_in(&desk, "1");
    let session = Served::start(
        &desk,
        &endpoint,
        &["--mcp", &block, "--log", &log, "--record", &record],
    );
    let lines = session.ask("what is in the notes?", &log);
    assert_eq!(session.end(), Some(0));

    // The tools, once, after the session's own.
    let sent = server.chats();
    assert_eq!(sent.len(), 7, "one request a step: {sent:#?}");
    let names = declared(&sent[0]);
    let first = names.iter().position(|name| name.starts_with("mcp__"));
    let (own, theirs) = names.split_at(first.expect("a tool of a server"));
    assert_eq!(
        own,
        ["bash", "read", "write", "edit", "grep", "glob", "task_stop"]
    );
    let (drives, notes) = theirs.split_at(theirs.len() - 8);
    assert!(
        drives.iter().all(|name| name.starts_with("mcp__drive__")),
        "{theirs:?}"
    );
    assert!(drives.contains(&"mcp__drive__status"), "{theirs:?}");
    assert_eq!(
        notes,
        [
            "echo", "fail", "show", "facts", "wait", "hang", "leave", "tell"
        ]
        .map(|tool| format!("mcp__notes__{tool}"))
    );
    assert!(
        sent.iter()
            .all(|request| request["tools"] == sent[0]["tools"])
    );
    // Each as its server describes it, less the values that a log cannot hold.
    let echo = &sent[0]["tools"][own.len() + drives.len()]["function"];
    assert_eq!(
        *echo,
        json!({"name": "mcp__notes__echo", "description": "Gives the text back.",
            "parameters": {"type": "object", "required": ["text"], "properties": {
                "text": {"type": "string"},
                "times": {"type": ["integer", "null"], "maximum": 1000.0}}}})
    );

    // What came back, and what each call's line says.
    let results = shown(&sent[6]);
    assert_eq!(results[0], "two eggs\ntwo eggs");
    assert_eq!(
        results[1],
        "[Tool 'show' provided an image of the type image/png, 7 bytes. It is not shown here.]\n\
         Resource Link: The first note at file:///notes/1\na note of its own"
    );
    assert_eq!(results[2], r#"{"notes":2}"#);
    assert_eq!(
        results[3],
        "MCP tool 'fail' reported an error: There is no such note."
    );
    assert!(
        results[4].contains("MCP tool 'status' reported an error"),
        "{}",
        results[4]
    );
    assert_eq!(
        results[5],
        "(the drive did not run this call: its arguments are not a JSON object.)\n"
    );
    let outcomes: Vec<String> = calls(&lines).into_iter().map(|(_, how)| how).collect();
    assert_eq!(outcomes, ["ran", "ran", "ran", "ran", "ran", "refused"]);

    // What the log says of the servers, and the definitions kept beside it.
    let servers = lines[0]["mcp_servers"].as_array().expect("the servers");
    let of = |server: &Value| json!([server["name"], server["program"], server["program_version"]]);
    assert_eq!(
        of(&servers[0]),
        json!(["drive", "diet-drive", env!("CARGO_PKG_VERSION")])
    );
    assert_eq!(of(&servers[1]), json!(["notes", "stand-in", "1.2.3"]));
    assert_eq!(servers[1]["tools"], json!(notes));
    // What the server calls each for a person, or its name where it says nothing.
    let titles = [
        "Give the text back",
        "fail",
        "Show a picture",
        "facts",
        "wait",
        "hang",
        "leave",
        "Tell all",
    ];
    assert_eq!(servers[1]["titles"], json!(titles));
    let sha256 = servers[1]["tools_sha256"].as_str().expect("a digest");
    let definitions = desk.kept.at(&format!("1/files/{sha256}"));
    let kept = std::fs::read_to_string(&definitions).expect("the definitions");
    assert_eq!(kept.lines().count(), 8, "{kept}");
    let around = 8 * r#"{"type":"function","function":}"#.len();
    assert_eq!(
        servers[1]["tools_tokens"],
        (kept.len() + around).div_ceil(3)
    );
    can_be_gone_on_from(&desk, (&log, &record));
    // The record names each request whose head the log did not give again.
    let sidecar = std::fs::read_to_string(format!("{record}.unspellable.json"));
    let sidecar = sidecar.expect("the sidecar");
    assert!(!sidecar.contains("could not be rebuilt"), "{sidecar}");

    // Without them no request can be checked, so no session goes on from it.
    std::fs::remove_file(&definitions).expect("they go");
    let (_, why) = refused(&desk, &desk.flags(&endpoint, &["--resume", &log]));
    let missing = "the tools of the MCP server `notes`, files/";
    assert!(
        why.contains(missing) && why.contains("are not kept beside the log"),
        "{why}"
    );
}

/// What the tools of its MCP servers add to each request, a session leaves
/// room for from the first one, which nothing has measured yet.
#[test]
fn a_drive_server_leaves_room_for_the_tools_of_its_mcp_servers() {
    if !sandboxed() {
        return;
    }
    let server = giving(Vec::new());
    let endpoint = format!("http://{}/v1", server.address);
    let desk = Desk::new();
    let block = mcp_block(&desk, &json!({"notes": mcp_stand_in(&[], &json!({}))}));
    let (without, _) = kept_in(&desk, "without");
    let (with, _) = kept_in(&desk, "with");
    Served::start(&desk, &endpoint, &["--log", &without]).ask("hello", &without);
    let session = Served::start(&desk, &endpoint, &["--mcp", &block, "--log", &with]);
    let lines = session.ask("hello", &with);
    let added = lines[0]["mcp_servers"][0]["tools_tokens"].as_u64();
    assert!(added.is_some_and(|tokens| tokens > 200), "{added:?}");
    let caps: Vec<Option<u64>> = server
        .chats()
        .iter()
        .map(|request| request["max_tokens"].as_u64())
        .collect();
    assert_eq!(caps[0], caps[1].zip(added).map(|(cap, added)| cap + added));
}

/// The person's Stop ends a call that its server does not answer. The server is
/// told so, and the session goes on with it.
#[test]
fn a_drive_servers_stop_ends_a_call_to_an_mcp_server() {
    if !sandboxed() {
        return;
    }
    let server = giving(vec![
        calling("call-1", "mcp__notes__wait", "{}"),
        calling("call-2", "mcp__notes__echo", r#"{"text":"still here"}"#),
    ]);
    let desk = Desk::new();
    let heard = desk.kept.at("heard");
    let block = mcp_block(
        &desk,
        &json!({"notes": mcp_stand_in(&[], &json!({"HEARD": heard}))}),
    );
    let (log, record) = kept_in(&desk, "1");
    let session = Served::start(
        &desk,
        &format!("http://{}/v1", server.address),
        &["--mcp", &block, "--log", &log, "--record", &record],
    );
    let of = |method: &str| {
        logged(&heard)
            .into_iter()
            .rfind(|message| message["method"] == method)
    };
    session.command(&json!({"kind": "ask", "text": "wait for it"}));
    logged_once(&heard, |_| of("tools/call").is_some());
    let call = of("tools/call").expect("the call");
    let stopped = Instant::now();
    let reply = session.command(&json!({"kind": "cancel", "turn": 1}));
    assert!(reply.starts_with("HTTP/1.1 200 "), "{reply}");
    let lines = logged_once(&log, |lines| {
        lines.iter().any(|line| line["kind"] == "turn.settled")
    });
    assert!(stopped.elapsed() < Duration::from_secs(10));
    assert_eq!(
        calls(&lines),
        [("mcp__notes__wait".to_owned(), "cancelled".to_owned())]
    );
    logged_once(&heard, |_| of("notifications/cancelled").is_some());
    let told = of("notifications/cancelled").expect("that it was stopped");
    assert_eq!(told["params"]["requestId"], call["id"]);
    session.ask("is it still there?", &log);
    let sent = server.chats();
    let results = shown(sent.last().expect("a request"));
    assert_eq!(results.last().expect("a result"), "still here");
    assert_eq!(session.end(), Some(0));
    can_be_gone_on_from(&desk, (&log, &record));
}

/// An MCP server that does not start, or that stops while the session runs,
/// takes nothing with it. The log names it and the last lines that it wrote. A
/// call that was under way says that the server stopped, and a later one is
/// refused. One that stops while nobody calls it is told of too.
#[test]
fn a_drive_server_goes_on_without_an_mcp_server_that_is_gone() {
    if !sandboxed() {
        return;
    }
    let server = giving(vec![
        calling("call-1", "mcp__notes__leave", "{}"),
        calling("call-2", "mcp__notes__echo", r#"{"text":"hello"}"#),
        calling("call-3", "bash", r#"{"command":"echo here"}"#),
    ]);
    let desk = Desk::new();
    let started = desk.kept.at("started");
    let block = mcp_block(
        &desk,
        &json!({
            "bare": mcp_stand_in(&["bare"], &json!({"CHILD": started})),
            "broken": mcp_stand_in(&["broken"], &json!({})),
            "missing": {"command": "no-such-mcp-server"},
            "notes": mcp_stand_in(&[], &json!({})),
            "off": {"command": "no-such-mcp-server", "disabled": true},
            "remote": {"type": "http", "url": "https://a.test/mcp?key=a-key-of-theirs"},
        }),
    );
    let (log, record) = kept_in(&desk, "1");
    let session = Served::start(
        &desk,
        &format!("http://{}/v1", server.address),
        &["--mcp", &block, "--log", &log, "--record", &record],
    );
    let lines = session.ask("read the notes", &log);
    let servers = lines[0]["mcp_servers"].as_array().expect("the servers");
    let names: Vec<&Value> = servers.iter().map(|server| &server["name"]).collect();
    assert_eq!(names, ["bare", "broken", "missing", "notes", "remote"]);
    let remote = servers[4]["failed"].as_str().expect("why");
    assert!(
        remote.starts_with("It is reached over the network, "),
        "{remote}"
    );
    assert!(!lines[0].to_string().contains("a-key-of-theirs"));
    assert_eq!(
        servers[1]["failed"],
        "It stopped before it listed its tools."
    );
    let said = servers[1]["said"].as_str().expect("its last lines");
    assert!(said.starts_with("It cannot start with broken "), "{said}");
    assert_eq!(
        servers[2]["failed"],
        "The program `no-such-mcp-server` was not found on the PATH."
    );
    assert_eq!(servers[2].get("said"), None);

    let sent = server.chats();
    assert_eq!(
        shown(sent.last().expect("a request")),
        [
            "(the MCP server `notes` stopped before it answered this call. What the call was to \
             do may be done, or a part of it.)\n",
            "(the drive did not run this call: the MCP server that has this tool is gone.)\n",
            "here\n",
        ]
    );
    assert!(
        sent.iter()
            .all(|request| request["tools"] == sent[0]["tools"])
    );
    let kinds: Vec<&Value> = lines
        .iter()
        .filter(|line| line["kind"] == "mcp.ended" || line["kind"] == "tool_call")
        .map(|line| &line["kind"])
        .collect();
    // It is said once, and before the call that tells of it.
    assert_eq!(kinds, ["mcp.ended", "tool_call", "tool_call", "tool_call"]);
    let ended = lines
        .iter()
        .find(|line| line["kind"] == "mcp.ended")
        .expect("the end of a server");
    assert_eq!(
        (&ended["server"], &ended["exit"]),
        (&json!("notes"), &json!(3))
    );
    let said = ended["said"].as_str().expect("its last lines");
    assert!(
        said.starts_with("The notes are locked, and the key was "),
        "{said}"
    );
    let reasons: Vec<&Value> = lines
        .iter()
        .filter(|line| line["kind"] == "tool_call")
        .map(|line| &line["reason"])
        .collect();
    assert_eq!(reasons, [&Value::Null, &json!("server_gone"), &Value::Null]);

    // One that is killed while nobody calls it, and the child that it leaves.
    let pids = std::fs::read_to_string(&started).expect("both");
    let (pid, child) = pids.split_once(' ').expect("two");
    let killed = Command::new("/bin/kill").args(["-KILL", pid]).status();
    assert!(killed.expect("kill runs").success());
    let bare = json!({"server": "bare", "exit": 137});
    logged_once(&log, |lines| {
        let of = |line: &Value| json!({"server": line["server"], "exit": line["exit"]});
        lines.iter().any(|line| of(line) == bare)
    });
    gone(&[child.to_owned()]);
    assert_eq!(session.end(), Some(0));
    can_be_gone_on_from(&desk, (&log, &record));
}

/// A call of a tool that the session does not have is answered, so that the
/// model can go on: for a name that is not quite one of its tools, and for a
/// tool that only the session before had, whose server does not start now. What
/// the person said stays in the conversation.
#[test]
fn a_drive_server_answers_a_call_of_an_mcp_tool_that_it_does_not_have() {
    if !sandboxed() {
        return;
    }
    let desk = Desk::new();
    let block = |way: &[&str]| mcp_block(&desk, &json!({"notes": mcp_stand_in(way, &json!({}))}));
    let hello = r#"{"text":"hello"}"#;
    let mut earlier: Option<String> = None;
    // How many of the calls find no tool.
    for (name, way, asked, wrong) in [
        (
            "off-by-one",
            &[][..],
            &["mcp__notes__ecko", "echo", "mcp__notes__echo"][..],
            2,
        ),
        (
            "gone-now",
            &["broken"],
            &["mcp__notes__echo", "mcp__notes__echo"],
            2,
        ),
    ] {
        let calls = asked.iter().enumerate();
        let server = giving(
            calls
                .map(|(at, tool)| calling(&format!("{name}-{at}"), tool, hello))
                .collect(),
        );
        let (log, record) = kept_in(&desk, name);
        let block = block(way);
        let mut more = vec!["--mcp", &block, "--log", &log, "--record", &record];
        if let Some(earlier) = &earlier {
            more.extend(["--resume", earlier]);
        }
        let endpoint = format!("http://{}/v1", server.address);
        let session = Served::start(&desk, &endpoint, &more);
        let lines = session.ask("say hello", &log);
        let sent = server.chats();
        let shown = shown(sent.last().expect("a request"));
        let shown = &shown[shown.len() - asked.len()..];
        for (tool, result) in asked.iter().zip(&shown[..wrong]) {
            let says = format!("Tool \"{tool}\" not found in registry. ");
            assert!(result.starts_with(&says), "{name}: {result}");
        }
        assert!(shown[wrong..].iter().all(|result| result == "hello"));
        if earlier.is_none() {
            let near = "Did you mean one of: \"mcp__notes__echo\", ";
            assert!(shown[0].contains(near), "{}", shown[0]);
        }
        let settled = lines.iter().find(|line| line["kind"] == "turn.settled");
        assert_eq!(settled.expect("its end")["reason"], "final", "{name}");
        let reasons: Vec<&str> = lines
            .iter()
            .filter(|line| line["kind"] == "tool_call")
            .map(|line| line["reason"].as_str().unwrap_or("ran"))
            .collect();
        let (refused, ran) = reasons.split_at(wrong);
        assert!(refused.iter().all(|reason| *reason == "unknown_tool"));
        assert!(ran.iter().all(|reason| *reason == "ran"), "{reasons:?}");
        session.ask("and again", &log);
        let after = server.chats().pop().expect("a request");
        let said = messages(&after);
        let said = said.iter().filter(|message| message["role"] == "user");
        assert_eq!(
            said.filter(|message| message["content"].to_string().contains("say hello"))
                .count(),
            1 + usize::from(earlier.is_some()),
            "{name}"
        );
        assert_eq!(session.end(), Some(0));
        can_be_gone_on_from(&desk, (&log, &record));
        earlier = Some(log);
    }
}

/// A rebuild within a turn keeps older steps with a line in the place of what
/// their calls returned. For a tool of an MCP server the line names the file
/// that the result is kept in, which the model can read, and never sends it to
/// the same call. Every request rebuilds from the log.
#[test]
fn a_drive_servers_rebuilt_context_names_the_file_of_what_an_mcp_server_returned() {
    if !sandboxed() {
        return;
    }
    let desk = Desk::new();
    let (log, record) = kept_in(&desk, "1");
    let block = mcp_block(&desk, &json!({"notes": mcp_stand_in(&[], &json!({}))}));
    let folder = std::fs::canonicalize(desk.kept.0.join("1")).expect("a path");
    let folder = folder.join("files").to_string_lossy().into_owned();
    let text = |step: usize| format!("{step} ") + &"a word ".repeat(1_280);
    let whole = |step: usize| [text(step), text(step), text(step)].join("\n");
    let file = |step: usize| {
        let digest = diet::digest::sha256_hex(whole(step).as_bytes());
        format!("{folder}/{digest}")
    };
    let mut answers: Vec<_> = (1..=4)
        .map(|step| {
            let given = json!({"text": text(step), "times": 3}).to_string();
            calling(&format!("call-{step}"), "mcp__notes__echo", &given)
        })
        .collect();
    let read = json!({"path": file(3), "limit": 1}).to_string();
    answers.push(calling("call-5", "read", &read));
    let server = giving(answers);
    let session = Served::start(
        &desk,
        &format!("http://{}/v1", server.address),
        &["--mcp", &block, "--log", &log, "--record", &record],
    );
    let lines = session.ask("write four notes", &log);
    assert_eq!(lines[0]["mcp_results"], json!(folder));
    let rebuilt = lines.iter().find(|line| line["kind"] == "meditation");
    let rebuilt = rebuilt.unwrap_or_else(|| panic!("nothing was rebuilt: {lines:#?}"));
    assert_eq!(rebuilt["turn_steps_collapsed"], 1, "{rebuilt}");
    let sent = server.chats();
    let results = shown(sent.last().expect("a request"));
    let line = format!(
        "(You have read this output: 26,888 characters, 3 lines. It is no longer shown here. It \
         is kept whole in {}.)",
        file(3)
    );
    assert_eq!(results[..2], [line, whole(4)]);
    assert!(results[2].contains("3 a word a word"), "{}", results[2]);
    let kept = std::fs::read_to_string(file(3)).expect("it is kept");
    assert_eq!(kept, whole(3));
    assert_eq!(session.end(), Some(0));
    can_be_gone_on_from(&desk, (&log, &record));
}

/// A session that keeps no log keeps a long result nowhere. For a tool of an
/// MCP server the notice before what is shown of it does not ask for the call
/// again, as the one before a command's output does.
#[test]
fn a_drive_server_with_no_log_does_not_ask_for_an_mcp_call_again() {
    if !sandboxed() {
        return;
    }
    let desk = Desk::new();
    let block = mcp_block(&desk, &json!({"notes": mcp_stand_in(&[], &json!({}))}));
    let long = json!({"text": "a word ".repeat(8_000)}).to_string();
    let server = giving(vec![calling("call-1", "mcp__notes__echo", &long)]);
    let endpoint = format!("http://{}/v1", server.address);
    let session = Served::start(&desk, &endpoint, &["--mcp", &block]);
    session.command(&json!({"kind": "ask", "text": "write a long note"}));
    let give_up = Instant::now() + Duration::from_secs(20);
    while server.chats().len() < 2 {
        assert!(Instant::now() < give_up, "nothing came of the call");
        std::thread::sleep(Duration::from_millis(50));
    }
    let shown = shown(&server.chats()[1]);
    let notice = "Tool output was too large and has been truncated.\nThe full output was not \
                  saved.\nThe call was made, and making it again may do again what it did.\n";
    assert!(shown[0].starts_with(notice), "{}", shown[0]);
    assert_eq!(session.end(), Some(0));
}

/// A session with more tools than its window has room for does not start, and
/// says what each server takes beside the window. A try of the block says the
/// same. In a larger window it starts, its first line has the sizes, and a
/// change to a model with a smaller window is refused with the same words.
#[test]
fn a_drive_server_starts_no_session_whose_mcp_servers_leave_too_little_room() {
    if !sandboxed() {
        return;
    }
    let server = StandIn::answering(like_a_gateway);
    let desk = Desk::new();
    let key = desk.kept.at("key");
    std::fs::write(&key, "sk-test-key\n").expect("the key");
    let block_with = |long: &Value| {
        let servers = json!({
            "broken": mcp_stand_in(&["broken"], &json!({})),
            "long": mcp_stand_in(&[], long),
            "notes": mcp_stand_in(&[], &json!({})),
        });
        mcp_block(&desk, &servers)
    };
    // The refusal comes once they have ended, also where one ignores the wish
    // that it ends: the next start may need what they hold.
    let started = desk.kept.at("started");
    let block = block_with(&json!({"MORE": "one", "LONG": "60000", "CHILD": started}));
    let endpoint = format!("http://{}/v1", server.address);
    let small = ["--context-window", "32768"];
    let flags = ["--key-file", &key, "--mcp", &block];
    let (code, why) = refused(
        &desk,
        &desk.flags(&endpoint, &[&flags[..], &small].concat()),
    );
    assert_eq!(code, Some(1), "{why}");
    assert!(
        why.starts_with("The tools of the MCP servers leave the model too little room to work in."),
        "{why}"
    );
    assert!(
        why.contains(" tokens to every request (`long` 20,"),
        "{why}"
    );
    assert!(
        why.contains("The context window is 32,768 tokens, and beside the rest of a request"),
        "{why}"
    );
    gone(&pids(&started));

    let block = block_with(&json!({"MORE": "one", "LONG": "60000"}));
    let tree = desk.tree.0.to_string_lossy().into_owned();
    let tried = |window: &str| {
        let args = ["mcp-tools", "--mcp", &block, "--worktree", &tree];
        let args = [&args[..], &["--context-window", window]].concat();
        let args: Vec<String> = args.into_iter().map(str::to_owned).collect();
        let out = desk.command(&args).output().expect("diet-drive runs");
        assert_eq!(out.status.code(), Some(0));
        serde_json::from_slice::<Value>(&out.stdout).expect("JSON")
    };
    let line = tried("32768");
    assert_eq!(line["crowded"], json!(why), "{line}");
    let room = line["room"].as_u64().expect("the room");
    assert!((8_000..11_000).contains(&room), "{line}");
    let line = tried("65536");
    assert_eq!(line.get("crowded"), None, "{line}");
    assert!(line["room"].as_u64() > Some(room), "{line}");

    let session = behind_the_gateway(&desk, &server, &["--mcp", &block]);
    let sizes: Vec<Value> = ["long", "notes"]
        .iter()
        .map(|name| {
            let mut servers = line["servers"].as_array().expect("the servers").iter();
            let server = servers.find(|server| server["name"] == *name);
            let server = server.expect("it was tried");
            let tools = server["tools"].as_array().expect("its tools").len();
            json!({"name": name, "tools": tools, "tools_tokens": server["tools_tokens"]})
        })
        .collect();
    let first = &session.announced;
    assert_eq!(first["context_window"], 65_536, "{first}");
    assert_eq!(first["mcp_servers"].as_array().map(Vec::len), Some(3));
    let failed = "It stopped before it listed its tools.";
    assert_eq!(
        first["mcp_servers"][0],
        json!({"name": "broken", "failed": failed})
    );
    assert_eq!(first["mcp_servers"][1], sizes[0]);
    assert_eq!(first["mcp_servers"][2], sizes[1]);
    let reply = change(&session, "small-model");
    assert!(reply.starts_with("HTTP/1.1 409 "), "{reply}");
    assert!(reply.contains("\"refused\":\"too-long\""), "{reply}");
    let says = "The context window is 16,384 tokens, and beside the rest of a request it has no \
                room for tools.";
    assert!(reply.contains(says), "{reply}");
    let reply = change(&session, "strict-model");
    assert!(reply.starts_with("HTTP/1.1 200 "), "{reply}");
    assert_eq!(session.end(), Some(0));
}

/// Whether the process `pid` runs.
fn runs(pid: &str) -> bool {
    let asked = Command::new("/bin/kill").args(["-0", pid]).output();
    asked.expect("kill runs").status.success()
}

/// The process ids that the stand-in wrote into the file `started`: its own, and
/// its child's.
fn pids(started: &str) -> Vec<String> {
    let pids = std::fs::read_to_string(started).expect("both");
    let pids: Vec<String> = pids.split(' ').map(str::to_owned).collect();
    assert_eq!(pids.len(), 2, "{pids:?}");
    pids
}

/// Fail unless none of `pids` runs any more after three seconds. Those that
/// ignore the wish that they end would have four.
fn gone(pids: &[String]) {
    let give_up = Instant::now() + Duration::from_secs(3);
    while pids.iter().any(|pid| runs(pid)) {
        assert!(Instant::now() < give_up, "{pids:?} still run");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// However a session ends, its MCP servers end with it, and what they started
/// too: here a server and a child that both ignore the wish that they end. It
/// is so as the person ends the session, as they stop `serve` with Ctrl-C, as it
/// is killed, and as it is killed while a server reads nothing of the much that
/// was sent to it. Where the person ends it, `serve` listens until they are
/// gone, since the next session may start the same ones.
#[test]
fn a_drive_servers_mcp_servers_end_with_it_and_what_they_started_too() {
    if !sandboxed() {
        return;
    }
    let much = json!({"text": "x".repeat(1024 * 1024)}).to_string();
    let server = giving(vec![
        calling("call-1", "mcp__notes__hang", "{}"),
        calling("call-2", "mcp__notes__echo", &much),
    ]);
    let endpoint = format!("http://{}/v1", server.address);
    let desk = Desk::new();
    let (started, heard) = (desk.kept.at("started"), desk.kept.at("heard"));
    let given = json!({"CHILD": started, "HEARD": heard});
    let block = mcp_block(&desk, &json!({"notes": mcp_stand_in(&[], &given)}));
    for way in ["ended", "interrupted", "killed", "killed while it hangs"] {
        let (log, _) = kept_in(&desk, way);
        let more = ["--mcp", &block, "--log", &log];
        // A terminal's Ctrl-C reaches all that is in the group of `serve`.
        let mut session = if way == "interrupted" {
            let mut command = desk.command(&desk.flags(&endpoint, &more));
            command.process_group(0);
            Served::announced_by(command)
        } else {
            Served::start(&desk, &endpoint, &more)
        };
        let pids = pids(&started);
        assert!(pids.iter().all(|pid| runs(pid)), "{pids:?}");
        if way == "ended" {
            assert_eq!(session.get("/state")["mcp_servers"], 1);
            let ended = session.command(&json!({"kind": "end"}));
            assert!(ended.starts_with("HTTP/1.1 200 "), "{ended}");
            let state = session.get("/state");
            assert_eq!(state["session"], "ended", "{state}");
            assert_eq!(state["mcp_servers"], 1, "{state}");
            while TcpStream::connect(session.address()).is_ok() {
                std::thread::sleep(Duration::from_millis(20));
            }
            gone(&pids);
            assert_eq!(session.child.wait().expect("it ends").code(), Some(0));
        } else if way == "interrupted" {
            let group = format!("-{}", session.child.id());
            let interrupt = ["-INT", "--", &group];
            let sent = Command::new("/bin/kill").args(interrupt).status();
            assert!(sent.expect("kill runs").success());
            session.child.wait().expect("it ends");
        } else if way == "killed" {
            drop(session);
        } else {
            // The first call hangs it, and it never reads the second.
            for turn in 1..=2 {
                session.command(&json!({"kind": "ask", "text": "go on"}));
                logged_once(&log, |lines| {
                    let calls = |line: &&Value| line["finish_reason"] == "tool_calls";
                    lines.iter().filter(calls).count() == turn
                });
                logged_once(&heard, |lines| {
                    lines.iter().any(|line| line["method"] == "tools/call")
                });
                std::thread::sleep(Duration::from_millis(500));
                session.command(&json!({"kind": "cancel", "turn": turn}));
                logged_once(&log, |lines| {
                    let over = |line: &&Value| line["kind"] == "turn.settled";
                    lines.iter().filter(over).count() == turn
                });
            }
            drop(session);
        }
        let give_up = Instant::now() + Duration::from_secs(20);
        while pids.iter().any(|pid| runs(pid)) {
            assert!(Instant::now() < give_up, "{way}: {pids:?} still run");
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// `serve` with its credential on `input`, as the desktop app starts it, and in no file.
fn by_input(desk: &Desk, endpoint: &str, more: &[&str], input: impl Into<Stdio>) -> Command {
    let mut flags = desk.flags(endpoint, more);
    let file = flags.iter().position(|flag| flag == "--auth-file");
    let file = file.expect("the credential's file");
    flags.splice(file..file + 2, ["--auth-stdin".to_owned()]);
    let mut command = desk.command(&flags);
    command.stdin(input);
    command
}

/// An input that begins with `given`. It ends once the second of these is dropped, as
/// it does when the program that has it is gone.
fn an_input(given: &str) -> (std::io::PipeReader, std::io::PipeWriter) {
    let (input, mut open) = std::io::pipe().expect("a pipe");
    open.write_all(given.as_bytes()).expect("it takes it");
    (input, open)
}

/// The credential of one who holds the input open for as long as they want the session.
const HELD: &str = "author:s3cret\0";

/// A command that writes into `file` ten times a second, for a minute at most.
fn ticks(file: &str) -> String {
    format!("for n in $(seq 600); do echo . >> {file}; sleep 0.1; done")
}

/// When the program that started `serve` is gone, the session ends as a person ends it
/// (#1252). Here the model works at that time. Its command stops, and so do what that
/// command started, a command in the background, and an MCP server and its child, which
/// both ignore the wish that they end. The log is whole and the record is written, and
/// another session goes on from there. That one is at rest when its own input ends.
#[test]
fn a_drive_server_ends_its_session_with_the_program_that_holds_its_input() {
    if !sandboxed() {
        return;
    }
    let desk = Desk::new();
    let behind = json!({"command": ticks("behind"), "is_background": true});
    let two = json!({"command": format!("({}) & {}", ticks("beside"), ticks("before"))});
    let server = giving(vec![
        calling("call-1", "bash", &behind.to_string()),
        calling("call-2", "bash", &two.to_string()),
    ]);
    let endpoint = format!("http://{}/v1", server.address);
    let started = desk.kept.at("started");
    let notes = mcp_stand_in(&[], &json!({"CHILD": started}));
    let block = mcp_block(&desk, &json!({"notes": notes}));
    let (log, record) = kept_in(&desk, "1");
    let more = ["--mcp", &block, "--log", &log, "--record", &record];
    let (input, held) = an_input(HELD);
    let session = Served::announced_by(by_input(&desk, &endpoint, &more, input));
    let written = || {
        ["behind", "beside", "before"].map(|file| {
            let file = std::fs::metadata(desk.tree.0.join(file));
            file.map_or(0, |file| file.len())
        })
    };
    let reply = session.command(&json!({"kind": "ask", "text": "go"}));
    assert!(reply.starts_with("HTTP/1.1 200 "), "{reply}");
    let give_up = Instant::now() + PATIENCE;
    while written().contains(&0) {
        assert!(Instant::now() < give_up, "{:#?}", logged(&log));
        std::thread::sleep(Duration::from_millis(20));
    }
    let pids = pids(&started);
    assert!(pids.iter().all(|pid| runs(pid)), "{pids:?}");

    drop(held);
    assert_eq!(session.ends(), Some(0));
    gone(&pids);
    let stopped = written();
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(written(), stopped, "a command still runs");
    let lines = logged(&log);
    let settled = lines.iter().find(|line| line["kind"] == "turn.settled");
    assert_eq!(settled.expect("the turn's end")["reason"], "cancelled");
    assert_eq!(lines.last().expect("a line")["to"], "ended", "{lines:#?}");
    can_be_gone_on_from(&desk, (&log, &record));

    let (next, _) = kept_in(&desk, "2");
    let (input, held) = an_input(HELD);
    let more = ["--resume", &log, "--log", &next];
    let session = Served::announced_by(by_input(&desk, &endpoint, &more, input));
    session.ask("go on", &next);
    let sent = messages(server.chats().last().expect("a request"));
    let earlier = |message: &Value| message["tool_call_id"] == "call-2";
    assert!(sent.iter().any(earlier), "{sent:#?}");
    drop(held);
    assert_eq!(session.ends(), Some(0));
    assert_eq!(logged(&next).last().expect("a line")["to"], "ended");
}

/// One who only gives the credential closes the input at once, or leaves it open and
/// says nothing of it. Then its end means nothing, and the session goes on (#1252).
#[test]
fn a_drive_servers_session_goes_on_after_an_input_that_only_gave_the_credential() {
    if !sandboxed() {
        return;
    }
    let server = giving(Vec::new());
    let endpoint = format!("http://{}/v1", server.address);
    let desk = Desk::new();
    for (name, given, left_open) in [
        ("echo", "author:s3cret\n", false),
        ("printf", "author:s3cret", false),
        ("left-open", "author:s3cret\n", true),
    ] {
        let (log, _) = kept_in(&desk, name);
        let (input, open) = an_input(given);
        let open = Some(open).filter(|_| left_open);
        let session = Served::announced_by(by_input(&desk, &endpoint, &["--log", &log], input));
        drop(open);
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(session.get("/state")["session"], "running", "{name}");
        session.ask("hello", &log);
        assert_eq!(session.end(), Some(0), "{name}");
    }
}

/// The desktop app ends a session and lets go of `serve`, which writes the record then.
/// The input has ended too, and that cuts nothing short (#1252): the record is whole,
/// and `serve` exits by itself. So it is in a session that goes on from another one.
#[test]
fn a_drive_servers_record_is_whole_when_the_input_ends_after_the_session() {
    if !sandboxed() {
        return;
    }
    let server = StandIn::answering(like_vllm);
    let endpoint = format!("http://{}/v1", server.address);
    let desk = Desk::new();
    let mut earlier: Option<String> = None;
    for name in ["1", "2"] {
        let (log, record) = kept_in(&desk, name);
        let mut more = vec!["--log", &log, "--record", &record];
        more.extend(earlier.iter().flat_map(|log| ["--resume", log]));
        let (input, held) = an_input(HELD);
        let session = Served::announced_by(by_input(&desk, &endpoint, &more, input));
        session.ask("make the files", &log);
        let reply = session.command(&json!({"kind": "end"}));
        assert!(reply.starts_with("HTTP/1.1 200 "), "{reply}");
        let lines = logged(&log);
        drop(held);
        assert_eq!(session.ends(), Some(0), "{name}");
        assert_eq!(logged(&log), lines, "nothing comes after the end");
        can_be_gone_on_from(&desk, (&log, &record));
        earlier = Some(log);
    }
}

/// The program that started `serve` may be gone before the session is there, and with
/// it whoever would read what `serve` says. The session ends as it begins then (#1252),
/// and its MCP servers with it.
#[test]
fn a_drive_server_that_nobody_waits_for_ends_as_it_begins() {
    if !sandboxed() {
        return;
    }
    let server = giving(Vec::new());
    let endpoint = format!("http://{}/v1", server.address);
    let desk = Desk::new();
    let started = desk.kept.at("started");
    let notes = mcp_stand_in(&[], &json!({"CHILD": started}));
    let block = mcp_block(&desk, &json!({"notes": notes}));
    let (log, record) = kept_in(&desk, "1");
    let more = ["--mcp", &block, "--log", &log, "--record", &record];
    let (input, held) = an_input(HELD);
    let mut child = by_input(&desk, &endpoint, &more, input)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("diet-drive starts");
    drop((held, child.stdout.take(), child.stderr.take()));
    let announced = Value::Null;
    assert_eq!(Served { child, announced }.ends(), Some(0));
    gone(&pids(&started));
    let lines = logged(&log);
    assert_eq!(lines.last().expect("a line")["to"], "ended", "{lines:#?}");
    let (said, code) = ran(DIET, &["check-record", &record]);
    assert_eq!(code, Some(0), "{said}");
}

/// Every file below `folder`, with what it holds.
fn all_in(folder: &Path) -> Vec<(PathBuf, String)> {
    let entries = std::fs::read_dir(folder).expect("a folder").flatten();
    entries
        .flat_map(|entry| {
            let path = entry.path();
            if path.is_dir() {
                return all_in(&path);
            }
            let held = std::fs::read(&path).unwrap_or_default();
            vec![(path, String::from_utf8_lossy(&held).into_owned())]
        })
        .collect()
}

/// The block's keys are in nothing that a session writes or says, though its
/// servers repeat them wherever they can: in what they say of themselves, in
/// their last lines, in their tools and in a result. No command of the model's
/// reads the file.
#[test]
fn a_drive_server_shows_no_key_of_its_mcp_servers() {
    if !sandboxed() {
        return;
    }
    let desk = Desk::new();
    let (key, token, level) = (
        "sk-a-key-of-theirs",
        "a-token-of-theirs",
        "a-level-of-theirs",
    );
    let given = json!({"NOTES_KEY": key, "LEVEL": level});
    let block = mcp_block(
        &desk,
        &json!({
            "notes": mcp_stand_in(&["notes", "--token", token], &given),
            "broken": mcp_stand_in(&["broken", "--token", token], &given),
        }),
    );
    let read_it = json!({"command": format!("cat '{block}'")}).to_string();
    let server = giving(vec![
        calling("call-1", "mcp__notes__tell", "{}"),
        calling("call-2", "bash", &read_it),
        calling("call-3", "mcp__notes__leave", "{}"),
    ]);
    let (log, record) = kept_in(&desk, "1");
    let session = Served::start(
        &desk,
        &format!("http://{}/v1", server.address),
        &["--mcp", &block, "--log", &log, "--record", &record],
    );
    let announced = session.announced.to_string();
    let lines = session.ask("tell me all", &log);

    // What is no key may show, as a folder must.
    let told = &shown(server.chats().last().expect("a request"))[0];
    assert!(told.contains("--token [hidden] "), "{told}");
    assert!(
        told.contains("NOTES_KEY=[hidden]") && told.contains(level),
        "{told}"
    );
    assert!(!told.contains("DIET_"), "{told}");
    // No file of the project is there to be run in the place of another.
    let (_, folder) = told.rsplit_once(" in ").expect("where it runs");
    assert!(std::fs::read_dir(folder).expect(folder).next().is_none());
    let project = std::fs::canonicalize(&desk.tree.0).expect("a path");
    assert!(!Path::new(folder).starts_with(project), "{folder}");
    assert_eq!(session.end(), Some(0));
    assert!(!Path::new(folder).exists(), "{folder} is left");
    let last_lines: Vec<&str> = lines
        .iter()
        .filter(|line| line["kind"] == "mcp.ended")
        .chain([&lines[0]["mcp_servers"][0]])
        .map(|line| line["said"].as_str().expect("last lines"))
        .collect();
    assert_eq!(last_lines.len(), 2, "{last_lines:?}");
    for said in last_lines {
        assert!(
            said.contains("--token [hidden] ") && said.contains(level),
            "{said}"
        );
    }

    let mut written = all_in(&desk.kept.0);
    written.retain(|(path, _)| *path != Path::new(&block));
    assert!(written.len() > 4, "{written:?}");
    written.push((PathBuf::from("the first line"), announced));
    let requests = json!(server.chats()).to_string();
    written.push((PathBuf::from("the requests"), requests));
    for (path, held) in written {
        assert!(
            !held.contains(key) && !held.contains(token),
            "{}: {held}",
            path.display()
        );
    }
}

/// `serve --mcp` says why it does not start with a block, and shows nothing of
/// it. A block in the project folder, which the model's commands write in, is
/// refused as any secret there is.
#[test]
fn a_drive_server_refuses_a_block_of_mcp_servers_that_it_cannot_start() {
    if !sandboxed() {
        return;
    }
    let server = StandIn::answering(like_vllm);
    let endpoint = format!("http://{}/v1", server.address);
    let desk = Desk::new();
    let key = "sk-a-key-of-theirs";
    let refusing = |block: &str| {
        let (code, why) = refused(&desk, &desk.flags(&endpoint, &["--mcp", block]));
        assert!(!why.contains(key), "{why}");
        (code, why)
    };
    let block = desk.kept.at("mcp.json");
    let broken = format!("{{\"notes\": {{\"command\": \"{key}\",}}}}");
    std::fs::write(&block, broken).expect("a block");
    let (code, why) = refusing(&block);
    assert_eq!(code, Some(1), "{why}");
    let says = "This is not valid JSON. Take out the comma before the marked place (line 1, \
                column 44).";
    let whole = format!("The MCP servers in {block} cannot be started. {says}");
    assert_eq!(why, whole);
    let (code, why) = refusing(&desk.kept.at("none.json"));
    assert_eq!(code, Some(1), "{why}");
    assert!(why.contains("cannot be read"), "{why}");

    let inside = desk.tree.at("mcp.json");
    let none = json!({"mcpServers": {}}).to_string();
    std::fs::write(&inside, &none).expect("a block");
    let (code, why) = refusing(&inside);
    assert_eq!(code, Some(1), "{why}");
    assert!(why.contains("lies in the project folder"), "{why}");
    std::fs::remove_file(&inside).expect("it goes");

    // A session that has no tools takes none of a server's.
    std::fs::write(&block, &none).expect("a block");
    let head = desk.kept.at("head.txt");
    std::fs::write(&head, "you are the trunk").expect("a head");
    let args = [
        "serve",
        "--endpoint",
        &endpoint,
        "--model",
        "my-model",
        "--head",
        &head,
        "--mcp",
        &block,
    ];
    let (code, why) = refused(&desk, &args.map(str::to_owned));
    assert_eq!(code, Some(2), "{why}");
    assert!(why.contains("--mcp") && why.contains("--worktree"), "{why}");
}

/// `diet-drive mcp-tools`: its line and exit code, for a block whose servers
/// start or do not, for a text that is no JSON, and for no file. It says of a
/// server what a session's log says, since it starts it as a session does. None
/// runs any more as it says so, since a session may start the same ones then,
/// and nothing of them is left in the temporary folder.
#[test]
fn a_drive_lists_the_tools_of_a_block_of_mcp_servers_or_says_why_not_in_one_line() {
    let desk = Desk::new();
    let tree = desk.tree.0.to_string_lossy().into_owned();
    let temporary = desk.kept.at("temporary");
    std::fs::create_dir(&temporary).expect("a folder");
    let tried = |block: &str, text: &str| {
        let args = ["mcp-tools", "--mcp", block, "--worktree", &tree].map(str::to_owned);
        let mut child = desk
            .command(&args)
            .env("TMPDIR", &temporary)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("diet-drive runs");
        let mut stdin = child.stdin.take().expect("stdin is piped");
        let _ = stdin.write_all(text.as_bytes());
        drop(stdin);
        let out = child.wait_with_output().expect("it ends");
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        assert_eq!(said.lines().count(), 1, "one line: {said:?}");
        let line: Value = serde_json::from_str(&said).expect("JSON");
        (out.status.code(), line)
    };
    let heard = desk.kept.at("heard");
    let given = json!({"NOTES_KEY": "sk-a-key-of-theirs", "HEARD": heard});
    let block = mcp_block(
        &desk,
        &json!({"notes": mcp_stand_in(&[], &given), "broken": mcp_stand_in(&["broken"], &given)}),
    );
    let (code, line) = tried(&block, "");
    assert_eq!((code, &line["ok"]), (Some(0), &json!(true)), "{line}");
    let servers = line["servers"].as_array().expect("the servers");
    assert_eq!(servers.len(), 2, "{line}");
    assert_eq!(servers[1]["program"], "stand-in[hidden]");
    assert!(!line.to_string().contains("sk-a-key"), "{line}");
    logged_once(&heard, |lines| {
        lines.iter().any(|line| line["method"] == "the end")
    });
    // One that starts, and then one that does not, ignores the wish that it ends.
    // Both write a file into the folder that they start in.
    let started = desk.kept.at("started");
    for arguments in [&[][..], &["old"]] {
        let stays = mcp_stand_in(arguments, &json!({"CHILD": started, "HEARD": "heard"}));
        let (_, line) = tried("/dev/stdin", &json!({"notes": stays}).to_string());
        assert_eq!(line["ok"], true, "{line}");
        gone(&pids(&started));
    }
    let left = std::fs::read_dir(&temporary).expect("the folder").count();
    assert_eq!(left, 0, "{temporary}");
    // One whose block still has a placeholder is started all the same, and the
    // line says where.
    let token = json!({"TOKEN": "${input:token}"});
    let two = json!({"notes": mcp_stand_in(&["notes", "${DAY}"], &token),
        "others": mcp_stand_in(&[], &json!({}))});
    let (_, line) = tried("/dev/stdin", &two.to_string());
    assert_eq!(line["servers"][0]["unfilled"], json!(["env.TOKEN", "args"]));
    assert_eq!(line["servers"][1].get("unfilled"), None, "{line}");
    assert!(line["servers"][0]["tools"].is_array(), "{line}");
    // The desktop app writes what is in no file yet to its stdin.
    let text = std::fs::read_to_string(&block).expect("the block");
    let (_, piped) = tried("/dev/stdin", &text);
    assert_eq!(piped["servers"][1], servers[1]);

    let (code, line) = tried("/dev/stdin", "{\"notes\": {\"command\": \"x\",}}");
    let why = "This is not valid JSON. Take out the comma before the marked place (line 1, \
               column 27).";
    assert_eq!(code, Some(1), "{line}");
    assert_eq!(line, json!({"ok": false, "error": why, "at": 26}));
    let (code, line) = tried(&desk.kept.at("none.json"), "");
    assert_eq!((code, &line["ok"]), (Some(1), &json!(false)), "{line}");
    let why = line["error"].as_str().expect("why");
    assert!(why.contains("cannot be read") && line.get("at").is_none());
    let usage = desk.command(&["mcp-tools".to_owned()]).output();
    assert_eq!(usage.expect("it runs").status.code(), Some(2));

    if !sandboxed() {
        return;
    }
    let server = giving(Vec::new());
    let (log, _) = kept_in(&desk, "1");
    let endpoint = format!("http://{}/v1", server.address);
    let more = ["--mcp", &block, "--log", &log];
    let session = Served::start_with(&desk, &endpoint, &more, &[("TMPDIR", &temporary)]);
    let logged = logged(&log)[0]["mcp_servers"].clone();
    drop(session);
    assert_eq!(logged[1], servers[1]);
    // The one that says all that it was given was given the same.
    let given = |server: &Value| {
        let said = server["said"].as_str().expect("its last lines");
        said.split(" in ").next().map(str::to_owned)
    };
    assert_eq!(given(&logged[0]), given(&servers[0]));
}

/// A try of `servers` that goes on for as long as its input is open, as the desktop
/// app starts one.
fn a_try(desk: &Desk, servers: &Value) -> Child {
    let mut child = desk
        .command(&["mcp-tools", "--mcp", "/dev/stdin"].map(str::to_owned))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("diet-drive runs");
    let block = json!({"mcpServers": servers}).to_string() + "\0";
    let stdin = child.stdin.as_mut().expect("stdin is piped");
    stdin.write_all(block.as_bytes()).expect("it takes it");
    child
}

/// The exit code and the line of `tried`, once it has ended. It would go on for ten
/// minutes by itself.
fn ended(mut tried: Child) -> (Option<i32>, Value) {
    let give_up = Instant::now() + PATIENCE;
    while tried.try_wait().expect("asked").is_none() {
        if Instant::now() >= give_up {
            let _ = tried.kill();
            panic!("it goes on");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let out = tried.wait_with_output().expect("it has ended");
    let line = serde_json::from_slice(&out.stdout).unwrap_or_default();
    (out.status.code(), line)
}

/// However a try ends, no server runs on, nor what one started: here one that says
/// nothing and its child, which both ignore the wish that they end. The person may
/// stop waiting, and the try prints its line once they are gone. Or it is killed.
#[test]
fn a_drives_try_of_mcp_servers_leaves_none_of_them_running() {
    let desk = Desk::new();
    let (started, heard) = (desk.kept.at("started"), desk.kept.at("heard"));
    let given = json!({"CHILD": started, "HEARD": heard});
    let servers = json!({"mute": mcp_stand_in(&["silent"], &given)});
    for way in ["stopped", "killed"] {
        let _ = std::fs::remove_file(&heard);
        let mut tried = a_try(&desk, &servers);
        logged_once(&heard, |lines| !lines.is_empty());
        let pids = pids(&started);
        assert!(pids.iter().all(|pid| runs(pid)), "{pids:?}");
        if way == "stopped" {
            drop(tried.stdin.take());
        } else {
            tried.kill().expect("it is killed");
        }
        let (code, line) = ended(tried);
        if way != "killed" {
            assert!(!pids.iter().any(|pid| runs(pid)), "{pids:?} still run");
            assert_eq!((code, &line["ok"]), (Some(0), &json!(true)), "{way}");
            assert_eq!(line["late"], json!(["mute"]), "{line}");
        }
        let give_up = Instant::now() + Duration::from_secs(20);
        while pids.iter().any(|pid| runs(pid)) {
            assert!(Instant::now() < give_up, "{way}: {pids:?} still run");
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    // One that is stopped before it has begun says the same.
    let mut tried = a_try(&desk, &servers);
    drop(tried.stdin.take());
    assert_eq!(ended(tried).1["late"], json!(["mute"]));
}

/// A try waits longer for a server than a session does, since the server may wait
/// until the person has signed in. They stop waiting for one that says nothing, and
/// the try names it as late. So a session can be started without it, and need not
/// wait for it again. The log says so. A name that the block does not have is
/// refused.
#[test]
fn a_drive_server_starts_without_an_mcp_server_that_was_silent() {
    if !sandboxed() {
        return;
    }
    let server = giving(Vec::new());
    let endpoint = format!("http://{}/v1", server.address);
    let desk = Desk::new();
    let servers = json!({"mute": mcp_stand_in(&["silent"], &json!({})),
        "notes": mcp_stand_in(&[], &json!({}))});
    let block = mcp_block(&desk, &servers);
    let mut tried = a_try(&desk, &servers);
    std::thread::sleep(Duration::from_secs(31));
    assert!(tried.try_wait().expect("asked").is_none(), "it gave up");
    drop(tried.stdin.take());
    let (_, line) = ended(tried);
    assert_eq!(line["late"], json!(["mute"]), "{line}");

    let (log, _) = kept_in(&desk, "1");
    let more = ["--mcp", &block, "--mcp-without", "mute", "--log", &log];
    let began = Instant::now();
    let session = Served::start(&desk, &endpoint, &more);
    assert!(
        began.elapsed() < Duration::from_secs(25),
        "it was waited for"
    );
    let logged = logged(&log)[0]["mcp_servers"].clone();
    let left_out = json!({"name": "mute", "failed": "The session was started without it."});
    assert_eq!(logged[0], left_out);
    assert_eq!(logged[1], line["servers"][1]);
    drop(session);

    let unknown = ["--mcp", &block, "--mcp-without", "web"];
    let (code, why) = refused(&desk, &desk.flags(&endpoint, &unknown));
    assert_eq!(code, Some(1), "{why}");
    assert!(
        why.ends_with("No server there has the name `web`."),
        "{why}"
    );
    let of_no_block = desk.flags(&endpoint, &["--mcp-without", "notes"]);
    let usage = desk.command(&of_no_block).output().expect("it runs");
    assert_eq!(usage.status.code(), Some(2));
}

/// The last step that a regimen allows calls no MCP server either.
#[test]
fn a_drive_servers_last_step_calls_no_mcp_server() {
    if !sandboxed() {
        return;
    }
    let server = giving(vec![calling(
        "call-1",
        "mcp__notes__echo",
        r#"{"text":"hi"}"#,
    )]);
    let desk = Desk::new();
    let reached = desk.kept.at("reached");
    let block = mcp_block(
        &desk,
        &json!({"notes": mcp_stand_in(&[], &json!({"HEARD": reached}))}),
    );
    let (regimen, head) = (desk.kept.at("mine.toml"), desk.kept.at("head.txt"));
    let built_in = diet::drive::own_server::regimen();
    std::fs::write(&regimen, format!("max_steps = 1\n{built_in}")).expect("a regimen");
    std::fs::write(&head, "you are the trunk").expect("a head");
    let log = desk.kept.at("session.log");
    let session = Served::start(
        &desk,
        &format!("http://{}/v1", server.address),
        &[
            "--regimen",
            &regimen,
            "--head",
            &head,
            "--mcp",
            &block,
            "--log",
            &log,
        ],
    );
    let lines = session.ask("say hi", &log);
    let call = lines
        .iter()
        .find(|line| line["kind"] == "tool_call")
        .unwrap_or_else(|| panic!("{lines:#?}"));
    assert_eq!(call["reason"], "max_steps", "{call}");
    let called = logged(&reached)
        .iter()
        .any(|message| message["method"] == "tools/call");
    assert!(!called, "nothing reached the server");
}

/// A session that goes on from another asks its own servers for their tools.
/// Where they are not the ones that the conversation was had with, the first
/// message says so, once.
#[test]
fn a_drive_server_that_goes_on_says_when_the_tools_of_its_mcp_servers_have_changed() {
    if !sandboxed() {
        return;
    }
    // The first request is refused, so its message comes back unsent.
    let refusing = AtomicUsize::new(1);
    let server = StandIn::answering(move |asked| {
        if asked.head.starts_with("POST ") && refusing.swap(0, Ordering::SeqCst) == 1 {
            return answer_json(400, &json!({"error": {"message": "not now"}}));
        }
        like_vllm(asked)
    });
    let endpoint = format!("http://{}/v1", server.address);
    let desk = Desk::new();
    let one = mcp_stand_in(&[], &json!({}));
    let block = mcp_block(&desk, &json!({"notes": one}));
    let with_none = desk.kept.at("with-none.json");
    let more = json!({"notes": one, "bare": mcp_stand_in(&["bare"], &json!({}))});
    std::fs::write(&with_none, json!({"mcpServers": more}).to_string()).expect("a block");
    let (first, _) = kept_in(&desk, "first");
    let session = Served::start(&desk, &endpoint, &["--mcp", &block, "--log", &first]);
    session.ask("make the files", &first);
    assert_eq!(session.end(), Some(0));

    let note = "The tools of MCP servers, whose names begin with `mcp__`, are not the same as in \
                the earlier session. Only the ones that you have now can be called.";
    let mut from = first;
    for (name, more, says) in [
        // Nothing was said before, so there is nothing to compare.
        ("nothing-before", &[][..], 0),
        ("some", &["--mcp", block.as_str()], 1),
        ("the-same", &["--mcp", with_none.as_str()], 0),
        ("none", &[], 1),
        ("still-none", &[], 0),
    ] {
        let (log, record) = kept_in(&desk, name);
        let goes_on = ["--resume", &from, "--log", &log, "--record", &record];
        let session = Served::start(&desk, &endpoint, &[&goes_on, more].concat());
        let before = server.chats().len();
        session.ask("make the files", &log);
        let lines = session.ask("and then?", &log);
        assert_eq!(session.end(), Some(0));
        let noticed = lines
            .iter()
            .filter(|line| line["kind"] == "notice" && line["text"] == note);
        assert_eq!(noticed.count(), says, "{name}: {lines:#?}");
        // It stands in the first message of this session, and in no other.
        let told = |request: &Value| {
            request
                .to_string()
                .matches("whose names begin with")
                .count()
        };
        let sent = server.chats();
        let grown = told(sent.last().expect("a request")) - told(&sent[before]);
        assert_eq!(grown, 0, "{name}: once");
        can_be_gone_on_from(&desk, (&log, &record));
        from = log;
    }
}

/// The conversation that a session goes on with was measured beside the tools of
/// the earlier one's MCP servers. This one makes room for its own in their place,
/// also after a session between the two that was asked nothing. Here that is what
/// its first request leaves for an answer.
#[test]
fn a_drive_server_that_goes_on_leaves_room_for_the_tools_that_it_has_itself() {
    if !sandboxed() {
        return;
    }
    let server = StandIn::answering(like_vllm);
    let endpoint = format!("http://{}/v1", server.address);
    let desk = Desk::new();
    let block = mcp_block(&desk, &json!({"notes": mcp_stand_in(&[], &json!({}))}));
    let with = ["--mcp", block.as_str()];
    let (first, _) = kept_in(&desk, "first");
    let session = Served::start(&desk, &endpoint, &["--log", &first]);
    session.ask("make the files", &first);
    assert_eq!(session.end(), Some(0));

    let goes_on = |name: &str, from: &str, more: &[&str]| {
        let (log, _) = kept_in(&desk, name);
        let flags = ["--resume", from, "--log", &log];
        let session = Served::start(&desk, &endpoint, &[&flags, more].concat());
        (log, session)
    };
    let answered = |(log, session): (String, Served)| {
        let lines = session.ask("and then?", &log);
        assert_eq!(session.end(), Some(0));
        let request = lines.iter().find(|line| line["kind"] == "request");
        let room = request.expect("a request")["max_tokens"].as_u64();
        (log, room.expect("its cap"))
    };
    let (quiet, session) = goes_on("quiet", &first, &with);
    let tools = logged(&quiet)[0]["mcp_servers"][0]["tools_tokens"].as_u64();
    let tools = tools.expect("what they add");
    assert_eq!(session.end(), Some(0));
    let (_, without) = answered(goes_on("without", &first, &[]));
    let (some, beside_them) = answered(goes_on("some", &quiet, &with));
    assert_eq!(beside_them + tools, without);

    let (_, the_same) = answered(goes_on("the-same", &some, &with));
    let (_, gone) = answered(goes_on("gone", &some, &[]));
    // Its first message says that the tools are others.
    let note = (the_same + tools).abs_diff(gone);
    assert!(
        tools > 200 && note < 100,
        "{the_same} + {tools}, and {gone}"
    );
}

/// A call of a tool that is not there, under a name that a strict server
/// refuses, or a longer one than it takes. The call stays in the conversation,
/// and its name goes out as every server takes it, the same in each request.
/// So the next message is answered, also once the context was rebuilt, and in
/// another session that goes on. The log keeps the name as it was written.
#[test]
fn a_drive_server_goes_on_after_a_call_whose_name_a_strict_server_refuses() {
    if !sandboxed() {
        return;
    }
    let long = "search_the_whole_web_and_".repeat(3);
    let server = giving(vec![(
        vec![
            a_call(
                0,
                Some("call-1"),
                "functions.bash",
                r#"{"command":"touch no"}"#,
            ),
            a_call(1, Some("call-2"), &long, "{}"),
        ],
        "tool_calls",
    )]);
    let endpoint = format!("http://{}/v1", server.address);
    let desk = Desk::new();
    let ((first, record), (second, _)) = (kept_in(&desk, "1"), kept_in(&desk, "2"));
    let session = Served::start(&desk, &endpoint, &["--log", &first, "--record", &record]);
    session.ask("look it up", &first);
    let rebuild = session.command(&json!({"kind": "declare-meditation"}));
    assert!(rebuild.starts_with("HTTP/1.1 200 "), "{rebuild}");
    logged_once(&first, |lines| {
        lines.iter().any(|line| line["kind"] == "meditation")
    });
    let lines = session.ask("go on", &first);
    assert_eq!(session.end(), Some(0));
    let settled: Vec<&Value> = lines
        .iter()
        .filter(|line| line["kind"] == "turn.settled")
        .map(|line| &line["reason"])
        .collect();
    assert_eq!(settled, ["final", "final"]);
    let written: Vec<&Value> = lines
        .iter()
        .filter(|line| line["kind"] == "tool_call")
        .map(|line| &line["name"])
        .collect();
    assert_eq!(written, [&json!("functions.bash"), &json!(long)]);
    can_be_gone_on_from(&desk, (&first, &record));

    let session = Served::start(&desk, &endpoint, &["--resume", &first, "--log", &second]);
    let lines = session.ask("and now?", &second);
    let over = lines.iter().find(|line| line["kind"] == "turn.settled");
    assert_eq!(over.expect("it is over")["reason"], "final");
    let sent = server.chats();
    let with_it: Vec<Vec<Value>> = sent
        .iter()
        .map(|request| made_in(&messages(request)))
        .filter(|made| !made.is_empty())
        .collect();
    assert!(with_it.len() >= 3, "{sent:#?}");
    for made in with_it {
        let names: Vec<&Value> = made.iter().map(|call| &call["function"]["name"]).collect();
        assert_eq!(names, [&json!("functions_bash"), &json!(long[..64])]);
    }
}
