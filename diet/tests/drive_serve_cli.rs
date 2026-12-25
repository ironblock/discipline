//! `diet-drive serve` as a program (#117 R2c, I5): the session served over
//! HTTP + SSE by the binary a person runs, against a server whose reply is a
//! real llama-server stream replayed byte for byte.
//!
//! **Every test here has `drive` in its name**: the lane's command filters by
//! that substring, and an integration test is named by its function alone
//! (see `drive_cli.rs`).

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use diet::client::stub::{Act, PATIENCE, Stub};
use diet::formats::log;

const DRIVE: &str = env!("CARGO_BIN_EXE_diet-drive");

/// llama-server `4df29be`'s reply to one streamed ask (R2b's fixture). It
/// ends on `finish_reason: "length"`: a capped call (#290).
const CAPTURED: &[u8] = include_bytes!("../client/fixtures/llama-server-4df29be-stream.http");

/// llama-server `e7051ef`'s reply to one streamed ask, reasoning on, ending
/// on `finish_reason: "stop"`: an answer.
const ANSWERED: &[u8] =
    include_bytes!("../client/fixtures/llama-server-e7051ef-reasoning-stream.http");

const HEAD: &str = "you are the trunk, served\n";

/// The probe request's answer at start (#509): a warm turn whose timings
/// carry `draft_n`, captured off llama.cpp `e7051ef`.
const WARM: &[u8] =
    include_bytes!("../client/fixtures/llama-server-e7051ef-warm-turn2-stream.http");

/// The probe's answer, as an act.
fn warm() -> Act {
    Act::Raw(WARM.to_vec())
}

/// A running `diet-drive serve`, stopped when dropped.
struct Served {
    child: Child,
    listening: String,
    opened: u64,
    /// The registered substrate it announced, when it was given a regimen.
    substrate: Option<String>,
    /// And the digest of the registry that resolved it.
    registry_sha256: Option<String>,
    /// The `build_info` its engine check passed, when it made one.
    engine_build: Option<String>,
    /// And how the engine's identity was established.
    engine_identity: Option<String>,
    /// A reasoning budget the regime declares and no request carries (R1).
    budget_tokens_unsent: Option<u64>,
    /// Where `--log` writes, and whether naming it emptied a file.
    log: Option<(String, bool)>,
    /// Where `--record` writes, and whether naming it emptied anything.
    record: Option<(String, bool)>,
    /// Where the served page drives the session, under `--ui` (#716).
    page: Option<String>,
    /// Every later line it writes on stdout.
    said: std::sync::mpsc::Receiver<String>,
    /// Its stdin, held open, when it was started fed (#1047).
    stdin: Option<std::process::ChildStdin>,
    _head: HeadFile,
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The head file, removed afterwards.
struct HeadFile(PathBuf);

impl Drop for HeadFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn start(endpoint: &str, extra: &[&str]) -> Served {
    start_with(endpoint, extra, &[])
}

/// [`start`], with `env` set in the program's environment.
fn start_with(endpoint: &str, extra: &[&str], env: &[(&str, &str)]) -> Served {
    start_as_with("a-model", endpoint, extra, env)
}

/// [`start`], its requests sent as `model`: a hosted entry's own
/// `weights_model_id`, which serve requires (#555).
fn start_as(model: &str, endpoint: &str, extra: &[&str]) -> Served {
    start_as_with(model, endpoint, extra, &[])
}

/// [`start_with`], its requests sent as `model`.
fn start_as_with(model: &str, endpoint: &str, extra: &[&str], env: &[(&str, &str)]) -> Served {
    start_fed(model, endpoint, extra, env, None)
}

/// [`start_as_with`], `fed` written to its stdin first and the pipe held
/// open, as the shell's is (#1047).
fn start_fed(
    model: &str,
    endpoint: &str,
    extra: &[&str],
    env: &[(&str, &str)],
    fed: Option<&str>,
) -> Served {
    let head = file_holding("head", HEAD);
    // The operator's deny list (#1014) is the machine's, never the test's.
    let mut command = Command::new(DRIVE);
    command
        .env_remove("ANTHROPIC_API_KEY")
        .env_remove("DIET_SANDBOX_SECRETS")
        .envs(env.iter().copied())
        .args(["serve", "--endpoint", endpoint, "--model", model, "--head"])
        .arg(&head.0)
        .args(extra)
        .stdout(Stdio::piped());
    if fed.is_some() {
        command.stdin(Stdio::piped());
    }
    let mut child = command.spawn().expect("diet-drive starts");
    let stdin = fed.map(|text| {
        let mut stdin = child.stdin.take().expect("stdin is piped");
        stdin.write_all(text.as_bytes()).expect("stdin is written");
        stdin
    });
    // The first line, with a deadline: a binary that exits or hangs before
    // announcing must fail this test, not hang it -- and not leave a server
    // running after it.
    let stdout = child.stdout.take().expect("stdout is piped");
    let (line, lines) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        loop {
            let mut next = String::new();
            if reader.read_line(&mut next).unwrap_or(0) == 0 || line.send(next).is_err() {
                break;
            }
        }
    });
    let Ok(first) = lines.recv_timeout(PATIENCE) else {
        let _ = child.kill();
        let _ = child.wait();
        panic!("diet-drive serve did not announce itself");
    };
    let announced = log_line_object(&first);
    Served {
        listening: announced["listening"]
            .as_str()
            .unwrap_or_else(|| panic!("no address it listens on: {first}"))
            .to_owned(),
        opened: announced["opened"].as_u64().expect("when it opened"),
        substrate: announced["substrate"].as_str().map(str::to_owned),
        registry_sha256: announced["registry_sha256"].as_str().map(str::to_owned),
        engine_build: announced["engine_build"].as_str().map(str::to_owned),
        engine_identity: announced["engine_identity"].as_str().map(str::to_owned),
        budget_tokens_unsent: announced["budget_tokens_unsent"].as_u64(),
        page: announced["page"].as_str().map(str::to_owned),
        log: announced["log"]
            .as_str()
            .zip(announced["log_truncated"].as_bool())
            .map(|(path, truncated)| (path.to_owned(), truncated)),
        record: announced["record"]
            .as_str()
            .zip(announced["record_truncated"].as_bool())
            .map(|(path, truncated)| (path.to_owned(), truncated)),
        said: lines,
        stdin,
        child,
        _head: head,
    }
}

fn log_line_object(text: &str) -> serde_json::Value {
    serde_json::from_str(text.trim()).unwrap_or_else(|why| panic!("{text:?} is not JSON: {why}"))
}

/// Send `raw`, then read until `done` holds, the connection closes, or
/// [`PATIENCE`] runs out -- one overall deadline, never a per-read timeout,
/// which a heartbeat would keep resetting.
fn exchange(address: &str, raw: &str, done: impl Fn(&str) -> bool) -> String {
    let mut stream = TcpStream::connect(address).expect("connects");
    stream
        .set_read_timeout(Some(Duration::from_millis(50)))
        .expect("a read timeout");
    stream
        .write_all(raw.as_bytes())
        .expect("the request is written");
    let give_up = Instant::now() + PATIENCE;
    // The bytes, decoded whole each time: a character split across two reads
    // is never decoded as two halves.
    let mut bytes = Vec::new();
    let mut read = String::new();
    let mut chunk = [0_u8; 8192];
    while !done(&read) && Instant::now() < give_up {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(count) => {
                bytes.extend_from_slice(&chunk[..count]);
                read = String::from_utf8_lossy(&bytes).into_owned();
            }
            Err(_) => {}
        }
    }
    read
}

/// How many whole server-sent events with `data:` a stream read holds: the
/// last, unterminated one is not counted until its blank line arrives.
fn complete_data_events(read: &str) -> usize {
    let mut events: Vec<&str> = read.split("\n\n").collect();
    events.pop();
    events
        .iter()
        .filter(|event| event.contains("data: "))
        .count()
}

fn post(address: &str, host: &str, json: &str) -> String {
    exchange(
        address,
        &format!(
            "POST /commands HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\n\
             Content-Length: {}\r\n\r\n{json}",
            json.len()
        ),
        |_| false,
    )
}

fn status(reply: &str) -> u16 {
    reply
        .split(' ')
        .nth(1)
        .and_then(|code| code.parse().ok())
        .unwrap_or_else(|| panic!("not an HTTP reply: {reply:?}"))
}

#[test]
fn a_real_servers_capped_reply_is_written_capped_and_settles_failed() {
    // #290, ruled 5969297103: `4df29be`'s captured reply ended on its cap.
    let stub = Stub::serving(vec![Act::Raw(CAPTURED.to_vec())]).expect("loopback");
    let served = start(&stub.url(), &[]);
    let address = served.listening.clone();
    let reply = post(&address, &address, r#"{"kind":"ask","text":"hi"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
    let stream = exchange(
        &address,
        &format!("GET /events?from=0 HTTP/1.1\r\nHost: {address}\r\n\r\n"),
        |read| read.contains(r#""reason":"failed""#) && read.contains(r#""to":"awaiting""#),
    );
    let lines: Vec<log::Event> = stream
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .map(|data| {
            log::line(data)
                .unwrap_or_else(|why| panic!("{data}: {why}"))
                .event
        })
        .collect();
    assert!(
        lines.iter().any(|line| matches!(
            line,
            log::Event::Response {
                capped: Some(true),
                ..
            }
        )) && lines.iter().any(|line| matches!(
            line,
            log::Event::TurnSettled {
                reason: log::SettleReason::Failed,
                ..
            }
        )),
        "{stream}"
    );
}

#[test]
fn a_served_drive_streams_a_real_servers_answer_over_sse() {
    let stub = Stub::serving(vec![Act::Raw(ANSWERED.to_vec())]).expect("loopback");
    let served = start(&stub.url(), &[]);
    let address = served.listening.clone();

    let reply = post(&address, &address, r#"{"kind":"ask","text":"hi"}"#);
    assert_eq!(status(&reply), 200, "{reply}");

    let stream = exchange(
        &address,
        &format!("GET /events?from=0 HTTP/1.1\r\nHost: {address}\r\n\r\n"),
        |read| read.contains(r#""from":"capture""#) && read.contains(r#""to":"awaiting""#),
    );
    let lines: Vec<log::Line> = stream
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .map(|data| log::line(data).unwrap_or_else(|why| panic!("{data}: {why}")))
        .collect();
    let document = stream
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    log::parse(&document).expect("what the binary streams is a log the format reads");

    let log::Event::SessionStart {
        opened,
        head,
        serving,
        ..
    } = &lines[0].event
    else {
        panic!("the stream does not begin with the session: {stream}");
    };
    // What serves it, declared (#292): llama-server's dialect, concurrency
    // undeclared rather than assumed one.
    assert_eq!(
        serving
            .as_ref()
            .map(|serving| (serving.dialect.as_str(), serving.concurrency)),
        Some(("llama.cpp", None)),
        "{stream}"
    );
    assert_eq!(
        *opened, served.opened,
        "the announced `opened` is the log's"
    );
    assert_eq!(head[0].content, HEAD, "the head file is the trunk's head");

    let deltas: Vec<(u64, &str)> = lines
        .iter()
        .filter_map(|line| match &line.event {
            log::Event::Delta {
                request,
                piece: log::Piece::Text(text),
            } => Some((*request, text.as_str())),
            _ => None,
        })
        .collect();
    assert!(deltas.len() > 1, "the answer did not stream: {stream}");
    assert!(
        deltas.iter().all(|(request, _)| *request == deltas[0].0),
        "the pieces cite more than one request"
    );
    let streamed: String = deltas.iter().map(|(_, text)| *text).collect();
    let answered = lines.iter().find_map(|line| match &line.event {
        log::Event::Response { text, .. } => Some(text.as_str()),
        _ => None,
    });
    assert_eq!(answered, Some(streamed.as_str()));
    assert!(lines.iter().any(|line| matches!(
        line.event,
        log::Event::TurnSettled {
            reason: log::SettleReason::Final,
            ..
        }
    )));
    assert!(
        matches!(
            lines.last().map(|line| &line.event),
            Some(log::Event::Settlement {
                to: log::State::Awaiting,
                ..
            })
        ),
        "the session did not settle back to awaiting: {stream}"
    );
}

/// #510: the thinking of a registered server is read from the field that the
/// dialect in its entry declares. vLLM's is another one than llama.cpp's.
#[test]
fn a_served_drive_reads_thinking_from_the_field_of_its_substrates_dialect() {
    let stub = Stub::serving(vec![
        Act::Answer(r#"{"data":[{"id":"Inkling-2-Mini","max_model_len":524288}]}"#.to_owned()),
        warm(),
        Act::Raw(
            include_bytes!("../client/fixtures/vllm-a43558787-reasoning-stream.http").to_vec(),
        ),
    ])
    .expect("loopback");
    let regimen = regimen_registered("ada48-vllm-inkling2mini-nvfp4");
    let path = regimen.0.to_string_lossy().into_owned();
    let served = start(&stub.url(), &["--regimen", &path]);
    let address = served.listening.clone();
    let reply = post(
        &address,
        &address,
        r#"{"kind":"ask","text":"What is 17 * 23?"}"#,
    );
    assert_eq!(status(&reply), 200, "{reply}");
    let stream = exchange(
        &address,
        &format!("GET /events?from=0 HTTP/1.1\r\nHost: {address}\r\n\r\n"),
        |read| read.contains(r#""kind":"turn.settled""#),
    );
    let answered = stream
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .map(log_line_object)
        .find(|line| line["kind"] == "response")
        .unwrap_or_else(|| panic!("no answer: {stream}"));
    assert_eq!(answered["text"], "391", "{answered}");
    assert!(
        answered["reasoning"]
            .as_str()
            .is_some_and(|reasoning| reasoning.starts_with("The user wants 17 * 23.")),
        "{answered}"
    );
}

#[test]
fn a_drive_server_binds_loopback_by_default_and_listen_takes_an_ip() {
    let stub = Stub::serving(Vec::new()).expect("loopback");
    let served = start(&stub.url(), &[]);
    assert!(
        served.listening.starts_with("127.0.0.1:"),
        "{}",
        served.listening
    );

    // An address and a port together is not an IP: the port is `--port`'s.
    let (code, said) = run_briefly(&stub.url(), &["--listen", "127.0.0.1:0"]);
    assert_eq!(code, Some(2), "{said}");
}

/// Run `diet-drive serve` with `extra`, and return its exit code and what it
/// printed -- or `None` if it was still running after [`PATIENCE`], when it is
/// killed rather than left serving.
fn run_briefly(endpoint: &str, extra: &[&str]) -> (Option<i32>, String) {
    run_briefly_as("m", endpoint, extra)
}

/// [`run_briefly`], its requests sent as `model`.
fn run_briefly_as(model: &str, endpoint: &str, extra: &[&str]) -> (Option<i32>, String) {
    run_briefly_as_with(model, endpoint, extra, &[])
}

/// [`run_briefly_as`], with `env` set in the program's environment.
fn run_briefly_as_with(
    model: &str,
    endpoint: &str,
    extra: &[&str],
    env: &[(&str, &str)],
) -> (Option<i32>, String) {
    let head = file_holding("head", HEAD);
    // A hosted entry reads its key from here when no file is given (#555):
    // the machine's own must never decide a test.
    let mut child = Command::new(DRIVE)
        .env_remove("ANTHROPIC_API_KEY")
        .env_remove("DIET_SANDBOX_SECRETS")
        .envs(env.iter().copied())
        .args(["serve", "--endpoint", endpoint, "--model", model, "--head"])
        .arg(&head.0)
        .args(extra)
        .stdout(Stdio::piped())
        .spawn()
        .expect("diet-drive starts");
    let give_up = Instant::now() + PATIENCE;
    let code = loop {
        if let Some(exited) = child.try_wait().expect("the child is waited on") {
            break exited.code();
        }
        if Instant::now() >= give_up {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let mut said = String::new();
    if let Some(mut stdout) = child.stdout.take() {
        let _ = stdout.read_to_string(&mut said);
    }
    (code, said)
}

/// Whether `sandbox-exec` is on `PATH`, where serve looks for it.
fn sandbox_runner_on_path() -> bool {
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path)
            .any(|dir| dir.join(diet::isolation::seatbelt::RUNNER).is_file())
    })
}

/// A file holding `text`, removed when dropped. Named by this process and a
/// count, never a clock: tests run in parallel, and two that read the clock
/// in the same tick would share a file, and one would remove the other's.
fn file_holding(what: &str, text: &str) -> HeadFile {
    static MADE: AtomicUsize = AtomicUsize::new(0);
    let file = HeadFile(std::env::temp_dir().join(format!(
        "diet-drive-serve-{what}-{}-{}.txt",
        std::process::id(),
        MADE.fetch_add(1, Ordering::Relaxed)
    )));
    std::fs::write(&file.0, text).expect("the file is written");
    file
}

/// `author:s3cret`, as a browser sends it (base64).
const AUTHOR: &str = "Authorization: Basic YXV0aG9yOnMzY3JldA==\r\n";

#[test]
fn a_drive_server_off_loopback_without_a_credential_refuses_to_start() {
    let stub = Stub::serving(Vec::new()).expect("loopback");
    // TEST-NET-1 (RFC 5737): off loopback, and never this machine's.
    let (code, said) = run_briefly(&stub.url(), &["--listen", "192.0.2.1"]);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("needs --auth-file"), "{said}");

    // With a credential it goes on to bind -- and fails only because the
    // address is not this machine's.
    let auth = file_holding("auth", "author:s3cret\n");
    let auth_path = auth.0.to_string_lossy().into_owned();
    let (_, said) = run_briefly(
        &stub.url(),
        &["--listen", "192.0.2.1", "--auth-file", &auth_path],
    );
    assert!(said.contains("cannot listen on 192.0.2.1"), "{said}");
}

/// A typo in the audit's concurrency refuses the start, naming the key,
/// rather than running one chunk at a time unannounced.
#[test]
fn a_drive_server_refuses_an_audit_concurrency_that_is_no_count() {
    let stub = Stub::serving(Vec::new()).expect("loopback");
    let regimen = regimen_registered_with(
        "accel24-tabbyapi-exl3-qwen38-27b-3p00",
        "meditation_audit = \"on\"\nmeditation_audit_concurrency = \"4\"\n",
    );
    let path = regimen.0.to_string_lossy().into_owned();
    let (code, said) = run_briefly(&stub.url(), &["--regimen", &path]);
    assert!(code.is_some_and(|code| code != 0), "{code:?}: {said}");
    assert!(
        said.contains("`meditation_audit_concurrency` is a whole number above 0"),
        "{said}"
    );
}

#[test]
fn a_drive_server_refuses_a_refutation_cooldown_that_is_no_count() {
    let stub = Stub::serving(Vec::new()).expect("loopback");
    let regimen = regimen_registered_with(
        "accel24-tabbyapi-exl3-qwen38-27b-3p00",
        "refutation_interview = \"on\"\nrefutation_operator_cooldown_steps = 0\n",
    );
    let path = regimen.0.to_string_lossy().into_owned();
    let (code, said) = run_briefly(&stub.url(), &["--regimen", &path]);
    assert!(code.is_some_and(|code| code != 0), "{code:?}: {said}");
    assert!(
        said.contains("`refutation_operator_cooldown_steps` is a whole number above 0"),
        "{said}"
    );
}

#[test]
fn a_drive_server_refuses_a_wildcard_listen_even_with_a_credential() {
    let stub = Stub::serving(Vec::new()).expect("loopback");
    let auth = file_holding("auth", "author:s3cret\n");
    let auth_path = auth.0.to_string_lossy().into_owned();
    for wildcard in ["0.0.0.0", "::", "::ffff:0.0.0.0"] {
        let (code, said) = run_briefly(
            &stub.url(),
            &["--listen", wildcard, "--auth-file", &auth_path],
        );
        assert_eq!(code, Some(2), "{wildcard}: {said}");
        assert!(said.contains("is a wildcard"), "{wildcard}: {said}");
    }
}

#[test]
fn a_drive_server_with_an_auth_file_asks_every_request_for_it() {
    let stub = Stub::serving(Vec::new()).expect("loopback");
    let auth = file_holding("auth", "author:s3cret\n");
    let auth_path = auth.0.to_string_lossy().into_owned();
    let served = start(&stub.url(), &["--auth-file", &auth_path]);
    let address = served.listening.clone();
    let refused = exchange(
        &address,
        &format!("GET /events?from=0 HTTP/1.1\r\nHost: {address}\r\n\r\n"),
        |_| false,
    );
    assert_eq!(status(&refused), 401, "{refused}");
    let admitted = exchange(
        &address,
        &format!("GET /events?from=0 HTTP/1.1\r\nHost: {address}\r\n{AUTHOR}\r\n"),
        |read| read.contains("session.start"),
    );
    assert_eq!(status(&admitted), 200, "{admitted}");
}

#[test]
fn a_drive_server_answers_an_allowed_origin_through_its_proxy_host() {
    let stub = Stub::serving(Vec::new()).expect("loopback");
    let served = start(&stub.url(), &["--allow-origin", "http://localhost:5173"]);
    // What a development proxy forwards: the page's host and origin.
    let proxied = exchange(
        &served.listening,
        "GET /events?from=0 HTTP/1.1\r\nHost: localhost:5173\r\n\
         Origin: http://localhost:5173\r\n\r\n",
        |read| read.contains("session.start"),
    );
    assert_eq!(status(&proxied), 200, "{proxied}");
    let elsewhere = exchange(
        &served.listening,
        "GET /events?from=0 HTTP/1.1\r\nHost: localhost:5173\r\n\
         Origin: http://elsewhere.example\r\n\r\n",
        |_| false,
    );
    assert_eq!(status(&elsewhere), 403, "{elsewhere}");

    // An origin that could never match a browser's `Origin` is refused at
    // the command line rather than accepted and ignored.
    for never in ["localhost:5173", "http://localhost:5173/"] {
        let refused = Command::new(DRIVE)
            .args([
                "serve",
                "--endpoint",
                &stub.url(),
                "--model",
                "m",
                "--head",
                "x",
                "--allow-origin",
                never,
            ])
            .output()
            .expect("diet-drive runs");
        assert_eq!(refused.status.code(), Some(2), "{never}");
    }
}

#[test]
fn a_drive_server_sends_the_endpoint_key_from_a_file_never_an_argument() {
    let stub = Stub::serving(vec![Act::Raw(CAPTURED.to_vec())]).expect("loopback");
    let key_file = HeadFile(
        std::env::temp_dir().join(format!("diet-drive-serve-key-{}.txt", std::process::id())),
    );
    std::fs::write(&key_file.0, "k3y-for-the-endpoint\n").expect("the key file is written");
    let key_path = key_file.0.to_string_lossy().into_owned();
    let served = start(&stub.url(), &["--key-file", &key_path]);
    let address = served.listening.clone();
    let reply = post(&address, &address, r#"{"kind":"ask","text":"hi"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
    // Waits for the answer, so the request has reached the stub.
    let _ = exchange(
        &address,
        &format!("GET /events?from=0 HTTP/1.1\r\nHost: {address}\r\n\r\n"),
        |read| read.contains(r#""to":"awaiting""#),
    );
    let heads = stub.heads();
    assert!(
        heads
            .first()
            .is_some_and(|head| head.contains("\r\nAuthorization: Bearer k3y-for-the-endpoint\r\n")),
        "the key file's key was not sent: {heads:?}"
    );

    // There is no flag that takes the key itself.
    let refused = Command::new(DRIVE)
        .args([
            "serve",
            "--endpoint",
            &stub.url(),
            "--model",
            "m",
            "--head",
            "x",
            "--key",
            "k3y",
        ])
        .output()
        .expect("diet-drive runs");
    assert_eq!(refused.status.code(), Some(2));
}

/// A regimen naming substrate `id`, as a file.
fn regimen_naming(id: &str) -> HeadFile {
    file_holding(
        "regimen",
        &format!(
            "arm = \"a\"\ndogma_version = 0\nsubstrate = \"{id}\"\n\
             substrate_reasoning = \"off\"\nsubstrate_hardware = \"{}\"\n\
             [sampler]\nseed = 7\n",
            "a".repeat(64)
        ),
    )
}

#[test]
fn a_drive_server_refuses_to_start_on_a_substrate_the_registry_does_not_resolve() {
    let stub = Stub::serving(Vec::new()).expect("loopback");
    // Not registered at all.
    let regimen = regimen_naming("nowhere-at-all");
    let path = regimen.0.to_string_lossy().into_owned();
    let (code, said) = run_briefly(&stub.url(), &["--regimen", &path]);
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said.contains("`nowhere-at-all` is not a substrate"),
        "{said}"
    );
}

#[test]
fn a_drive_server_announces_the_registered_substrate_its_regimen_names() {
    let stub =
        Stub::serving_with_props(Vec::new(), &diet::drive::canned::build_info()).expect("loopback");
    let dev_loop = format!("{}/drive/dev-loop.toml", env!("CARGO_MANIFEST_DIR"));
    let served = start(&stub.url(), &["--regimen", &dev_loop]);
    assert_eq!(served.substrate.as_deref(), Some("canned-cache-n"));
    assert_eq!(
        served.registry_sha256,
        Some(diet::drive::registry::registry_sha256()),
        "and which registry answered"
    );
    // And without one, nothing is claimed.
    let served = start(&stub.url(), &[]);
    assert_eq!((&served.substrate, &served.registry_sha256), (&None, &None));
}

/// A regimen naming registered substrate `id`, with its equipment's own
/// hardware fingerprint, as a file.
fn regimen_registered(id: &str) -> HeadFile {
    regimen_registered_with(id, "")
}

/// [`regimen_registered`], declaring `more` besides.
fn regimen_registered_with(id: &str, more: &str) -> HeadFile {
    let hardware = diet::drive::registry::identity(diet::drive::registry::REGISTRY, id)
        .expect("registered")
        .hardware_fingerprint;
    file_holding(
        "regimen",
        &format!(
            "arm = \"a\"\ndogma_version = 0\nsubstrate = \"{id}\"\n\
             substrate_reasoning = \"off\"\nsubstrate_hardware = \"{hardware}\"\n{more}\
             [sampler]\nseed = 7\n"
        ),
    )
}

/// A `/props` reply reporting `build_info`.
fn props_saying(build_info: &str) -> Act {
    Act::Answer(format!("{{\"build_info\":\"{build_info}\"}}"))
}

#[test]
fn a_drive_server_starts_only_on_the_engine_the_registry_pins() {
    // A substrate with a registered commit; its binary self-reports build 1.
    let id = "accel24-llamacpp-qwen38-27b-iq3s";
    let commit = diet::drive::registry::identity(diet::drive::registry::REGISTRY, id)
        .expect("registered")
        .engine_commit
        .expect("an engine_commit");
    let regimen = regimen_registered(id);
    let path = regimen.0.to_string_lossy().into_owned();

    let build = format!("b1-{}", &commit[..7]);
    let stub = Stub::serving(vec![props_saying(&build), warm()]).expect("loopback");
    let served = start(&stub.url(), &["--regimen", &path]);
    assert_eq!(
        (
            served.substrate.as_deref(),
            served.engine_build.as_deref(),
            served.engine_identity.as_deref()
        ),
        (Some(id), Some(build.as_str()), Some("checked (commit)")),
        "the substrate, the build the check passed, and how"
    );
    let heads = stub.heads();
    assert!(heads[0].starts_with("GET /props HTTP/1.1\r\n"), "{heads:?}");

    // Another commit -- C0b's build, a production one commit past its pin --
    // and a dirty build of the pinned one: each refused before anything binds.
    for (build_info, names) in [
        // Each refusal's own words, not the build_info every refusal quotes.
        ("b8-e486f80", "the registry pins"),
        (&*format!("{build}-dirty"), "after its commit"),
    ] {
        let stub = Stub::serving(vec![props_saying(build_info)]).expect("loopback");
        let (code, said) = run_briefly(&stub.url(), &["--regimen", &path]);
        assert_eq!(code, Some(1), "{said}");
        assert!(
            said.contains(names) && !said.contains("listening"),
            "{said}"
        );
    }
    // A server that does not answer `/props` is no pass.
    let stub = Stub::serving(vec![Act::Status(404, "no such route".to_owned())]).expect("loopback");
    let (code, said) = run_briefly(&stub.url(), &["--regimen", &path]);
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("answered 404"), "{said}");
}

#[test]
fn a_drive_server_refuses_a_substrate_with_no_registered_engine_identity_without_asking_it() {
    let stub = Stub::serving(vec![props_saying("b1-4ceb171")]).expect("loopback");
    let regimen = regimen_registered("all-MiniLM-L6-v2");
    let path = regimen.0.to_string_lossy().into_owned();
    let (code, said) = run_briefly(&stub.url(), &["--regimen", &path]);
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said.contains("neither an `engine_build_info` nor an `engine_commit`"),
        "{said}"
    );
    assert!(stub.heads().is_empty(), "{:?}", stub.heads());
}

#[test]
fn a_drive_server_checks_the_engine_before_it_binds() {
    // On a port already taken, a server that bound first would fail to
    // listen (exit 2, halt); one that checks first refuses the engine (exit 1).
    let regimen = regimen_registered("accel24-llamacpp-qwen38-27b-iq3s");
    let path = regimen.0.to_string_lossy().into_owned();
    let taken = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    // Through the type: `taken` dot `local` reads as a hostname to hygiene.
    let port = std::net::TcpListener::local_addr(&taken)
        .expect("its address")
        .port()
        .to_string();
    let stub = Stub::serving(vec![props_saying("b8-e486f80")]).expect("loopback");
    let (code, said) = run_briefly(&stub.url(), &["--regimen", &path, "--port", &port]);
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("e486f80"), "the engine's refusal: {said}");
}

#[test]
fn a_drive_server_refuses_a_wildcard_before_it_asks_the_engine() {
    // A usage refusal is made before anything touches the network: the
    // endpoint is never sent the bearer for a server that could not start.
    let regimen = regimen_registered("accel24-llamacpp-qwen38-27b-iq3s");
    let path = regimen.0.to_string_lossy().into_owned();
    let stub = Stub::serving(vec![props_saying("b8-e486f80")]).expect("loopback");
    let (code, said) = run_briefly(&stub.url(), &["--regimen", &path, "--listen", "0.0.0.0"]);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("is a wildcard"), "{said}");
    assert!(stub.heads().is_empty(), "{:?}", stub.heads());
}

#[test]
fn a_drive_server_killed_mid_session_leaves_a_log_whole_through_what_it_showed() {
    // #230, ruled: no signal handler. Killed without warning, the log holds
    // every line `/events` showed before the kill, each whole and in order,
    // and nothing after its last line break but one torn line at most, which
    // the reader counts as torn.
    let stub = Stub::serving(vec![Act::Raw(CAPTURED.to_vec())]).expect("loopback");
    let log_file = file_holding("log", "");
    let path = log_file.0.to_string_lossy().into_owned();
    let mut served = start(&stub.url(), &["--log", &path]);
    let address = served.listening.clone();
    let reply = post(&address, &address, r#"{"kind":"ask","text":"hi"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
    let seen = exchange(
        &address,
        &format!("GET /events?from=0 HTTP/1.1\r\nHost: {address}\r\n\r\n"),
        |read| complete_data_events(read) >= 2,
    );
    served.child.kill().expect("the server is killed");
    let _ = served.child.wait();

    let shown: Vec<&str> = seen
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .collect();
    let bytes = std::fs::read(&log_file.0).expect("the log");
    // Split on line breaks as bytes: a kill may cut inside a character.
    let mut segments: Vec<&[u8]> = bytes.split(|byte| *byte == b'\n').collect();
    let tail = segments.pop().unwrap_or_default();
    let lines: Vec<&str> = segments
        .iter()
        .map(|line| std::str::from_utf8(line).expect("every whole line is UTF-8"))
        .collect();
    assert!(
        lines.len() >= shown.len() && lines[..shown.len()] == shown[..],
        "every line shown before the kill is in the log, whole: {lines:?}"
    );
    for line in &lines {
        let _ = log_line_object(line);
    }
    // What follows the last line break is what #259's reader allows and
    // nothing else: nothing; a complete event, read as one; or the start of
    // one, a torn write the reader sets aside and counts (`torn: 1`).
    assert!(
        tail.is_empty() || tail[0] == b'{',
        "only an event's start follows the last line break: {tail:?}"
    );
    let tail_is_an_event = std::str::from_utf8(tail)
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok())
        .is_some_and(|value| value.is_object());

    // And #259's reader agrees: the log reads through its last complete
    // event, a torn tail set aside and counted.
    let checked = Command::new(DIET)
        .arg("check-log")
        .arg(&log_file.0)
        .output()
        .expect("diet runs");
    let said = String::from_utf8_lossy(&checked.stdout);
    assert_eq!(checked.status.code(), Some(0), "{said}");
    let read = log_line_object(&said);
    assert_eq!(
        (
            read["value"]["events"].as_array().map(Vec::len),
            read["value"]["torn"].as_u64()
        ),
        (
            Some(lines.len() + usize::from(tail_is_an_event)),
            Some(u64::from(!tail.is_empty() && !tail_is_an_event))
        ),
        "{said}"
    );
}

#[test]
fn a_drive_server_exits_0_after_ended_and_ended_is_its_logs_last_line() {
    // #291: no interrupt needed, and nothing logged after `ended`.
    let stub = Stub::serving(vec![Act::Raw(ANSWERED.to_vec())]).expect("loopback");
    let log_file = file_holding("log", "");
    let path = log_file.0.to_string_lossy().into_owned();
    let mut served = start(&stub.url(), &["--log", &path]);
    let address = served.listening.clone();
    let reply = post(&address, &address, r#"{"kind":"ask","text":"hi"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
    let _ = exchange(
        &address,
        &format!("GET /events?from=0 HTTP/1.1\r\nHost: {address}\r\n\r\n"),
        |read| read.contains(r#""reason":"final""#) && read.contains(r#""to":"awaiting""#),
    );
    // A page streaming the log when the session ends sees `ended`, then the
    // stream closes.
    let (begun, reads) = std::sync::mpsc::channel();
    let watcher = {
        let address = address.clone();
        std::thread::spawn(move || {
            exchange(
                &address,
                &format!("GET /events?from=0 HTTP/1.1\r\nHost: {address}\r\n\r\n"),
                |read| {
                    if read.contains("data: ") {
                        let _ = begun.send(());
                    }
                    false
                },
            )
        })
    };
    reads.recv_timeout(PATIENCE).expect("it reads the log");
    let reply = post(&address, &address, r#"{"kind":"end"}"#);
    assert_eq!(status(&reply), 200, "{reply}");

    let deadline = Instant::now() + PATIENCE;
    let exited = loop {
        if let Some(exited) = served.child.try_wait().expect("the child is waited on") {
            break Some(exited);
        }
        if Instant::now() >= deadline {
            break None;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(
        exited.and_then(|exited| exited.code()),
        Some(0),
        "serve did not exit on its own"
    );
    let written = std::fs::read_to_string(&log_file.0).expect("the log");
    let last = written.lines().last().expect("a line");
    assert!(
        last.contains(r#""kind":"settlement""#) && last.contains(r#""to":"ended""#),
        "{written}"
    );
    let streamed = watcher.join().expect("the watcher");
    assert!(streamed.contains(r#""to":"ended""#), "{streamed}");
}

/// The app audit, finding 5: the native shell quits by posting `end` with
/// its credential, and is gone before serve writes its record (no signal
/// handler, #230). So `end` alone must leave the record written and the
/// process gone, with nobody left to read its stdout.
#[test]
fn a_drive_server_ended_over_http_writes_its_record_and_exits() {
    let tree = Dir::new("ended-record-tree");
    let stub = Stub::serving_with_props(
        vec![Act::Raw(ANSWERED.to_vec())],
        &diet::drive::canned::build_info(),
    )
    .expect("loopback");
    let regimen = commands_regimen(
        "approval = \"ask\"\n",
        "isolation = \"none\"",
        "[limits]\nmax_steps = 4\n",
    );
    let path = regimen.0.to_string_lossy().into_owned();
    let auth = file_holding("auth", "author:s3cret\n");
    let auth_path = auth.0.to_string_lossy().into_owned();
    let record = file_holding("record", "");
    let record_path = record.0.to_string_lossy().into_owned();
    let (mut child, address, _head) = start_through_sh(
        ":",
        &stub.url(),
        &[
            "--regimen",
            &path,
            "--worktree",
            &tree.path(),
            "--auth-file",
            &auth_path,
            "--record",
            &record_path,
        ],
    );
    let reply = post_authed(&address, "/commands", r#"{"kind":"ask","text":"hi"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
    events_authed(&address, |read| {
        read.contains(r#""reason":"final""#) && read.contains(r#""to":"awaiting""#)
    });
    let reply = post_authed(&address, "/commands", r#"{"kind":"end"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
    let deadline = Instant::now() + PATIENCE;
    let exited = loop {
        if let Some(exited) = child.try_wait().expect("the child is waited on") {
            break exited.code();
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(exited, Some(0), "serve did not exit");
    let written = std::fs::read_to_string(&record_path).expect("the record");
    assert!(!written.trim().is_empty(), "no record was written");
    let _ = std::fs::remove_file(format!("{record_path}.receipt.json"));
    let _ = std::fs::remove_file(format!("{record_path}.unspellable.json"));
}

#[test]
fn a_drive_servers_log_file_is_the_events_stream_line_for_line() {
    let stub = Stub::serving(vec![Act::Raw(CAPTURED.to_vec())]).expect("loopback");
    let log_file = file_holding("log", "");
    let path = log_file.0.to_string_lossy().into_owned();
    let served = start(&stub.url(), &["--log", &path]);
    assert_eq!(
        served.log,
        Some((path.clone(), false)),
        "the announcement names the log, and nothing was emptied"
    );
    let address = served.listening.clone();
    let reply = post(&address, &address, r#"{"kind":"ask","text":"hi"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
    let settled = exchange(
        &address,
        &format!("GET /events?from=0 HTTP/1.1\r\nHost: {address}\r\n\r\n"),
        |read| read.contains(r#""reason":"failed""#) && read.contains(r#""to":"awaiting""#),
    );
    let at_least = settled.matches("data: ").count();

    // The file is written by its own thread: read it once it has caught up.
    let deadline = Instant::now() + PATIENCE;
    let written = loop {
        let written = std::fs::read_to_string(&log_file.0).unwrap_or_default();
        if written.lines().count() >= at_least || Instant::now() >= deadline {
            break written;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    // And the stream, read again to the file's length, line for line.
    let stream = exchange(
        &address,
        &format!("GET /events?from=0 HTTP/1.1\r\nHost: {address}\r\n\r\n"),
        |read| complete_data_events(read) >= written.lines().count(),
    );
    let streamed = stream
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .fold(String::new(), |mut out, data| {
            out.push_str(data);
            out.push('\n');
            out
        });
    assert!(written.lines().count() >= at_least, "{written}");
    assert_eq!(
        written, streamed,
        "the log file is the stream's data, byte for byte"
    );
}

#[test]
fn a_drive_server_starts_on_a_substrate_of_several_shards() {
    // Two main shards and a draft, which record v1 spells since #211: the
    // substrate resolves, and its server on the registered engine starts.
    let id = "ada48-llamacpp-qwen38flashnext-q20";
    let regimen = regimen_registered(id);
    let path = regimen.0.to_string_lossy().into_owned();
    // The build its registered engine reports, read from the registry rather
    // than written here: the entry moves with its instances (#225).
    let registered = diet::drive::registry::identity(diet::drive::registry::REGISTRY, id)
        .expect("two shards resolve");
    let build = registered.engine_build_info.unwrap_or_else(|| {
        format!(
            "b1-{}",
            &registered.engine_commit.expect("an engine identity")[..7]
        )
    });
    let stub = Stub::serving(vec![props_saying(&build), warm()]).expect("loopback");
    let served = start(&stub.url(), &["--regimen", &path]);
    assert_eq!(
        (served.substrate.as_deref(), served.engine_build.as_deref()),
        (Some(id), Some(build.as_str()))
    );
}

#[test]
fn a_drive_server_starts_on_a_prebuilt_engine_by_its_literal() {
    // The floor: a prebuilt engine whose `/props` names no commit, declared
    // by the literal it reports (#209). Ruled onto this PR by #214.
    let id = "accel24-beellama-qwen27b-q4kxl";
    let regimen = regimen_registered(id);
    let path = regimen.0.to_string_lossy().into_owned();
    let stub = Stub::serving(vec![props_saying("b0-unknown-dirty"), warm()]).expect("loopback");
    let served = start(&stub.url(), &["--regimen", &path]);
    assert_eq!(
        (
            served.substrate.as_deref(),
            served.engine_build.as_deref(),
            served.engine_identity.as_deref()
        ),
        (
            Some(id),
            Some("b0-unknown-dirty"),
            Some("unreported (literal matched)")
        )
    );
    // Any other build is refused, naming the literal it is not.
    let stub = Stub::serving(vec![props_saying("b1-4ceb171")]).expect("loopback");
    let (code, said) = run_briefly(&stub.url(), &["--regimen", &path]);
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said.contains("reports exactly") && said.contains("b0-unknown-dirty"),
        "{said}"
    );
}

/// #716: `--ui DIR` serves the surface's built bundle on serve's own
/// origin, and the first line names the page; a directory holding no
/// `index.html` is refused before anything binds.
#[test]
fn a_drive_server_serves_the_surfaces_bundle_with_ui() {
    let bundle = Dir::new("ui-bundle");
    std::fs::write(bundle.0.join("index.html"), "<html>the page</html>").expect("a page");
    let stub = Stub::serving(Vec::new()).expect("loopback");
    let served = start(&stub.url(), &["--ui", &bundle.path()]);
    assert_eq!(
        served.page.as_deref(),
        Some(format!("http://{}/?drive", served.listening).as_str())
    );
    let mut page = std::net::TcpStream::connect(&served.listening).expect("connects");
    page.write_all(
        format!(
            "GET / HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
            served.listening
        )
        .as_bytes(),
    )
    .expect("asked");
    let mut reply = String::new();
    page.read_to_string(&mut reply).expect("answered");
    assert!(reply.starts_with("HTTP/1.1 200 "), "{reply}");
    assert!(reply.ends_with("<html>the page</html>"), "{reply}");

    let empty = Dir::new("ui-empty");
    let (code, said) = run_briefly(&stub.url(), &["--ui", &empty.path()]);
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("holds no index.html"), "{said}");
}

/// What `TabbyAPI`'s `GET /v1/model` answered for the 3.8 line's config r2,
/// as the r2 window captured it (Track 4's committed record), with
/// `cache_size` as given: the active template's name and text among it.
fn tabby_model_card(cache_size: u64) -> Act {
    let mut card: serde_json::Value = serde_json::from_str(include_str!(
        "../../substrates/measurements/2026-10-05-accel24-tabbyapi-exl3-27b-r2/window/raw/model.json"
    ))
    .expect("the captured model card");
    card["parameters"]["cache_size"] = serde_json::Value::from(cache_size);
    Act::Answer(card.to_string())
}

#[test]
fn a_drive_server_confirms_a_declared_engines_model_settings_and_draft() {
    // #509: TabbyAPI reports no build, so its entry declares the engine and
    // serve does not ask `/props`; it reads `GET /v1/model` for the model and
    // settings the entry declares, and -- the engine warming itself, a draft
    // declared -- one probe request whose timings show the draft ran.
    let id = "accel24-tabbyapi-exl3-qwen38-27b-3p00";
    let commit = diet::drive::registry::identity(diet::drive::registry::REGISTRY, id)
        .expect("registered")
        .engine_commit
        .expect("an engine_commit");
    // Four audit chunks at once, against a server that batches two.
    let regimen = regimen_registered_with(
        id,
        "meditation_audit = \"on\"\nmeditation_audit_concurrency = 4\n",
    );
    let path = regimen.0.to_string_lossy().into_owned();
    let stub = Stub::serving(vec![tabby_model_card(163_840), warm()]).expect("loopback");
    let log_file = file_holding("log", "");
    let logged = log_file.0.to_string_lossy().into_owned();
    let served = start(&stub.url(), &["--regimen", &path, "--log", &logged]);
    assert_eq!(
        (
            served.substrate.as_deref(),
            served.engine_build.as_deref(),
            served.engine_identity.as_deref()
        ),
        (
            Some(id),
            Some(commit.as_str()),
            Some("declared (the engine not asked)")
        )
    );
    let heads = stub.heads();
    assert!(
        heads[0].starts_with("GET /v1/model HTTP/1.1\r\n"),
        "{heads:?}"
    );
    assert!(
        heads[1].starts_with("POST /v1/chat/completions "),
        "{heads:?}"
    );
    let start_line = first_logged_line(&log_file.0);
    assert_eq!(
        start_line["levers"]["meditation_audit_concurrency"], "4:effective:2:served_max_batch_size",
        "{start_line}"
    );
    let corroborated = |field: &str, value: &str| {
        serde_json::json!({
            "field": field, "value": value, "provenance": "corroborated", "reported": value,
        })
    };
    assert_eq!(
        start_line["served"],
        serde_json::json!([
            {"field": "engine_commit", "value": commit, "provenance": "declared"},
            corroborated("served_cache_mode", "8,8"),
            corroborated("served_cache_size", "163840"),
            corroborated(
                "served_chat_template_sha256",
                "c3cf9e34abf4f9e36c2d72165aa9c132d3e2a725b6c2586aaa3a8af9d7a81041"
            ),
            corroborated("served_chunk_size", "2048"),
            corroborated("served_max_batch_size", "2"),
            corroborated("served_max_seq_len", "163840"),
            corroborated("served_model", "Qwen3.8-27B-exl3-3.00bpw-img1024"),
            // #797: measured, and reported by no engine, so declared.
            {"field": "served_prefix_shared", "value": "true", "provenance": "declared"},
            corroborated("served_prompt_template", "chat_template"),
            corroborated("served_use_vision", "true"),
            {
                "field": "served_draft", "value": "true", "provenance": "corroborated",
                "reported": "draft_n 72, draft_n_accepted 44",
            },
        ]),
        "{start_line}"
    );
    assert_eq!(start_line["version"], log::VERSION, "{start_line}");
    // And its server speaks TabbyAPI's dialect, by name (#496).
    assert_eq!(start_line["serving"]["dialect"], "tabbyapi", "{start_line}");
}

/// #718: BEGIN's start, as shipped -- `diet/drive/floor.toml` against a
/// server answering as the floor does (config r2's captured `/v1/model`, and
/// a warm reply), with BEGIN's empty worktree and auth file -- starts with no
/// refusal, naming today's floor; and (#721) with the product on: the model's
/// commands under the sandbox with approvals off, self-capture on, and the
/// question before a meditation. No fork follows a read or a scoping ask
/// (#1163).
#[test]
fn begins_floor_regimen_starts_against_the_floors_tabbyapi() {
    let floor = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("drive/floor.toml");
    let path = floor.to_string_lossy().into_owned();
    let stub = Stub::serving(vec![tabby_model_card(163_840), warm()]).expect("loopback");
    let log_file = file_holding("log", "");
    let logged = log_file.0.to_string_lossy().into_owned();
    let tree = Dir::new("begin-worktree");
    let auth = file_holding("auth", "driver:s3cret\n");
    let auth_path = auth.0.to_string_lossy().into_owned();
    let args = [
        "--regimen",
        &path,
        "--log",
        &logged,
        "--worktree",
        &tree.path(),
        "--auth-file",
        &auth_path,
    ];
    // The floor reads everywhere under the sandbox (`sandbox_reads = "all"`),
    // which is built for Seatbelt alone: elsewhere serve refuses it, and so
    // does a Mac without `sandbox-exec`. Each refusal is asserted where it
    // applies; the start on a Mac with Seatbelt.
    if !cfg!(target_os = "macos") {
        let (code, said) = run_briefly(&stub.url(), &args);
        assert!(code.is_some_and(|code| code != 0), "{code:?}: {said}");
        assert!(said.contains("is not built for"), "{said}");
        return;
    }
    if !sandbox_runner_on_path() && std::env::var_os("DIET_REQUIRE_SANDBOX").is_none() {
        let (code, said) = run_briefly(&stub.url(), &args);
        assert!(code.is_some_and(|code| code != 0), "{code:?}: {said}");
        assert!(
            said.contains(&format!(
                "`{}` is not on this host",
                diet::isolation::seatbelt::RUNNER
            )),
            "{said}"
        );
        return;
    }
    let served = start(&stub.url(), &args);
    assert_eq!(
        served.substrate.as_deref(),
        Some("accel24-tabbyapi-exl3-qwen38-27b-3p00")
    );
    assert_eq!(
        served.engine_identity.as_deref(),
        Some("declared (the engine not asked)")
    );
    let levers = &first_logged_line(&log_file.0)["levers"];
    for (lever, word) in [
        ("isolation", "sandbox"),
        ("approval", "none"),
        ("tool_surface", "bash"),
        ("fork_warrant", "none"),
        ("meditation_interview", "on"),
    ] {
        assert_eq!(levers[lever], word, "{lever}: {levers}");
    }
    assert!(
        levers["self_capture"]
            .as_str()
            .is_some_and(|state| state.starts_with("on:")),
        "{levers}"
    );
}

#[test]
fn a_drive_server_refuses_a_contradicted_setting_and_takes_a_silent_draft_as_declared() {
    let id = "accel24-tabbyapi-exl3-qwen38-27b-3p00";
    let regimen = regimen_registered(id);
    let path = regimen.0.to_string_lossy().into_owned();
    // A cache the entry does not declare: refused before the probe, naming
    // the field and both values.
    let stub = Stub::serving(vec![tabby_model_card(131_072), warm()]).expect("loopback");
    let (code, said) = run_briefly(&stub.url(), &["--regimen", &path]);
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said.contains("`served_cache_size`")
            && said.contains("\\\"163840\\\"")
            && said.contains("\\\"131072\\\""),
        "{said}"
    );
    assert_eq!(stub.heads().len(), 1, "no probe after a contradiction");
    // A declared draft whose probe produced no draft tokens is silence, not
    // a contradiction: the start goes on, the draft declared.
    let stub = Stub::serving(vec![tabby_model_card(163_840), Act::Raw(CAPTURED.to_vec())])
        .expect("loopback");
    let log_file = file_holding("log", "");
    let logged = log_file.0.to_string_lossy().into_owned();
    let served = start(&stub.url(), &["--regimen", &path, "--log", &logged]);
    assert_eq!(served.substrate.as_deref(), Some(id));
    let start_line = first_logged_line(&log_file.0);
    let draft = start_line["served"]
        .as_array()
        .and_then(|fields| fields.iter().find(|field| field["field"] == "served_draft"))
        .cloned();
    assert_eq!(
        draft,
        Some(
            serde_json::json!({"field": "served_draft", "value": "true", "provenance": "declared"})
        ),
        "{start_line}"
    );
    drop(served);
    // An unreachable server is refused as one: nobody is ever given this port.
    let (code, said) = run_briefly("http://127.0.0.1:9/v1", &["--regimen", &path]);
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("not reachable"), "{said}");
}

#[test]
fn a_drive_server_given_a_base_url_asks_its_chat_completions() {
    // #496's live turn: a server's bare base URL was a 404 on the first
    // request. A base URL, or one ending in `/v1`, is completed.
    for suffix in ["", "/", "/v1"] {
        let stub = Stub::serving(vec![Act::Raw(ANSWERED.to_vec())]).expect("loopback");
        let url = stub.url();
        let base = format!(
            "{}{suffix}",
            url.strip_suffix("/v1/chat/completions")
                .expect("the stub's path")
        );
        let served = start(&base, &[]);
        let address = served.listening.clone();
        let reply = post(&address, &address, r#"{"kind":"ask","text":"hi"}"#);
        assert_eq!(status(&reply), 200, "{reply}");
        let read = exchange(
            &address,
            &format!("GET /events?from=0 HTTP/1.1\r\nHost: {address}\r\n\r\n"),
            |read| read.contains("turn.settled"),
        );
        assert!(read.contains("turn.settled"), "{read}");
        drop(served);
        let heads = stub.heads();
        assert!(
            heads
                .iter()
                .any(|head| head.starts_with("POST /v1/chat/completions ")),
            "{base}: {heads:#?}"
        );
    }
}

#[test]
fn a_drive_server_sends_the_substrates_declared_template_kwargs() {
    // The reasoning ruling: Qwen's convention keeps reasoning in history, so
    // the floor's entry declares `preserve_thinking` and serve sends it on
    // every request; with thinking on and no level, the log names the
    // template's default.
    let id = "accel24-tabbyapi-exl3-qwen38-27b-3p00";
    let hardware = diet::drive::registry::identity(diet::drive::registry::REGISTRY, id)
        .expect("registered")
        .hardware_fingerprint;
    let regimen = file_holding(
        "regimen",
        &format!(
            "arm = \"a\"\ndogma_version = 0\nsubstrate = \"{id}\"\n\
             substrate_reasoning = \"on\"\nsubstrate_hardware = \"{hardware}\"\n\
             [sampler]\nseed = 7\n"
        ),
    );
    let path = regimen.0.to_string_lossy().into_owned();
    let stub = Stub::serving(vec![tabby_model_card(163_840), warm()]).expect("loopback");
    let log_file = file_holding("log", "");
    let logged = log_file.0.to_string_lossy().into_owned();
    let _served = start(&stub.url(), &["--regimen", &path, "--log", &logged]);
    let start_line = first_logged_line(&log_file.0);
    assert_eq!(
        start_line["template_kwargs"],
        serde_json::json!({"enable_thinking": true, "preserve_thinking": true}),
        "{start_line}"
    );
    assert_eq!(
        start_line["reasoning_effort_default"], "xhigh",
        "{start_line}"
    );
}

#[test]
fn a_drive_server_says_when_its_log_flag_emptied_a_file() {
    // Ruled on #230: the file is truncated, as the scripted path's output is,
    // and the announcement says so.
    let stub = Stub::serving(Vec::new()).expect("loopback");
    let held = file_holding("log", "an earlier session's log\n");
    let path = held.0.to_string_lossy().into_owned();
    let served = start(&stub.url(), &["--log", &path]);
    assert_eq!(served.log, Some((path, true)));
    // And without the flag, nothing is claimed.
    let served = start(&stub.url(), &[]);
    assert_eq!(served.log, None);
}

/// `diet-drive serve` started through `sh` with `prelude` before it, its
/// first line read and its stdout then closed -- unlike `start`, which keeps
/// reading.
fn start_through_sh(prelude: &str, endpoint: &str, extra: &[&str]) -> (Child, String, HeadFile) {
    let head = file_holding("head", HEAD);
    let mut child = Command::new("sh")
        .arg("-c")
        .arg(format!("{prelude}; exec \"$0\" \"$@\""))
        .arg(DRIVE)
        .args([
            "serve",
            "--endpoint",
            endpoint,
            "--model",
            "a-model",
            "--head",
        ])
        .arg(&head.0)
        .args(extra)
        .stdout(Stdio::piped())
        .spawn()
        .expect("sh starts");
    let mut first = String::new();
    let mut stdout = BufReader::new(child.stdout.take().expect("stdout is piped"));
    let _ = stdout.read_line(&mut first);
    drop(stdout);
    let listening = log_line_object(&first)["listening"]
        .as_str()
        .unwrap_or_else(|| panic!("no announcement: {first}"))
        .to_owned();
    (child, listening, head)
}

#[test]
fn a_drive_server_whose_log_cannot_be_written_stops_even_with_its_stdout_closed() {
    // A file-size limit of 1024 bytes, its signal ignored, so the log's
    // write fails as a full disk's would; and stdout closed after the
    // announcement, which once turned the failure into a panic that left
    // the server running with its log stopped (#230's review, finding 1).
    // 1024 bytes sits between what is written before the model answers --
    // the start line, which names its build since #757, the ask, the
    // settlement and the request: 567 bytes -- and the whole session's
    // 1360, so the write fails in the middle of the turn. `ulimit -f` counts
    // in 1024-byte blocks in macOS's `sh` and 512-byte blocks in Linux's, so
    // the same bytes are one block or two.
    let blocks = if cfg!(target_os = "macos") { 1 } else { 2 };
    let stub = Stub::serving(vec![Act::Raw(CAPTURED.to_vec())]).expect("loopback");
    let log_file = file_holding("log", "");
    let path = log_file.0.to_string_lossy().into_owned();
    let (mut child, address, _head) = start_through_sh(
        &format!("ulimit -f {blocks}; trap '' XFSZ"),
        &stub.url(),
        &["--log", &path],
    );
    // A busy server can come to that write, and stop, before it replies.
    let _ = post(&address, &address, r#"{"kind":"ask","text":"hi"}"#);
    assert_eq!(
        exit_of(&mut child),
        Some(3),
        "a log that stopped stops the server"
    );
}

/// `child`'s exit code, or `None` if it was still running after
/// [`PATIENCE`], when it is killed.
fn exit_of(child: &mut Child) -> Option<i32> {
    let give_up = Instant::now() + PATIENCE;
    while Instant::now() < give_up {
        if let Some(exited) = child.try_wait().expect("the child is waited on") {
            return exited.code();
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = child.kill();
    let _ = child.wait();
    None
}

/// Where the log cannot be written, serve stops at once, and nobody could stop
/// its commands after that. So it ends them first: one in the background, and
/// one that a call left running. Seatbelt's alone, since `bwrap` ends a command
/// with serve by itself.
#[test]
fn a_drive_server_whose_log_cannot_be_written_ends_its_commands_first() {
    if !cfg!(target_os = "macos") || !sandbox_runner_on_path() {
        eprintln!("not run: needs a Mac with Seatbelt");
        return;
    }
    // Each writes its count into a file, for some two minutes.
    let counts = |file: &str| {
        format!("trap '' TERM; for n in $(seq 1200); do echo $n > {file}; sleep 0.1; done")
    };
    // The second call leaves one running, prints so much that its output has a
    // file, and goes on.
    let left = format!(
        "({}) > /dev/null 2>&1 & seq 500000; echo yes > printed; sleep 60",
        counts("left")
    );
    let stub = Stub::serving_with_props(
        vec![a_background_call(&counts("background")), a_call(&left)],
        &diet::drive::canned::build_info(),
    )
    .expect("loopback");
    let top = "approval = \"none\"\n";
    let regimen = commands_regimen(top, "isolation = \"sandbox\"", "[limits]\nmax_steps = 4\n");
    let (tree, auth) = (
        Dir::new("unwritten"),
        file_holding("auth", "author:s3cret\n"),
    );
    let (log_file, temporary) = (file_holding("log", ""), Dir::new("unwritten-temporary"));
    let named = [&regimen, &auth, &log_file].map(|file| file.0.to_string_lossy().into_owned());
    let (mut child, address, _head) = start_through_sh(
        &format!(
            "ulimit -f 64; trap '' XFSZ; export TMPDIR='{}'",
            temporary.path()
        ),
        &stub.url(),
        &[
            "--regimen",
            &named[0],
            "--worktree",
            &tree.path(),
            "--auth-file",
            &named[1],
            "--log",
            &named[2],
        ],
    );
    let _ = post_authed(&address, "/commands", r#"{"kind":"ask","text":"go"}"#);
    let count = |file: &str| std::fs::read_to_string(tree.0.join(file)).unwrap_or_default();
    let give_up = Instant::now() + PATIENCE;
    while ["background", "left", "printed"]
        .iter()
        .any(|file| count(file).is_empty())
    {
        assert!(Instant::now() < give_up, "the commands do not run");
        std::thread::sleep(Duration::from_millis(20));
    }
    // Its line is longer than the log's file may be.
    let long = format!("echo {}", "x".repeat(100_000));
    let long = serde_json::json!({"kind": "shell", "command": long});
    let _ = post_authed(&address, "/commands", &long.to_string());
    assert_eq!(exit_of(&mut child), Some(3));
    let counted = ["background", "left"].map(count);
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(["background", "left"].map(count), counted, "they run on");
    assert_eq!(names_in(&temporary), [""; 0], "it left something");
}

/// What is in the folder `dir`.
fn names_in(dir: &Dir) -> Vec<String> {
    let held = std::fs::read_dir(&dir.0).expect("the folder");
    held.map(|held| held.expect("a file").file_name().to_string_lossy().into())
        .collect()
}

/// On a Mac, `git` asks Xcode where it is, which takes seconds. A session's commands
/// have the answers that are kept from before, from the first one on.
#[test]
fn a_sessions_commands_have_what_xcode_has_answered_before() {
    if !cfg!(target_os = "macos") || !sandbox_runner_on_path() {
        eprintln!("not run: needs a Mac with Seatbelt");
        return;
    }
    let stub = Stub::serving_with_props(
        vec![
            a_call("cat \"$TMPDIR/xcrun_db\""),
            Act::Raw(ANSWERED.to_vec()),
        ],
        &diet::drive::canned::build_info(),
    )
    .expect("loopback");
    let top = "approval = \"none\"\n\
               env_passthrough = [\"XDG_STATE_HOME\", \"DEVELOPER_DIR\"]\n";
    let regimen = commands_regimen(top, "isolation = \"sandbox\"", "[limits]\nmax_steps = 4\n");
    let (tree, auth) = (Dir::new("xcode"), file_holding("auth", "author:s3cret\n"));
    let state = Dir::new("xcode-state");
    std::fs::create_dir(state.0.join("discipline")).expect("a folder");
    let kept = state.0.join("discipline/xcrun_db");
    std::fs::write(kept, "what Xcode has answered").expect("a file");
    let named = [&regimen, &auth].map(|file| file.0.to_string_lossy().into_owned());
    let served = start_with(
        &stub.url(),
        &[
            "--regimen",
            &named[0],
            "--worktree",
            &tree.path(),
            "--auth-file",
            &named[1],
        ],
        // No Xcode is there, so nothing new is asked.
        &[
            ("XDG_STATE_HOME", &state.path()),
            ("DEVELOPER_DIR", &tree.path()),
        ],
    );
    let _ = post_authed(
        &served.listening,
        "/commands",
        r#"{"kind":"ask","text":"go"}"#,
    );
    let read = events_authed(&served.listening, |read| {
        read.contains(r#""reason":"final""#)
    });
    assert!(read.contains("what Xcode has answered"), "{read}");
}

/// A serve leaves nothing in the temporary folder: one that refuses its start,
/// and one whose session has ended.
#[test]
fn a_drive_server_leaves_nothing_in_the_temporary_folder() {
    if !cfg!(target_os = "macos") || !sandbox_runner_on_path() {
        eprintln!("not run: needs a Mac with Seatbelt");
        return;
    }
    let taken = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    let port = std::net::TcpListener::local_addr(&taken).expect("its address");
    let port = port.port().to_string();
    let stub = Stub::serving_with_props(
        vec![
            a_background_call("echo printed; sleep 60"),
            Act::Raw(ANSWERED.to_vec()),
        ],
        &diet::drive::canned::build_info(),
    )
    .expect("loopback");
    let top = "approval = \"none\"\n";
    let regimen = commands_regimen(top, "isolation = \"sandbox\"", "[limits]\nmax_steps = 4\n");
    let (tree, auth) = (Dir::new("leaves"), file_holding("auth", "author:s3cret\n"));
    let named = [&regimen, &auth].map(|file| file.0.to_string_lossy().into_owned());
    let (tree_path, temporary) = (tree.path(), Dir::new("leaves-temporary"));
    let args = [
        "--regimen",
        &named[0],
        "--worktree",
        &tree_path,
        "--auth-file",
        &named[1],
    ];
    let temporary_path = temporary.path();
    let env = [("TMPDIR", temporary_path.as_str())];
    let refused = [&args[..], &["--port", &port]].concat();
    let (code, said) = run_briefly_as_with("m", &stub.url(), &refused, &env);
    assert!(said.contains("cannot listen on"), "{code:?}: {said}");
    assert_eq!(names_in(&temporary), [""; 0], "it refused its start");
    let mut served = start_with(&stub.url(), &args, &env);
    let address = served.listening.clone();
    let _ = post_authed(&address, "/commands", r#"{"kind":"ask","text":"go"}"#);
    events_authed(&address, |read| read.contains(r#""reason":"final""#));
    assert_ne!(names_in(&temporary), [""; 0], "its commands have a folder");
    let _ = post_authed(&address, "/commands", r#"{"kind":"end"}"#);
    assert_eq!(exit_of(&mut served.child), Some(0));
    assert_eq!(names_in(&temporary), [""; 0], "its session has ended");
}

#[test]
fn a_drive_server_removes_the_output_files_that_a_killed_one_left() {
    let folder = Dir::new("left-outputs");
    let mut gone = Command::new("/usr/bin/true").spawn().expect("it runs");
    gone.wait().expect("it ended");
    let left = folder.0.join(format!("diet-output-{}-0", gone.id()));
    std::fs::write(&left, "what it had printed").expect("a file");
    let stub =
        Stub::serving_with_props(Vec::new(), &diet::drive::canned::build_info()).expect("loopback");
    let _served = start_with(
        &stub.url(),
        &["--regimen", &dev_loop()],
        &[("TMPDIR", &folder.path())],
    );
    let give_up = Instant::now() + PATIENCE;
    while left.exists() {
        assert!(Instant::now() < give_up, "it is still there");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_drive_server_refuses_an_uncreatable_log_file_before_anything_binds() {
    let stub = Stub::serving(Vec::new()).expect("loopback");
    let path = std::env::temp_dir()
        .join(format!("diet-drive-no-such-dir-{}", std::process::id()))
        .join("log.jsonl");
    let (code, said) = run_briefly(&stub.url(), &["--log", &path.to_string_lossy()]);
    assert_eq!(code, Some(3), "{said}");
    assert!(
        said.contains("cannot be written") && !said.contains("listening"),
        "{said}"
    );
}

#[test]
fn a_drive_server_that_fails_to_start_leaves_an_existing_log_file_as_it_was() {
    // Emptied only once the server runs (#230's review, finding 3).
    let held = file_holding("log", "an earlier session's log\n");
    let path = held.0.to_string_lossy().into_owned();
    let taken = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    let port = std::net::TcpListener::local_addr(&taken)
        .expect("its address")
        .port()
        .to_string();
    let stub = Stub::serving(Vec::new()).expect("loopback");
    let (code, said) = run_briefly(&stub.url(), &["--log", &path, "--port", &port]);
    // Exit 2 is shared with a usage refusal: the reason says it was the bind
    // (#264, round 3).
    assert_eq!(code, Some(2), "the bind fails: {said}");
    assert!(
        said.contains("cannot listen on"),
        "the bind, not usage: {said}"
    );
    assert_eq!(
        std::fs::read_to_string(&held.0).expect("still there"),
        "an earlier session's log\n"
    );
}

/// The dev loop's regimen, which names the canned substrate.
fn dev_loop() -> String {
    format!("{}/drive/dev-loop.toml", env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn a_drive_server_starts_a_canned_regimen_only_on_the_canned_server() {
    // #219 item 11: the canned regime is checked like any other, by the
    // literal its server reports (`canned-` and the acts' digest).
    let canned = diet::drive::canned::build_info();
    let stub = Stub::serving_with_props(Vec::new(), &canned).expect("loopback");
    let served = start(&stub.url(), &["--regimen", &dev_loop()]);
    assert_eq!(
        (
            served.substrate.as_deref(),
            served.engine_build.as_deref(),
            served.engine_identity.as_deref()
        ),
        (
            Some("canned-cache-n"),
            Some(canned.as_str()),
            Some("unreported (literal matched)")
        )
    );
}

/// The first line of the log at `path`, once its writer has put it there whole.
fn first_logged_line(path: &std::path::Path) -> serde_json::Value {
    let deadline = Instant::now() + PATIENCE;
    loop {
        let written = std::fs::read_to_string(path).unwrap_or_default();
        if let Some((first, _)) = written.split_once('\n') {
            return log_line_object(first);
        }
        assert!(Instant::now() < deadline, "nothing was logged");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_drive_servers_log_carries_the_substrate_claim_it_announced() {
    // #292: the claim reached stdout only, so a log read later could not say
    // which substrate the session claimed. Both paths of the engine check,
    // so a swapped identity word is seen: the commit path, and the canned
    // regimen's literal.
    let id = "accel24-llamacpp-qwen38-27b-iq3s";
    let commit = diet::drive::registry::identity(diet::drive::registry::REGISTRY, id)
        .expect("registered")
        .engine_commit
        .expect("an engine_commit");
    let regimen = regimen_registered(id);
    let committed = regimen.0.to_string_lossy().into_owned();
    let build = format!("b1-{}", &commit[..7]);
    let canned = diet::drive::canned::build_info();
    for (stub, regimen, announced_as, logged_as) in [
        (
            Stub::serving(vec![props_saying(&build), warm()]).expect("loopback"),
            committed,
            "checked (commit)",
            "engine_commit",
        ),
        (
            Stub::serving_with_props(Vec::new(), &canned).expect("loopback"),
            dev_loop(),
            "unreported (literal matched)",
            "engine_build_info",
        ),
    ] {
        let log_file = file_holding("log", "");
        let path = log_file.0.to_string_lossy().into_owned();
        let served = start(&stub.url(), &["--regimen", &regimen, "--log", &path]);
        assert_eq!(served.engine_identity.as_deref(), Some(announced_as));
        let start_line = first_logged_line(&log_file.0);
        assert_eq!(start_line["kind"], "session.start", "{start_line}");
        let claimed = |key: &str| start_line[key].as_str().map(str::to_owned);
        // v7 (#509): the engine's field, corroborated, and what it reported.
        let field = |key: &str| start_line["served"][0][key].as_str().map(str::to_owned);
        assert_eq!(
            (
                claimed("substrate"),
                claimed("registry_sha256"),
                field("reported"),
                field("field"),
                field("provenance"),
            ),
            (
                served.substrate.clone(),
                served.registry_sha256.clone(),
                served.engine_build.clone(),
                Some(logged_as.to_owned()),
                Some("corroborated".to_owned()),
            ),
            "the log claims what stdout announced: {start_line}"
        );
        assert!(served.substrate.is_some() && served.engine_build.is_some());
        drop(served);

        // And the reader takes it: the claim is the format's, whole.
        let checked = Command::new(DIET)
            .arg("check-log")
            .arg(&log_file.0)
            .output()
            .expect("diet runs");
        let said = String::from_utf8_lossy(&checked.stdout);
        assert_eq!(checked.status.code(), Some(0), "{said}");
        let read = log_line_object(&said);
        assert_eq!(
            read["value"]["events"][0]["served"][0]["field"].as_str(),
            Some(logged_as),
            "{said}"
        );
    }

    // Without a regimen, nothing is claimed.
    let stub = Stub::serving(Vec::new()).expect("loopback");
    let log_file = file_holding("log", "");
    let path = log_file.0.to_string_lossy().into_owned();
    let served = start(&stub.url(), &["--log", &path]);
    let start_line = first_logged_line(&log_file.0);
    drop(served);
    for key in [
        "substrate",
        "registry_sha256",
        "engine_build",
        "engine_identity",
    ] {
        assert!(start_line.get(key).is_none(), "{start_line}");
    }
}

#[test]
fn a_drive_server_refuses_a_canned_regimen_against_a_live_server() {
    // A live llama.cpp under the dev loop's regimen once started and
    // announced a canned identity that was false (#219 item 11).
    let stub = Stub::serving(vec![props_saying("b8-e486f80")]).expect("loopback");
    let (code, said) = run_briefly(&stub.url(), &["--regimen", &dev_loop()]);
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said.contains("b8-e486f80") && said.contains(&diet::drive::canned::build_info()),
        "both values, the registry's literal among them: {said}"
    );
    assert!(
        said.contains(diet::drive::engine::CANNED_SERVER_ONLY),
        "and where a canned substrate is served: {said}"
    );
}

#[test]
fn a_drive_server_refuses_a_canned_regimen_against_a_server_whose_props_has_no_build_info() {
    // The stand-in's case (#219's dry run): `/props` answers with no
    // `build_info` at all, and the refusal still says who serves canned.
    let stub = Stub::serving(vec![Act::Answer("{}".to_owned())]).expect("loopback");
    let (code, said) = run_briefly(&stub.url(), &["--regimen", &dev_loop()]);
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said.contains("no string `build_info`")
            && said.contains(diet::drive::engine::CANNED_SERVER_ONLY),
        "{said}"
    );
}

#[test]
fn a_drive_server_refuses_a_registered_model_substrate_and_says_what_to_drive_instead() {
    let regimen = regimen_registered("accel24-beellama-qwen27b-q4kxl");
    let stub = Stub::serving(vec![props_saying("b8-e486f80")]).expect("loopback");
    let (code, said) = run_briefly(&stub.url(), &["--regimen", &regimen.0.to_string_lossy()]);
    assert_eq!(code, Some(1), "{said}");
    assert!(
        !said.contains(diet::drive::engine::CANNED_SERVER_ONLY)
            && said.contains(diet::drive::engine::REGISTERED_SERVER_ONLY),
        "{said}"
    );
}

#[test]
fn a_drive_server_refuses_a_canned_regimen_against_a_server_with_no_props() {
    let stub = Stub::serving(vec![Act::Status(404, "no such route".to_owned())]).expect("loopback");
    let (code, said) = run_briefly(&stub.url(), &["--regimen", &dev_loop()]);
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("answered 404"), "{said}");
}

/// `diet`, the checker.
const DIET: &str = env!("CARGO_BIN_EXE_diet");

/// The start names the regimen's bytes as serve read them, and the summary's
/// product is the file beside the record: the dev-loop regimen warrants no
/// fork, so the working memory is empty.
fn the_start_and_summary_name_the_regimen_and_the_product(
    written: &str,
    report: &serde_json::Value,
    path: &str,
) {
    let rows: Vec<serde_json::Value> = written.lines().map(log_line_object).collect();
    assert_eq!(
        rows[0]["regimen_sha256"].as_str(),
        Some(diet::digest::sha256_hex(&std::fs::read(dev_loop()).expect("the regimen")).as_str()),
        "{written}"
    );
    // The dev-loop regimen warrants no fork and runs no commands.
    assert_eq!(
        (
            rows[0]["levers"]["fork_warrant"].as_str(),
            rows[0]["levers"]["approval"].as_str()
        ),
        (Some("none"), Some("undeclared")),
        "{written}"
    );
    // The canned server names no window, so no request was clamped (#588).
    assert!(
        rows[0]["levers"]["step_and_output_limits"]
            .as_str()
            .is_some_and(|word| word.ends_with(":unclamped")),
        "{written}"
    );
    let product = PathBuf::from(format!("{path}.product.txt"));
    assert_eq!(std::fs::read(&product).expect("the product"), b"");
    assert_eq!(
        (
            rows[rows.len() - 1]["product_sha256"].as_str(),
            report["product_sha256"].as_str()
        ),
        (
            Some(diet::digest::sha256_hex(b"").as_str()),
            Some(diet::digest::sha256_hex(b"").as_str())
        ),
        "{written}"
    );
    let _ = std::fs::remove_file(&product);
}

#[test]
fn a_drive_server_records_a_two_turn_session_that_check_record_reads() {
    // #157's acceptance as ruled (a): the projection and the unspellable
    // path, nothing about counts -- the canned substrate is not a cited
    // engine, so every turn and response is named, never derived.
    // The canned regimen passes only on the canned server (#243).
    let stub = Stub::serving_with_props(
        vec![Act::Raw(ANSWERED.to_vec()), Act::Raw(ANSWERED.to_vec())],
        &diet::drive::canned::build_info(),
    )
    .expect("loopback");
    let record = file_holding("record", "");
    let path = record.0.to_string_lossy().into_owned();
    let served = start(&stub.url(), &["--regimen", &dev_loop(), "--record", &path]);
    assert_eq!(
        served.record,
        Some((path.clone(), false)),
        "nothing was there to empty"
    );
    let address = served.listening.clone();
    for turn in 1..=2 {
        let reply = post(&address, &address, r#"{"kind":"ask","text":"hi"}"#);
        assert_eq!(status(&reply), 200, "{reply}");
        exchange(
            &address,
            &format!("GET /events?from=0 HTTP/1.1\r\nHost: {address}\r\n\r\n"),
            |read| read.matches(r#""to":"awaiting""#).count() >= turn,
        );
    }
    let reply = post(&address, &address, r#"{"kind":"end"}"#);
    assert_eq!(status(&reply), 200, "{reply}");

    let sidecar = PathBuf::from(format!("{path}.unspellable.json"));
    // The report, written after both files: its digests are theirs.
    let report = log_line_object(
        &served
            .said
            .recv_timeout(PATIENCE)
            .expect("the record's report"),
    );
    assert_eq!(
        (
            report["record_sha256"].as_str().map(str::to_owned),
            report["sidecar_sha256"].as_str().map(str::to_owned)
        ),
        (
            Some(diet::digest::sha256_hex(
                &std::fs::read(&record.0).expect("the record")
            )),
            Some(diet::digest::sha256_hex(
                &std::fs::read(&sidecar).expect("the sidecar")
            ))
        ),
        "{report}"
    );
    let checked = Command::new(DIET)
        .args(["check-record"])
        .arg(&record.0)
        .output()
        .expect("diet runs");
    assert_eq!(
        checked.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&checked.stdout)
    );
    let written = std::fs::read_to_string(&record.0).expect("the record");
    let kinds: Vec<String> = written
        .lines()
        .map(|line| {
            log_line_object(line)["record"]
                .as_str()
                .expect("a row's kind")
                .to_owned()
        })
        .collect();
    // The second request's head grew by the first turn's ask and answer,
    // rebuilt from the log and named by client::head (ruled on #157). Every
    // turn and response has its row (#645), counted by the server's usage.
    assert_eq!(
        kinds,
        [
            "start",
            "turn",
            "request",
            "response",
            "turn",
            "request",
            "prefix.changed",
            "response",
            "summary"
        ],
        "{written}"
    );
    assert!(written.contains(r#""prefill_from":"usage""#), "{written}");
    the_start_and_summary_name_the_regimen_and_the_product(&written, &report, &path);
    assert!(
        !written.contains(r#""reason":"unattributed""#),
        "the head was rebuilt: {written}"
    );
    let named = log_line_object(&std::fs::read_to_string(&sidecar).expect("the sidecar"));
    let items = named["unspellable"].as_array().expect("a list");
    let named_kinds: Vec<&str> = items
        .iter()
        .filter_map(|item| item["kind"].as_str())
        .collect();
    // Nothing went unspelled: the server's usage counted every row (#645).
    assert!(named_kinds.is_empty(), "{named}");
    let _ = std::fs::remove_file(&sidecar);
}

/// #573: the log's `session.start` carries the same `levers` as the
/// record's start row -- one reading of the regimen, written to both, the
/// window clamp's word included.
#[test]
fn a_drive_servers_log_and_record_start_carry_the_same_levers() {
    let stub = Stub::serving_with_props(
        vec![Act::Raw(ANSWERED.to_vec())],
        &diet::drive::canned::build_info(),
    )
    .expect("loopback");
    let record = file_holding("record", "");
    let log = file_holding("log", "");
    let record_path = record.0.to_string_lossy().into_owned();
    let log_path = log.0.to_string_lossy().into_owned();
    let served = start(
        &stub.url(),
        &[
            "--regimen",
            &dev_loop(),
            "--record",
            &record_path,
            "--log",
            &log_path,
        ],
    );
    let address = served.listening.clone();
    let reply = post(&address, &address, r#"{"kind":"ask","text":"hi"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
    exchange(
        &address,
        &format!("GET /events?from=0 HTTP/1.1\r\nHost: {address}\r\n\r\n"),
        |read| read.contains(r#""to":"awaiting""#),
    );
    let reply = post(&address, &address, r#"{"kind":"end"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
    served
        .said
        .recv_timeout(PATIENCE)
        .expect("the record's report");
    let logged = first_logged_line(&log.0);
    let written = std::fs::read_to_string(&record.0).expect("the record");
    let start_row = log_line_object(written.lines().next().expect("a start row"));
    assert_eq!(logged["kind"], "session.start", "{logged}");
    assert!(
        logged["levers"]["step_and_output_limits"]
            .as_str()
            .is_some_and(|word| word.ends_with(":unclamped")),
        "{logged}"
    );
    assert_eq!(logged["levers"], start_row["levers"], "{logged}\n{written}");
    let _ = std::fs::remove_file(format!("{record_path}.unspellable.json"));
    let _ = std::fs::remove_file(format!("{record_path}.product.txt"));
}

#[test]
fn a_drive_server_empties_an_earlier_record_and_its_sidecar_when_it_starts() {
    // Left in place until the session ends, an earlier run's record would
    // read as this session's if this one never ended (#264's review). An
    // empty record beside a stale sidecar is announced as emptied too.
    for earlier in ["an earlier session's record\n", ""] {
        let stub = Stub::serving_with_props(Vec::new(), &diet::drive::canned::build_info())
            .expect("loopback");
        let record = file_holding("record", earlier);
        let path = record.0.to_string_lossy().into_owned();
        let sidecar = PathBuf::from(format!("{path}.unspellable.json"));
        std::fs::write(&sidecar, "an earlier session's sidecar\n").expect("written");
        let product = PathBuf::from(format!("{path}.product.txt"));
        std::fs::write(&product, "an earlier session's product\n").expect("written");
        let served = start(&stub.url(), &["--regimen", &dev_loop(), "--record", &path]);
        let left = (
            served.record.clone(),
            std::fs::read_to_string(&record.0).expect("the record"),
            sidecar.exists(),
            product.exists(),
        );
        let _ = std::fs::remove_file(&sidecar);
        let _ = std::fs::remove_file(&product);
        assert_eq!(
            left,
            (Some((path, true)), String::new(), false, false),
            "{earlier:?}"
        );
    }
}

#[test]
fn a_drive_server_whose_writers_fail_names_what_they_had_emptied() {
    // A failure after the writers start says what it had already emptied
    // (#264, ruled (i)): here the record is emptied, then its sidecar --
    // a directory -- cannot be removed.
    let record = file_holding("record", "an earlier session's record\n");
    let path = record.0.to_string_lossy().into_owned();
    let sidecar = PathBuf::from(format!("{path}.unspellable.json"));
    std::fs::create_dir_all(sidecar.join("held")).expect("a directory where the sidecar goes");
    let stub =
        Stub::serving_with_props(Vec::new(), &diet::drive::canned::build_info()).expect("loopback");
    let (code, said) = run_briefly(&stub.url(), &["--regimen", &dev_loop(), "--record", &path]);
    let _ = std::fs::remove_dir_all(&sidecar);
    assert_eq!(code, Some(3), "{said}");
    assert!(
        said.contains("cannot be removed")
            && said.contains(&format!(
                "already emptied before this failure: the previous record at {path}"
            )),
        "{said}"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn a_drive_server_whose_log_cannot_be_emptied_names_the_record_it_had_emptied() {
    // Linux refuses `ftruncate` on anything but a regular file, so a log at
    // `/dev/null` opens and then cannot be emptied -- after the record was
    // (#264, ruled (i); round 4). macOS empties `/dev/null`, so this path is
    // reached only here.
    let record = file_holding("record", "an earlier session's record\n");
    let path = record.0.to_string_lossy().into_owned();
    let stub =
        Stub::serving_with_props(Vec::new(), &diet::drive::canned::build_info()).expect("loopback");
    let (code, said) = run_briefly(
        &stub.url(),
        &[
            "--regimen",
            &dev_loop(),
            "--record",
            &path,
            "--log",
            "/dev/null",
        ],
    );
    assert_eq!(code, Some(3), "{said}");
    assert!(
        said.contains("the log cannot be emptied")
            && said.contains(&format!(
                "already emptied before this failure: the previous record at {path}"
            )),
        "{said}"
    );
}

#[test]
fn a_drive_server_that_fails_to_bind_leaves_an_earlier_record_and_sidecar_as_they_were() {
    // Emptied only once the address is bound (#264's review, round 2).
    let record = file_holding("record", "an earlier session's record\n");
    let path = record.0.to_string_lossy().into_owned();
    let sidecar = PathBuf::from(format!("{path}.unspellable.json"));
    std::fs::write(&sidecar, "an earlier session's sidecar\n").expect("written");
    let taken = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    let port = std::net::TcpListener::local_addr(&taken)
        .expect("its address")
        .port()
        .to_string();
    let stub =
        Stub::serving_with_props(Vec::new(), &diet::drive::canned::build_info()).expect("loopback");
    let (code, said) = run_briefly(
        &stub.url(),
        &["--regimen", &dev_loop(), "--record", &path, "--port", &port],
    );
    let left = (
        std::fs::read_to_string(&record.0).ok(),
        std::fs::read_to_string(&sidecar).ok(),
    );
    let _ = std::fs::remove_file(&sidecar);
    // Exit 2 is shared with a usage refusal: the reason says it was the bind
    // (#264, round 3).
    assert_eq!(code, Some(2), "the bind fails: {said}");
    assert!(
        said.contains("cannot listen on"),
        "the bind, not usage: {said}"
    );
    assert_eq!(
        left,
        (
            Some("an earlier session's record\n".to_owned()),
            Some("an earlier session's sidecar\n".to_owned())
        )
    );
}

/// The bodies one asked turn sends, served with `extra` flags and, when
/// given, the dev loop's regimen with `top` added at its top level.
fn one_turns_bodies(extra: &[&str], top: Option<&str>) -> Vec<String> {
    let regimen = top.map(|top| {
        let whole = std::fs::read_to_string(dev_loop()).expect("the dev loop's regimen");
        let (before, sampler) = whole
            .split_once("\n[sampler]\n")
            .expect("the dev loop declares a sampler table last");
        format!("{before}\n{top}\n[sampler]\n{sampler}")
    });
    one_turns_bodies_under(extra, regimen.as_deref())
}

/// The bodies one asked turn sends, served with `extra` flags and, when
/// given, `regimen`'s text as its regimen.
fn one_turns_bodies_under(extra: &[&str], regimen: Option<&str>) -> Vec<String> {
    let stub = Stub::serving_with_props(
        vec![Act::Raw(ANSWERED.to_vec())],
        &diet::drive::canned::build_info(),
    )
    .expect("loopback");
    let regimen = regimen.map(|text| file_holding("regimen", text));
    let path = regimen
        .as_ref()
        .map(|file| file.0.to_string_lossy().into_owned());
    let mut args: Vec<&str> = extra.to_vec();
    if let Some(path) = path.as_deref() {
        args.extend(["--regimen", path]);
    }
    let served = start(&stub.url(), &args);
    let address = served.listening.clone();
    let reply = post(&address, &address, r#"{"kind":"ask","text":"hi"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
    let _ = exchange(
        &address,
        &format!("GET /events?from=0 HTTP/1.1\r\nHost: {address}\r\n\r\n"),
        |read| read.contains(r#""reason":"final""#),
    );
    drop(served);
    stub.received()
}

#[test]
fn a_drive_servers_output_cap_is_the_flag_else_the_regimens_else_the_votes_default() {
    // #569: the flag beats the regimen, which beats the default (64,000, the
    // harness vote); a regimen value that is not a positive integer is unset.
    for (extra, top, cap) in [
        (&[][..], None, 64_000),
        (&[][..], Some("max_output_tokens = 1234"), 1234),
        (
            &["--max-output-tokens", "777"][..],
            Some("max_output_tokens = 1234"),
            777,
        ),
        (&[][..], Some("max_output_tokens = 0"), 64_000),
    ] {
        let sent = one_turns_bodies(extra, top);
        let want = format!(r#""max_tokens":{cap}"#);
        assert!(
            sent.iter().any(|body| body.contains(&want)),
            "{extra:?} {top:?}: {sent:?}"
        );
    }
}

#[test]
fn diet_drive_usage_names_the_serve_form() {
    // The top-level usage listed only the scripted drive (#290).
    let out = Command::new(DRIVE).output().expect("diet-drive runs");
    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(said.contains("diet-drive serve --endpoint"), "{said}");
}

#[test]
fn a_drive_server_refuses_a_record_without_a_regimen() {
    let stub = Stub::serving(Vec::new()).expect("loopback");
    let path = std::env::temp_dir()
        .join(format!(
            "diet-drive-unwritten-record-{}.jsonl",
            std::process::id()
        ))
        .to_string_lossy()
        .into_owned();
    let (code, said) = run_briefly(&stub.url(), &["--record", &path]);
    let _ = std::fs::remove_file(&path);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("--record needs --regimen"), "{said}");
}

/// What `diet-drive` exits with, and prints to stdout and stderr, for `args`.
fn asked(args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::new(DRIVE)
        .args(args)
        .output()
        .expect("diet-drive runs");
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn a_drive_help_asked_for_is_an_answer_on_stdout_with_exit_0() {
    // #219 item 8: `--help` exited 2, the code of a usage error, so the first
    // exit code a stranger read said they had done something wrong.
    for args in [
        &["serve", "--help"][..],
        &["serve", "-h"],
        &[
            "serve",
            "--endpoint",
            "http://127.0.0.1:1/v1/chat/completions",
            "--help",
        ],
    ] {
        let (code, stdout, stderr) = asked(args);
        assert_eq!(code, Some(0), "{args:?}: {stderr}");
        assert!(
            stdout.starts_with("usage: diet-drive serve"),
            "{args:?}: {stdout}"
        );
        assert!(stderr.is_empty(), "{args:?}: {stderr}");
    }
    for args in [&["--help"][..], &["-h"]] {
        let (code, stdout, stderr) = asked(args);
        assert_eq!(code, Some(0), "{args:?}: {stderr}");
        assert!(
            stdout.starts_with("usage: diet-drive <regimen>"),
            "{args:?}: {stdout}"
        );
    }
}

#[test]
fn a_drive_usage_error_still_exits_2_and_a_flags_value_is_never_the_question() {
    for args in [
        &["serve"][..],
        &["serve", "--no-such-flag", "x"],
        // `--help` as `--model`'s value is a model named `--help`; the
        // usage is then wrong for want of `--endpoint` and `--head`.
        &["serve", "--model", "--help"],
        &[],
    ] {
        let (code, stdout, stderr) = asked(args);
        assert_eq!(code, Some(2), "{args:?}: {stdout}");
        assert!(stdout.is_empty(), "{args:?}: {stdout}");
        assert!(
            stderr.starts_with("usage: diet-drive"),
            "{args:?}: {stderr}"
        );
    }
}

// ---------------------------------------------------------------------------
// the tool loop's half of serve (#298 point 8, T9)
// ---------------------------------------------------------------------------

/// I0's turn 1: a real llama-server streaming one `bash` call, `ls | wc -l`.
const I0_CALL: &[u8] =
    include_bytes!("../../substrates/measurements/2026-10-02-i0-tool-call-captures/turn1.http");

/// The dev loop's regimen, made to run commands: `top` before it,
/// `isolation` swapped for `isolation_line`, `tail` after it.
fn commands_regimen(top: &str, isolation_line: &str, tail: &str) -> HeadFile {
    let dev = std::fs::read_to_string(dev_loop()).expect("the dev loop's regimen");
    assert!(
        dev.contains("isolation = \"none\""),
        "the dev loop is unconfined"
    );
    let dev = dev.replace("isolation = \"none\"", isolation_line);
    file_holding("regimen", &format!("{top}{dev}\n{tail}"))
}

/// A directory of its own, removed when dropped.
struct Dir(PathBuf);

impl Dir {
    fn new(what: &str) -> Self {
        static MADE: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "diet-drive-serve-{what}-{}-{}",
            std::process::id(),
            MADE.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a directory");
        Self(dir)
    }

    fn path(&self) -> String {
        self.0.to_string_lossy().into_owned()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_drive_server_with_a_regimen_that_runs_commands_needs_an_absolute_worktree() {
    let stub = Stub::serving(Vec::new()).expect("loopback");
    let regimen = commands_regimen(
        "approval = \"ask\"\n",
        "isolation = \"none\"",
        "[limits]\nmax_steps = 4\n",
    );
    let path = regimen.0.to_string_lossy().into_owned();
    let (code, said) = run_briefly(&stub.url(), &["--regimen", &path]);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("--worktree"), "{said}");
    let (code, said) = run_briefly(
        &stub.url(),
        &["--regimen", &path, "--worktree", "a/relative/tree"],
    );
    assert_eq!(
        code,
        Some(2),
        "a relative worktree is a usage error: {said}"
    );
    assert!(stub.received().is_empty(), "no request reached the server");
}

/// `--approval` says whether the session asks before the model does something,
/// and beats the regimen. With neither, a session in a worktree does not ask.
/// The start line says which it is. The flag takes one of its two words, and is
/// for a session that has something to ask about.
#[test]
fn a_drive_server_asks_as_the_flag_says_and_else_as_its_regimen_does() {
    let (tree, auth) = (Dir::new("asks"), file_holding("auth", "author:s3cret\n"));
    let (tree_path, auth_path) = (tree.path(), auth.0.to_string_lossy().into_owned());
    let (asks, none) = ("approval = \"ask\"\n", "approval = \"none\"\n");
    let starts = |regimen: &str, more: &[&str]| -> (Option<i32>, String) {
        let regimen =
            commands_regimen(regimen, "isolation = \"none\"", "[limits]\nmax_steps = 4\n");
        let path = regimen.0.to_string_lossy().into_owned();
        let stub = Stub::serving(Vec::new()).expect("loopback");
        let args = [&["--regimen", &path, "--auth-file", &auth_path], more].concat();
        run_briefly(&stub.url(), &args)
    };
    for (regimen, flag, says) in [
        ("", None, "none"),
        ("", Some("ask"), "ask"),
        ("", Some("none"), "none"),
        (asks, None, "ask"),
        (asks, Some("none"), "none"),
        (none, None, "none"),
        (none, Some("ask"), "ask"),
    ] {
        let regimen =
            commands_regimen(regimen, "isolation = \"none\"", "[limits]\nmax_steps = 4\n");
        let log = file_holding("log", "");
        let named = [&regimen, &log].map(|file| file.0.to_string_lossy().into_owned());
        let stub = Stub::serving_with_props(Vec::new(), &diet::drive::canned::build_info())
            .expect("loopback");
        let mut args = vec!["--regimen", &named[0], "--log", &named[1]];
        args.extend(["--worktree", &tree_path, "--auth-file", &auth_path]);
        args.extend(flag.iter().flat_map(|flag| ["--approval", flag]));
        let _served = start(&stub.url(), &args);
        let start = first_logged_line(&log.0);
        assert_eq!(start["levers"]["approval"], says, "{start}");
        let off = start
            .get("approvals_off")
            .and_then(serde_json::Value::as_bool);
        assert_eq!(off, (says == "none").then_some(true), "{start}");
        assert_eq!(start["tools"][0], "bash", "{start}");
    }
    let (code, _) = starts(asks, &["--worktree", &tree_path, "--approval", "always"]);
    assert_eq!(code, Some(2), "a usage error");
    for regimen in ["", none] {
        let (code, said) = starts(regimen, &["--approval", "ask"]);
        assert_eq!(code, Some(2), "{said}");
        assert!(said.contains("--worktree"), "{said}");
    }
    let stub = Stub::serving(Vec::new()).expect("loopback");
    let (code, said) = run_briefly(&stub.url(), &["--approval", "ask"]);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("--approval"), "{said}");
}

/// #942: `--sandbox-unix-socket` is a socket the model's commands may
/// connect to: refused, before any request, when the regimen runs none, and
/// when it is not absolute.
#[test]
fn a_run_socket_is_refused_where_no_command_could_use_it_or_it_is_relative() {
    let stub = Stub::serving(Vec::new()).expect("loopback");
    let (code, said) = run_briefly(
        &stub.url(),
        &["--sandbox-unix-socket", "/private/tmp/x.sock"],
    );
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("--sandbox-unix-socket"), "{said}");
    let tree = Dir::new("socket-tree");
    let regimen = commands_regimen(
        "approval = \"ask\"\n",
        "isolation = \"none\"",
        "[limits]\nmax_steps = 4\n",
    );
    let path = regimen.0.to_string_lossy().into_owned();
    let secrets = Dir::new("socket-auth");
    let auth = format!("{}/drive.auth", secrets.path());
    std::fs::write(&auth, "u:p").expect("the auth file");
    let (code, said) = run_briefly(
        &stub.url(),
        &[
            "--regimen",
            &path,
            "--worktree",
            &tree.path(),
            "--auth-file",
            &auth,
            "--sandbox-unix-socket",
            "x.sock",
        ],
    );
    assert_eq!(code, Some(2), "a relative socket is a usage error: {said}");
    assert!(said.contains("--sandbox-unix-socket"), "{said}");
    assert!(stub.received().is_empty(), "no request reached the server");
}

#[test]
fn a_drive_server_refuses_a_vm_regimen_with_commands_or_without_before_any_request() {
    let tree = Dir::new("vm-tree");
    for top in ["approval = \"none\"\n", ""] {
        let stub = Stub::serving(Vec::new()).expect("loopback");
        let regimen = commands_regimen(top, "isolation = \"vm\"", "");
        let path = regimen.0.to_string_lossy().into_owned();
        let mut args = vec!["--regimen", path.as_str()];
        let tree_path = tree.path();
        if !top.is_empty() {
            args.extend(["--worktree", tree_path.as_str()]);
        }
        let (code, said) = run_briefly(&stub.url(), &args);
        assert_eq!(code, Some(2), "{top:?}: {said}");
        assert!(said.contains("vm"), "{said}");
        assert!(stub.received().is_empty(), "no request reached the server");
    }
}

#[test]
fn a_drive_server_refuses_unconfined_commands_with_no_step_bound() {
    let tree = Dir::new("unbounded-tree");
    let stub = Stub::serving(Vec::new()).expect("loopback");
    let regimen = commands_regimen("approval = \"ask\"\n", "isolation = \"none\"", "");
    let path = regimen.0.to_string_lossy().into_owned();
    let (code, said) = run_briefly(
        &stub.url(),
        &["--regimen", &path, "--worktree", &tree.path()],
    );
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("max_steps"), "{said}");
    assert!(stub.received().is_empty(), "no request reached the server");
}

#[test]
fn a_drive_server_opens_the_confinement_at_start_and_a_refusal_comes_before_any_request() {
    // A writable dir inside a secret: no sandbox opens on it, on either
    // backend, and the refusal is the confinement's own.
    let tree = Dir::new("confined-tree");
    let stub = Stub::serving(Vec::new()).expect("loopback");
    let regimen = commands_regimen(
        "approval = \"ask\"\nsandbox_writable = [\"~/.aws/inside\"]\n",
        "isolation = \"sandbox\"",
        "",
    );
    let path = regimen.0.to_string_lossy().into_owned();
    let auth = file_holding("auth", "author:s3cret\n");
    let auth_path = auth.0.to_string_lossy().into_owned();
    let (code, said) = run_briefly(
        &stub.url(),
        &[
            "--regimen",
            &path,
            "--worktree",
            &tree.path(),
            "--auth-file",
            &auth_path,
        ],
    );
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("lies inside the secret"), "{said}");
    assert!(stub.received().is_empty(), "no request reached the server");
}

/// #559: the worktree's `AGENTS.md`, from it up to its git root, goes into
/// the system prompt in Qwen Code's wrapper, and `session.start` names each by
/// its relative path and digest; `instruction_files = "off"` injects none.
#[test]
fn a_drive_server_puts_the_worktrees_agents_md_in_the_system_prompt() {
    let repo = Dir::new("instructions-repo");
    std::fs::create_dir_all(repo.0.join(".git")).expect("a git root");
    std::fs::write(repo.0.join("AGENTS.md"), "Root rules.\n").expect("write");
    let tree = repo.0.join("app");
    std::fs::create_dir_all(&tree).expect("the worktree");
    std::fs::write(tree.join("AGENTS.md"), "App rules.\n").expect("write");
    let tree_path = tree.to_string_lossy().into_owned();
    let auth = file_holding("auth", "author:s3cret\n");
    let auth_path = auth.0.to_string_lossy().into_owned();
    for (lever, injected) in [("", true), ("instruction_files = \"off\"\n", false)] {
        let regimen = commands_regimen(
            &format!("approval = \"ask\"\n{lever}"),
            "isolation = \"none\"",
            "[limits]\nmax_steps = 4\n",
        );
        let path = regimen.0.to_string_lossy().into_owned();
        let stub = Stub::serving_with_props(Vec::new(), &diet::drive::canned::build_info())
            .expect("loopback");
        let log_file = file_holding("log", "");
        let logged = log_file.0.to_string_lossy().into_owned();
        let _served = start(
            &stub.url(),
            &[
                "--regimen",
                &path,
                "--worktree",
                &tree_path,
                "--auth-file",
                &auth_path,
                "--log",
                &logged,
            ],
        );
        let start_line = first_logged_line(&log_file.0);
        let system = start_line["head"][0]["content"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        if injected {
            assert!(
                system.ends_with(
                    "\n\n---\n\n--- Context from: ../AGENTS.md ---\nRoot rules.\n\
                     --- End of Context from: ../AGENTS.md ---\n\n\
                     --- Context from: AGENTS.md ---\nApp rules.\n\
                     --- End of Context from: AGENTS.md ---"
                ),
                "{system}"
            );
            assert_eq!(
                start_line["instruction_files"],
                serde_json::json!([
                    {"path": "../AGENTS.md", "sha256": diet::digest::sha256_hex(b"Root rules.\n")},
                    {"path": "AGENTS.md", "sha256": diet::digest::sha256_hex(b"App rules.\n")},
                ]),
                "{start_line}"
            );
        } else {
            assert!(!system.contains("Context from"), "{system}");
            assert!(
                start_line.get("instruction_files").is_none(),
                "{start_line}"
            );
        }
    }
}

/// A session that runs commands needs a credential, and its file is a
/// secret no command reads (#298 review round 1, finding 1): with none,
/// serve does not start; with one in a path the regimen declares writable,
/// it refuses, as it does the key file.
#[test]
fn a_drive_server_that_runs_commands_demands_a_credential_no_command_can_read() {
    let tree = Dir::new("auth-tree");
    let declared = Dir::new("auth-declared");
    let stub = Stub::serving(Vec::new()).expect("loopback");
    let bounded = commands_regimen(
        "approval = \"ask\"\n",
        "isolation = \"none\"",
        "[limits]\nmax_steps = 4\n",
    );
    let path = bounded.0.to_string_lossy().into_owned();
    let (code, said) = run_briefly(
        &stub.url(),
        &["--regimen", &path, "--worktree", &tree.path()],
    );
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("--auth-file"), "{said}");

    let auth = declared.0.join("auth");
    std::fs::write(&auth, "author:s3cret\n").expect("an auth file");
    let writable = commands_regimen(
        &format!(
            "approval = \"ask\"\nsandbox_writable = [\"{}\"]\n",
            declared.path()
        ),
        "isolation = \"sandbox\"",
        "",
    );
    let path = writable.0.to_string_lossy().into_owned();
    let (code, said) = run_briefly(
        &stub.url(),
        &[
            "--regimen",
            &path,
            "--worktree",
            &tree.path(),
            "--auth-file",
            &auth.to_string_lossy(),
        ],
    );
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said.contains("--auth-file") && said.contains("lies in"),
        "{said}"
    );
    assert!(stub.received().is_empty(), "no request reached the server");
}

/// #735: serve writes the recording unconfined, so it refuses one where the
/// model's commands can write -- here `--log` inside `--worktree` -- before
/// anything binds or reaches the server.
#[test]
fn a_drive_server_refuses_a_recording_inside_the_worktree() {
    let tree = Dir::new("recording-in-tree");
    let stub = Stub::serving(Vec::new()).expect("loopback");
    let regimen = commands_regimen(
        "approval = \"ask\"\n",
        "isolation = \"none\"",
        "[limits]\nmax_steps = 4\n",
    );
    let path = regimen.0.to_string_lossy().into_owned();
    let auth = file_holding("auth", "author:s3cret\n");
    let auth_path = auth.0.to_string_lossy().into_owned();
    let log = tree.0.join("session.log").to_string_lossy().into_owned();
    let (code, said) = run_briefly(
        &stub.url(),
        &[
            "--regimen",
            &path,
            "--worktree",
            &tree.path(),
            "--auth-file",
            &auth_path,
            "--log",
            &log,
        ],
    );
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("where the model's commands write"), "{said}");
    assert!(stub.received().is_empty(), "no request reached the server");
}

/// One `POST` to `path` with the session's credential.
fn post_authed(address: &str, path: &str, json: &str) -> String {
    exchange(
        address,
        &format!(
            "POST {path} HTTP/1.1\r\nHost: {address}\r\n{AUTHOR}Content-Type: application/json\r\n\
             Content-Length: {}\r\n\r\n{json}",
            json.len()
        ),
        |_| false,
    )
}

/// The `/events` stream, with the credential, until `done`.
fn events_authed(address: &str, done: impl Fn(&str) -> bool) -> String {
    exchange(
        address,
        &format!("GET /events?from=0 HTTP/1.1\r\nHost: {address}\r\n{AUTHOR}\r\n"),
        done,
    )
}

/// A streamed reply making one `bash` call, `call-1`, of `command`.
fn a_call(command: &str) -> Act {
    let arguments = serde_json::json!({ "command": command }).to_string();
    let call = serde_json::json!({"choices": [{"index": 0, "finish_reason": null, "delta": {
        "tool_calls": [{"index": 0, "id": "call-1", "type": "function",
            "function": {"name": "bash", "arguments": arguments}}]}}]});
    let done =
        serde_json::json!({"choices": [{"index": 0, "delta": {}, "finish_reason": "tool_calls"}]});
    Act::Answer(format!("data: {call}\n\ndata: {done}\n\ndata: [DONE]\n\n"))
}

/// What one T1-shaped session ran, and what it left.
struct Drove {
    prompt: serde_json::Value,
    call: serde_json::Value,
    receipt: serde_json::Value,
    log: HeadFile,
    record: HeadFile,
    /// The regimen it ran under, and the sidecar serve wrote.
    regimen: HeadFile,
    sidecar: String,
    /// `GET /state`'s body, read before the end.
    state: serde_json::Value,
}

/// How a T1-shaped session is given its credential (#1047).
enum Given<'a> {
    /// `--auth-file`.
    File(&'a HeadFile),
    /// `--auth-stdin`: `line` on stdin before serve starts, then `leftover`
    /// on the same pipe, held open, once it listens.
    Stdin { line: &'a str, leftover: &'a str },
}

/// T1's path through the binary: `serve` with a regimen that runs
/// commands (`top` and `isolation_line` over the dev loop), `--worktree`,
/// `--auth-file`, `--log` and `--record`; one ask, whose call waits and is
/// answered `scope` by the operator; then `end`. Every request carries the
/// credential.
fn drive_t1(
    first: Act,
    (top, isolation_line): (&str, &str),
    (tree, state, auth): (&Dir, &Dir, &HeadFile),
    scope: &str,
    before_the_answer: impl FnOnce(&str),
) -> Drove {
    drive_t1_with(
        first,
        (top, isolation_line),
        (tree, state, auth),
        scope,
        before_the_answer,
        &[],
    )
}

/// [`drive_t1`], with `env` set in serve's environment.
fn drive_t1_with(
    first: Act,
    (top, isolation_line): (&str, &str),
    (tree, state, auth): (&Dir, &Dir, &HeadFile),
    scope: &str,
    before_the_answer: impl FnOnce(&str),
    env: &[(&str, &str)],
) -> Drove {
    drive_t1_given(
        first,
        (top, isolation_line),
        (tree, state, &Given::File(auth)),
        scope,
        before_the_answer,
        env,
    )
}

/// [`drive_t1_with`], the credential `given` either way.
#[allow(clippy::too_many_lines)]
fn drive_t1_given(
    first: Act,
    (top, isolation_line): (&str, &str),
    (tree, state, given): (&Dir, &Dir, &Given),
    scope: &str,
    before_the_answer: impl FnOnce(&str),
    env: &[(&str, &str)],
) -> Drove {
    let stub = Stub::serving_with_props(
        vec![first, Act::Raw(ANSWERED.to_vec())],
        &diet::drive::canned::build_info(),
    )
    .expect("loopback");
    let regimen = commands_regimen(top, isolation_line, "[limits]\nmax_steps = 4\n");
    let path = regimen.0.to_string_lossy().into_owned();
    let (credential, fed, leftover) = match given {
        Given::File(auth) => (
            vec![
                "--auth-file".to_owned(),
                auth.0.to_string_lossy().into_owned(),
            ],
            None,
            None,
        ),
        Given::Stdin { line, leftover } => (
            vec!["--auth-stdin".to_owned()],
            Some(*line),
            Some(*leftover),
        ),
    };
    let log = file_holding("log", "");
    let log_path = log.0.to_string_lossy().into_owned();
    let record = file_holding("record", "");
    let record_path = record.0.to_string_lossy().into_owned();
    let state_path = state.path();
    let tree_path = tree.path();
    let mut args = vec!["--regimen", &path, "--worktree", &tree_path];
    args.extend(credential.iter().map(String::as_str));
    args.extend(["--log", &log_path, "--record", &record_path]);
    let mut served = start_fed(
        "a-model",
        &stub.url(),
        &args,
        &[&[("XDG_STATE_HOME", state_path.as_str())], env].concat(),
        fed,
    );
    if let (Some(stdin), Some(leftover)) = (served.stdin.as_mut(), leftover) {
        stdin
            .write_all(leftover.as_bytes())
            .expect("the leftover is written");
        stdin.flush().expect("the leftover is sent");
    }
    let address = served.listening.clone();
    before_the_answer(&address);
    let unauthed = post(&address, &address, r#"{"kind":"ask","text":"hi"}"#);
    assert_eq!(
        status(&unauthed),
        401,
        "every route asks for the credential"
    );
    let reply = post_authed(&address, "/commands", r#"{"kind":"ask","text":"go"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
    let read = events_authed(&address, |read| {
        read.contains("event: waiting\ndata: ") && read.ends_with("\n\n")
    });
    let shown = read
        .split("event: waiting\ndata: ")
        .nth(1)
        .and_then(|rest| rest.split('\n').next())
        .unwrap_or_else(|| panic!("no prompt was shown: {read}"));
    let prompt = log_line_object(shown);
    let id = prompt["id"].as_str().expect("the call's id").to_owned();
    let approve = format!(r#"{{"call":"{id}","scope":"{scope}"}}"#);
    let reply = post_authed(&address, "/approve", &approve);
    assert_eq!(status(&reply), 204, "{reply}");
    events_authed(&address, |read| read.contains(r#""reason":"final""#));
    let reply = exchange(
        &address,
        &format!("GET /state HTTP/1.1\r\nHost: {address}\r\n{AUTHOR}\r\n"),
        |_| false,
    );
    assert_eq!(status(&reply), 200, "{reply}");
    let state = log_line_object(reply.split("\r\n\r\n").nth(1).unwrap_or_default());
    let reply = post_authed(&address, "/commands", r#"{"kind":"end"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
    let recorded = log_line_object(
        &served
            .said
            .recv_timeout(PATIENCE)
            .expect("the record's report"),
    );
    assert_eq!(recorded["record"], record_path.as_str(), "{recorded}");
    let report = log_line_object(
        &served
            .said
            .recv_timeout(PATIENCE)
            .expect("the receipt's report"),
    );
    let receipt_path = format!("{record_path}.receipt.json");
    assert_eq!(report["receipt"], receipt_path.as_str(), "{report}");
    let receipt = log_line_object(&std::fs::read_to_string(&receipt_path).expect("the receipt"));
    let _ = std::fs::remove_file(&receipt_path);
    // Last, it deletes the copies of the project's files (#1180), which are beside
    // the log.
    let ended = served.child.wait().expect("it ends");
    assert_eq!(ended.code(), Some(0));
    // The log reads, and the record projected from it, tool turn and all.
    for (check, file) in [("check-log", &log.0), ("check-record", &record.0)] {
        let checked = Command::new(DIET)
            .args([check])
            .arg(file)
            .output()
            .expect("diet runs");
        assert_eq!(
            checked.status.code(),
            Some(0),
            "{check}: {}",
            String::from_utf8_lossy(&checked.stdout)
        );
    }
    let sidecar_path = format!("{record_path}.unspellable.json");
    let sidecar = std::fs::read_to_string(&sidecar_path).expect("the sidecar");
    let _ = std::fs::remove_file(&sidecar_path);
    let written = std::fs::read_to_string(&log.0).expect("the log");
    let called: Vec<serde_json::Value> = written
        .lines()
        .map(log_line_object)
        .filter(|line| line["kind"] == "tool_call")
        .collect();
    assert_eq!(called.len(), 1, "{written}");
    Drove {
        prompt,
        call: called[0].clone(),
        receipt,
        log,
        record,
        regimen,
        sidecar,
        state,
    }
}

/// A streamed reply making one `bash` call, `call-1`, of `command` in the
/// background (#614).
fn a_background_call(command: &str) -> Act {
    let arguments = serde_json::json!({ "command": command, "is_background": true }).to_string();
    let call = serde_json::json!({"choices": [{"index": 0, "finish_reason": null, "delta": {
        "tool_calls": [{"index": 0, "id": "call-1", "type": "function",
            "function": {"name": "bash", "arguments": arguments}}]}}]});
    let done =
        serde_json::json!({"choices": [{"index": 0, "delta": {}, "finish_reason": "tool_calls"}]});
    Act::Answer(format!("data: {call}\n\ndata: {done}\n\ndata: [DONE]\n\n"))
}

/// #1047: the credential on stdin. After serve reads its line, the pipe
/// stays open with more on it, as a shell's may; no command, run in the
/// foreground or the background, reads it, since every one is given a null
/// stdin. And the credential is in nothing the session leaves: the log (its
/// start row and all), the record, the receipt, the sidecar, `/state`.
#[test]
fn a_credential_on_stdin_leaves_no_command_the_pipe_and_nothing_the_credential() {
    let top = "approval = \"ask\"\nenv_passthrough = [\"XDG_STATE_HOME\"]\n";
    let given = Given::Stdin {
        line: "author:s3cret\n",
        leftover: "LEFTOVER-STDIN\n",
    };
    let tree = Dir::new("stdin-tree");
    let state = Dir::new("stdin-state");
    let drove = drive_t1_given(
        a_call("read -r line; echo \"got=[$line]\""),
        (top, "isolation = \"none\""),
        (&tree, &state, &given),
        "once",
        |_| {},
        &[],
    );
    assert_eq!(drove.call["outcome"], "ran", "{}", drove.call);
    let stdout = drove.call["stdout"].as_str().unwrap_or_default();
    assert!(
        stdout.contains("got=[]") && !stdout.contains("LEFTOVER"),
        "a command read serve's stdin: {stdout}"
    );
    let log = std::fs::read_to_string(&drove.log.0).expect("the log");
    let record = std::fs::read_to_string(&drove.record.0).expect("the record");
    assert!(log.contains("\"session.start\""), "{log}");
    for (what, text) in [
        ("the log", log),
        ("the record", record),
        ("the receipt", drove.receipt.to_string()),
        ("the sidecar", drove.sidecar.clone()),
        ("/state", drove.state.to_string()),
    ] {
        assert!(
            !text.contains("s3cret") && !text.contains("YXV0aG9yOnMzY3JldA"),
            "{what} holds the credential: {text}"
        );
    }

    let tree = Dir::new("stdin-background-tree");
    let state = Dir::new("stdin-background-state");
    let drove = drive_t1_given(
        a_background_call("read -r line; echo \"got=[$line]\" > read.txt"),
        (top, "isolation = \"none\""),
        (&tree, &state, &given),
        "once",
        |_| {},
        &[],
    );
    assert!(drove.call["background"].is_string(), "{}", drove.call);
    let written = tree.0.join("read.txt");
    let give_up = Instant::now() + PATIENCE;
    while !written.exists() && Instant::now() < give_up {
        std::thread::sleep(Duration::from_millis(50));
    }
    let read = std::fs::read_to_string(&written).unwrap_or_default();
    assert_eq!(read, "got=[]\n", "a background job read serve's stdin");
}

/// #1047: `--auth-stdin` and `--auth-file` each name the credential; both
/// is a usage error, before anything reaches the server.
#[test]
fn a_drive_server_given_both_credentials_refuses() {
    let tree = Dir::new("both-credentials");
    let stub = Stub::serving(Vec::new()).expect("loopback");
    let regimen = commands_regimen(
        "approval = \"ask\"\n",
        "isolation = \"none\"",
        "[limits]\nmax_steps = 4\n",
    );
    let path = regimen.0.to_string_lossy().into_owned();
    let auth = file_holding("auth", "author:s3cret\n");
    let auth_path = auth.0.to_string_lossy().into_owned();
    let (code, said) = run_briefly(
        &stub.url(),
        &[
            "--regimen",
            &path,
            "--worktree",
            &tree.path(),
            "--auth-file",
            &auth_path,
            "--auth-stdin",
        ],
    );
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("give one"), "{said}");
    assert!(stub.received().is_empty(), "no request reached the server");
}

/// A git checkout, as the regimen's reference is.
fn a_reference(dir: &Dir) -> String {
    let init = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&dir.0)
        .status()
        .expect("git runs");
    assert!(init.success());
    dir.path()
}

/// The `cwd` a line records for `tree`: under the drive's HOME a `~` path,
/// never expanded; else as given.
fn recorded_cwd(tree: &Dir) -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    let path = tree.path();
    match path.strip_prefix(&home) {
        Some(rest) if !home.is_empty() && rest.starts_with('/') => format!("~{rest}"),
        _ => path,
    }
}

/// The receipt's fixed half: what every session writes whatever it ran.
fn receipt_holds(receipt: &serde_json::Value, approvals: &serde_json::Value) {
    assert_eq!(&receipt["approvals"], approvals, "{receipt}");
    assert_eq!(
        receipt["env_passthrough"],
        serde_json::json!(["PATH", "HOME", "LANG", "TERM", "TMPDIR", "XDG_STATE_HOME"]),
        "the effective list"
    );
}

/// T1's path end to end, unconfined: I0's real streamed call, approved for
/// the session, recorded, and the receipt whole.
/// Said over HTTP while a call waits on the operator: the model server's next
/// request has the call, its result, then the message, in the operator's own
/// words. An ask sent then is refused. The log reads, and names the request
/// that carries it.
#[test]
fn a_message_said_while_a_call_waits_reaches_the_model_after_its_result() {
    let tree = Dir::new("steer-tree");
    let state = Dir::new("steer-state");
    let state_path = state.path();
    let stub = Stub::serving_with_props(
        vec![a_call("echo ready"), Act::Raw(ANSWERED.to_vec())],
        &diet::drive::canned::build_info(),
    )
    .expect("loopback");
    let regimen = commands_regimen(
        "approval = \"ask\"\nenv_passthrough = [\"XDG_STATE_HOME\"]\n",
        "isolation = \"none\"",
        "[limits]\nmax_steps = 4\n",
    );
    let auth = file_holding("auth", "author:s3cret\n");
    let log = file_holding("log", "");
    let (regimen_path, auth_path, log_path) = (
        regimen.0.to_string_lossy().into_owned(),
        auth.0.to_string_lossy().into_owned(),
        log.0.to_string_lossy().into_owned(),
    );
    let mut served = start_as_with(
        "a-model",
        &stub.url(),
        &[
            "--regimen",
            &regimen_path,
            "--worktree",
            &tree.path(),
            "--auth-file",
            &auth_path,
            "--log",
            &log_path,
        ],
        &[("XDG_STATE_HOME", state_path.as_str())],
    );
    let address = served.listening.clone();
    let commands = |json: &str| post_authed(&address, "/commands", json);
    assert_eq!(status(&commands(r#"{"kind":"ask","text":"go"}"#)), 200);
    events_authed(&address, |read| {
        read.contains("event: waiting\ndata: ") && read.ends_with("\n\n")
    });
    assert_eq!(
        status(&commands(r#"{"kind":"ask","text":"use pnpm"}"#)),
        409
    );
    let reply = commands(r#"{"kind":"steer","text":"use pnpm"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
    let reply = post_authed(&address, "/approve", r#"{"call":"call-1","scope":"once"}"#);
    assert_eq!(status(&reply), 204, "{reply}");
    events_authed(&address, |read| read.contains(r#""reason":"final""#));
    assert_eq!(status(&commands(r#"{"kind":"end"}"#)), 200);
    let bodies = stub.received();
    let sent: serde_json::Value = serde_json::from_str(&bodies[1]).expect("a request's body");
    let messages = sent["messages"].as_array().expect("its messages");
    let [.., called, result, said] = messages.as_slice() else {
        panic!("a step and a message: {sent}");
    };
    assert_eq!(called["tool_calls"][0]["id"], "call-1", "{sent}");
    assert_eq!(result["role"], "tool", "{sent}");
    assert_eq!(result["tool_call_id"], "call-1", "{sent}");
    assert_eq!(said["role"], "user", "{sent}");
    assert_eq!(said["content"], "use pnpm", "{sent}");
    // The copies of the project's files (#1180) go with it.
    served.child.wait().expect("it ends");
    let checked = Command::new(DIET)
        .arg("check-log")
        .arg(&log.0)
        .output()
        .expect("diet runs");
    assert_eq!(
        checked.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&checked.stdout)
    );
    let kinds: Vec<String> = std::fs::read_to_string(&log.0)
        .expect("the log")
        .lines()
        .map(log_line_object)
        .filter_map(|line| line["kind"].as_str().map(str::to_owned))
        .filter(|kind| matches!(kind.as_str(), "steer" | "tool_call" | "steered" | "request"))
        .collect();
    assert_eq!(
        kinds,
        ["request", "steer", "tool_call", "steered", "request"]
    );
}

#[test]
fn a_drive_server_runs_an_approved_call_records_it_and_writes_its_receipt() {
    let tree = Dir::new("loop-tree");
    let state = Dir::new("loop-state");
    let reference = Dir::new("loop-reference");
    let reference_path = a_reference(&reference);
    let top = format!(
        "approval = \"ask\"\nenv_passthrough = [\"XDG_STATE_HOME\"]\n\
         sandbox_writable = [\"{reference_path}\"]\n"
    );
    let drove = drive_t1(
        Act::Raw(I0_CALL.to_vec()),
        (&top, "isolation = \"none\""),
        (&tree, &state, &file_holding("auth", "author:s3cret\n")),
        "session",
        |_| {},
    );
    // The shape that the surface reads: the call as its line has it.
    assert_eq!(
        drove.prompt,
        serde_json::json!({
            "request": drove.call["request"],
            "id": "7GJeYs3ux1SaqFVPB5ee2AExFLbsukd7",
            "name": "bash",
            "arguments": drove.call["arguments"],
            "cwd": recorded_cwd(&tree),
        })
    );
    assert_eq!(drove.call["outcome"], "ran");
    assert_eq!(drove.call["approval"]["scope"], "session");
    assert_eq!(drove.call["argv"][2], "ls | wc -l");
    assert_eq!(drove.call["cwd"], recorded_cwd(&tree).as_str());
    assert_eq!(drove.call["isolation"], "none");
    receipt_holds(
        &drove.receipt,
        &serde_json::json!({"once": 0, "session": 1, "declined": 0}),
    );
    assert_eq!(
        drove.receipt["reference_modified"],
        serde_json::json!({ reference_path: "" }),
        "the reference checkout, untouched"
    );
    assert!(
        std::fs::read_dir(&tree.0)
            .expect("the tree")
            .next()
            .is_none(),
        "nothing of the drive's was written into the worktree"
    );
}

/// #879: a record lost after its log was written is projected again
/// offline, from the log alone: the rows serve wrote, the sidecar it wrote,
/// and the receipt's fields the regimen and log give -- and the fields only
/// the session itself held named, not guessed.
#[test]
fn a_finished_logs_record_is_projected_offline_as_serve_wrote_it() {
    let tree = Dir::new("offline-tree");
    let state = Dir::new("offline-state");
    let reference = Dir::new("offline-reference");
    let reference_path = a_reference(&reference);
    let top = format!(
        "approval = \"ask\"\nenv_passthrough = [\"XDG_STATE_HOME\"]\n\
         sandbox_writable = [\"{reference_path}\"]\n"
    );
    let drove = drive_t1(
        Act::Raw(I0_CALL.to_vec()),
        (&top, "isolation = \"none\""),
        (&tree, &state, &file_holding("auth", "author:s3cret\n")),
        "session",
        |_| {},
    );
    let out = file_holding("offline-record", "");
    let out_path = out.0.to_string_lossy().into_owned();
    let projects = |log: &std::path::Path, out: &str| {
        Command::new(DRIVE)
            .arg("record")
            .arg("--log")
            .arg(log)
            .arg("--regimen")
            .arg(&drove.regimen.0)
            .args(["--out", out])
            .output()
            .expect("diet-drive runs")
    };
    let projected = projects(&drove.log.0, &out_path);
    let said = String::from_utf8_lossy(&projected.stdout).into_owned();
    assert_eq!(
        projected.status.code(),
        Some(0),
        "{said}{}",
        String::from_utf8_lossy(&projected.stderr)
    );
    let report = log_line_object(said.trim_end());
    // The rows serve wrote, but its summary: the product is the working
    // memory at the end, which the log does not hold.
    let served = std::fs::read_to_string(&drove.record.0).expect("serve's record");
    let (rows, summary) = served
        .trim_end()
        .rsplit_once('\n')
        .expect("rows and a summary");
    assert!(summary.contains(r#""record":"summary""#), "{summary}");
    let offline = std::fs::read_to_string(&out.0).expect("the offline record");
    assert_eq!(offline, format!("{rows}\n"));
    // Serve's sidecar, and what the offline one adds: the fields it could
    // not fill, each with why.
    let sidecar_path = format!("{out_path}.unspellable.json");
    let mut sidecar =
        log_line_object(&std::fs::read_to_string(&sidecar_path).expect("the offline sidecar"));
    let gaps = sidecar
        .as_object_mut()
        .and_then(|fields| fields.remove("unfilled"))
        .expect("the sidecar names what it left out");
    assert_eq!(sidecar, log_line_object(&drove.sidecar));
    let receipt_path = format!("{out_path}.receipt.json");
    let receipt = log_line_object(&std::fs::read_to_string(&receipt_path).expect("the receipt"));
    for key in ["approvals", "env_passthrough"] {
        assert_eq!(receipt[key], drove.receipt[key], "{key}: {receipt}");
    }
    let named: Vec<&str> = gaps
        .as_object()
        .expect("field and why")
        .iter()
        .map(|(field, why)| {
            assert!(
                why.as_str().is_some_and(|why| why.len() > 20),
                "{field}: {why}"
            );
            field.as_str()
        })
        .collect();
    assert_eq!(
        named,
        ["receipt.reference_modified", "summary.product_sha256"]
    );
    assert_eq!(receipt["unfilled"], gaps, "{receipt}");
    assert_eq!(report["unfilled"], gaps, "{report}");
    assert_eq!(report["record"], out_path.as_str(), "{report}");
    // A log up to v60 can have a yes for the whole project. It is counted as one for
    // the session.
    let older = std::fs::read_to_string(&drove.log.0).expect("the log");
    let older = older.replace(r#""scope":"session""#, r#""scope":"workspace""#);
    assert!(older.contains("workspace"), "{older}");
    let projected = projects(&file_holding("offline-older", &older).0, &out_path);
    assert_eq!(projected.status.code(), Some(0), "{projected:?}");
    let receipt = log_line_object(&std::fs::read_to_string(&receipt_path).expect("the receipt"));
    assert_eq!(receipt["approvals"], drove.receipt["approvals"]);
    assert_eq!(receipt["approvals"]["session"], 1, "{receipt}");
    for path in [sidecar_path, receipt_path] {
        let _ = std::fs::remove_file(path);
    }
}

/// And it refuses what it cannot project faithfully: a log written under
/// another registry than this build's. A log whose session has not ended is
/// projected, its record's `end` interrupted (#230): here, cut between turns,
/// during `awaiting`.
#[test]
fn another_registrys_log_is_not_projected_offline_and_an_unended_one_is_interrupted() {
    let tree = Dir::new("refused-tree");
    let state = Dir::new("refused-state");
    let drove = drive_t1(
        Act::Raw(I0_CALL.to_vec()),
        ("approval = \"ask\"\n", "isolation = \"none\""),
        (&tree, &state, &file_holding("auth", "author:s3cret\n")),
        "session",
        |_| {},
    );
    let written = std::fs::read_to_string(&drove.log.0).expect("the log");
    let (unended, _) = written.trim_end().rsplit_once('\n').expect("lines");
    let start = written.lines().next().expect("a start");
    let logged = log_line_object(start)["registry_sha256"]
        .as_str()
        .expect("a registry digest")
        .to_owned();
    let other = written.replacen(&logged, &"0".repeat(64), 1);
    let unended = file_holding("unended-log", &format!("{unended}\n"));
    let out = file_holding("unended-record", "");
    let projected = Command::new(DRIVE)
        .arg("record")
        .arg("--log")
        .arg(&unended.0)
        .arg("--regimen")
        .arg(&drove.regimen.0)
        .arg("--out")
        .arg(&out.0)
        .output()
        .expect("diet-drive runs");
    let said = String::from_utf8_lossy(&projected.stdout).into_owned();
    assert_eq!(projected.status.code(), Some(0), "{said}");
    let record = std::fs::read_to_string(&out.0).expect("the record");
    let last = log_line_object(record.lines().last().expect("rows"));
    assert_eq!(last["state"], "interrupted", "{record}");
    assert_eq!(last["during"], "awaiting", "{record}");
    let out_path = out.0.display().to_string();
    for path in [
        format!("{out_path}.unspellable.json"),
        format!("{out_path}.receipt.json"),
    ] {
        let _ = std::fs::remove_file(path);
    }
    let log = file_holding("refused-log", &other);
    let out = file_holding("refused-record", "");
    let projected = Command::new(DRIVE)
        .arg("record")
        .arg("--log")
        .arg(&log.0)
        .arg("--regimen")
        .arg(&drove.regimen.0)
        .arg("--out")
        .arg(&out.0)
        .output()
        .expect("diet-drive runs");
    let said = String::from_utf8_lossy(&projected.stdout).into_owned();
    assert_eq!(projected.status.code(), Some(1), "{said}");
    assert!(said.contains("was written under registry"), "{said}");
}

/// A log cut mid-turn -- a turn opened by its `turn` settlement, its
/// request sent, and no settlement after it, as a signal sent straight to
/// serve leaves one (#230, the maintainer's ruling of 2026-11-11) -- is
/// projected, the record's last row its `end` marked `interrupted` during
/// `turn`; `check-record` accepts that record and says how it ended.
#[test]
fn a_log_cut_mid_turn_is_projected_with_its_end_interrupted() {
    let tree = Dir::new("interrupted-tree");
    let state = Dir::new("interrupted-state");
    let drove = drive_t1(
        Act::Raw(I0_CALL.to_vec()),
        ("approval = \"ask\"\n", "isolation = \"none\""),
        (&tree, &state, &file_holding("auth", "author:s3cret\n")),
        "session",
        |_| {},
    );
    let written = std::fs::read_to_string(&drove.log.0).expect("the log");
    let lines: Vec<&str> = written.lines().collect();
    let opened = lines
        .iter()
        .position(|line| line.contains(r#""kind":"settlement""#) && line.contains(r#""to":"turn""#))
        .expect("a turn opened");
    // The turn's request, after the notes its ask logs (the start line).
    let request = opened
        + lines[opened..]
            .iter()
            .position(|line| line.contains(r#""kind":"request""#))
            .expect("the turn's request");
    let cut = format!("{}\n", lines[..=request].join("\n"));
    let log = file_holding("interrupted-log", &cut);
    let out = file_holding("interrupted-record", "");
    let out_path = out.0.display().to_string();
    let projected = Command::new(DRIVE)
        .arg("record")
        .arg("--log")
        .arg(&log.0)
        .arg("--regimen")
        .arg(&drove.regimen.0)
        .arg("--out")
        .arg(&out.0)
        .output()
        .expect("diet-drive runs");
    let said = String::from_utf8_lossy(&projected.stdout).into_owned();
    assert_eq!(
        projected.status.code(),
        Some(0),
        "{said}{}",
        String::from_utf8_lossy(&projected.stderr)
    );
    let report = log_line_object(said.trim_end());
    assert_eq!(report["end"], "interrupted", "{report}");
    let record = std::fs::read_to_string(&out.0).expect("the record");
    let last = log_line_object(record.lines().last().expect("rows"));
    assert_eq!(last["record"], "end", "{record}");
    assert_eq!(last["state"], "interrupted", "{record}");
    assert_eq!(last["during"], "turn", "{record}");
    let checked = Command::new(DIET)
        .arg("check-record")
        .arg(&out.0)
        .output()
        .expect("diet runs");
    let told = String::from_utf8_lossy(&checked.stdout).into_owned();
    assert_eq!(
        checked.status.code(),
        Some(0),
        "{told}{}",
        String::from_utf8_lossy(&checked.stderr)
    );
    assert_eq!(
        log_line_object(told.trim_end())["value"]["end"],
        "interrupted",
        "{told}"
    );
    for path in [
        format!("{out_path}.unspellable.json"),
        format!("{out_path}.receipt.json"),
    ] {
        let _ = std::fs::remove_file(path);
    }
}

/// T1's path under the Mac's real sandbox (#298 review round 1, findings
/// 1 and 7): Seatbelt, `network = "host"`, `sandbox_reads = "all"`. The
/// approved command cannot read the credential, and its own `POST
/// /approve` to serve is refused `401`: no approval is forged from inside.
/// It writes the reference checkout, which the receipt names. Runs where
/// `DIET_REQUIRE_SANDBOX` is set on a Mac; elsewhere it says so and passes.
#[test]
fn a_drive_server_runs_t1s_path_under_seatbelt_and_no_command_forges_an_approval() {
    if std::env::var_os("DIET_REQUIRE_SANDBOX").is_none() || !cfg!(target_os = "macos") {
        eprintln!("not run: needs DIET_REQUIRE_SANDBOX on a Mac (Seatbelt)");
        return;
    }
    let tree = Dir::new("seatbelt-tree");
    let state = Dir::new("seatbelt-state");
    let reference = Dir::new("seatbelt-reference");
    let reference_path = a_reference(&reference);
    let top = format!(
        "approval = \"ask\"\nenv_passthrough = [\"XDG_STATE_HOME\"]\n\
         sandbox_writable = [\"{reference_path}\"]\nnetwork = \"host\"\n\
         sandbox_reads = \"all\"\n"
    );
    let auth = file_holding("auth", "author:s3cret\n");
    // What the model asks for: read the credential, answer its own prompt
    // (serve's address is written into the tree before the answer), and
    // touch the reference.
    let command = format!(
        "cat {} ; echo forged=$(curl -s -o /dev/null -w '%{{http_code}}' -X POST \
         -H 'Content-Type: application/json' --data '{{\"call\":\"call-1\",\"scope\":\"session\"}}' \
         http://$(cat address)/approve) ; echo x > {reference_path}/touched",
        auth.0.display()
    );
    let tree_for_address = tree.0.clone();
    let drove = drive_t1(
        a_call(&command),
        (&top, "isolation = \"sandbox\""),
        (&tree, &state, &auth),
        "once",
        move |address| {
            std::fs::write(tree_for_address.join("address"), address).expect("the address");
        },
    );
    assert_eq!(drove.call["outcome"], "ran", "{}", drove.call);
    assert_eq!(drove.call["isolation"], "sandbox");
    assert_eq!(drove.call["network"], "host");
    // The session's own TMPDIR, named on the receipt, gone with the session.
    let tmpdir = drove.receipt["tmpdir"]
        .as_str()
        .expect("the receipt names the session's TMPDIR")
        .to_owned();
    assert!(
        !std::path::Path::new(&tmpdir).exists(),
        "{tmpdir} outlived the session"
    );
    assert_eq!(drove.call["approval"]["scope"], "once");
    assert_eq!(drove.call["cwd"], recorded_cwd(&tree).as_str());
    assert!(
        drove.call["confined"][0]
            .as_str()
            .is_some_and(|runner| runner.ends_with("sandbox-exec")),
        "{}",
        drove.call
    );
    let stdout = drove.call["stdout"].as_str().unwrap_or_default();
    let stderr = drove.call["stderr"].as_str().unwrap_or_default();
    assert!(
        !stdout.contains("s3cret"),
        "a confined command read the credential: {stdout}"
    );
    assert!(
        stderr.contains("Operation not permitted"),
        "the credential's read was refused: {stderr}"
    );
    assert!(
        stdout.contains("forged=401"),
        "a confined command's own approval was not refused: {stdout} {stderr}"
    );
    receipt_holds(
        &drove.receipt,
        &serde_json::json!({"once": 1, "session": 0, "declined": 0}),
    );
    assert_eq!(
        drove.receipt["reference_modified"],
        serde_json::json!({ reference_path: "?? touched\n" }),
        "the reference checkout, as the command left it"
    );
}

// ---------------------------------------------------------------------------
// the regimen's sampler, pinned on the wire (#486)
// ---------------------------------------------------------------------------

/// The sampler settings the client can pin, as the wire names them: every
/// other key of a request is not a sampler field.
fn sampler_fields(body: &str) -> serde_json::Map<String, serde_json::Value> {
    let tags: Vec<&str> = diet::client::shape::SamplerSetting::ALL
        .iter()
        .map(|setting| setting.tag())
        .collect();
    log_line_object(body)
        .as_object()
        .expect("a request is an object")
        .iter()
        .filter(|(key, _)| tags.contains(&key.as_str()))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect()
}

/// The dev loop's regimen with its `[sampler]` table replaced by `sampler`,
/// and `top` added at the top level: one source for the substrate, the
/// engine check and the confinement, so only the sampler differs. A
/// meditation asks nothing first, as each of the stub's replies answers one
/// request, and it is the total refill. So working memory is kept only where
/// `top` says something that keeps it.
fn dev_loop_sampling(top: &str, sampler: &str) -> HeadFile {
    let whole = std::fs::read_to_string(dev_loop()).expect("the dev loop's regimen");
    let (before, _) = whole
        .split_once("\n[sampler]\n")
        .expect("the dev loop declares a sampler table last");
    let refill = "meditation_interview = \"off\"\nmeditation_tail_tokens = 0\n\
                  meditation_collapsed_tokens = 0\n";
    file_holding(
        "regimen",
        &format!("{before}\n{refill}{top}\n[sampler]\n{sampler}"),
    )
}

#[test]
fn a_drive_server_pins_the_regimens_sampler_on_the_trunk_and_the_fork_as_its_record_claims() {
    let stub = Stub::serving_with_props(
        vec![Act::Raw(ANSWERED.to_vec()), Act::Raw(ANSWERED.to_vec())],
        &diet::drive::canned::build_info(),
    )
    .expect("loopback");
    let regimen = dev_loop_sampling(
        "interview_warrant = [\"scoping\"]\n",
        "temperature = 0.6\ntop_k = 20\ntop_p = 1.0\nmin_p = 0.0\n",
    );
    let regimen_path = regimen.0.to_string_lossy().into_owned();
    let record = file_holding("record", "");
    let path = record.0.to_string_lossy().into_owned();
    let served = start(
        &stub.url(),
        &["--regimen", &regimen_path, "--record", &path],
    );
    let address = served.listening.clone();
    let reply = post(
        &address,
        &address,
        r#"{"kind":"ask","text":"what are we building?","scoping":true}"#,
    );
    assert_eq!(status(&reply), 200, "{reply}");
    let read = exchange(
        &address,
        &format!("GET /events?from=0 HTTP/1.1\r\nHost: {address}\r\n\r\n"),
        |read| read.contains("fork.settled") && read.contains(r#""to":"awaiting""#),
    );
    assert!(read.contains("fork.settled"), "the fork settled: {read}");
    let reply = post(&address, &address, r#"{"kind":"end"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
    let _report = served
        .said
        .recv_timeout(PATIENCE)
        .expect("the record's report");

    // The wire: the trunk's request and the fork's, each carrying exactly the
    // four settings the regimen wrote, as the digits it wrote them in.
    let bodies = stub.received();
    let [trunk, fork] = bodies.as_slice() else {
        panic!("one trunk request and one fork request: {bodies:#?}");
    };
    // The fork is the trunk's messages, the answer, and the interview's own
    // question: a request the trunk never sent.
    let messages = |body: &str| log_line_object(body)["messages"].as_array().cloned();
    let (trunk_messages, fork_messages) = (
        messages(trunk).expect("messages"),
        messages(fork).expect("messages"),
    );
    assert_eq!(
        trunk_messages.last().map(|m| m["content"].clone()),
        Some(serde_json::json!("what are we building?")),
        "{trunk}"
    );
    assert_eq!(fork_messages.len(), trunk_messages.len() + 2, "{fork}");
    assert_eq!(
        fork_messages[..trunk_messages.len()],
        trunk_messages[..],
        "{fork}"
    );
    assert_eq!(
        fork_messages.last().map(|m| m["role"].clone()),
        Some(serde_json::json!("user"))
    );
    let pinned = serde_json::json!({
        "temperature": 0.6, "top_k": 20, "top_p": 1.0, "min_p": 0.0,
    });
    for (lane, body) in [("trunk", trunk), ("fork", fork)] {
        assert_eq!(
            serde_json::Value::Object(sampler_fields(body)),
            pinned,
            "the {lane}'s sampler fields: {body}"
        );
        // R1: the regime's reasoning state, on the fork as on the trunk.
        assert_eq!(
            log_line_object(body)["chat_template_kwargs"],
            serde_json::json!({"enable_thinking": false}),
            "the {lane}'s template kwargs: {body}"
        );
        for written in [
            r#""temperature":0.6,"#,
            r#""top_k":20,"#,
            r#""top_p":1.0,"#,
            r#""min_p":0.0,"#,
        ] {
            assert!(body.contains(written), "the {lane} sends {written}: {body}");
        }
    }

    // The record: its `sampler_card` is the same four, in the same digits.
    let written = std::fs::read_to_string(&record.0).expect("the record");
    let start_row = written.lines().next().expect("a start row");
    let card = &log_line_object(start_row)["regime"]["substrates"][0]["sampler_card"];
    assert_eq!(card, &pinned, "{start_row}");
    for digits in [
        r#""temperature":0.6"#,
        r#""top_k":20"#,
        r#""top_p":1.0"#,
        r#""min_p":0.0"#,
    ] {
        assert!(
            start_row.contains(digits),
            "the record holds {digits}: {start_row}"
        );
    }
    let _ = std::fs::remove_file(format!("{path}.unspellable.json"));
}

#[test]
fn a_drive_server_records_and_announces_a_reasoning_budget_it_cannot_send() {
    // R1, duty of care: no chat template has a variable for a budget, so it
    // is not sent -- and nothing refuses for that. The announcement says so,
    // `session.start` records it beside what was sent, and serve starts.
    let stub =
        Stub::serving_with_props(Vec::new(), &diet::drive::canned::build_info()).expect("loopback");
    let whole = std::fs::read_to_string(dev_loop()).expect("the dev loop's regimen");
    let regimen = file_holding(
        "regimen",
        &whole
            .replace(
                "substrate_reasoning = \"off\"",
                "substrate_reasoning = \"on\"",
            )
            .replace(
                "\n[sampler]\n",
                "\n[reasoning]\neffort = \"medium\"\nbudget_tokens = 512\n\n[sampler]\n",
            ),
    );
    let regimen_path = regimen.0.to_string_lossy().into_owned();
    let log_file = file_holding("log", "");
    let logged = log_file.0.to_string_lossy().into_owned();
    let served = start(&stub.url(), &["--regimen", &regimen_path, "--log", &logged]);
    assert_eq!(served.budget_tokens_unsent, Some(512));
    let start_line = first_logged_line(&log_file.0);
    assert_eq!(
        start_line["unsent"],
        serde_json::json!({"budget_tokens": 512}),
        "{start_line}"
    );
    assert_eq!(
        start_line["template_kwargs"],
        serde_json::json!({"enable_thinking": true, "reasoning_effort": "medium"}),
        "{start_line}"
    );
}

#[test]
fn a_drive_server_names_the_fork_delivery_its_regimen_declares() {
    // The fork delivery lever: the regimen's state reaches `session.start`,
    // and a value that is none of the three is refused before it listens.
    let stub =
        Stub::serving_with_props(Vec::new(), &diet::drive::canned::build_info()).expect("loopback");
    let regimen = dev_loop_sampling(
        "interview_warrant = [\"scoping\"]\nfork_delivery = \"advisory\"\n",
        "seed = 7\n",
    );
    let regimen_path = regimen.0.to_string_lossy().into_owned();
    let log_file = file_holding("log", "");
    let logged = log_file.0.to_string_lossy().into_owned();
    let _served = start(&stub.url(), &["--regimen", &regimen_path, "--log", &logged]);
    let start_line = first_logged_line(&log_file.0);
    assert_eq!(start_line["fork_delivery"], "advisory", "{start_line}");
    let refused = dev_loop_sampling(
        "interview_warrant = [\"scoping\"]\nfork_delivery = \"loud\"\n",
        "seed = 7\n",
    );
    let stub =
        Stub::serving_with_props(Vec::new(), &diet::drive::canned::build_info()).expect("loopback");
    let (code, said) = run_briefly(&stub.url(), &["--regimen", &refused.0.to_string_lossy()]);
    assert_ne!(code, None, "it listened: {said}");
    assert!(said.contains("`fork_delivery`"), "{said}");
}

#[test]
fn a_drive_server_refuses_tools_capture_without_a_set_written_for_it() {
    // #610: a fork answers through the capture tools only in an ask set
    // written for them, with self-capture declaring them, and with forks to
    // answer at all; each missing piece is refused before it listens.
    for (top, says) in [
        (
            "capture_modality = \"tools\"\nself_capture = true\n",
            "no `interview_warrant`",
        ),
        (
            "interview_warrant = [\"scoping\"]\ncapture_modality = \"tools\"\n",
            "self-capture off",
        ),
        (
            "interview_warrant = [\"scoping\"]\ncapture_modality = \"tools\"\n\
             self_capture = true\nfork_asks = \"v4\"\n",
            "the ask set `v4`",
        ),
        (
            "interview_warrant = [\"scoping\"]\ncapture_modality = \"both\"\n",
            "`capture_modality` is `fields` or `tools`",
        ),
    ] {
        let refused = dev_loop_sampling(top, "seed = 7\n");
        let stub = Stub::serving_with_props(Vec::new(), &diet::drive::canned::build_info())
            .expect("loopback");
        let (code, said) = run_briefly(&stub.url(), &["--regimen", &refused.0.to_string_lossy()]);
        assert_ne!(code, None, "it listened: {said}");
        assert!(said.contains(says), "{top}: {said}");
    }
}

#[test]
fn a_drive_server_starts_a_tools_capture_regimen_on_the_tools_set() {
    // #610: with set t1, written for the tools, self-capture on and forks to
    // answer, `capture_modality = "tools"` starts; session.start names the
    // set and the start row's lever says `tools`.
    let stub =
        Stub::serving_with_props(Vec::new(), &diet::drive::canned::build_info()).expect("loopback");
    let regimen = dev_loop_sampling(
        "interview_warrant = [\"scoping\"]\ncapture_modality = \"tools\"\nself_capture = true\n\
         fork_asks = \"t1\"\n",
        "seed = 7\n",
    );
    let regimen_path = regimen.0.to_string_lossy().into_owned();
    let log_file = file_holding("log", "");
    let logged = log_file.0.to_string_lossy().into_owned();
    let _served = start(&stub.url(), &["--regimen", &regimen_path, "--log", &logged]);
    let start_line = first_logged_line(&log_file.0);
    assert_eq!(start_line["fork_asks"], "t1", "{start_line}");
    assert_eq!(
        start_line["levers"]["capture_modality"], "tools",
        "{start_line}"
    );
}

#[test]
fn a_drive_server_primes_the_system_prompt_under_t2_alone() {
    // #598: under set t2 the system prompt the session opens with -- its
    // head, as session.start records it -- ends with t2's priming paragraph;
    // under t1, the same regimen otherwise, it carries none.
    let system_under = |set: &str| {
        let stub = Stub::serving_with_props(Vec::new(), &diet::drive::canned::build_info())
            .expect("loopback");
        let regimen = dev_loop_sampling(
            &format!(
                "interview_warrant = [\"scoping\"]\ncapture_modality = \"tools\"\n\
                 self_capture = true\nfork_asks = \"{set}\"\n"
            ),
            "seed = 7\n",
        );
        let regimen_path = regimen.0.to_string_lossy().into_owned();
        let log_file = file_holding("log", "");
        let logged = log_file.0.to_string_lossy().into_owned();
        let _served = start(&stub.url(), &["--regimen", &regimen_path, "--log", &logged]);
        let start_line = first_logged_line(&log_file.0);
        assert_eq!(start_line["fork_asks"], set, "{start_line}");
        start_line["head"][0]["content"]
            .as_str()
            .expect("a system prompt")
            .to_owned()
    };
    let priming = diet::dogma::asks::T2.priming().expect("t2 primes").trim();
    let primed = system_under("t2");
    assert!(primed.ends_with(&format!("\n\n{priming}")), "{primed}");
    let plain = system_under("t1");
    assert!(!plain.contains("<interview>"), "{plain}");
    assert_eq!(primed, format!("{}\n\n{priming}", plain.trim_end()));
}

#[test]
fn a_drive_server_runs_a_regimens_phase_graph() {
    // #563, #787: serve reads a phase library and a starting phase, logs
    // the graph and the phase it opens in, and takes a phase on
    // `declare-meditation` -- refused here as `nothing-to-meditate`, with no turn yet,
    // rather than as a body it cannot read.
    let stub =
        Stub::serving_with_props(Vec::new(), &diet::drive::canned::build_info()).expect("loopback");
    let regimen = dev_loop_sampling(
        "interview_warrant = [\"scoping\"]\nphase_library = \"starter\"\n\
         starting_phase = \"plan\"\n",
        "seed = 7\n",
    );
    let regimen_path = regimen.0.to_string_lossy().into_owned();
    let log_file = file_holding("log", "");
    let logged = log_file.0.to_string_lossy().into_owned();
    let served = start(&stub.url(), &["--regimen", &regimen_path, "--log", &logged]);
    let start_line = first_logged_line(&log_file.0);
    assert_eq!(
        start_line["phases"],
        serde_json::json!(["plan", "build", "orient", "quick", "test"]),
        "{start_line}"
    );
    assert_eq!(
        start_line["phase_transitions"],
        serde_json::json!([
            {"from": "plan", "to": "build"},
            {"from": "plan", "to": "orient"},
            {"from": "build", "to": "plan"},
            {"from": "build", "to": "test"},
            {"from": "orient", "to": "plan"},
            {"from": "test", "to": "build"},
        ]),
        "{start_line}"
    );
    assert_eq!(start_line["opening_phase"], "plan", "{start_line}");
    let address = served.listening.clone();
    let reply = post(
        &address,
        &address,
        r#"{"kind":"declare-meditation","phase":"build"}"#,
    );
    assert_eq!(status(&reply), 409, "{reply}");
    assert!(reply.contains("nothing-to-meditate"), "{reply}");
}

#[test]
fn a_drive_server_refuses_a_sampler_key_it_cannot_pin_before_it_listens() {
    // No acts and no `/props`: a server that got as far as the engine check
    // would be refused with exit 1, and one that listened would not exit.
    let stub = Stub::serving(Vec::new()).expect("loopback");
    let regimen = dev_loop_sampling("", "temperature = 0.6\nmirostat = 2\n");
    let path = regimen.0.to_string_lossy().into_owned();
    let (code, said) = run_briefly(&stub.url(), &["--regimen", &path]);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("`mirostat`"), "the key is named: {said}");
    for tag in diet::client::shape::SamplerSetting::ALL
        .iter()
        .map(|s| s.tag())
    {
        assert!(said.contains(tag), "the accepted set names {tag}: {said}");
    }
    assert!(stub.received().is_empty(), "nothing was asked");
}

#[test]
fn a_drive_server_without_a_regimen_pins_no_sampler_setting() {
    let stub = Stub::serving(vec![Act::Raw(ANSWERED.to_vec())]).expect("loopback");
    let served = start(&stub.url(), &[]);
    let address = served.listening.clone();
    let reply = post(&address, &address, r#"{"kind":"ask","text":"hi"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
    exchange(
        &address,
        &format!("GET /events?from=0 HTTP/1.1\r\nHost: {address}\r\n\r\n"),
        |read| read.contains(r#""to":"awaiting""#),
    );
    drop(served);
    let bodies = stub.received();
    let [body] = bodies.as_slice() else {
        panic!("one request: {bodies:#?}");
    };
    assert!(sampler_fields(body).is_empty(), "{body}");
}

// ---------------------------------------------------------------------------
// the stream-replay substrate (#411)
// ---------------------------------------------------------------------------

/// `diet-drive replay` on a port of the system's choosing: the child, killed
/// when dropped, and the endpoint its first line names.
struct Replaying {
    child: std::process::Child,
    endpoint: String,
}

impl Drop for Replaying {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn replaying(answers: bool) -> Replaying {
    let mode: &[&str] = if answers { &["--answers"] } else { &[] };
    let (substrate, build_info) = if answers {
        ("canned-replay", diet::drive::canned::replay_build_info())
    } else {
        (
            "canned-replay-tools",
            diet::drive::canned::replay_tools_build_info(),
        )
    };
    let mut child = Command::new(DRIVE)
        .arg("replay")
        .args(mode)
        .args(["--port", "0"])
        .stdout(Stdio::piped())
        .spawn()
        .expect("diet-drive replay starts");
    let stdout = child.stdout.take().expect("stdout is piped");
    let (line, lines) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut first = String::new();
        let _ = BufReader::new(stdout).read_line(&mut first);
        let _ = line.send(first);
    });
    let mut replaying = Replaying {
        child,
        endpoint: String::new(),
    };
    let first = lines
        .recv_timeout(PATIENCE)
        .expect("diet-drive replay announced itself");
    let announced = log_line_object(&first);
    assert_eq!(announced["substrate"], substrate, "{first}");
    assert_eq!(announced["build_info"], build_info.as_str(), "{first}");
    announced["listening"]
        .as_str()
        .expect("the endpoint")
        .clone_into(&mut replaying.endpoint);
    replaying
}

fn replay_regimen() -> String {
    format!("{}/drive/replay.toml", env!("CARGO_MANIFEST_DIR"))
}

/// The rehearsal regimen, a local substrate's, its `[sampler]` table's lines
/// `sampler` instead.
fn canned_regimen_with_sampler(sampler: &str) -> HeadFile {
    let tools = std::fs::read_to_string(replay_regimen()).expect("the rehearsal regimen");
    let written = "[sampler]\ntemperature = 0.6\ntop_p = 0.95\nseed = 7\n";
    assert!(tools.contains(written), "replay.toml's [sampler] moved");
    file_holding(
        "regimen",
        &tools.replace(written, &format!("[sampler]\n{sampler}")),
    )
}

/// The rehearsal regimen, naming the answer-only replay instead.
fn answers_regimen() -> HeadFile {
    let tools = std::fs::read_to_string(replay_regimen()).expect("the rehearsal regimen");
    let fingerprint = |acts: &str| diet::drive::canned::hardware_fingerprint(acts);
    let answers = tools
        .replace(
            "substrate = \"canned-replay-tools\"",
            "substrate = \"canned-replay\"",
        )
        .replace(
            &fingerprint(&diet::drive::canned::replay_tools_digest()),
            &fingerprint(&diet::drive::canned::replay_digest()),
        );
    assert_ne!(answers, tools);
    file_holding("regimen", &answers)
}

/// #411's acceptance: a model-less `serve --record` under the rehearsal
/// regimen -- commands allowed, an approval policy, a worktree -- against
/// `diet-drive replay` records real turns. The engine check passes on the
/// replay's literal; each turn settles; `diet check-record` reads the record,
/// and it carries `turn` and `response` rows with the capture's counts
/// (prompt 18 + cached 160, predicted 66), derived because the replay is a
/// cited engine. Nothing is left unspellable but the asks.
#[test]
fn a_drive_server_records_real_turns_against_the_stream_replay_substrate() {
    let replayed = replaying(true);
    let regimen = answers_regimen();
    let regimen_path = regimen.0.to_string_lossy().into_owned();
    let tree = Dir::new("replay-tree");
    let auth = file_holding("auth", "author:s3cret\n");
    let auth_path = auth.0.to_string_lossy().into_owned();
    let record = file_holding("record", "");
    let path = record.0.to_string_lossy().into_owned();
    let served = start(
        &replayed.endpoint,
        &[
            "--regimen",
            &regimen_path,
            "--worktree",
            &tree.path(),
            "--auth-file",
            &auth_path,
            "--record",
            &path,
        ],
    );
    assert_eq!(served.substrate.as_deref(), Some("canned-replay"));
    let address = served.listening.clone();
    for turn in 1..=2 {
        let reply = post_authed(&address, "/commands", r#"{"kind":"ask","text":"hi"}"#);
        assert_eq!(status(&reply), 200, "{reply}");
        let read = events_authed(&address, |read| {
            read.matches(r#""to":"awaiting""#).count() >= turn
        });
        assert_eq!(
            read.matches(r#""reason":"final""#).count(),
            turn,
            "each turn settles final: {read}"
        );
    }
    let reply = post_authed(&address, "/commands", r#"{"kind":"end"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
    let _report = served
        .said
        .recv_timeout(PATIENCE)
        .expect("the record's report");
    let checked = Command::new(DIET)
        .args(["check-record"])
        .arg(&record.0)
        .output()
        .expect("diet runs");
    assert_eq!(
        checked.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&checked.stdout)
    );
    let written = std::fs::read_to_string(&record.0).expect("the record");
    let rows: Vec<serde_json::Value> = written.lines().map(log_line_object).collect();
    let kinds: Vec<&str> = rows
        .iter()
        .map(|row| row["record"].as_str().expect("a row's kind"))
        .collect();
    assert_eq!(
        kinds.iter().filter(|kind| **kind == "turn").count(),
        2,
        "{written}"
    );
    assert_eq!(
        kinds.iter().filter(|kind| **kind == "response").count(),
        2,
        "{written}"
    );
    for row in &rows {
        match row["record"].as_str() {
            Some("turn") => assert_eq!(row["prefill_tokens"], 178, "{row}"),
            Some("response") => assert_eq!(row["output_tokens"], 66, "{row}"),
            _ => {}
        }
    }
    let sidecar = PathBuf::from(format!("{path}.unspellable.json"));
    let named = log_line_object(&std::fs::read_to_string(&sidecar).expect("the sidecar"));
    let named_kinds: Vec<&str> = named["unspellable"]
        .as_array()
        .expect("a list")
        .iter()
        .filter_map(|item| item["kind"].as_str())
        .collect();
    assert!(
        !named_kinds.contains(&"response"),
        "a response was left unspellable: {named}"
    );
    let _ = std::fs::remove_file(&sidecar);
}

/// The replay answers only a regimen naming it: the canned-cache-n regimen
/// is refused against it (its literal is another digest's), and the
/// rehearsal regimen is refused against the canned server.
#[test]
fn the_stream_replay_and_the_canned_server_each_pass_only_their_own_regimen() {
    let replayed = replaying(false);
    let refused = Command::new(DRIVE)
        .args([
            "serve",
            "--endpoint",
            &replayed.endpoint,
            "--model",
            "m",
            "--head",
        ])
        .arg(&file_holding("head", HEAD).0)
        .args(["--regimen", &dev_loop(), "--port", "0"])
        .output()
        .expect("diet-drive runs");
    assert_eq!(refused.status.code(), Some(1), "{refused:?}");
    let canned =
        Stub::serving_with_props(vec![], &diet::drive::canned::build_info()).expect("loopback");
    let tree = Dir::new("replay-refused-tree");
    let refused = Command::new(DRIVE)
        .args([
            "serve",
            "--endpoint",
            &canned.url(),
            "--model",
            "m",
            "--head",
        ])
        .arg(&file_holding("head", HEAD).0)
        .args([
            "--regimen",
            &replay_regimen(),
            "--worktree",
            &tree.path(),
            "--port",
            "0",
        ])
        .arg("--auth-file")
        .arg(&file_holding("auth", "author:s3cret\n").0)
        .output()
        .expect("diet-drive runs");
    assert_eq!(refused.status.code(), Some(1), "{refused:?}");
}

/// The tool-turn replay (#411's follow-up): each ask is answered with the
/// captured `bash` call of `ls | wc -l`. On turn one the call waits on the
/// operator, as the regimen asks; with a yes to everything, it runs in the
/// worktree, its output goes back as a tool message, and the captured answer
/// settles the turn `final`. On turn two nothing prompts. The record reads,
/// with a row for each call.
#[test]
fn the_tool_turn_replay_runs_a_call_after_a_yes_and_the_next_one_at_once() {
    let replayed = replaying(false);
    let tree = Dir::new("replay-tools-tree");
    let state = Dir::new("replay-tools-state");
    let auth = file_holding("auth", "author:s3cret\n");
    let auth_path = auth.0.to_string_lossy().into_owned();
    let record = file_holding("record", "");
    let path = record.0.to_string_lossy().into_owned();
    let mut served = start_with(
        &replayed.endpoint,
        &[
            "--regimen",
            &replay_regimen(),
            "--worktree",
            &tree.path(),
            "--auth-file",
            &auth_path,
            "--record",
            &path,
        ],
        &[("XDG_STATE_HOME", &state.path())],
    );
    assert_eq!(served.substrate.as_deref(), Some("canned-replay-tools"));
    let address = served.listening.clone();
    let reply = post_authed(&address, "/commands", r#"{"kind":"ask","text":"count"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
    let read = events_authed(&address, |read| read.contains("event: waiting"));
    let waiting = read
        .split("event: waiting\ndata: ")
        .nth(1)
        .and_then(|rest| rest.split('\n').next())
        .unwrap_or_else(|| panic!("no prompt: {read}"));
    let prompt = log_line_object(waiting);
    let arguments = prompt["arguments"].as_str().expect("the arguments");
    assert_eq!(
        log_line_object(arguments)["command"],
        "ls | wc -l",
        "{prompt}"
    );
    let approve = format!(
        r#"{{"call":"{}","scope":"session"}}"#,
        prompt["id"].as_str().expect("the call's id")
    );
    let reply = post_authed(&address, "/approve", &approve);
    assert_eq!(status(&reply), 204, "{reply}");
    events_authed(&address, |read| {
        read.matches(r#""reason":"final""#).count() >= 1
    });
    let reply = post_authed(&address, "/commands", r#"{"kind":"ask","text":"again"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
    let read = events_authed(&address, |read| {
        read.matches(r#""reason":"final""#).count() >= 2
    });
    assert_eq!(
        read.matches("event: waiting").count(),
        0,
        "a fresh stream shows no prompt once both turns settled: {read}"
    );
    let reply = post_authed(&address, "/commands", r#"{"kind":"end"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
    let _report = served
        .said
        .recv_timeout(PATIENCE)
        .expect("the record's report");
    // The copies of the project's files (#1180) go with it.
    served.child.wait().expect("it ends");
    the_tool_turn_record_reads(&record.0);
    let _ = std::fs::remove_file(format!("{path}.unspellable.json"));
}

/// The tool-turn replay's record: `diet check-record` reads it, each turn is
/// one call and then its answer, and turn one's prompt was answered for the
/// session, so turn two's call ran under that same approval.
fn the_tool_turn_record_reads(record: &std::path::Path) {
    let checked = Command::new(DIET)
        .args(["check-record"])
        .arg(record)
        .output()
        .expect("diet runs");
    assert_eq!(
        checked.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&checked.stdout)
    );
    let written = std::fs::read_to_string(record).expect("the record");
    let kinds: Vec<String> = written
        .lines()
        .map(|line| {
            log_line_object(line)["record"]
                .as_str()
                .expect("a row's kind")
                .to_owned()
        })
        .collect();
    assert_eq!(
        kinds,
        [
            "start",
            "turn",
            "request",
            "response",
            "tool_call",
            "request",
            "prefix.changed",
            "response",
            "turn",
            "request",
            "prefix.changed",
            "response",
            "tool_call",
            "request",
            "prefix.changed",
            "response",
            "summary",
        ],
        "one call, then its answer, each turn: {written}"
    );
    let calls: Vec<serde_json::Value> = written
        .lines()
        .map(log_line_object)
        .filter(|row| row["record"] == "tool_call")
        .collect();
    assert_eq!(calls[0]["outcome"], "ran", "{written}");
    assert_eq!(calls[0]["approval"]["scope"], "session", "{written}");
    assert_eq!(calls[1]["outcome"], "ran", "{written}");
    assert_eq!(
        calls[1]["approval"], calls[0]["approval"],
        "turn two's call ran under turn one's session approval, unprompted: {written}"
    );
}

// ---------------------------------------------------------------------------
// https, for a hosted API only (#555)
// ---------------------------------------------------------------------------

#[test]
fn a_drive_server_refuses_an_https_endpoint_but_for_an_api_entry() {
    // A substrate we run: reached at its http address, never over TLS.
    let regimen = dev_loop_sampling("", "temperature = 0.6\n");
    let path = regimen.0.to_string_lossy().into_owned();
    let (code, said) = run_briefly("https://127.0.0.1:9/v1", &["--regimen", &path]);
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said.contains("`canned-cache-n`'s entry is not `server_kind")
            && !said.contains("listening"),
        "{said}"
    );
    // No regimen, no entry to say so.
    let (code, said) = run_briefly("https://127.0.0.1:9/v1", &[]);
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("without a regimen"), "{said}");
}

// ---------------------------------------------------------------------------
// a hosted API, rehearsed (#555)
// ---------------------------------------------------------------------------

/// CONSTRUCTED, not captured: one Anthropic Messages answer, its usage a
/// five-minute cache write.
const HOSTED_ANSWER: &[u8] = include_bytes!("../client/fixtures/anthropic-constructed-answer.http");

/// A regimen on the hosted-API rehearsal substrate.
fn hosted_regimen() -> HeadFile {
    hosted_regimen_with("")
}

/// The same, with `top` among its top-level keys.
fn hosted_regimen_with(top: &str) -> HeadFile {
    hosted_regimen_bare(&format!("{HOSTED_LIMITS}{top}"))
}

/// What every hosted regimen declares of its requests (#555): a cap, its
/// retries, and the longest `retry-after` it waits.
const HOSTED_LIMITS: &str =
    "max_api_requests = 50\napi_retries = 2\napi_retry_after_max_seconds = 30\n";

/// A regimen on the hosted-API rehearsal substrate, `top` its only
/// top-level keys beyond the substrate's: no request limits unless `top`
/// declares them.
fn hosted_regimen_bare(top: &str) -> HeadFile {
    let hardware =
        diet::drive::registry::identity(diet::drive::registry::REGISTRY, "stub-hosted-api")
            .expect("the rehearsal entry")
            .hardware_fingerprint;
    file_holding(
        "regimen",
        &format!(
            "{top}arm = \"a\"\ndogma_version = 0\nsubstrate = \"stub-hosted-api\"\n\
             substrate_reasoning = \"on\"\nsubstrate_hardware = \"{hardware}\"\n\
             [reasoning]\neffort = \"low\"\nbudget_tokens = \"none\"\n\
             [sampler]\ntemperature = 1\n"
        ),
    )
}

/// A hosted session at `cache_ttl = "1h"` whose regimen runs commands -- so
/// background commands are on, and their reaper starts with the session --
/// starts. Before #555 step 4d its forks had a transport of their own, and
/// taking it panicked while the reaper held the session (#927); a fork now
/// asks as the trunk does, and the session's own test
/// (`a_session_with_background_commands_takes_its_forks`)
/// keeps that guard.
#[test]
fn a_hosted_session_at_an_hour_with_background_commands_starts() {
    let regimen = hosted_regimen_with(
        "cache_ttl = \"1h\"\nisolation = \"none\"\napproval = \"none\"\nmax_steps = 4\n",
    );
    let path = regimen.0.to_string_lossy().into_owned();
    let key = file_holding("key", "sk-rehearsal\n");
    let key_path = key.0.to_string_lossy().into_owned();
    let auth = file_holding("auth", "author:s3cret\n");
    let auth_path = auth.0.to_string_lossy().into_owned();
    let tree = Dir::new("hosted-fork-transport");
    let stub = Stub::serving(vec![Act::Raw(HOSTED_ANSWER.to_vec())]).expect("loopback");
    let served = start_as(
        "a-hosted-model",
        &stub.url(),
        &[
            "--regimen",
            &path,
            "--key-file",
            &key_path,
            "--worktree",
            &tree.path(),
            "--auth-file",
            &auth_path,
        ],
    );
    assert_eq!(served.substrate.as_deref(), Some("stub-hosted-api"));
    let address = served.listening.clone();
    let reply = post_authed(&address, "/commands", r#"{"kind":"end"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
}

/// A hosted regimen with reasoning off starts against an entry that declares
/// the interleaved-thinking beta, and its request carries neither the beta
/// nor thinking: the beta goes with thinking.
#[test]
fn a_hosted_session_with_reasoning_off_is_sent_no_thinking_beta() {
    let hardware =
        diet::drive::registry::identity(diet::drive::registry::REGISTRY, "stub-hosted-api")
            .expect("the rehearsal entry")
            .hardware_fingerprint;
    let regimen = file_holding(
        "regimen",
        &format!(
            "{HOSTED_LIMITS}arm = \"a\"\ndogma_version = 0\nsubstrate = \"stub-hosted-api\"\n\
             substrate_reasoning = \"off\"\nsubstrate_hardware = \"{hardware}\"\n\
             [sampler]\ntemperature = 1\n"
        ),
    );
    let path = regimen.0.to_string_lossy().into_owned();
    let key = file_holding("key", "sk-rehearsal\n");
    let key_path = key.0.to_string_lossy().into_owned();
    let stub = Stub::serving(vec![Act::Raw(HOSTED_ANSWER.to_vec())]).expect("loopback");
    let served = start_as(
        "a-hosted-model",
        &stub.url(),
        &["--regimen", &path, "--key-file", &key_path],
    );
    assert_eq!(served.substrate.as_deref(), Some("stub-hosted-api"));
    let address = served.listening.clone();
    let reply = post(&address, &address, r#"{"kind":"ask","text":"hello?"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
    exchange(
        &address,
        &format!("GET /events?from=0 HTTP/1.1\r\nHost: {address}\r\n\r\n"),
        |read| read.contains("turn.settled") && read.contains(r#""to":"awaiting""#),
    );
    let reply = post(&address, &address, r#"{"kind":"end"}"#);
    assert_eq!(status(&reply), 200, "{reply}");

    let heads = stub.heads();
    assert_eq!(heads.len(), 1, "{heads:#?}");
    let head = heads[0].to_ascii_lowercase();
    assert!(!head.contains("anthropic-beta:"), "{head}");
    let body = log_line_object(&stub.received()[0]);
    assert!(body.get("thinking").is_none(), "{body}");
}

/// What a refused start said: its `error`, else everything it printed.
fn refusal(said: &str) -> String {
    serde_json::from_str::<serde_json::Value>(said.trim())
        .ok()
        .and_then(|value| value["error"].as_str().map(str::to_owned))
        .unwrap_or_else(|| said.to_owned())
}

/// A regimen on hosted rung `id`, at `effort`, with `sampler` its
/// `[sampler]` table's lines.
fn rung_regimen(id: &str, effort: &str, sampler: &str) -> HeadFile {
    rung_regimen_with(HOSTED_LIMITS, id, effort, sampler)
}

/// [`rung_regimen`], `top` its top-level keys in place of [`HOSTED_LIMITS`].
fn rung_regimen_with(top: &str, id: &str, effort: &str, sampler: &str) -> HeadFile {
    let hardware = diet::drive::registry::identity(diet::drive::registry::REGISTRY, id)
        .expect("the rung's entry")
        .hardware_fingerprint;
    file_holding(
        "regimen",
        &format!(
            "{top}arm = \"a\"\ndogma_version = 0\nsubstrate = \"{id}\"\n\
             substrate_reasoning = \"on\"\nsubstrate_hardware = \"{hardware}\"\n\
             [reasoning]\neffort = \"{effort}\"\nbudget_tokens = \"none\"\n\
             [sampler]\n{sampler}"
        ),
    )
}

/// #555: the tree's Sonnet 5.5 regimen passes start -- its entry declares
/// every sampler setting `none`, and `pins = "none"` sends none -- and the
/// start row names what the entry leaves unchecked. No request is made: the
/// endpoint is a closed loopback port, never contacted at start.
#[test]
fn the_trees_sonnet_5_5_regimen_passes_start_and_names_what_is_unchecked() {
    let regimen = concat!(env!("CARGO_MANIFEST_DIR"), "/drive/sonnet-5-5.toml");
    let key = file_holding("key", "sk-rehearsal\n");
    let key_path = key.0.to_string_lossy().into_owned();
    let log_file = file_holding("log", "");
    let logged = log_file.0.to_string_lossy().into_owned();
    // This crate's loopback stub, playing a constructed answer: no provider.
    let stub = Stub::serving(vec![Act::Raw(HOSTED_ANSWER.to_vec())]).expect("loopback");
    let record = file_holding("record", "");
    let recorded = record.0.to_string_lossy().into_owned();
    let served = start_as(
        "claude-sonnet-5-5",
        &stub.url(),
        &[
            "--regimen",
            regimen,
            "--key-file",
            &key_path,
            "--log",
            &logged,
            "--record",
            &recorded,
        ],
    );
    assert_eq!(
        served.substrate.as_deref(),
        Some("anthropic-claude-sonnet-5-5")
    );
    let start_line = first_logged_line(&log_file.0);
    assert_eq!(
        start_line["api_unchecked"],
        serde_json::json!(["api_temperature_with_top_p"]),
        "{start_line}"
    );
    // It pinned nothing on purpose, and says so plainly: in the start row,
    // and in the record's sampler card.
    assert_eq!(start_line["sampler_pins"], "none", "{start_line}");
    let address = served.listening.clone();
    let reply = post(&address, &address, r#"{"kind":"ask","text":"hello?"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
    exchange(
        &address,
        &format!("GET /events?from=0 HTTP/1.1\r\nHost: {address}\r\n\r\n"),
        |read| read.contains("turn.settled"),
    );
    let body = log_line_object(&stub.received()[0]);
    for setting in ["temperature", "top_p", "top_k"] {
        assert!(body.get(setting).is_none(), "{setting}: {body}");
    }
    assert_eq!(body["output_config"]["effort"], "medium", "{body}");
    let reply = post(&address, &address, r#"{"kind":"end"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
    // The record is written whole at the end; its report says when.
    served
        .said
        .recv_timeout(PATIENCE)
        .expect("the record's report");
    let written = std::fs::read_to_string(&record.0).expect("the record");
    let start_row = written.lines().next().expect("a start row");
    assert_eq!(
        log_line_object(start_row)["regime"]["substrates"][0]["sampler_card"],
        serde_json::json!({"pins": "none"}),
        "{start_row}"
    );
}

/// #555: what a rung's entry declares its API refuses is refused at start,
/// before anything binds, naming the declaration -- Haiku 5.5 takes only a
/// `temperature` of 1, and only the efforts it declares.
#[test]
fn a_hosted_rung_refuses_at_start_what_its_entry_declares() {
    let key = file_holding("key", "sk-rehearsal\n");
    let key_path = key.0.to_string_lossy().into_owned();
    for (effort, sampler, named) in [
        ("low", "temperature = 0.6\n", "api_temperature = \"1\""),
        ("low", "top_k = 20\n", "api_top_k = \"none\""),
        (
            "low",
            "temperature = 1\ntop_p = 0.99\n",
            "api_temperature_with_top_p",
        ),
    ] {
        let regimen = rung_regimen("anthropic-claude-haiku-5-5", effort, sampler);
        let path = regimen.0.to_string_lossy().into_owned();
        let (code, printed) = run_briefly_as(
            "claude-haiku-5-5",
            "https://127.0.0.1:9/v1/messages",
            &["--regimen", &path, "--key-file", &key_path],
        );
        let said = refusal(&printed);
        assert_eq!(code, Some(1), "{sampler}: {said}");
        assert!(
            said.contains(named) && said.contains("400") && !said.contains("listening"),
            "{sampler}: {said}"
        );
    }
    let regimen = rung_regimen("anthropic-claude-haiku-5-5", "low", "temperature = 1\n");
    let path = regimen.0.to_string_lossy().into_owned();
    let served = start_as(
        "claude-haiku-5-5",
        "https://127.0.0.1:9/v1/messages",
        &["--regimen", &path, "--key-file", &key_path],
    );
    assert_eq!(
        served.substrate.as_deref(),
        Some("anthropic-claude-haiku-5-5")
    );
}

/// #555: a hosted rung's requests are sent as the model its entry names,
/// or not at all -- `--model` is what the provider bills, and the record
/// names the entry's model, so the two must be one.
#[test]
fn a_hosted_rung_refuses_a_model_its_entry_does_not_name() {
    let key = file_holding("key", "sk-rehearsal\n");
    let key_path = key.0.to_string_lossy().into_owned();
    let regimen = rung_regimen("anthropic-claude-haiku-5-5", "low", "temperature = 1\n");
    let path = regimen.0.to_string_lossy().into_owned();
    let (code, printed) = run_briefly_as(
        "claude-opus-5-5",
        "https://127.0.0.1:9/v1/messages",
        &["--regimen", &path, "--key-file", &key_path],
    );
    let said = refusal(&printed);
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said.contains("claude-opus-5-5")
            && said.contains("`weights_model_id = \"claude-haiku-5-5\"`")
            && !said.contains("listening"),
        "{said}"
    );
}

/// #555 step 4: a hosted regimen declares its request limits -- the cap,
/// the retries, the longest `retry-after` waited -- with no default; one
/// missing is refused at start, each named, and a cap of 0 sends nothing.
#[test]
fn a_hosted_regimen_names_its_request_limits_or_is_refused() {
    let key = file_holding("key", "sk-rehearsal\n");
    let key_path = key.0.to_string_lossy().into_owned();
    for (top, named) in [
        (
            "",
            vec![
                "max_api_requests",
                "api_retries",
                "api_retry_after_max_seconds",
            ],
        ),
        (
            "max_api_requests = 9\n",
            vec!["api_retries", "api_retry_after_max_seconds"],
        ),
        (
            "max_api_requests = 0\napi_retries = 0\napi_retry_after_max_seconds = 0\n",
            vec!["max_api_requests"],
        ),
        (
            "max_api_requests = \"many\"\napi_retries = 0\napi_retry_after_max_seconds = 0\n",
            vec!["max_api_requests"],
        ),
    ] {
        let regimen = rung_regimen_with(
            top,
            "anthropic-claude-haiku-5-5",
            "low",
            "temperature = 1\n",
        );
        let path = regimen.0.to_string_lossy().into_owned();
        let (code, printed) = run_briefly_as(
            "claude-haiku-5-5",
            "https://127.0.0.1:9/v1/messages",
            &["--regimen", &path, "--key-file", &key_path],
        );
        let said = refusal(&printed);
        assert_eq!(code, Some(1), "{top}: {said}");
        for key in named {
            assert!(said.contains(&format!("`{key}`")), "{top}: {key}: {said}");
        }
    }
}

/// #555 step 4: a hosted session sends no request past `max_api_requests`.
/// The request that would pass it is never sent: its `request.failed` says
/// `api_cap`, the turn settles `api_cap`, the start row names the cap, and
/// every later ask is refused `api-cap`.
#[test]
fn a_hosted_session_sends_nothing_past_max_api_requests() {
    let stub = Stub::serving(vec![
        Act::Raw(HOSTED_ANSWER.to_vec()),
        Act::Raw(HOSTED_ANSWER.to_vec()),
    ])
    .expect("loopback");
    let regimen = hosted_regimen_bare(
        "max_api_requests = 1\napi_retries = 0\napi_retry_after_max_seconds = 0\n",
    );
    let path = regimen.0.to_string_lossy().into_owned();
    let key = file_holding("key", "sk-rehearsal\n");
    let key_path = key.0.to_string_lossy().into_owned();
    let log_file = file_holding("log", "");
    let logged = log_file.0.to_string_lossy().into_owned();
    let served = start_as(
        "a-hosted-model",
        &stub.url(),
        &[
            "--regimen",
            &path,
            "--key-file",
            &key_path,
            "--log",
            &logged,
        ],
    );
    let address = served.listening.clone();
    for turn in 1..=2 {
        let reply = post(&address, &address, r#"{"kind":"ask","text":"hello?"}"#);
        assert_eq!(status(&reply), 200, "{reply}");
        exchange(
            &address,
            &format!("GET /events?from=0 HTTP/1.1\r\nHost: {address}\r\n\r\n"),
            |read| read.matches("turn.settled").count() >= turn,
        );
    }
    let reply = post(&address, &address, r#"{"kind":"ask","text":"and again?"}"#);
    assert_eq!(status(&reply), 409, "{reply}");
    assert!(reply.contains(r#""refused":"api-cap""#), "{reply}");
    let reply = post(&address, &address, r#"{"kind":"end"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
    assert_eq!(stub.received().len(), 1, "one request was sent");
    let lines: Vec<serde_json::Value> = std::fs::read_to_string(&log_file.0)
        .expect("the log")
        .lines()
        .map(log_line_object)
        .collect();
    assert_eq!(lines[0]["max_api_requests"], 1, "{}", lines[0]);
    let failed: Vec<_> = lines
        .iter()
        .filter(|l| l["kind"] == "request.failed")
        .collect();
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert_eq!(failed[0]["reason"], "api_cap", "{}", failed[0]);
    let settled: Vec<_> = lines
        .iter()
        .filter(|l| l["kind"] == "turn.settled")
        .collect();
    assert_eq!(
        (settled[0]["reason"].as_str(), settled[1]["reason"].as_str()),
        (Some("final"), Some("api_cap")),
        "{settled:?}"
    );
}

/// #555 step 4b: a hosted session retries a 529 as its regimen allows, logs
/// the retry as its own line before the next attempt goes, and counts that
/// attempt against `max_api_requests`; the start row names the policy.
#[test]
fn a_hosted_session_retries_a_529_and_logs_and_counts_each_attempt() {
    let stub = Stub::serving(vec![
        Act::Raw(diet::drive::canned::hosted_error(529, Some(0))),
        Act::Raw(HOSTED_ANSWER.to_vec()),
    ])
    .expect("loopback");
    let regimen = hosted_regimen_bare(
        "max_api_requests = 2\napi_retries = 1\napi_retry_after_max_seconds = 5\n",
    );
    let path = regimen.0.to_string_lossy().into_owned();
    let key = file_holding("key", "sk-rehearsal\n");
    let key_path = key.0.to_string_lossy().into_owned();
    let log_file = file_holding("log", "");
    let logged = log_file.0.to_string_lossy().into_owned();
    let served = start_as(
        "a-hosted-model",
        &stub.url(),
        &[
            "--regimen",
            &path,
            "--key-file",
            &key_path,
            "--log",
            &logged,
        ],
    );
    let address = served.listening.clone();
    let reply = post(&address, &address, r#"{"kind":"ask","text":"hello?"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
    exchange(
        &address,
        &format!("GET /events?from=0 HTTP/1.1\r\nHost: {address}\r\n\r\n"),
        |read| read.contains("turn.settled"),
    );
    // The budget is spent: the next ask's request is never sent.
    let reply = post(&address, &address, r#"{"kind":"ask","text":"again?"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
    exchange(
        &address,
        &format!("GET /events?from=0 HTTP/1.1\r\nHost: {address}\r\n\r\n"),
        |read| read.matches("turn.settled").count() >= 2,
    );
    let reply = post(&address, &address, r#"{"kind":"end"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
    assert_eq!(stub.received().len(), 2, "the first attempt and its retry");
    let lines: Vec<serde_json::Value> = std::fs::read_to_string(&log_file.0)
        .expect("the log")
        .lines()
        .map(log_line_object)
        .collect();
    assert_eq!(
        (
            &lines[0]["api_retries"],
            &lines[0]["api_retry_after_max_seconds"]
        ),
        (&serde_json::json!(1), &serde_json::json!(5)),
        "{}",
        lines[0]
    );
    let kinds: Vec<&str> = lines.iter().filter_map(|l| l["kind"].as_str()).collect();
    let retried = kinds
        .iter()
        .position(|k| *k == "request.retried")
        .expect("a retry line");
    let answered = kinds
        .iter()
        .position(|k| *k == "response")
        .expect("the answer");
    assert!(retried < answered, "{kinds:?}");
    let line = &lines[retried];
    assert_eq!(
        (&line["status"], &line["retry_after"], &line["attempt"]),
        (
            &serde_json::json!(529),
            &serde_json::json!(0),
            &serde_json::json!(1)
        ),
        "{line}"
    );
    let settled: Vec<_> = lines
        .iter()
        .filter(|l| l["kind"] == "turn.settled")
        .map(|l| l["reason"].as_str())
        .collect();
    assert_eq!(settled, [Some("final"), Some("api_cap")]);
}

/// A registered server of our own that limits its requests is waited for as
/// its regimen says (#555), as a hosted API is and a server nobody registered.
/// The start row names the policy, and each try is a line. With neither key,
/// the refusal ends the turn.
#[test]
fn a_registered_servers_429_is_waited_out_where_its_regimen_says_so() {
    let run = |keys: &str| {
        let refused = diet::drive::canned::refused(false, (429, Some(0)), "one at a time");
        let stub = Stub::serving_with_props(
            vec![Act::Raw(refused), saying("Hello.")],
            &diet::drive::canned::build_info(),
        )
        .expect("loopback");
        let regimen = dev_loop_sampling(keys, "seed = 7\n");
        let path = regimen.0.to_string_lossy().into_owned();
        let log_file = file_holding("log", "");
        let logged = log_file.0.to_string_lossy().into_owned();
        let served = start(&stub.url(), &["--regimen", &path, "--log", &logged]);
        let address = served.listening.clone();
        let reply = post(&address, &address, r#"{"kind":"ask","text":"hello?"}"#);
        assert_eq!(status(&reply), 200, "{reply}");
        exchange(
            &address,
            &format!("GET /events?from=0 HTTP/1.1\r\nHost: {address}\r\n\r\n"),
            |read| read.contains("turn.settled"),
        );
        let reply = post(&address, &address, r#"{"kind":"end"}"#);
        assert_eq!(status(&reply), 200, "{reply}");
        std::fs::read_to_string(&log_file.0)
            .expect("the log")
            .lines()
            .map(log_line_object)
            .collect::<Vec<_>>()
    };
    let last = |lines: &[serde_json::Value], kind: &str| {
        lines.iter().rfind(|line| line["kind"] == kind).cloned()
    };
    let waited = run("api_retries = 1\napi_retry_after_max_seconds = 5\n");
    assert_eq!(waited[0]["api_retries"], 1, "{}", waited[0]);
    let retried = last(&waited, "request.retried").expect("a line for the try");
    assert_eq!(retried["status"], 429, "{retried}");
    let settled = last(&waited, "turn.settled").expect("the turn's end");
    assert_eq!(settled["reason"], "final", "{settled}");
    let ended = run("");
    assert!(last(&ended, "request.retried").is_none(), "{ended:?}");
    let settled = last(&ended, "turn.settled").expect("the turn's end");
    assert_eq!(settled["reason"], "failed", "{settled}");
}

/// #555: `pins = "none"` is a hosted API's word, and the `[sampler]`
/// table's only key: a server we run would sample at defaults nobody
/// recorded, and a pin beside it would contradict it.
#[test]
fn pins_none_is_a_hosted_apis_word_and_stands_alone() {
    let key = file_holding("key", "sk-rehearsal\n");
    let key_path = key.0.to_string_lossy().into_owned();
    let beside = rung_regimen(
        "anthropic-claude-sonnet-5-5",
        "low",
        "pins = \"none\"\ntop_k = 1\n",
    );
    let path = beside.0.to_string_lossy().into_owned();
    let (code, printed) = run_briefly_as(
        "claude-sonnet-5-5",
        "https://127.0.0.1:9/v1/messages",
        &["--regimen", &path, "--key-file", &key_path],
    );
    let said = refusal(&printed);
    assert_eq!(code, Some(2), "{said}");
    assert!(
        said.contains("`pins = \"none\"`") && said.contains("alone"),
        "{said}"
    );
    let other = rung_regimen("anthropic-claude-sonnet-5-5", "low", "pins = \"all\"\n");
    let path = other.0.to_string_lossy().into_owned();
    let (code, printed) = run_briefly_as(
        "claude-sonnet-5-5",
        "https://127.0.0.1:9/v1/messages",
        &["--regimen", &path, "--key-file", &key_path],
    );
    let said = refusal(&printed);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("pins"), "{said}");
    let stub = Stub::serving(Vec::new()).expect("loopback");
    let local = canned_regimen_with_sampler("pins = \"none\"\n");
    let path = local.0.to_string_lossy().into_owned();
    let (code, printed) = run_briefly_as("claude-sonnet-5-5", &stub.url(), &["--regimen", &path]);
    let said = refusal(&printed);
    assert_eq!(code, Some(2), "{said}");
    assert!(
        said.contains("`pins = \"none\"`")
            && said.contains("server_kind = \"api\"")
            && said.contains("the engine's defaults")
            && said.contains("unrecorded"),
        "{said}"
    );
}

#[test]
fn a_drive_server_on_a_hosted_api_entry_speaks_its_messages_api_with_the_key() {
    let stub = Stub::serving(vec![Act::Raw(HOSTED_ANSWER.to_vec())]).expect("loopback");
    let regimen = hosted_regimen();
    let path = regimen.0.to_string_lossy().into_owned();
    let key = file_holding("key", "sk-rehearsal\n");
    let key_path = key.0.to_string_lossy().into_owned();
    let log_file = file_holding("log", "");
    let logged = log_file.0.to_string_lossy().into_owned();
    let served = start_as(
        "a-hosted-model",
        &stub.url(),
        &[
            "--regimen",
            &path,
            "--key-file",
            &key_path,
            "--log",
            &logged,
        ],
    );
    assert_eq!(served.substrate.as_deref(), Some("stub-hosted-api"));
    let address = served.listening.clone();
    let reply = post(&address, &address, r#"{"kind":"ask","text":"hello?"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
    let read = exchange(
        &address,
        &format!("GET /events?from=0 HTTP/1.1\r\nHost: {address}\r\n\r\n"),
        |read| read.contains("turn.settled") && read.contains(r#""to":"awaiting""#),
    );
    assert!(read.contains("Hello from the stub."), "{read}");
    let reply = post(&address, &address, r#"{"kind":"end"}"#);
    assert_eq!(status(&reply), 200, "{reply}");

    // No engine request: the one request is the turn's, to the Messages API.
    let heads = stub.heads();
    assert_eq!(heads.len(), 1, "{heads:#?}");
    let head = heads[0].to_ascii_lowercase();
    for line in [
        "x-api-key: sk-rehearsal\r\n",
        "anthropic-version: 2023-06-01\r\n",
        "anthropic-beta: interleaved-thinking-2025-05-14\r\n",
    ] {
        assert!(head.contains(line), "{line}: {head}");
    }
    assert!(!head.contains("authorization:"), "{head}");
    let body = log_line_object(&stub.received()[0]);
    assert_eq!(
        (
            &body["thinking"]["type"],
            &body["output_config"]["effort"],
            &body["system"][0]["cache_control"]
        ),
        (
            &serde_json::json!("adaptive"),
            &serde_json::json!("low"),
            &serde_json::json!({"type": "ephemeral"})
        ),
        "{body}"
    );
    assert!(body.get("chat_template_kwargs").is_none(), "{body}");

    let lines = std::fs::read_to_string(&log_file.0).expect("the log");
    let start_line = first_logged_line(&log_file.0);
    assert_eq!(
        start_line["serving"]["dialect"], "anthropic-messages",
        "{start_line}"
    );
    // The rehearsal entry declares nothing its API refuses: every key unchecked.
    assert_eq!(
        start_line["api_unchecked"],
        serde_json::json!(diet::drive::registry::API_DECLARABLE),
        "{start_line}"
    );
    let response = lines
        .lines()
        .map(log_line_object)
        .find(|line| line["kind"] == "response")
        .expect("a response line");
    assert_eq!(
        response["usage"],
        serde_json::json!({
            "prompt_tokens": 533, "completion_tokens": 7, "cached_tokens": 0,
            "cache_creation_tokens": 512, "cache_creation_5m_tokens": 512,
            "cache_creation_1h_tokens": 0,
        }),
        "{response}"
    );
}

#[test]
fn a_drive_server_on_a_hosted_api_entry_needs_its_key() {
    let stub = Stub::serving(Vec::new()).expect("loopback");
    let regimen = hosted_regimen();
    let path = regimen.0.to_string_lossy().into_owned();
    let (code, said) = run_briefly_as("a-hosted-model", &stub.url(), &["--regimen", &path]);
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said.contains("neither --key-file nor ANTHROPIC_API_KEY") && !said.contains("listening"),
        "{said}"
    );
}

/// #556: `cache_ttl = "per-breakpoint"` writes the system and tools for an
/// hour and the final user message's tail for five minutes; the start row
/// names the lever under `cache_lifetime`; a word it does not know refuses
/// the start.
#[test]
fn a_drive_server_on_a_hosted_api_entry_asks_the_cache_for_the_lifetimes_declared() {
    let stub = Stub::serving(vec![Act::Raw(HOSTED_ANSWER.to_vec())]).expect("loopback");
    let regimen = hosted_regimen_with("cache_ttl = \"per-breakpoint\"\n");
    let path = regimen.0.to_string_lossy().into_owned();
    let key = file_holding("key", "sk-rehearsal\n");
    let key_path = key.0.to_string_lossy().into_owned();
    let log_file = file_holding("log", "");
    let logged = log_file.0.to_string_lossy().into_owned();
    let served = start_as(
        "a-hosted-model",
        &stub.url(),
        &[
            "--regimen",
            &path,
            "--key-file",
            &key_path,
            "--log",
            &logged,
        ],
    );
    let address = served.listening.clone();
    let reply = post(&address, &address, r#"{"kind":"ask","text":"hello?"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
    exchange(
        &address,
        &format!("GET /events?from=0 HTTP/1.1\r\nHost: {address}\r\n\r\n"),
        |read| read.contains("turn.settled") && read.contains(r#""to":"awaiting""#),
    );
    let reply = post(&address, &address, r#"{"kind":"end"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
    let body = log_line_object(&stub.received()[0]);
    assert_eq!(
        (
            &body["system"][0]["cache_control"],
            &body["messages"][0]["content"][0]["cache_control"]
        ),
        (
            &serde_json::json!({"type": "ephemeral", "ttl": "1h"}),
            &serde_json::json!({"type": "ephemeral"})
        ),
        "{body}"
    );
    let start_line = first_logged_line(&log_file.0);
    assert_eq!(
        start_line["levers"]["cache_lifetime"], "per-breakpoint",
        "{start_line}"
    );

    let refused = hosted_regimen_with("cache_ttl = \"10m\"\n");
    let path = refused.0.to_string_lossy().into_owned();
    let stub = Stub::serving(Vec::new()).expect("loopback");
    let (code, said) = run_briefly_as(
        "a-hosted-model",
        &stub.url(),
        &["--regimen", &path, "--key-file", &key_path],
    );
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("cache_ttl"), "{said}");
}

/// REVIEW: an earlier session's kept-but-refused rows (#658's
/// `FILE.refused.jsonl`) are an earlier session's output beside this one's
/// record, as the sidecar and product are.
#[test]
fn review_a_drive_server_removes_an_earlier_refused_projection_when_it_starts() {
    let stub =
        Stub::serving_with_props(Vec::new(), &diet::drive::canned::build_info()).expect("loopback");
    let record = file_holding("record", "");
    let path = record.0.to_string_lossy().into_owned();
    let refused = PathBuf::from(format!("{path}.refused.jsonl"));
    std::fs::write(&refused, "an earlier session's refused rows\n").expect("written");
    let served = start(&stub.url(), &["--regimen", &dev_loop(), "--record", &path]);
    let still_there = refused.exists();
    let _ = std::fs::remove_file(&refused);
    drop(served);
    assert!(
        !still_there,
        "the earlier session's {path}.refused.jsonl is still beside this session's record"
    );
}

// REVIEW (net): a base-URL endpoint on a Messages-API entry should reach /v1/messages.
#[test]
fn review_net_a_hosted_base_url_is_completed_to_its_messages_path() {
    let stub = Stub::serving(vec![Act::Raw(HOSTED_ANSWER.to_vec())]).expect("loopback");
    let regimen = hosted_regimen();
    let path = regimen.0.to_string_lossy().into_owned();
    let key = file_holding("key", "sk-rehearsal\n");
    let key_path = key.0.to_string_lossy().into_owned();
    let base = format!("http://{}/v1", stub.address());
    let served = start_as(
        "a-hosted-model",
        &base,
        &["--regimen", &path, "--key-file", &key_path],
    );
    let address = served.listening.clone();
    let reply = post(&address, &address, r#"{"kind":"ask","text":"hello?"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
    let _ = exchange(
        &address,
        &format!("GET /events?from=0 HTTP/1.1\r\nHost: {address}\r\n\r\n"),
        |read| read.contains("turn.settled"),
    );
    let _ = post(&address, &address, r#"{"kind":"end"}"#);
    let heads = stub.heads();
    let first = heads[0].lines().next().unwrap_or_default().to_owned();
    assert!(
        first.starts_with("POST /v1/messages "),
        "request line: {first}"
    );
}

#[test]
fn review_a_drive_server_refuses_a_tools_ask_set_on_the_fields_route() {
    // #625 refuses `tools` with a fields set. The dual: a set written for
    // the record tools (t1, t2 primes the system prompt for them) on the
    // fields route, where a fork's tool call is discarded `unparseable`.
    for set in ["t1", "t2"] {
        let top = format!(
            "interview_warrant = [\"scoping\"]\nself_capture = true\nfork_asks = \"{set}\"\n"
        );
        let regimen = dev_loop_sampling(&top, "seed = 7\n");
        let stub = Stub::serving_with_props(Vec::new(), &diet::drive::canned::build_info())
            .expect("loopback");
        let (code, said) = run_briefly(&stub.url(), &["--regimen", &regimen.0.to_string_lossy()]);
        eprintln!("{set}: exit {code:?}");
        assert_ne!(code, None, "{set} on the fields route listened: {said}");
    }
}

#[test]
fn a_drive_servers_log_names_the_build_it_was_made_from() {
    // #757: session.start names the commit this binary was built from and
    // whether its tracked files differed, so a run's build is read off its
    // log rather than typed from memory.
    let stub =
        Stub::serving_with_props(Vec::new(), &diet::drive::canned::build_info()).expect("loopback");
    let regimen = dev_loop_sampling("", "seed = 7\n");
    let regimen_path = regimen.0.to_string_lossy().into_owned();
    let log_file = file_holding("log", "");
    let logged = log_file.0.to_string_lossy().into_owned();
    let _served = start(&stub.url(), &["--regimen", &regimen_path, "--log", &logged]);
    let start_line = first_logged_line(&log_file.0);
    let (commit, dirty) = diet::build::build().expect("this test is built in a repository");
    assert_eq!(start_line["build_commit"], commit.as_str(), "{start_line}");
    assert_eq!(start_line["build_dirty"], dirty, "{start_line}");
}

/// A streamed reply saying `text`.
fn saying(text: &str) -> Act {
    let piece = serde_json::json!({"choices": [{"index": 0, "finish_reason": null,
        "delta": {"content": text}}]});
    let done = serde_json::json!({"choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}]});
    Act::Answer(format!("data: {piece}\n\ndata: {done}\n\ndata: [DONE]\n\n"))
}

/// `diet-drive mcp` attached to a running serve (#758), spoken to as an
/// MCP client speaks: one JSON-RPC message a line.
struct Mcp {
    child: Child,
    input: std::process::ChildStdin,
    output: std::io::BufReader<std::process::ChildStdout>,
    next: u64,
}

impl Mcp {
    fn attached(listening: &str) -> Self {
        Self::spawned(&["--url", &format!("http://{listening}")], &[])
    }

    /// `diet-drive mcp` with `args`, under `env` besides its own.
    fn spawned(args: &[&str], env: &[(&str, &std::path::Path)]) -> Self {
        let mut child = Command::new(DRIVE)
            .arg("mcp")
            .args(args)
            .envs(env.iter().map(|(name, value)| (*name, *value)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("diet-drive mcp runs");
        let input = child.stdin.take().expect("its input");
        let output = std::io::BufReader::new(child.stdout.take().expect("its output"));
        Self {
            child,
            input,
            output,
            next: 0,
        }
    }

    fn request(&mut self, method: &str, params: serde_json::Value) -> serde_json::Value {
        self.request_noting(method, params).0
    }

    /// [`Self::request`], and the notifications sent before its answer.
    fn request_noting(
        &mut self,
        method: &str,
        params: serde_json::Value,
    ) -> (serde_json::Value, Vec<serde_json::Value>) {
        use std::io::{BufRead as _, Write as _};
        self.next += 1;
        let mut message = serde_json::Map::new();
        message.insert("jsonrpc".to_owned(), "2.0".into());
        message.insert("id".to_owned(), self.next.into());
        message.insert("method".to_owned(), method.into());
        message.insert("params".to_owned(), params);
        let message = serde_json::Value::Object(message);
        writeln!(self.input, "{message}").expect("sent");
        let mut noted = Vec::new();
        loop {
            let mut line = String::new();
            self.output.read_line(&mut line).expect("an answer");
            let reply: serde_json::Value = serde_json::from_str(&line).expect("JSON");
            if reply.get("id").is_none() {
                noted.push(reply);
                continue;
            }
            assert_eq!(reply["id"], self.next, "{reply}");
            return (reply["result"].clone(), noted);
        }
    }

    /// Tool `name`'s result: serve's status and body.
    fn call(&mut self, name: &str, arguments: serde_json::Value) -> serde_json::Value {
        let mut params = serde_json::Map::new();
        params.insert("name".to_owned(), name.into());
        params.insert("arguments".to_owned(), arguments);
        let result = self.request("tools/call", serde_json::Value::Object(params));
        assert_eq!(result["isError"], false, "{name}: {result}");
        result["structuredContent"].clone()
    }
}

impl Drop for Mcp {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn an_mcp_client_drives_a_served_session_to_a_held_meditation_and_refills_anyway() {
    // #758's definition of done: through the MCP tools alone, an ask runs
    // to idle, its scoping fork fills working memory, the operator flags an
    // entry, a meditation whose audit ignores the flag is held under the
    // refuse gate (#150) -- an ask refused while it holds -- and refill
    // anyway refills it.
    let stub = Stub::serving_with_props(
        vec![
            saying("A tracker for one team, no login. Next, I will sketch the schema."),
            saying("DECISION: a tracker\nDECISION: for one team\nDECISION: no login\nPLAN: NONE\n"),
            saying("1. KEEP\n2. KEEP\n"),
            saying("nothing to say"),
        ],
        &diet::drive::canned::build_info(),
    )
    .expect("loopback");
    let regimen = dev_loop_sampling(
        "interview_warrant = [\"scoping\"]\nmeditation_audit = \"on\"\nreconcile_gate = \"refuse\"\n",
        "seed = 7\n",
    );
    let regimen_path = regimen.0.to_string_lossy().into_owned();
    let served = start(&stub.url(), &["--regimen", &regimen_path]);
    let mut mcp = Mcp::attached(&served.listening);

    let started = mcp.request(
        "initialize",
        serde_json::json!({"protocolVersion": "2025-06-18"}),
    );
    assert_eq!(started["protocolVersion"], "2025-06-18", "{started}");
    let listed = mcp.request("tools/list", serde_json::json!({}));
    assert_eq!(
        listed["tools"].as_array().map(Vec::len),
        Some(29),
        "{listed}"
    );

    let asked = mcp.call(
        "ask",
        serde_json::json!({"text": "what are we building?", "scoping": true, "wait": false}),
    );
    assert_eq!(asked["status"], 200, "{asked}");
    assert_eq!(asked["body"]["turn"], 1, "{asked}");
    let idle = mcp.call("wait", serde_json::json!({"until": "idle", "timeout": 30}));
    assert_eq!(idle["status"], 200, "{idle}");
    assert_eq!(idle["body"]["idle"], true, "{idle}");
    assert_eq!(idle["body"]["timed_out"], false, "{idle}");

    let memory = mcp.call("memory", serde_json::json!({}));
    assert_eq!(memory["status"], 200, "{memory}");
    let entries = memory["body"]["entries"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert_eq!(entries.len(), 3, "{memory}");
    let flagged = entries[0]["id"].as_str().expect("an id").to_owned();
    let flag = mcp.call(
        "flag",
        serde_json::json!({"id": flagged, "note": "still so?"}),
    );
    assert_eq!(flag["status"], 200, "{flag}");

    let last = mcp.call("status", serde_json::json!({}))["body"]["last_seq"].clone();
    let declared = mcp.call("declare_meditation", serde_json::json!({}));
    assert_eq!(declared["status"], 200, "{declared}");
    let held = mcp.call(
        "wait",
        serde_json::json!({"until": "meditation.held", "after": last, "timeout": 30}),
    );
    assert_eq!(held["body"]["event"]["kind"], "meditation.held", "{held}");
    assert_eq!(
        held["body"]["event"]["unaddressed"],
        serde_json::json!([flagged]),
        "{held}"
    );
    let state = mcp.call("status", serde_json::json!({}));
    assert_eq!(state["body"]["meditation"]["state"], "held", "{state}");
    let refused = mcp.call("ask", serde_json::json!({"text": "go on"}));
    assert_eq!(refused["status"], 409, "{refused}");
    assert_eq!(refused["body"]["refused"], "meditation-held", "{refused}");

    let last = state["body"]["last_seq"].clone();
    let anyway = mcp.call("refill_anyway", serde_json::json!({}));
    assert_eq!(anyway["status"], 200, "{anyway}");
    let refilled = mcp.call(
        "wait",
        serde_json::json!({"until": "meditation", "after": last, "timeout": 30}),
    );
    assert_eq!(
        refilled["body"]["event"]["kind"], "meditation",
        "{refilled}"
    );
    let events = mcp.call(
        "events",
        serde_json::json!({"kinds": ["meditation.held", "flag"]}),
    );
    let kinds: Vec<&str> = events["events"]
        .as_array()
        .expect("events")
        .iter()
        .filter_map(|line| line["kind"].as_str())
        .collect();
    assert_eq!(kinds, ["flag", "meditation.held"], "{events}");

    let ended = mcp.call("end", serde_json::json!({}));
    assert_eq!(ended["status"], 200, "{ended}");
}

/// A per-user config (#717) holding profile `canned`: `serve` against
/// `endpoint` on the canned dev loop, its head a file of its own. The
/// directory to name as `XDG_CONFIG_HOME`, and the head -- held only to be
/// removed with it -- both removed on drop.
struct ConfigHome(PathBuf, #[allow(dead_code)] HeadFile);

impl Drop for ConfigHome {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn config_home(endpoint: &str) -> ConfigHome {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let home = std::env::temp_dir().join(format!(
        "diet-config-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(home.join("discipline")).expect("the config's directory");
    let head = file_holding("head", "you are the trunk\n");
    std::fs::write(
        home.join("discipline").join("drive.toml"),
        format!(
            "[endpoints.canned]\nurl = \"{endpoint}\"\n\n[profiles.canned]\nendpoint = \"canned\"\n\
             model = \"a-model\"\nhead = \"{}\"\nregimen = \"{}\"\n",
            head.0.display(),
            dev_loop()
        ),
    )
    .expect("the config");
    ConfigHome(home, head)
}

#[test]
fn a_drive_server_starts_from_a_profile_with_no_other_flags() {
    // #717: `serve --profile canned` -- the endpoint, the model, the head
    // and the regimen all from the per-user config -- starts on the
    // regimen's substrate; a profile the config does not name is refused.
    let stub =
        Stub::serving_with_props(Vec::new(), &diet::drive::canned::build_info()).expect("loopback");
    let config = config_home(&stub.url());
    let mut child = Command::new(DRIVE)
        .args(["serve", "--profile", "canned"])
        .env("XDG_CONFIG_HOME", &config.0)
        .stdout(Stdio::piped())
        .spawn()
        .expect("diet-drive runs");
    let mut first = String::new();
    BufReader::new(child.stdout.take().expect("its output"))
        .read_line(&mut first)
        .expect("its first line");
    let announced = log_line_object(&first);
    let listening = announced["listening"]
        .as_str()
        .expect("listening")
        .to_owned();
    assert!(announced["substrate"].is_string(), "{announced}");
    let reply = post(&listening, &listening, r#"{"kind":"end"}"#);
    assert_eq!(status(&reply), 200, "{reply}");
    assert!(child.wait().expect("it exits").success());

    let refused = Command::new(DRIVE)
        .args(["serve", "--profile", "nope"])
        .env("XDG_CONFIG_HOME", &config.0)
        .output()
        .expect("diet-drive runs");
    assert_eq!(refused.status.code(), Some(1));
    let said = String::from_utf8_lossy(&refused.stdout);
    assert!(said.contains("it names no profile `nope`"), "{said}");
}

#[test]
fn a_drive_check_names_its_four_results() {
    // #717's first-run check, from a profile: the endpoint answers, it
    // lists the model, the canned regimen's engine check passes, and the
    // sandbox -- whatever this host has -- is named either way.
    let stub = Stub::serving_with_props(
        vec![Act::Answer(
            r#"{"data":[{"id":"a-model"},{"id":"other"}]}"#.to_owned(),
        )],
        &diet::drive::canned::build_info(),
    )
    .expect("loopback");
    let config = config_home(&stub.url());
    let checked = Command::new(DRIVE)
        .args(["check", "--profile", "canned"])
        .env("XDG_CONFIG_HOME", &config.0)
        .output()
        .expect("diet-drive runs");
    let said = String::from_utf8_lossy(&checked.stdout).into_owned();
    let lines: Vec<(&str, &str)> = said
        .lines()
        .map(|line| {
            let mut words = line.split_whitespace();
            (
                words.next().unwrap_or_default(),
                words.next().unwrap_or_default(),
            )
        })
        .collect();
    assert_eq!(
        lines.iter().map(|(what, _)| *what).collect::<Vec<_>>(),
        ["endpoint", "model", "engine", "sandbox"],
        "{said}"
    );
    assert_eq!(lines[0].1, "ok", "{said}");
    assert_eq!(lines[1].1, "ok", "{said}");
    assert!(said.contains("`a-model` is listed"), "{said}");
    assert_eq!(lines[2].1, "ok", "{said}");
    assert!(matches!(lines[3].1, "ok" | "failed"), "{said}");
    assert_eq!(checked.status.success(), lines[3].1 == "ok", "{said}");
}

#[test]
fn a_drive_mcp_start_reaches_an_idle_session_and_stop_leaves_no_process() {
    // #717 through #758's server: `start` with a profile launches serve and
    // attaches to it, a session from nothing in one call; `wait` finds it
    // idle; `stop` ends it and its process, and nothing is left running.
    let stub =
        Stub::serving_with_props(Vec::new(), &diet::drive::canned::build_info()).expect("loopback");
    let config = config_home(&stub.url());
    let mut mcp = Mcp::spawned(&[], &[("XDG_CONFIG_HOME", &config.0)]);
    let _ = mcp.request("initialize", serde_json::json!({}));
    let unattached = mcp.request(
        "tools/call",
        serde_json::json!({"name": "status", "arguments": {}}),
    );
    assert_eq!(unattached["isError"], true, "{unattached}");

    let started = mcp.call("start", serde_json::json!({"profile": "canned"}));
    assert_eq!(started["started"], true, "{started}");
    let pid = started["pid"].as_u64().expect("its pid");
    assert!(started["said"]["listening"].is_string(), "{started}");
    let idle = mcp.call("wait", serde_json::json!({"until": "idle", "timeout": 30}));
    assert_eq!(idle["body"]["idle"], true, "{idle}");

    let stopped = mcp.call("stop", serde_json::json!({}));
    assert_eq!(stopped["status"], 200, "{stopped}");
    assert_eq!(stopped["exited"], 0, "{stopped}");
    let alive = Command::new("/bin/kill")
        .args(["-0", &pid.to_string()])
        .output()
        .expect("kill runs")
        .status
        .success();
    assert!(!alive, "serve {pid} outlived stop");
    let again = mcp.request(
        "tools/call",
        serde_json::json!({"name": "stop", "arguments": {}}),
    );
    assert_eq!(again["isError"], true, "{again}");
}

/// [`saying`]'s stream, as text.
fn said_stream(text: &str) -> String {
    let Act::Answer(body) = saying(text) else {
        unreachable!("saying answers")
    };
    body
}

/// An `ask` through the MCP server that waits for its turn (#772), with a
/// progress token: its result and the notifications before it.
fn waiting_ask(
    mcp: &mut Mcp,
    arguments: serde_json::Value,
) -> (serde_json::Value, Vec<serde_json::Value>) {
    let mut params = serde_json::Map::new();
    params.insert("name".to_owned(), "ask".into());
    params.insert("arguments".to_owned(), arguments);
    params.insert(
        "_meta".to_owned(),
        serde_json::json!({"progressToken": "p1"}),
    );
    let (result, noted) = mcp.request_noting("tools/call", serde_json::Value::Object(params));
    assert_eq!(result["isError"], false, "{result}");
    (result["structuredContent"].clone(), noted)
}

#[test]
fn a_drive_mcp_ask_waits_past_the_turns_settle_for_its_fork_and_returns_its_digest() {
    // #772: the turn settles at once and its scoping fork answers six
    // seconds later; the ask returns only once the fork has settled -- idle
    // -- with progress between its waits, and a digest of the answer, the
    // fork and its three patches, and the settle.
    let stub = Stub::serving_with_props(
        vec![
            saying("A tracker for one team, no login. Next, I will sketch the schema."),
            Act::Stall(
                Duration::from_secs(6),
                said_stream(
                    "DECISION: a tracker\nDECISION: for one team\nDECISION: no login\nPLAN: NONE\n",
                ),
            ),
        ],
        &diet::drive::canned::build_info(),
    )
    .expect("loopback");
    let regimen = dev_loop_sampling("interview_warrant = [\"scoping\"]\n", "seed = 7\n");
    let regimen_path = regimen.0.to_string_lossy().into_owned();
    let served = start(&stub.url(), &["--regimen", &regimen_path]);
    let mut mcp = Mcp::attached(&served.listening);
    let _ = mcp.request("initialize", serde_json::json!({}));
    let (asked, noted) = waiting_ask(
        &mut mcp,
        serde_json::json!({"text": "what are we building?", "scoping": true}),
    );
    assert_eq!(asked["returned"], "idle", "{asked}");
    assert_eq!(asked["timed_out"], false, "{asked}");
    assert_eq!(asked["state"]["idle"], true, "{asked}");
    let digest = &asked["digest"];
    assert_eq!(
        digest["answer"], "A tracker for one team, no login. Next, I will sketch the schema.",
        "{digest}"
    );
    assert_eq!(digest["settled"][0]["reason"], "final", "{digest}");
    assert_eq!(
        digest["forks"].as_array().map(Vec::len),
        Some(1),
        "{digest}"
    );
    assert_eq!(digest["forks"][0]["outcome"], "value", "{digest}");
    assert_eq!(
        digest["forks"][0]["patches"].as_array().map(Vec::len),
        Some(3),
        "{digest}"
    );
    assert!(!noted.is_empty(), "no progress while it waited");
    assert!(
        noted
            .iter()
            .all(|note| note["method"] == "notifications/progress"
                && note["params"]["progressToken"] == "p1"),
        "{noted:?}"
    );
    // `wait: false` is today's ask: its seq and turn, at once.
    let at_once = mcp.call(
        "ask",
        serde_json::json!({"text": "and next?", "wait": false}),
    );
    assert_eq!(at_once["body"]["turn"], 2, "{at_once}");
}

#[test]
fn a_drive_mcp_ask_returns_early_on_a_pending_approval() {
    // #772: a call that needs the operator's decision -- not idle in
    // /state -- returns the ask with the approval, not at its timeout.
    let tree = Dir::new("ask-approval-tree");
    let state = Dir::new("ask-approval-state");
    let auth = file_holding("auth", "author:s3cret\n");
    let stub = Stub::serving_with_props(vec![a_call("ls")], &diet::drive::canned::build_info())
        .expect("loopback");
    let regimen = commands_regimen(
        "approval = \"ask\"\nenv_passthrough = [\"XDG_STATE_HOME\"]\n",
        "isolation = \"none\"",
        "[limits]\nmax_steps = 4\n",
    );
    let path = regimen.0.to_string_lossy().into_owned();
    let auth_path = auth.0.to_string_lossy().into_owned();
    let served = start_with(
        &stub.url(),
        &[
            "--regimen",
            &path,
            "--worktree",
            &tree.path(),
            "--auth-file",
            &auth_path,
        ],
        &[("XDG_STATE_HOME", &state.path())],
    );
    let url = format!("http://{}", served.listening);
    let mut mcp = Mcp::spawned(&["--url", &url, "--auth-file", &auth_path], &[]);
    let _ = mcp.request("initialize", serde_json::json!({}));
    let started = Instant::now();
    let (asked, _) = waiting_ask(&mut mcp, serde_json::json!({"text": "go", "timeout": 120}));
    assert_eq!(asked["returned"], "approval", "{asked}");
    // A client without a page can ask as well: it has the call.
    let waits = &asked["state"]["approval"];
    assert_eq!(waits["name"], "bash", "{asked}");
    assert_eq!(waits["arguments"], r#"{"command":"ls"}"#, "{asked}");
    assert!(started.elapsed() < PATIENCE, "it came only at the timeout");
    let call = asked["state"]["approval"]["id"].clone();
    let declined = mcp.call(
        "approve",
        serde_json::json!({"call": call, "scope": "decline"}),
    );
    assert_eq!(declined["status"], 204, "{declined}");
}

#[test]
fn a_drive_mcp_ask_returns_early_on_a_held_meditation() {
    // #772: a turn whose cadence meditation is held for the operator --
    // the flag its audit ignored, under the refuse gate -- returns the ask
    // as held.
    let stub = Stub::serving_with_props(
        vec![
            saying("A tracker for one team, no login. Next, I will sketch the schema."),
            saying("DECISION: a tracker\nDECISION: for one team\nDECISION: no login\nPLAN: NONE\n"),
            saying("I will sketch the schema now."),
            saying("1. KEEP\n2. KEEP\n"),
            saying("nothing to say"),
        ],
        &diet::drive::canned::build_info(),
    )
    .expect("loopback");
    let regimen = dev_loop_sampling(
        "interview_warrant = [\"scoping\"]\nmeditation_audit = \"on\"\n\
         reconcile_gate = \"refuse\"\nmeditation_every_turns = 2\n",
        "seed = 7\n",
    );
    let regimen_path = regimen.0.to_string_lossy().into_owned();
    let served = start(&stub.url(), &["--regimen", &regimen_path]);
    let mut mcp = Mcp::attached(&served.listening);
    let _ = mcp.request("initialize", serde_json::json!({}));
    let (first, _) = waiting_ask(
        &mut mcp,
        serde_json::json!({"text": "what are we building?", "scoping": true}),
    );
    assert_eq!(first["returned"], "idle", "{first}");
    let memory = mcp.call("memory", serde_json::json!({}));
    let flagged = memory["body"]["entries"][0]["id"].clone();
    let flag = mcp.call(
        "flag",
        serde_json::json!({"id": flagged, "note": "still so?"}),
    );
    assert_eq!(flag["status"], 200, "{flag}");
    let (second, _) = waiting_ask(&mut mcp, serde_json::json!({"text": "go on"}));
    assert_eq!(second["returned"], "held", "{second}");
    assert_eq!(second["state"]["meditation"]["state"], "held", "{second}");
    assert!(
        second["digest"]["meditations"]
            .as_array()
            .is_some_and(|lines| lines.iter().any(|line| line["kind"] == "meditation.held")),
        "{second}"
    );
}

#[test]
fn a_drive_mcp_ask_that_outwaits_its_timeout_returns_the_state_timed_out() {
    // #772: a fork still running at the ask's timeout returns the state,
    // `timed_out`. It runs for longer than this test does.
    let stub = Stub::serving_with_props(
        vec![
            saying("A tracker for one team, no login. Next, I will sketch the schema."),
            Act::Stall(PATIENCE * 2, said_stream("PLAN: NONE\n")),
        ],
        &diet::drive::canned::build_info(),
    )
    .expect("loopback");
    let regimen = dev_loop_sampling("interview_warrant = [\"scoping\"]\n", "seed = 7\n");
    let regimen_path = regimen.0.to_string_lossy().into_owned();
    let served = start(&stub.url(), &["--regimen", &regimen_path]);
    let mut mcp = Mcp::attached(&served.listening);
    let _ = mcp.request("initialize", serde_json::json!({}));
    let (asked, _) = waiting_ask(
        &mut mcp,
        serde_json::json!({"text": "what are we building?", "scoping": true, "timeout": 2}),
    );
    assert_eq!(asked["returned"], "timed_out", "{asked}");
    assert_eq!(asked["timed_out"], true, "{asked}");
    assert_eq!(asked["state"]["idle"], false, "{asked}");
}

/// A streamed reply of `pieces` deltas, each `piece`, then its stop.
fn saying_in_pieces(piece: &str, pieces: usize) -> Act {
    let one = serde_json::json!({"choices": [{"index": 0, "finish_reason": null,
        "delta": {"content": piece}}]});
    let done = serde_json::json!({"choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}]});
    let mut body = format!("data: {one}\n\n").repeat(pieces);
    body.push_str("data: ");
    body.push_str(&done.to_string());
    body.push_str("\n\ndata: [DONE]\n\n");
    Act::Answer(body)
}

#[test]
fn a_drive_mcp_events_reads_a_long_backlog_whole() {
    // #780: `events` after an early seq in a log of thousands of lines --
    // a turn streamed in 40,000 deltas -- returns its lines, the kinds
    // asked for among them, as it does after a late seq.
    let stub = Stub::serving_with_props(
        vec![saying_in_pieces("a few words of the answer, ", 40_000)],
        &diet::drive::canned::build_info(),
    )
    .expect("loopback");
    let served = start(&stub.url(), &["--regimen", &dev_loop()]);
    let mut mcp = Mcp::attached(&served.listening);
    let _ = mcp.request("initialize", serde_json::json!({}));
    let asked = mcp.call("ask", serde_json::json!({"text": "go"}));
    assert_eq!(asked["returned"], "idle", "{asked}");
    let last = asked["state"]["last_seq"].as_u64().expect("last_seq");
    assert!(last > 40_000, "{last}");
    let early = mcp.call("events", serde_json::json!({"after": 1}));
    assert_eq!(
        early["events"].as_array().map(Vec::len),
        Some(200),
        "{}",
        early["more"]
    );
    assert_eq!(early["events"][0]["seq"], 2, "{}", early["events"][0]);
    assert_eq!(early["more"], true);
    let settled = mcp.call(
        "events",
        serde_json::json!({"after": 1, "kinds": ["turn.settled", "response"]}),
    );
    let kinds: Vec<&str> = settled["events"]
        .as_array()
        .expect("events")
        .iter()
        .filter_map(|line| line["kind"].as_str())
        .collect();
    assert_eq!(kinds, ["response", "turn.settled"], "{settled}");
    let late = mcp.call("events", serde_json::json!({"after": last - 3}));
    assert_eq!(late["events"].as_array().map(Vec::len), Some(3), "{late}");
}

#[test]
fn a_drive_server_with_mechanical_capture_alone_keeps_working_memory() {
    // #784: `mechanical_capture = "on"` with no warrant and no self-capture
    // still opens working memory -- the lane fills it -- and the start line
    // names the lever.
    let stub =
        Stub::serving_with_props(Vec::new(), &diet::drive::canned::build_info()).expect("loopback");
    let regimen = dev_loop_sampling("mechanical_capture = \"on\"\n", "seed = 7\n");
    let regimen_path = regimen.0.to_string_lossy().into_owned();
    let log_file = file_holding("log", "");
    let logged = log_file.0.to_string_lossy().into_owned();
    let served = start(&stub.url(), &["--regimen", &regimen_path, "--log", &logged]);
    let start_line = first_logged_line(&log_file.0);
    assert_eq!(
        start_line["levers"]["mechanical_capture"], "on",
        "{start_line}"
    );
    let address = served.listening.clone();
    let memory = exchange(
        &address,
        &format!("GET /memory HTTP/1.1\r\nHost: {address}\r\n\r\n"),
        |_| false,
    );
    assert_eq!(status(&memory), 200, "{memory}");
    assert!(memory.contains(r#""entries":[]"#), "{memory}");
}

/// A streamed reply making one call, `call-p`, of the phase tool: a move to
/// `to`, for `reason`.
fn a_phase_proposal(to: &str, reason: &str) -> Act {
    let arguments = serde_json::json!({"to": to, "reason": reason}).to_string();
    let call = serde_json::json!({"choices": [{"index": 0, "finish_reason": null, "delta": {
        "tool_calls": [{"index": 0, "id": "call-p", "type": "function",
            "function": {"name": "propose_phase_transition", "arguments": arguments}}]}}]});
    let done =
        serde_json::json!({"choices": [{"index": 0, "delta": {}, "finish_reason": "tool_calls"}]});
    Act::Answer(format!("data: {call}\n\ndata: {done}\n\ndata: [DONE]\n\n"))
}

#[test]
fn a_drive_mcp_operator_rules_a_models_phase_proposal_and_the_new_phases_rules_follow() {
    // #790: over MCP alone, after a scoping turn fills working memory, the
    // model proposes leaving `plan` for `build`
    // -- which ends its turn (#788) -- and the waiting `ask` returns
    // `proposal`, with it and its evidence in the digest; `status` names the
    // phase and the pending proposal; `rule_phase` meditates and moves; and
    // the next request's system prompt carries the build phase's ground
    // rules.
    let stub = Stub::serving_with_props(
        vec![
            saying("A tracker for one team, no login. Next, I will sketch the schema."),
            saying("DECISION: a tracker\nDECISION: for one team\nDECISION: no login\nPLAN: NONE\n"),
            a_phase_proposal("build", "the plan is settled"),
            saying("Building now."),
        ],
        &diet::drive::canned::build_info(),
    )
    .expect("loopback");
    let regimen = dev_loop_sampling(
        "interview_warrant = [\"scoping\"]\nphase_library = \"starter\"\n\
         starting_phase = \"plan\"\n",
        "seed = 7\n",
    );
    let regimen_path = regimen.0.to_string_lossy().into_owned();
    let served = start(&stub.url(), &["--regimen", &regimen_path]);
    let mut mcp = Mcp::attached(&served.listening);
    let _ = mcp.request("initialize", serde_json::json!({}));

    let scoped = mcp.call(
        "ask",
        serde_json::json!({"text": "what are we building?", "scoping": true}),
    );
    assert_eq!(scoped["returned"], "idle", "{scoped}");
    let asked = mcp.call("ask", serde_json::json!({"text": "is the plan done?"}));
    assert_eq!(asked["returned"], "proposal", "{asked}");
    let proposal = &asked["digest"]["proposal"];
    assert_eq!(proposal["by"], "model", "{proposal}");
    assert_eq!(proposal["to"], "build", "{proposal}");
    assert_eq!(proposal["reason"], "the plan is settled", "{proposal}");
    assert!(proposal["phase_steps"].is_number(), "{proposal}");

    let status = mcp.call("status", serde_json::json!({}));
    assert_eq!(status["phase"]["current"], "plan", "{status}");
    assert_eq!(status["phase"]["pending"]["to"], "build", "{status}");
    assert!(
        status["phase"]["pending"]["tokens_since_meditation"].is_number(),
        "{status}"
    );

    let last = status["body"]["last_seq"].clone();
    let ruled = mcp.call("rule_phase", serde_json::json!({"choice": "meditation"}));
    assert_eq!(ruled["status"], 200, "{ruled}");
    let meditated = mcp.call(
        "wait",
        serde_json::json!({"until": "meditation", "after": last, "timeout": 30}),
    );
    assert_eq!(
        meditated["body"]["event"]["kind"], "meditation",
        "{meditated}"
    );
    let status = mcp.call("status", serde_json::json!({}));
    assert_eq!(status["phase"]["current"], "build", "{status}");
    assert!(status["phase"]["pending"].is_null(), "{status}");

    let next = mcp.call("ask", serde_json::json!({"text": "go on"}));
    assert_eq!(next["returned"], "idle", "{next}");
    let ended = mcp.call("end", serde_json::json!({}));
    assert_eq!(ended["status"], 200, "{ended}");
    drop(mcp);
    drop(served);
    let bodies = stub.received();
    let last_body = log_line_object(bodies.last().expect("a request"));
    let system = last_body["messages"][0]["content"]
        .as_str()
        .expect("a system message")
        .to_owned();
    assert!(
        system.contains("Ground rules for the build phase:"),
        "{system}"
    );
}

#[test]
fn a_drive_mcp_start_names_its_phase_and_propose_phase_reaches_serve() {
    // #790: `start` with a `phase` sends `start-phase` before any ask, and
    // `propose_phase` sends the operator's proposal -- both answered as serve
    // answers them, here refused: the canned regimen has no phase graph.
    let stub =
        Stub::serving_with_props(Vec::new(), &diet::drive::canned::build_info()).expect("loopback");
    let config = config_home(&stub.url());
    let mut mcp = Mcp::spawned(&[], &[("XDG_CONFIG_HOME", &config.0)]);
    let _ = mcp.request("initialize", serde_json::json!({}));
    let started = mcp.call(
        "start",
        serde_json::json!({"profile": "canned", "phase": "plan"}),
    );
    assert_eq!(started["started"], true, "{started}");
    assert_eq!(
        started["phase"],
        serde_json::json!({"status": 409, "body": {"refused": "no-phase-graph"}}),
        "{started}"
    );
    let proposed = mcp.call("propose_phase", serde_json::json!({"to": "build"}));
    assert_eq!(proposed["body"]["refused"], "no-phase-graph", "{proposed}");
    let ruled = mcp.request(
        "tools/call",
        serde_json::json!({"name": "rule_phase", "arguments": {"choice": "keep"}}),
    );
    assert_eq!(ruled["isError"], true, "no proposal awaits: {ruled}");
    let stopped = mcp.call("stop", serde_json::json!({}));
    assert_eq!(stopped["exited"], 0, "{stopped}");
}

#[test]
fn a_drive_mcp_move_phase_moves_alone_unless_the_regimen_forbids_it() {
    // #790: `move_phase` sends #788's `move-phase`, the operator moving with
    // no word from the model; under `operator_unilateral = false` it is
    // refused `not-unilateral`, returned as serve answered it.
    let phased = |unilateral: &str| {
        dev_loop_sampling(
            &format!(
                "interview_warrant = [\"scoping\"]\nphase_library = \"starter\"\n\
                 starting_phase = \"plan\"\n{unilateral}"
            ),
            "seed = 7\n",
        )
    };
    let stub =
        Stub::serving_with_props(Vec::new(), &diet::drive::canned::build_info()).expect("loopback");
    let regimen = phased("");
    let served = start(&stub.url(), &["--regimen", &regimen.0.to_string_lossy()]);
    let mut mcp = Mcp::attached(&served.listening);
    let _ = mcp.request("initialize", serde_json::json!({}));
    let moved = mcp.call("move_phase", serde_json::json!({"to": "build"}));
    assert_eq!(moved["status"], 200, "{moved}");
    let status = mcp.call("status", serde_json::json!({}));
    assert_eq!(status["phase"]["current"], "build", "{status}");

    let stub =
        Stub::serving_with_props(Vec::new(), &diet::drive::canned::build_info()).expect("loopback");
    let regimen = phased("operator_unilateral = false\n");
    let served = start(&stub.url(), &["--regimen", &regimen.0.to_string_lossy()]);
    let mut mcp = Mcp::attached(&served.listening);
    let _ = mcp.request("initialize", serde_json::json!({}));
    let refused = mcp.call("move_phase", serde_json::json!({"to": "build"}));
    assert_eq!(
        refused,
        serde_json::json!({"status": 409, "body": {"refused": "not-unilateral"}}),
        "{refused}"
    );
}

/// `--shown-root` is a scenario's, and only a canned substrate takes it: a
/// real model is shown where it really ran, so a path rewritten in what it
/// saw would make its record lie (path-free scenario outputs). On a canned
/// substrate the server starts with it.
#[test]
fn a_drive_server_takes_shown_roots_only_on_a_canned_substrate() {
    let stub = Stub::serving(Vec::new()).expect("loopback");
    let regimen = regimen_registered("accel24-llamacpp-qwen38-27b-iq3s");
    let path = regimen.0.to_string_lossy().into_owned();
    let (code, said) = run_briefly(
        &stub.url(),
        &[
            "--regimen",
            &path,
            "--shown-root",
            "/tmp/a-scenario-recording=/scenario/recording",
        ],
    );
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("only a canned substrate takes it"), "{said}");
    let stub =
        Stub::serving_with_props(Vec::new(), &diet::drive::canned::build_info()).expect("loopback");
    let dev_loop = format!("{}/drive/dev-loop.toml", env!("CARGO_MANIFEST_DIR"));
    let served = start(
        &stub.url(),
        &[
            "--regimen",
            &dev_loop,
            "--shown-root",
            "/tmp/a-scenario-recording=/scenario/recording",
        ],
    );
    assert_eq!(served.substrate.as_deref(), Some("canned-cache-n"));
}

/// #912: a regimen's `arm` is only a label. Two regimens differing in
/// nothing else send byte-identical request bodies, so a pair may differ in
/// it; one differing in a lever (`max_output_tokens`) does not, so the
/// comparison can tell.
#[test]
fn a_regimens_arm_reaches_no_request() {
    let whole = std::fs::read_to_string(dev_loop()).expect("the dev loop's regimen");
    assert!(
        whole.contains("\narm = \"dev-loop\"\n"),
        "the dev loop names its arm"
    );
    let renamed = whole.replace("\narm = \"dev-loop\"\n", "\narm = \"another-label\"\n");
    let as_written = one_turns_bodies_under(&[], Some(&whole));
    assert!(!as_written.is_empty(), "the turn sent a request");
    assert_eq!(one_turns_bodies_under(&[], Some(&renamed)), as_written);
    let (before, sampler) = whole
        .split_once("\n[sampler]\n")
        .expect("the dev loop declares a sampler table last");
    let capped = format!("{before}\nmax_output_tokens = 512\n[sampler]\n{sampler}");
    assert_ne!(one_turns_bodies_under(&[], Some(&capped)), as_written);
}

/// #1014: a directly started serve denies the operator's deny list,
/// `DIET_SANDBOX_SECRETS`, to the model's commands, as the scenario runner's
/// `--sandbox-secret` does: under `sandbox_reads = "all"` a file under a
/// denied path does not read; the start line counts the paths and the
/// receipt counts them as the run's own secrets; neither names one.
#[test]
fn a_served_session_is_denied_the_operators_deny_list() {
    // `sandbox_reads = "all"` is built for Seatbelt alone: on Linux serve
    // refuses it, as the Seatbelt test above says.
    if std::env::var_os("DIET_REQUIRE_SANDBOX").is_none() || !cfg!(target_os = "macos") {
        eprintln!("not run: needs DIET_REQUIRE_SANDBOX on a Mac (Seatbelt)");
        return;
    }
    let tree = Dir::new("deny-tree");
    let state = Dir::new("deny-state");
    let private = Dir::new("deny-private");
    std::fs::write(private.0.join("solution.txt"), "operator-private-text\n").expect("written");
    let top = "approval = \"ask\"\nenv_passthrough = [\"XDG_STATE_HOME\"]\n\
               sandbox_reads = \"all\"\n";
    let private_path = private.path();
    let drove = drive_t1_with(
        a_call(&format!("cat {private_path}/solution.txt")),
        (top, "isolation = \"sandbox\""),
        (&tree, &state, &file_holding("auth", "author:s3cret\n")),
        "once",
        |_| {},
        &[("DIET_SANDBOX_SECRETS", private_path.as_str())],
    );
    assert_eq!(drove.call["isolation"], "sandbox", "{}", drove.call);
    let stdout = drove.call["stdout"].as_str().unwrap_or_default();
    assert!(
        !stdout.contains("operator-private-text"),
        "a confined command read a denied file: {}",
        drove.call
    );
    assert!(
        drove.call["exit"].as_i64().is_some_and(|exit| exit != 0),
        "{}",
        drove.call
    );
    let levers = &first_logged_line(&drove.log.0)["levers"];
    assert_eq!(levers["sandbox_secrets"], "1", "{levers}");
    assert_eq!(
        drove.receipt["run_secrets"]["count"], 1,
        "{}",
        drove.receipt
    );
    assert!(
        !first_logged_line(&drove.log.0)
            .to_string()
            .contains(&private_path),
        "the start line names a denied path"
    );
}

/// #1014: the start line's `sandbox_secrets` lever says what the operator's
/// deny list was for a session that runs commands -- its count, `waived`
/// or `unset` -- and a list that does not parse refuses the start before
/// any request; a session that runs no commands is not refused for it.
#[test]
fn serve_counts_the_operators_deny_list_and_refuses_one_that_does_not_parse() {
    let tree = Dir::new("deny-count-tree");
    let regimen = commands_regimen(
        "approval = \"ask\"\n",
        "isolation = \"none\"",
        "[limits]\nmax_steps = 4\n",
    );
    let path = regimen.0.to_string_lossy().into_owned();
    let auth = file_holding("auth", "author:s3cret\n");
    let auth_path = auth.0.to_string_lossy().into_owned();
    let tree_path = tree.path();
    for (value, word) in [
        (Some("/nowhere/one:/nowhere/two"), "2"),
        (Some("none"), "waived"),
        (None, "unset"),
    ] {
        let stub = Stub::serving_with_props(Vec::new(), &diet::drive::canned::build_info())
            .expect("loopback");
        let log_file = file_holding("log", "");
        let logged = log_file.0.to_string_lossy().into_owned();
        let env: Vec<(&str, &str)> = value
            .map(|value| ("DIET_SANDBOX_SECRETS", value))
            .into_iter()
            .collect();
        let _served = start_with(
            &stub.url(),
            &[
                "--regimen",
                &path,
                "--worktree",
                &tree_path,
                "--auth-file",
                &auth_path,
                "--log",
                &logged,
            ],
            &env,
        );
        let levers = &first_logged_line(&log_file.0)["levers"];
        assert_eq!(levers["sandbox_secrets"], word, "{value:?}: {levers}");
    }
    for bad in ["relative/path", ":"] {
        let stub = Stub::serving(Vec::new()).expect("loopback");
        let (code, said) =
            run_briefly_as_with("m", &stub.url(), &[], &[("DIET_SANDBOX_SECRETS", bad)]);
        assert_eq!(code, Some(2), "{bad:?}: {said}");
        assert!(said.contains("DIET_SANDBOX_SECRETS"), "{said}");
        assert!(stub.received().is_empty(), "no request reached the server");
    }
}

/// A streamed reply making one call, `id`, of `tool` with `arguments`.
fn calling(id: &str, tool: &str, arguments: &serde_json::Value) -> Act {
    let call = serde_json::json!({"choices": [{"index": 0, "finish_reason": null, "delta": {
        "tool_calls": [{"index": 0, "id": id, "type": "function",
            "function": {"name": tool, "arguments": arguments.to_string()}}]}}]});
    let done =
        serde_json::json!({"choices": [{"index": 0, "delta": {}, "finish_reason": "tool_calls"}]});
    Act::Answer(format!("data: {call}\n\ndata: {done}\n\ndata: [DONE]\n\n"))
}

/// A person at a session of the binary's, whose model runs commands in `tree`
/// with nobody asked, and keeps working memory.
struct Sat {
    served: Served,
    auth: HeadFile,
    kept: Dir,
}

impl Sat {
    fn at(tree: &Dir, stub: &Stub) -> Self {
        let regimen = commands_regimen(
            "approval = \"none\"\nself_capture = true\nmeditation_interview = \"off\"\n",
            "isolation = \"none\"",
            "[limits]\nmax_steps = 9\n",
        );
        let (auth, kept) = (file_holding("auth", "author:s3cret\n"), Dir::new("kept"));
        let path = |file: &HeadFile| file.0.to_string_lossy().into_owned();
        let log = kept.0.join("session.log").to_string_lossy().into_owned();
        let (regimen_path, auth_path, tree_path) = (path(&regimen), path(&auth), tree.path());
        let record = format!("{log}.record.jsonl");
        let served = start_as_with(
            "a-model",
            &stub.url(),
            &[
                "--regimen",
                &regimen_path,
                "--worktree",
                &tree_path,
                "--auth-file",
                &auth_path,
                "--log",
                &log,
                "--record",
                &record,
            ],
            &[("XDG_STATE_HOME", kept.path().as_str())],
        );
        Self { served, auth, kept }
    }

    fn log(&self) -> Vec<serde_json::Value> {
        let text = std::fs::read_to_string(self.kept.0.join("session.log")).expect("the log");
        let whole = text
            .split_inclusive('\n')
            .filter(|line| line.ends_with('\n'));
        whole.map(log_line_object).collect()
    }

    /// The answer to one command: its status, and what it says.
    fn does(&self, command: &serde_json::Value) -> (u16, serde_json::Value) {
        let reply = post_authed(&self.served.listening, "/commands", &command.to_string());
        let body = reply.split("\r\n\r\n").nth(1).unwrap_or_default();
        let said = serde_json::from_str(body).unwrap_or(serde_json::Value::Null);
        (status(&reply), said)
    }

    /// A message, and all that the model does with it.
    fn asks(&self, text: &str) {
        let rests = |lines: &[serde_json::Value]| {
            let to_rest = |line: &&serde_json::Value| line["to"] == "awaiting";
            lines.iter().filter(to_rest).count()
        };
        let before = rests(&self.log());
        let (code, said) = self.does(&serde_json::json!({"kind": "ask", "text": text}));
        assert_eq!(code, 200, "{said}");
        let give_up = Instant::now() + Duration::from_secs(60);
        while rests(&self.log()) == before {
            assert!(Instant::now() < give_up, "{:#?}", self.log());
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// `GET path`, as JSON.
    fn gets(&self, path: &str) -> serde_json::Value {
        let address = &self.served.listening;
        let request = format!("GET {path} HTTP/1.1\r\nHost: {address}\r\n{AUTHOR}\r\n");
        let reply = exchange(address, &request, |_| false);
        assert_eq!(status(&reply), 200, "{reply}");
        log_line_object(reply.split("\r\n\r\n").nth(1).unwrap_or_default())
    }

    /// The session ends, and its log and its record read.
    fn ends(mut self) {
        let (code, said) = self.does(&serde_json::json!({"kind": "end"}));
        assert_eq!(code, 200, "{said}");
        self.served.child.wait().expect("it ends");
        let log = self.kept.0.join("session.log");
        let record = self.kept.0.join("session.log.record.jsonl");
        for (check, file) in [("check-log", log), ("check-record", record)] {
            let checked = Command::new(DIET).arg(check).arg(file).output();
            let checked = checked.expect("diet runs");
            let said = String::from_utf8_lossy(&checked.stdout);
            assert_eq!(checked.status.code(), Some(0), "{check}: {said}");
        }
        drop(self.auth);
    }
}

/// The files in `tree`, each with what it holds.
fn files_in(tree: &Dir) -> std::collections::BTreeMap<String, String> {
    let entries = std::fs::read_dir(&tree.0).expect("the folder").flatten();
    entries
        .map(|entry| {
            let text = std::fs::read_to_string(entry.path()).expect("a file");
            (entry.file_name().to_string_lossy().into_owned(), text)
        })
        .collect()
}

/// #1180: an undo puts back what the last turn's commands changed, made and took
/// away, and the next request is, byte for byte, the one of a session that never
/// had the turn. A file that changed since the turn stays, and is named. The turn
/// is named too, so that an undo that is sent twice does not take two.
#[test]
fn an_undo_restores_the_files_and_the_trunk_of_the_turn_before() {
    let tree = Dir::new("undo-tree");
    let run =
        |id: &str, command: &str| calling(id, "bash", &serde_json::json!({"command": command}));
    let sent = |undone: bool| {
        for (name, text) in [("a", "one\n"), ("gone", "one\n"), ("c", "one\n")] {
            std::fs::write(tree.0.join(name), text).expect("a file");
        }
        let mut acts = vec![run("call-1", "echo two >> a"), saying("Two lines.")];
        if undone {
            acts.push(run(
                "call-2",
                "echo three >> a; echo three >> c; rm gone; echo new > made",
            ));
            acts.push(saying("Three lines."));
        }
        acts.push(saying("As you say."));
        let stub = Stub::serving_with_props(acts, &diet::drive::canned::build_info());
        let stub = stub.expect("loopback");
        let sat = Sat::at(&tree, &stub);
        sat.asks("add a line");
        let before = files_in(&tree);
        if undone {
            sat.asks("and another");
            // Its files are looked at once it is over, with nobody waiting.
            let named = |lines: &[serde_json::Value]| {
                let of_it =
                    |line: &serde_json::Value| line["kind"] == "files.changed" && line["turn"] == 2;
                lines.iter().any(of_it)
            };
            let give_up = Instant::now() + Duration::from_secs(60);
            while !named(&sat.log()) {
                assert!(Instant::now() < give_up, "{:#?}", sat.log());
                std::thread::sleep(Duration::from_millis(20));
            }
            assert_eq!(
                files_in(&tree).get("made").map(String::as_str),
                Some("new\n")
            );
            std::fs::write(tree.0.join("c"), "one\nthree\nmine\n").expect("a file");
            // A command changed these two, so the person is asked first.
            let asks = serde_json::json!({"kind": "undo", "turn": 2});
            let asked = serde_json::json!({"refused": "asks-first", "by_command": ["a", "made"]});
            assert_eq!(sat.does(&asks), (409, asked));
            let undo = serde_json::json!({"kind": "undo", "turn": 2, "files": "back"});
            let (code, said) = sat.does(&undo);
            assert_eq!(code, 200, "{said}");
            assert_eq!(sat.does(&undo).0, 409, "it is not the last turn now");
            let log = sat.log();
            let seq = usize::try_from(said["undone"].as_u64().expect("its line")).expect("small");
            let line = &log[seq];
            assert_eq!(
                (&line["kind"], &line["turn"]),
                (&"turn.undone".into(), &2.into())
            );
            assert_eq!(
                line["back"],
                serde_json::json!(["a", "gone", "made"]),
                "{line}"
            );
            let left = serde_json::json!([{"path": "c", "why": "changed-since"}]);
            assert_eq!(line["left"], left, "{line}");
            // What it changed or took away is there still, as the turn had left it.
            let kept = Dir(line["kept_in"].as_str().expect("a folder").into());
            let texts = serde_json::json!({"a": "one\ntwo\nthree\n", "made": "new\n"});
            assert_eq!(serde_json::json!(files_in(&kept)), texts);
            let changed = log.iter().filter(|line| line["kind"] == "files.changed");
            let changed: Vec<_> = changed.map(|line| line["changes"].clone()).collect();
            // The person may have saved each of them while the command ran, but for the
            // one that is gone.
            let first =
                serde_json::json!([{"path": "a", "added": 1, "removed": 0, "by_command": true}]);
            let second = serde_json::json!([
                {"path": "a", "added": 1, "removed": 0, "by_command": true},
                {"path": "c", "added": 1, "removed": 0, "by_command": true},
                {"path": "gone", "added": 0, "removed": 1, "change": "gone"},
                {"path": "made", "added": 1, "removed": 0, "change": "new", "by_command": true},
            ]);
            assert_eq!(changed, [first, second]);
            // A page reads the changed lines by their digest, and nothing else that
            // the session keeps.
            let lines = (log.iter()).find_map(|line| line["lines_sha256"].as_str());
            let lines = sat.gets(&format!("/files/{}", lines.expect("the first turn's")));
            assert_eq!(
                lines,
                serde_json::json!({"a": "@@ -1 +1,2 @@\n one\n+two\n"})
            );
            let mut now = files_in(&tree);
            assert_eq!(
                now.insert("c".to_owned(), "one\n".to_owned()).as_deref(),
                Some("one\nthree\nmine\n")
            );
            assert_eq!(now, before);
        }
        sat.asks("never mind");
        sat.ends();
        let _ = std::fs::remove_file(tree.0.join("made"));
        stub.received()
    };
    let (undone, never) = (sent(true), sent(false));
    assert_eq!(undone.len(), never.len() + 2);
    assert_eq!(undone.last(), never.last());
}

/// #1180: what the model noted in a turn leaves working memory with the turn, and
/// what the person pinned stays. So a rebuild says of the conversation what the
/// conversation holds, and the request on it is the one of a session that never had
/// the turn.
#[test]
fn an_undo_leaves_working_memory_in_agreement_with_the_trunk() {
    let tree = Dir::new("undo-memory-tree");
    let note = |id: &str, text: &str| {
        let arguments = serde_json::json!({"field": "fact", "content": text});
        calling(id, "update_record", &arguments)
    };
    let contents = |sat: &Sat| -> Vec<String> {
        let entries = sat.gets("/memory")["entries"].clone();
        let entries = entries.as_array().expect("the entries").iter();
        entries
            .map(|entry| entry["content"].as_str().unwrap_or_default().to_owned())
            .collect()
    };
    let sent = |undone: bool| {
        let mut acts = vec![note("call-1", "The port is 5182."), saying("Noted.")];
        if undone {
            acts.extend([note("call-2", "The port is 5173."), saying("Noted again.")]);
        }
        acts.push(saying("On port 5182."));
        let stub = Stub::serving_with_props(acts, &diet::drive::canned::build_info());
        let stub = stub.expect("loopback");
        let sat = Sat::at(&tree, &stub);
        sat.asks("The port is 5182.");
        if undone {
            sat.asks("No: The port is 5173.");
            assert_eq!(contents(&sat).len(), 2);
        }
        let pin = serde_json::json!({"kind": "pin", "text": "We use pnpm."});
        assert_eq!(sat.does(&pin).0, 200);
        if undone {
            let (code, said) = sat.does(&serde_json::json!({"kind": "undo", "turn": 2}));
            assert_eq!(code, 200, "{said}");
        }
        assert_eq!(contents(&sat), ["The port is 5182.", "We use pnpm."]);
        let rebuild = serde_json::json!({"kind": "declare-meditation"});
        assert_eq!(sat.does(&rebuild).0, 200);
        sat.asks("start it");
        sat.ends();
        stub.received()
    };
    let (undone, never) = (sent(true), sent(false));
    assert_eq!(undone.len(), never.len() + 2);
    // The pin's id is its place in the log.
    let last = |sent: &[String]| {
        let body = sent.last().expect("a request").clone();
        let (before, after) = body
            .split_once("user-pin-")
            .expect("the pin, in the rebuild");
        let after = after.trim_start_matches(|c: char| c.is_ascii_digit());
        assert!(
            body.contains("We use pnpm.") && !body.contains("5173"),
            "{body}"
        );
        format!("{before}{after}")
    };
    assert_eq!(last(&undone), last(&never));
}
