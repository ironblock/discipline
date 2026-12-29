//! What a person enters on the setup page: what is kept of it, and what
//! `diet-drive` is started with from it. Nothing here opens a window or starts
//! a process.
//!
//! Three files, all in the app's config directory: settings.json's `serve`
//! holds everything but the secrets, each value under the name of `serve`'s flag
//! as a profile spells it; [`KEY_FILE`] holds the model server's key; and
//! [`MCP_FILE`] holds the block of the MCP servers, which may hold keys too. This
//! person alone can read the last two. Each is given to `diet-drive` by its
//! path, or on its stdin when it is not kept yet, and neither is ever sent back
//! to the page.

use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use tauri::Url;

/// The file that holds the model server's key, beside settings.json.
pub const KEY_FILE: &str = "endpoint.key";

/// The file that holds the block of the MCP servers, beside settings.json.
pub const MCP_FILE: &str = "mcp.json";

/// The path that a key or a block given on stdin is read from.
pub const STDIN: &str = "/dev/stdin";

/// `--approval`'s word, and settings.json's, for a session that asks first.
const ASK: &str = "ask";

/// What a session is started from: settings.json's `serve`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setup {
    /// The project folder, where the model's commands run (`--worktree`).
    pub folder: String,
    /// The model server's address, as it was typed.
    pub endpoint: String,
    pub model: String,
    /// In tokens. None leaves it to `serve`.
    pub context_window: Option<u64>,
    /// How much the model is asked to think. None leaves it to the server.
    pub effort: Option<String>,
    /// The session asks the person before the model does something. Off for
    /// settings that do not say.
    pub ask_first: bool,
    /// A file of the headers that a gateway in front of the server asks for
    /// (`--header-file`). The page has no field for it: a person writes it into
    /// settings.json by hand.
    pub header_file: Option<String>,
    /// The MCP servers that this one start leaves out (`--mcp-without`), since
    /// they were silent when they were tried. They are not kept: the next session
    /// starts them again.
    pub without: Vec<String>,
}

impl Setup {
    /// The setup in settings.json's `serve`; none when it lacks a part.
    pub fn read(serve: &Value) -> Option<Self> {
        let text = |key: &str| serve.get(key).and_then(Value::as_str).map(str::to_owned);
        Some(Self {
            folder: text("worktree")?,
            endpoint: text("endpoint")?,
            model: text("model")?,
            context_window: serve.get("context_window").and_then(Value::as_u64),
            effort: text("effort"),
            // A word of a person's own that says neither asks too: they meant something.
            ask_first: serve.get("approval").is_some_and(|word| word != "none"),
            header_file: text("header_file"),
            without: Vec::new(),
        })
    }

    /// settings.json's text for this setup, which takes the place of a `drive`
    /// or a `profile` that it named before.
    pub fn settings(&self) -> String {
        let mut serve = json!({
            "worktree": self.folder,
            "endpoint": self.endpoint,
            "model": self.model,
        });
        if let Some(tokens) = self.context_window {
            serve["context_window"] = json!(tokens);
        }
        if let Some(level) = &self.effort {
            serve["effort"] = json!(level);
        }
        if self.ask_first {
            serve["approval"] = json!(ASK);
        }
        if let Some(file) = &self.header_file {
            serve["header_file"] = json!(file);
        }
        format!("{:#}\n", json!({ "serve": serve }))
    }

    /// The setup that the page's fields hold, FOLDER the one the shell's own
    /// panel picked. The file of headers in KEPT stays while the server does.
    ///
    /// # Errors
    ///
    /// The first part that is missing or cannot be used, as a sentence for the
    /// person who typed it.
    pub fn entered(
        kept: Option<&Self>,
        folder: Option<String>,
        endpoint: &str,
        model: &str,
        context_window: &str,
        effort: &str,
        ask_first: bool,
    ) -> Result<Self, String> {
        let folder = folder.ok_or("Choose a project folder.")?;
        let endpoint = address(endpoint)?;
        let model = model.trim();
        if model.is_empty() {
            return Err("Choose a model, or type its name.".to_owned());
        }
        Ok(Self {
            folder,
            header_file: headers_for(kept, &endpoint).map(str::to_owned),
            endpoint,
            model: model.to_owned(),
            context_window: window(context_window)?,
            effort: Some(effort.trim().to_owned()).filter(|level| !level.is_empty()),
            ask_first,
            without: Vec::new(),
        })
    }

    /// `serve`'s arguments for this setup: the model server's key from KEY when
    /// there is one, the MCP servers from MCP when there are any, the webview's
    /// ORIGIN admitted, the credential on stdin, and the log and the record in
    /// SESSION. RESUME is the log of the session that
    /// this one goes on from, when it goes on from one. Such a session is given
    /// only what belongs to it: a setting that is meant for a new session would
    /// beat what the earlier one had. It names no regimen and no head:
    /// `diet-drive` has its own of both.
    pub fn serve_args(
        &self,
        (key, mcp): (Option<&Path>, Option<&Path>),
        origin: &str,
        session: &Path,
        resume: Option<&Path>,
    ) -> Vec<String> {
        let path = |path: &Path| path.to_string_lossy().into_owned();
        let (key, mcp) = (key.map(path), mcp.map(path));
        let window = self.context_window.map(|tokens| tokens.to_string());
        let log = path(&session.join("session.log"));
        let record = path(&session.join("session.record.jsonl"));
        let resume = resume.map(path);
        let mut args = vec!["serve", "--endpoint", &self.endpoint];
        if let Some(key) = &key {
            args.extend(["--key-file", key]);
        }
        if let Some(headers) = &self.header_file {
            args.extend(["--header-file", headers]);
        }
        if let Some(mcp) = &mcp {
            args.extend(["--mcp", mcp]);
            for name in &self.without {
                args.extend(["--mcp-without", name]);
            }
        }
        args.extend(["--model", &self.model, "--worktree", &self.folder]);
        if let Some(window) = &window {
            args.extend(["--context-window", window]);
        }
        // A session that goes on asks for the level that the earlier one had.
        if let (Some(level), None) = (&self.effort, &resume) {
            args.extend(["--effort", level]);
        }
        args.extend(["--approval", if self.ask_first { ASK } else { "none" }]);
        args.extend(["--auth-stdin", "--allow-origin", origin, "--port", "0"]);
        args.extend(["--log", &log, "--record", &record]);
        if let Some(resume) = &resume {
            args.extend(["--resume", resume]);
        }
        args.into_iter().map(str::to_owned).collect()
    }
}

/// The model server's address as `diet-drive` takes it: what was TYPED, written
/// as a reader of addresses reads it. A key is matched to a server by that
/// reading, so what is passed on can name no other server.
///
/// # Errors
///
/// A sentence, when it is no http or https URL, or when it holds a password,
/// which would be kept in settings.json and passed as an argument.
pub fn address(typed: &str) -> Result<String, String> {
    let url = Url::parse(typed.trim())
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https"))
        .ok_or(
            "The address of the model server starts with http:// or https://, for example \
             http://localhost:8000/v1.",
        )?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err(
            "The address holds a user name or a password. Take it out, and type the key in the \
             field for the API key."
                .to_owned(),
        );
    }
    Ok(url.into())
}

/// `diet-drive models`' arguments for the server at ENDPOINT, asked with the
/// files KEY and HEADERS when there are any.
pub fn models_args(endpoint: &str, key: Option<&str>, headers: Option<&str>) -> Vec<String> {
    let mut args = vec!["models", "--endpoint", endpoint];
    if let Some(key) = key {
        args.extend(["--key-file", key]);
    }
    if let Some(headers) = headers {
        args.extend(["--header-file", headers]);
    }
    args.into_iter().map(str::to_owned).collect()
}

/// What the page is told of the models: the line `diet-drive models` PRINTED,
/// or a sentence when it printed none.
pub fn models_answer(printed: &[u8]) -> Value {
    answer(printed, "models").unwrap_or_else(|| {
        not_listed("The models could not be listed. Type the name of the model.")
    })
}

/// The line that `diet-drive` PRINTED for a page: a list under the name LISTED,
/// or why there is none.
fn answer(printed: &[u8], listed: &str) -> Option<Value> {
    serde_json::from_slice(printed)
        .ok()
        .filter(|answer: &Value| match answer["ok"].as_bool() {
            Some(true) => answer[listed].is_array(),
            Some(false) => answer["error"].is_string(),
            None => false,
        })
}

/// The context window TYPED, in tokens; none when the field is empty. A person
/// may write a large number as 131072, 131,072 or 131 072.
///
/// # Errors
///
/// A sentence, when it is no such number.
pub fn window(typed: &str) -> Result<Option<u64>, String> {
    let digits: String = typed
        .chars()
        .filter(|c| !matches!(c, ',' | ' ' | '_'))
        .collect();
    match digits.parse::<u64>() {
        Ok(tokens) if tokens > 0 => Ok(Some(tokens)),
        _ if digits.is_empty() => Ok(None),
        _ => Err("The context window is a number of tokens, for example 131072.".to_owned()),
    }
}

/// `diet-drive mcp-tools`' arguments for a block that it is given on stdin, for a
/// session in the project folder FOLDER and a context window of WINDOW tokens.
pub fn servers_args(folder: Option<&str>, window: Option<u64>) -> Vec<String> {
    let window = window.map(|tokens| tokens.to_string());
    let mut args = vec!["mcp-tools", "--mcp", STDIN];
    if let Some(folder) = folder {
        args.extend(["--worktree", folder]);
    }
    if let Some(window) = &window {
        args.extend(["--context-window", window]);
    }
    args.into_iter().map(str::to_owned).collect()
}

/// TEXT as `diet-drive` reads it from an stdin that the app holds open: with a NUL
/// after it. `mcp-tools` then tries the servers of the block for as long as its stdin
/// is open, and `serve` runs the session of the credential for as long.
pub fn held_open(text: &str) -> Vec<u8> {
    [text.as_bytes(), &[0]].concat()
}

/// What the page is told of the MCP servers: the line `diet-drive mcp-tools`
/// PRINTED, or a sentence when it printed none.
pub fn servers_answer(printed: &[u8]) -> Value {
    answer(printed, "servers").unwrap_or_else(|| not_tried("The servers could not be tried."))
}

/// The answer that tries no servers, and why.
pub fn not_tried(why: &str) -> Value {
    json!({ "ok": false, "error": why })
}

/// The servers that TEXT names, each as it stands there: the block that the page of a
/// server gives, or that the settings of another tool hold, or what stands inside it.
/// It is read as `diet-drive` reads it (`named` in `diet/src/drive/mcp_servers.rs`).
/// None when TEXT is no such block, and `diet-drive` says why.
pub fn servers_in(text: &str) -> Option<Map<String, Value>> {
    // A web page may have hard spaces in it.
    let text = text.replace('\u{a0}', " ");
    let inside = format!("{{{}}}", text.trim_end().trim_end_matches(','));
    let bare = text.trim_start().starts_with('"');
    let read: Value = serde_json::from_str(if bare { &inside } else { &text }).ok()?;
    // A server may have the name `mcp` itself, where it stands under no other name.
    let a_server = |one: &Value| {
        let named = ["command", "url", "httpUrl", "serverUrl"];
        named.iter().any(|name| one.get(name).is_some())
    };
    let inner = read.get("mcp").filter(|inner| !a_server(inner));
    let under = [Some(&read), inner].into_iter().flatten();
    let mut blocks = under
        .flat_map(|one| ["mcpServers", "servers"].map(|name| one.get(name)))
        .flatten();
    if let Some(block) = blocks.next() {
        return block.as_object().cloned();
    }
    let servers = inner.unwrap_or(&read).as_object();
    let servers = servers.filter(|servers| servers.values().all(Value::is_object));
    servers.cloned()
}

/// The names of the servers in BLOCK that a session starts, which the page shows in
/// its place, since the rest of it may hold keys. One that does not read names none.
pub fn server_names(block: &str) -> Vec<String> {
    let servers = servers_in(block).into_iter().flatten();
    let on = servers.filter(|(_, server)| !is_off(server));
    on.map(|(name, _)| name).collect()
}

/// Whether the block of SERVER says that it is off, so that no session starts it.
pub fn is_off(server: &Value) -> bool {
    server["disabled"] == true || server["enabled"] == false
}

/// The block of the person's own servers in the file at PATH. None when there is no
/// such file.
///
/// # Errors
///
/// A sentence that names the file, when it cannot be read. The app never writes over
/// such a file, since the servers in it, and their keys, would be gone.
pub fn kept_block(path: &Path) -> Result<Option<String>, String> {
    let read = match std::fs::read_to_string(path) {
        Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(None),
        read => read.ok().filter(|text| servers_in(text).is_some()),
    };
    read.map(Some).ok_or_else(|| {
        format!(
            "The app cannot read the file of your own MCP servers, {}. One comma too many is \
             enough for that. Mend the file or remove it. Until then no session starts, and the \
             app does not change the file.",
            path.display()
        )
    })
}

/// The block that a session has when the person has PASTED one over the KEPT, ADDED
/// servers that the project recommends, and REMOVED servers of the kept one by their
/// names: the kept servers that are left, those that are added, and those that are
/// pasted, each in the place of one of its name before it. It has one form,
/// `{"mcpServers": …}`, and it is empty where no server is left. None when what is
/// pasted is no block, or what is kept ([`kept_block`]).
pub fn block_of(
    kept: Option<&str>,
    removed: &[String],
    added: Map<String, Value>,
    pasted: &str,
) -> Option<String> {
    let mut servers = kept.map_or_else(|| Some(Map::new()), servers_in)?;
    servers.retain(|name, _| !removed.contains(name));
    servers.extend(added);
    if !pasted.trim().is_empty() {
        servers.extend(servers_in(pasted)?);
    }
    Some(if servers.is_empty() {
        String::new()
    } else {
        format!("{:#}\n", json!({ "mcpServers": servers }))
    })
}

/// What the app writes in the place of the KEPT block when a session starts from the
/// page: [`block_of`]. None where the person neither pasted, added nor removed a
/// server, so the file stays as it is, also one that was changed by hand and does not
/// read. The start says why then.
///
/// # Errors
///
/// A sentence, when what is pasted is no block.
pub fn block_to_keep(
    kept: Option<&str>,
    removed: &[String],
    added: Map<String, Value>,
    pasted: &str,
) -> Result<Option<String>, String> {
    if removed.is_empty() && added.is_empty() && pasted.trim().is_empty() {
        return Ok(None);
    }
    let why = "The text in the field for MCP servers names no servers.";
    block_of(kept, removed, added, pasted)
        .map(Some)
        .ok_or_else(|| why.to_owned())
}

/// The answer that lists no models, and why.
pub fn not_listed(why: &str) -> Value {
    json!({ "ok": false, "error": why, "kind": "not-asked" })
}

/// The sentence in a line that `diet-drive` prints when it cannot go on:
/// `{"ok": false, "error": "…"}`.
pub fn refusal(line: &[u8]) -> Option<String> {
    let line: Value = serde_json::from_slice(line).ok()?;
    Some(line.get("error")?.as_str()?.to_owned())
}

/// Which key a server is sent.
#[derive(Debug, PartialEq, Eq)]
pub enum Key<'a> {
    None,
    /// The one in [`KEY_FILE`].
    Kept,
    /// One that the person has just typed.
    Typed(&'a str),
}

/// The key for the server at ENDPOINT. TYPED is what the page's field holds, or
/// none when the person left the kept key as it is: that one was typed for the
/// server it is kept with, and goes to no other.
pub fn key_for<'a>(kept: Option<&Setup>, endpoint: &str, typed: Option<&'a str>) -> Key<'a> {
    match typed.map(str::trim) {
        Some("") => Key::None,
        Some(key) => Key::Typed(key),
        None if on_its_server(kept, endpoint).is_some() => Key::Kept,
        None => Key::None,
    }
}

/// The file of headers that KEPT names for the server at ENDPOINT. Its values
/// are secrets as the key is, and go to no other server either.
pub fn headers_for<'a>(kept: Option<&'a Setup>, endpoint: &str) -> Option<&'a str> {
    on_its_server(kept, endpoint)?.header_file.as_deref()
}

/// KEPT, when ENDPOINT is on the server that it was kept for.
fn on_its_server<'a>(kept: Option<&'a Setup>, endpoint: &str) -> Option<&'a Setup> {
    let asked = server(endpoint)?;
    kept.filter(|kept| server(&kept.endpoint) == Some(asked))
}

/// The server that an address is on: its scheme, host and port.
pub fn server(endpoint: &str) -> Option<String> {
    let url = Url::parse(endpoint).ok()?;
    url.has_host().then(|| url.origin().ascii_serialization())
}

/// A credential for one start of `serve`, `user:password`, so that nothing but
/// this app's own window can drive the session.
pub fn credential() -> Result<String, String> {
    Ok(format!("exercise:{}", token()?))
}

/// What nobody can guess: 32 random bytes, as text.
pub fn token() -> Result<String, String> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).map_err(|why| format!("no credential could be made: {why}"))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Whether FOLDER holds PATH, each as it resolves. PATH need not exist yet.
pub fn holds(folder: &Path, path: &Path) -> bool {
    let there = path.ancestors().find_map(|at| at.canonicalize().ok());
    folder
        .canonicalize()
        .is_ok_and(|folder| there.is_some_and(|there| there.starts_with(folder)))
}

/// A new folder under SESSIONS for the session that starts now in the project
/// folder FOLDER, named by the time and by the project. No two starts share one.
pub fn session_folder(sessions: &Path, started: &str, folder: &str) -> io::Result<PathBuf> {
    let project = Path::new(folder)
        .file_name()
        .map_or_else(|| "folder".into(), |name| name.to_string_lossy());
    std::fs::create_dir_all(sessions)?;
    let mut more = String::new();
    for next in 2.. {
        let path = sessions.join(format!("{started}_{project}{more}"));
        match std::fs::create_dir(&path) {
            Err(why) if why.kind() == io::ErrorKind::AlreadyExists => more = format!("-{next}"),
            made => return made.map(|()| path),
        }
    }
    unreachable!("a number is free")
}

/// Write TEXT to PATH as [`write_private`] does, or remove the file at PATH when
/// TEXT is empty.
pub fn replace(path: &Path, text: &str) -> io::Result<()> {
    if !text.is_empty() {
        return write_private(path, text);
    }
    match std::fs::remove_file(path) {
        Err(why) if why.kind() != io::ErrorKind::NotFound => Err(why),
        _ => Ok(()),
    }
}

/// Write TEXT to PATH, whole or not at all, readable by this person alone.
pub fn write_private(path: &Path, text: &str) -> io::Result<()> {
    let beside = path.with_extension("new");
    match std::fs::remove_file(&beside) {
        Err(why) if why.kind() != io::ErrorKind::NotFound => return Err(why),
        _ => {}
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(&beside)?.write_all(text.as_bytes())?;
    std::fs::rename(&beside, path)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{
        Key, Setup, address, block_of, block_to_keep, credential, headers_for, held_open, holds,
        kept_block, key_for, models_answer, models_args, refusal, replace, server_names,
        servers_answer, servers_args, servers_in, session_folder, write_private,
    };

    fn setup() -> Setup {
        Setup {
            folder: "/projects/my app".to_owned(),
            endpoint: "http://localhost:8000/v1".to_owned(),
            model: "my-model".to_owned(),
            context_window: Some(131_072),
            effort: Some("low".to_owned()),
            ask_first: true,
            header_file: None,
            without: Vec::new(),
        }
    }

    /// A folder of this test's own, gone when it ends.
    struct Scratch(std::path::PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("exercise-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("a scratch folder");
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The contract with the engine: every flag of a start, in one place.
    #[test]
    fn serve_is_started_from_the_setup_alone() {
        let args = setup().serve_args(
            (
                Some(Path::new("/config/endpoint.key")),
                Some(Path::new("/config/mcp.json")),
            ),
            "tauri://localhost",
            Path::new("/data/sessions/one"),
            None,
        );
        assert_eq!(
            args,
            [
                "serve",
                "--endpoint",
                "http://localhost:8000/v1",
                "--key-file",
                "/config/endpoint.key",
                "--mcp",
                "/config/mcp.json",
                "--model",
                "my-model",
                "--worktree",
                "/projects/my app",
                "--context-window",
                "131072",
                "--effort",
                "low",
                "--approval",
                "ask",
                "--auth-stdin",
                "--allow-origin",
                "tauri://localhost",
                "--port",
                "0",
                "--log",
                "/data/sessions/one/session.log",
                "--record",
                "/data/sessions/one/session.record.jsonl",
            ]
        );
        let least = Setup {
            context_window: None,
            effort: None,
            ..setup()
        };
        let args = least.serve_args((None, None), "tauri://localhost", Path::new("/s"), None);
        for absent in [
            "--key-file",
            "--mcp",
            "--context-window",
            "--effort",
            "--header-file",
        ] {
            assert!(!args.iter().any(|arg| arg == absent), "{absent}");
        }
    }

    /// All that a session is given that goes on from another. What the settings hold
    /// for a new session alone is not among it: a flag would beat what the earlier
    /// session had.
    #[test]
    fn a_session_that_goes_on_is_given_only_what_belongs_to_it() {
        let earlier = Path::new("/data/sessions/one/session.log");
        let going_on = |setup: &Setup| {
            let session = Path::new("/data/sessions/two");
            let mcp = Some(Path::new("/config/mcp.json"));
            setup.serve_args((None, mcp), "tauri://localhost", session, Some(earlier))
        };
        assert_eq!(
            going_on(&setup()),
            [
                "serve",
                "--endpoint",
                "http://localhost:8000/v1",
                "--mcp",
                "/config/mcp.json",
                "--model",
                "my-model",
                "--worktree",
                "/projects/my app",
                "--context-window",
                "131072",
                "--approval",
                "ask",
                "--auth-stdin",
                "--allow-origin",
                "tauri://localhost",
                "--port",
                "0",
                "--log",
                "/data/sessions/two/session.log",
                "--record",
                "/data/sessions/two/session.record.jsonl",
                "--resume",
                "/data/sessions/one/session.log",
            ]
        );
        // One that is started without a server of the block.
        let without = Setup {
            without: vec!["notes".to_owned()],
            ..setup()
        };
        let args = going_on(&without);
        let at = args.iter().position(|arg| arg == "--mcp-without");
        assert_eq!(at.map(|at| args[at + 1].as_str()), Some("notes"));
        assert!(!without.settings().contains("notes"), "it is not kept");
        // Nobody typed a context window: none is named, so `serve` takes at least
        // the one that the conversation had.
        let untyped = Setup {
            context_window: None,
            ..setup()
        };
        let window = |arg: &String| arg == "--context-window";
        assert!(!going_on(&untyped).iter().any(window));
    }

    /// Each start says whether the session asks before the model does something, as the
    /// settings hold it now, also one that goes on from a session that had it otherwise
    /// (#1251). Settings of 0.5.0 do not know it, and such a session asks before nothing.
    /// A word that nobody knows asks.
    #[test]
    fn each_start_says_whether_the_session_asks_first() {
        let mut kept = serde_json::json!({
            "worktree": "/projects/my app",
            "endpoint": "http://localhost:8000/v1",
            "model": "my-model",
        });
        for (said, word) in [
            (None, "none"),
            (Some("none"), "none"),
            (Some("ask"), "ask"),
            (Some("always"), "ask"),
        ] {
            if let Some(said) = said {
                kept["approval"] = said.into();
            }
            let setup = Setup::read(&kept).expect("a setup");
            for earlier in [None, Some(Path::new("/data/sessions/one/session.log"))] {
                let args =
                    setup.serve_args((None, None), "tauri://localhost", Path::new("/s"), earlier);
                let at = args.iter().position(|arg| arg == "--approval");
                assert_eq!(at.map(|at| args[at + 1].as_str()), Some(word), "{args:?}");
            }
        }
    }

    /// A gateway's headers: written into settings.json by hand, given to `serve`
    /// and `models` alike, and kept by the setup page for their own server.
    #[test]
    fn a_file_of_headers_goes_with_its_server_and_to_no_other() {
        let by_hand = serde_json::json!({
            "worktree": "/projects/my app",
            "endpoint": "http://localhost:8000/v1",
            "model": "my-model",
            "header_file": "/config/headers",
        });
        let kept = Setup::read(&by_hand).expect("a setup");
        let args = kept.serve_args((None, None), "tauri://localhost", Path::new("/s"), None);
        assert!(
            args.windows(2)
                .any(|two| two == ["--header-file", "/config/headers"])
        );
        let same = "http://localhost:8000";
        assert_eq!(headers_for(Some(&kept), same), Some("/config/headers"));
        assert_eq!(
            models_args(same, None, headers_for(Some(&kept), same)),
            [
                "models",
                "--endpoint",
                same,
                "--header-file",
                "/config/headers"
            ]
        );
        let started = |endpoint| {
            let folder = Some("/projects/another".to_owned());
            let entered = Setup::entered(Some(&kept), folder, endpoint, "my-model", "", "", false);
            let written: serde_json::Value =
                serde_json::from_str(&entered.expect("a setup").settings()).expect("it reads");
            written["serve"]["header_file"].clone()
        };
        assert_eq!(started(same), "/config/headers");
        assert_eq!(started("https://HOST/v1"), serde_json::Value::Null);
    }

    #[test]
    fn the_models_are_asked_of_the_server_by_its_address_and_a_key_file() {
        assert_eq!(
            models_args("https://HOST/v1", None, None),
            ["models", "--endpoint", "https://HOST/v1"]
        );
        assert_eq!(
            models_args("https://HOST/v1", Some("/dev/stdin"), None),
            [
                "models",
                "--endpoint",
                "https://HOST/v1",
                "--key-file",
                "/dev/stdin"
            ]
        );
    }

    #[test]
    fn the_page_is_told_what_diet_drive_printed_or_a_sentence() {
        let listed =
            r#"{"ok": true, "models": [{"id": "my-model", "context": 262144, "session": 131072}]}"#;
        assert_eq!(
            models_answer(listed.as_bytes())["models"][0]["id"],
            "my-model"
        );
        let refused =
            "{\"ok\": false, \"error\": \"The key was refused.\", \"kind\": \"refused\"}\n";
        assert_eq!(models_answer(refused.as_bytes())["kind"], "refused");
        // A usage error, or a crash, prints no line.
        for nothing in ["", "usage: diet-drive", "{}", "[1]", r#"{"ok": true}"#] {
            let answer = models_answer(nothing.as_bytes());
            assert_eq!(answer["ok"], false, "{nothing:?}");
            assert!(answer["error"].is_string(), "{nothing:?}");
        }
    }

    /// The servers are tried as a session starts them, and the page is told what
    /// `diet-drive` printed: what each one offers, or where a text is no JSON.
    #[test]
    fn the_mcp_servers_are_tried_for_the_project_folder() {
        assert_eq!(
            servers_args(Some("/projects/my app"), Some(32_768)),
            [
                "mcp-tools",
                "--mcp",
                "/dev/stdin",
                "--worktree",
                "/projects/my app",
                "--context-window",
                "32768"
            ]
        );
        assert_eq!(
            servers_args(None, None),
            ["mcp-tools", "--mcp", "/dev/stdin"]
        );
        assert_eq!(held_open("{}"), b"{}\0");
        let tried = br#"{"ok": true, "servers": [{"name": "notes", "tools": []}]}"#;
        assert_eq!(servers_answer(tried)["servers"][0]["name"], "notes");
        let broken = br#"{"ok": false, "error": "The text is no JSON.", "at": 27}"#;
        assert_eq!(servers_answer(broken)["at"], 27);
        for nothing in ["", "usage: diet-drive", r#"{"ok": true, "models": []}"#] {
            let answer = servers_answer(nothing.as_bytes());
            assert_eq!(answer["ok"], false, "{nothing:?}");
            assert!(answer["error"].is_string(), "{nothing:?}");
        }
    }

    const SERVER: &str = r#"{"command": "npx", "env": {"API_KEY": "a-key"}}"#;

    /// The block of the server NAMED, as the app keeps it.
    fn kept(named: &str, server: &str) -> String {
        let server: serde_json::Value = serde_json::from_str(server).expect("a server");
        format!(
            "{:#}\n",
            serde_json::json!({ "mcpServers": { named: server } })
        )
    }

    /// The page shows the names of the kept servers, and nothing else of them. A block
    /// has one of the forms that `diet-drive` reads.
    #[test]
    fn a_block_is_named_by_its_servers_alone_in_every_form() {
        let two = format!(r#""notes": {SERVER}, "off": {{"disabled": true}}, "web": {SERVER}"#);
        for block in [
            format!(r#"{{"mcpServers": {{{two}}}}}"#),
            format!(r#"{{"inputs": [], "servers": {{{two}}}}}"#),
            format!(r#"{{"mcp": {{"inputs": [], "servers": {{{two}}}}}}}"#),
            format!(r#"{{"$schema": "https://example.com/a.json", "mcp": {{{two}}}}}"#),
            format!("{{{two}}}"),
            format!("\n  {two},\n"),
            format!("{{\n\u{a0}\u{a0}\"mcpServers\": {{{two}}}\n}}"),
        ] {
            assert_eq!(server_names(&block), ["notes", "web"], "{block}");
        }
        // A server may be called as the settings of another tool are.
        assert_eq!(server_names(&format!(r#"{{"mcp": {SERVER}}}"#)), ["mcp"]);
        for none in ["", "no JSON", "[1]", "{}", r#"{"mcpServers": {}}"#, SERVER] {
            assert!(server_names(none).is_empty(), "{none}");
        }
    }

    /// `diet-drive` reads each of these texts in its own tests, and names the same
    /// servers (`each_example_names_the_servers_that_are_on` in
    /// `diet/src/drive/mcp_servers.rs`).
    #[test]
    fn a_block_is_read_as_diet_drive_reads_it() {
        let examples = include_str!("../../../diet/tests/fixtures/mcp-blocks.json");
        let examples: Vec<serde_json::Value> =
            serde_json::from_str(examples).expect("the examples");
        for example in examples {
            let text = example["text"].as_str().expect("a text");
            let names = servers_in(text).map(|_| server_names(text));
            assert_eq!(serde_json::json!(names), example["servers"], "{text}");
        }
    }

    /// A block that is pasted adds to the one that is kept, whichever form it has, and
    /// a server of the same name takes the kept one's place. Each kept one can go by
    /// itself. What is no block changes nothing, and `diet-drive` says what it is.
    #[test]
    fn a_pasted_block_adds_to_the_kept_one() {
        let notes = kept("notes", SERVER);
        let other = r#"{"command": ["uvx", "web-mcp"], "type": "local"}"#;
        let web = format!(r#""web": {other}"#);
        let none = serde_json::Map::new;
        let both = block_of(Some(&notes), &[], none(), &web).expect("a block");
        assert_eq!(server_names(&both), ["notes", "web"]);
        // Each stands there as it was given.
        let gone = |name: &str| block_of(Some(&both), &[name.to_owned()], none(), "");
        assert_eq!(gone("web"), Some(notes.clone()));
        assert_eq!(gone("notes"), Some(kept("web", other)));
        let again = format!(r#"{{"mcp": {{"servers": {{"notes": {other}}}}}}}"#);
        let replaced = Some(kept("notes", other));
        assert_eq!(block_of(Some(&notes), &[], none(), &again), replaced);
        // One that goes and is pasted again is there.
        assert_eq!(
            block_of(Some(&notes), &["notes".to_owned()], none(), &again),
            replaced
        );
        assert_eq!(block_of(None, &[], none(), &again), replaced);
        assert_eq!(
            block_of(Some(&notes), &[], none(), " \n"),
            Some(notes.clone())
        );
        let left = block_of(Some(&notes), &["notes".to_owned()], none(), "");
        assert_eq!(left.as_deref(), Some(""), "no server is left");
        for no_block in ["no JSON", "[1]", SERVER, r#"{"mcpServers": []}"#] {
            assert_eq!(
                block_of(Some(&notes), &[], none(), no_block),
                None,
                "{no_block}"
            );
        }
    }

    /// A file of the person's own servers that cannot be read is named, and is not taken
    /// for one that is not there.
    #[test]
    fn a_kept_block_that_cannot_be_read_is_named_and_not_taken_for_none() {
        let scratch = Scratch::new("kept-block");
        let path = scratch.0.join("mcp.json");
        assert_eq!(kept_block(&path), Ok(None));
        let notes = kept("notes", SERVER);
        std::fs::write(&path, &notes).expect("written");
        assert_eq!(kept_block(&path), Ok(Some(notes.clone())));
        let comma = notes.replace("}\n}", "},\n}");
        for broken in [comma.as_bytes(), b"", b"[1]", b"\xff\xfe{}"] {
            std::fs::write(&path, broken).expect("written");
            let why = kept_block(&path).expect_err("a sentence");
            assert!(why.contains(&path.display().to_string()), "{why}");
            assert!(!why.contains("a-key"), "{why}");
        }
    }

    /// The file of the kept block is written where the person changed something, and one
    /// that was broken by hand is not emptied by a start that has nothing to do with it.
    #[test]
    fn the_kept_block_is_written_only_where_the_page_changed_it() {
        let notes = kept("notes", SERVER);
        let none = serde_json::Map::new;
        let broken = "{\"mcpServers\": {,}}";
        for kept in [None, Some(notes.as_str()), Some(broken)] {
            assert_eq!(
                block_to_keep(kept, &[], none(), " \n"),
                Ok(None),
                "{kept:?}"
            );
        }
        assert_eq!(
            block_to_keep(None, &[], none(), &notes),
            Ok(Some(notes.clone()))
        );
        let gone = ["notes".to_owned()];
        let left = block_to_keep(Some(&notes), &gone, none(), "");
        assert_eq!(left, Ok(Some(String::new())), "the file goes");
        // What is broken is never written over, whatever is pasted or removed.
        assert!(block_to_keep(Some(broken), &[], none(), &notes).is_err());
        assert!(block_to_keep(Some(broken), &gone, none(), "").is_err());
        assert!(block_to_keep(Some(&notes), &[], none(), "no JSON").is_err());
    }

    #[test]
    fn a_refused_start_is_the_sentence_that_serve_gave() {
        assert_eq!(
            refusal(br#"{"error":"the model server did not answer","ok":false}"#).as_deref(),
            Some("the model server did not answer")
        );
        assert_eq!(refusal(br#"{"listening":"127.0.0.1:7801"}"#), None);
        assert_eq!(refusal(b"no JSON"), None);
    }

    #[test]
    fn what_was_entered_is_read_back_from_settings_json() {
        for kept in [
            setup(),
            Setup {
                context_window: None,
                effort: None,
                ask_first: false,
                ..setup()
            },
        ] {
            let written: serde_json::Value =
                serde_json::from_str(&kept.settings()).expect("settings.json reads");
            assert_eq!(Setup::read(&written["serve"]), Some(kept));
        }
        assert_eq!(
            Setup::read(&serde_json::json!({ "endpoint": "http://localhost:8000/v1" })),
            None
        );
    }

    #[test]
    fn a_missing_or_unusable_part_is_named_in_a_sentence() {
        let folder = || Some("/projects/my app".to_owned());
        let entered = Setup::entered(
            None,
            folder(),
            " http://localhost:8000/v1 ",
            " my-model ",
            "131,072",
            " low ",
            true,
        );
        assert_eq!(entered, Ok(setup()));
        let server = "http://localhost:8000/v1";
        for (folder, endpoint, model, window, part) in [
            (None, server, "my-model", "", "project folder"),
            (folder(), "", "my-model", "", "http://"),
            (folder(), server, " ", "", "model"),
            (folder(), server, "my-model", "128k", "context window"),
            (folder(), server, "my-model", "0", "context window"),
        ] {
            let why =
                Setup::entered(None, folder, endpoint, model, window, "", false).expect_err(part);
            assert!(why.contains(part), "{why}");
        }
    }

    #[test]
    fn an_address_is_an_http_url_that_holds_no_password() {
        assert_eq!(
            address(" https://HOST/v1\n").as_deref(),
            Ok("https://host/v1")
        );
        // What is passed on is what a key is matched by, however it was typed.
        for typed in [
            "http://localhost:28910?x.localhost:28911/v1",
            "http://localhost:28910#x.localhost:28911/v1",
            "http://localhost:28910\\x.localhost:28911/v1",
        ] {
            let read = address(typed).expect(typed);
            assert!(read.starts_with("http://localhost:28910/"), "{read}");
            assert_eq!(super::server(&read), super::server(typed), "{typed}");
        }
        for refused in ["localhost:8000", "HOST", "file:///etc/hosts", ""] {
            assert!(address(refused).is_err(), "{refused}");
        }
        let why = address("https://me:secret@HOST/v1").expect_err("a password");
        assert!(!why.contains("secret"), "{why}");
    }

    /// A key goes to the server that it was typed for, and to no other.
    #[test]
    fn the_kept_key_goes_to_its_own_server_alone() {
        let kept = setup();
        let kept = Some(&kept);
        assert_eq!(key_for(kept, "http://localhost:8000", None), Key::Kept);
        for other in [
            "http://localhost:8001/v1",
            "https://localhost:8000/v1",
            "https://HOST/v1",
            "nothing",
        ] {
            assert_eq!(key_for(kept, other, None), Key::None, "{other}");
        }
        assert_eq!(key_for(None, "http://localhost:8000", None), Key::None);
        assert_eq!(
            key_for(kept, "https://HOST/v1", Some(" typed ")),
            Key::Typed("typed")
        );
        assert_eq!(key_for(kept, "http://localhost:8000", Some("")), Key::None);
    }

    #[test]
    fn each_start_has_a_credential_of_its_own() {
        let (one, two) = (credential().expect("one"), credential().expect("two"));
        assert_ne!(one, two);
        let password = one.strip_prefix("exercise:").expect("user:password");
        assert_eq!(password.len(), 64);
    }

    #[test]
    fn no_two_starts_share_a_folder() {
        let scratch = Scratch::new("sessions");
        let sessions = scratch.0.join("sessions");
        let start = |folder| {
            let made = session_folder(&sessions, "2026-01-02_03-04-05", folder).expect("a folder");
            made.file_name()
                .expect("a name")
                .to_string_lossy()
                .into_owned()
        };
        assert_eq!(start("/projects/my-app"), "2026-01-02_03-04-05_my-app");
        assert_eq!(start("/projects/my-app"), "2026-01-02_03-04-05_my-app-2");
        assert_eq!(start("/projects/my-app/"), "2026-01-02_03-04-05_my-app-3");
        assert_eq!(start("/"), "2026-01-02_03-04-05_folder");
    }

    /// A home folder picked as the project holds the app's own files too.
    #[test]
    fn a_project_folder_that_holds_the_sessions_is_known() {
        let scratch = Scratch::new("holds");
        let sessions = scratch.0.join("app").join("sessions");
        let project = scratch.0.join("projects");
        std::fs::create_dir_all(&project).expect("a project");
        assert!(holds(&scratch.0, &sessions));
        assert!(!holds(&project, &sessions));
        std::fs::create_dir_all(&sessions).expect("sessions");
        assert!(holds(&scratch.0, &sessions));
        assert!(!holds(&project, &sessions));
    }

    #[cfg(unix)]
    #[test]
    fn the_key_file_is_readable_by_this_person_alone() {
        use std::os::unix::fs::PermissionsExt as _;
        let scratch = Scratch::new("key");
        let path = scratch.0.join("endpoint.key");
        std::fs::write(&path, "an older one").expect("written");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).expect("opened up");
        write_private(&path, "the key").expect("written");
        assert_eq!(
            std::fs::read_to_string(&path).ok().as_deref(),
            Some("the key")
        );
        let mode = std::fs::metadata(&path)
            .expect("there")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        assert_eq!(std::fs::read_dir(&scratch.0).expect("listed").count(), 1);
        // An empty one takes it away, whether it was there or not.
        for _ in 0..2 {
            replace(&path, "").expect("gone");
            assert!(!path.exists());
        }
        replace(&path, "another").expect("written");
        assert_eq!(
            std::fs::read_to_string(&path).ok().as_deref(),
            Some("another")
        );
    }
}
