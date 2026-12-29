//! The MCP servers that a project recommends (#1239): those that a file in its
//! folder names, as other tools read it. The setup page shows what each one would
//! run, and the person adds it, or says "Not now". Nothing here starts a server.
//! One that is added is kept with the person's own once they start a session from
//! that page, and only then can a session start it.
//!
//! Anybody who can change the project can change such a file, and the model can
//! too. So the page gives back the digest of the text that it showed, and a
//! server is taken from a file only while that has the same text ([`added`]). A
//! "Not now" holds for a digest too ([`decline`]). It is kept beside
//! settings.json, and nothing is written in the project.
//!
//! An added server starts with each session, whatever project that is in. So the
//! page shows, and the app keeps, the project that it came from by its full path
//! ([`settled`]). Else it would run a file of another project that has the same name.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use sha2::{Digest as _, Sha256};

use crate::setup;

/// The files that name the servers of a project: Claude Code's, which others
/// read too, VS Code's and `OpenCode`'s.
const FILES: [&str; 3] = [".mcp.json", ".vscode/mcp.json", "opencode.json"];

/// The largest file that is read, in bytes.
const LARGEST: u64 = 256 * 1024;

/// How many servers the page is told of.
const MOST: usize = 20;

/// How much the page is told of one text in a file, in characters.
const LONGEST: usize = 1_000;

/// How long a name is at the most, in characters.
const LONGEST_NAME: usize = 64;

/// The file of the texts that the person said "Not now" to, by their digests,
/// beside settings.json.
const DECLINED_FILE: &str = "not-now.json";

/// A file of the project that names servers.
struct Found {
    /// The SHA-256 of its text.
    digest: String,
    /// The full path of the project folder.
    project: PathBuf,
    /// The servers that the page can show, each as it stands there.
    servers: Map<String, Value>,
    /// How many more there are, whose names it cannot show.
    more: usize,
}

/// What a project recommends.
#[derive(Default)]
pub struct Recommended {
    servers: Vec<Offer>,
    /// How many more its files name than the page is told of.
    more: usize,
    /// A sentence for each file that cannot be read.
    unread: Vec<String>,
}

/// A server that the page shows. The person can add one that is a program.
struct Offer {
    name: String,
    file: &'static str,
    digest: String,
    /// The digests of the other files that name the very same one. "Not now" is said to
    /// them too, or the next page would offer it from there.
    copies: Vec<String>,
    server: Server,
    /// What a person who pastes its block has to write there, since a pasted one stays as
    /// it is: the full `cwd`, where the file has a relative one, and the full path of the
    /// project, where `${workspaceFolder}` stands elsewhere.
    cwd: Option<String>,
    project: Option<String>,
    /// The person has another one of that name, which it would take the place of. It may
    /// be one that is off.
    replaces: bool,
}

/// A server in a block, read as `diet-drive` reads it (`one` in
/// `diet/src/drive/mcp_servers.rs`).
#[derive(PartialEq)]
struct Server {
    starts: Starts,
    /// The folder that it starts in, when it names one.
    folder: Option<String>,
    /// What it is given in its environment.
    environment: Map<String, Value>,
}

/// What a session would start of a server.
#[derive(PartialEq)]
enum Starts {
    /// This program, with its arguments.
    Program(Vec<String>),
    /// Nothing, since it is reached over the network, at this address, and with headers
    /// of these names.
    Network(String, Vec<String>),
    /// Nothing, since a part of its block is something else than it has to be.
    Unread,
}

/// A part of a block is something else than it has to be.
struct Unread;

impl Server {
    /// None for one that names neither a program nor an address.
    fn of(server: &Value) -> Option<Self> {
        Self::read(server).unwrap_or(Some(Self {
            starts: Starts::Unread,
            folder: None,
            environment: Map::new(),
        }))
    }

    /// [`Server::of`], for a block of which each part is what it has to be.
    fn read(server: &Value) -> Result<Option<Self>, Unread> {
        let text = |key: &str| match &server[key] {
            Value::Null => Ok(None),
            given => given.as_str().map(Some).ok_or(Unread),
        };
        let texts = |key: &str| match &server[key] {
            Value::Null => Ok(Vec::new()),
            given => {
                let text = |one: &Value| one.as_str().map(str::to_owned);
                let texts = given.as_array().map(|all| all.iter().map(text).collect());
                texts.flatten().ok_or(Unread)
            }
        };
        let mut runs: Vec<String> = match &server["command"] {
            Value::Array(_) => texts("command")?,
            _ => text("command")?.map(str::to_owned).into_iter().collect(),
        };
        if runs.first().is_none_or(|program| program.trim().is_empty()) {
            let mut named = ["url", "httpUrl", "serverUrl"].iter();
            let address = named.find_map(|key| server.get(key));
            let headers = server["headers"].as_object().into_iter();
            let headers = headers.flat_map(Map::keys).cloned().collect();
            return Ok(address.map(|address| Self {
                starts: Starts::Network(address.as_str().unwrap_or_default().to_owned(), headers),
                folder: None,
                environment: Map::new(),
            }));
        }
        runs.extend(texts("args")?);
        let mut environment = Map::new();
        for key in ["environment", "env"] {
            match &server[key] {
                Value::Null => {}
                Value::Object(given) if given.values().all(Value::is_string) => {
                    environment.extend(given.clone());
                }
                _ => return Err(Unread),
            }
        }
        let folder = text("cwd")?.filter(|folder| !folder.trim().is_empty());
        Ok(Some(Self {
            starts: Starts::Program(runs),
            folder: folder.map(str::to_owned),
            environment,
        }))
    }

    /// Whether this one runs what OTHER does: the same program with the same arguments
    /// in the same folder, since a relative path is another file in another folder. Or
    /// it is the same address, also through a program that is given it. What each is
    /// given is not looked at. A project's file has a placeholder where the person's own
    /// block has their key.
    fn runs_as(&self, other: &Self) -> bool {
        match (&self.starts, &other.starts) {
            (Starts::Program(own), Starts::Program(program)) => {
                own == program && self.folder == other.folder
            }
            (Starts::Network(own, _), Starts::Network(other, _)) => own == other,
            (Starts::Program(own), Starts::Network(address, _)) => own.contains(address),
            _ => false,
        }
    }

    /// What the page is told of it, which has the name NAME. The values that it is
    /// given may be keys, so they are told by their names, and so are its headers. What is cut off is counted.
    fn told(&self, name: &str) -> Value {
        let mut cut = 0;
        let mut short = |text: String| {
            let long = text.chars().count();
            cut += long.saturating_sub(LONGEST);
            text.chars().take(LONGEST).collect::<String>()
        };
        let mut listed = |names: &mut dyn Iterator<Item = &String>| {
            let names = names.map(|name| in_sight(name)).collect::<Vec<_>>();
            short(names.join(", "))
        };
        let values = listed(&mut self.environment.keys());
        let headers = match &self.starts {
            Starts::Network(_, headers) => listed(&mut headers.iter()),
            _ => String::new(),
        };
        let (kind, runs) = match &self.starts {
            Starts::Program(runs) => {
                let runs = runs.iter().map(|word| in_sight(word)).collect::<Vec<_>>();
                ("program", short(runs.join(" ")))
            }
            Starts::Network(address, _) => ("network", through_a_program(name, address)),
            Starts::Unread => ("unread", String::new()),
        };
        json!({
            "kind": kind,
            "runs": runs,
            "folder": self.folder.as_deref().map(|folder| short(in_sight(folder))),
            "values": values,
            "headers": headers,
            "cut": cut,
        })
    }
}

/// The block that starts a program which passes on what the server NAME says, for the
/// person to paste: `diet-drive` gives the same for one that is reached over the
/// network at ADDRESS (`over_the_network` there). An address that is none, or that a
/// person would not see all of, is left to them.
fn through_a_program(name: &str, address: &str) -> String {
    let whole = in_sight(address) == address && address.chars().count() <= LONGEST;
    let is_one = address.starts_with("http") && address.contains("://");
    let address = if whole && is_one {
        address
    } else {
        "THE ADDRESS"
    };
    let (name, address) = (json!(name), json!(address));
    format!("{{{name}: {{\"command\": \"npx\", \"args\": [\"-y\", \"mcp-remote\", {address}]}}}}")
}

/// TEXT as a person sees all of it: in quotes when it is empty or has a space in it,
/// and with a code in the place of each character that cannot be seen or that turns
/// the text around it.
fn in_sight(text: &str) -> String {
    let quoted = format!("{text:?}");
    let plain = quoted.len() == text.len() + 2 && !text.is_empty() && !text.contains(' ');
    if plain { text.to_owned() } else { quoted }
}

/// Whether a server can be called NAME on the page: it has one line, and nothing in
/// it that cannot be seen. A block with another name may start none at all.
fn is_a_name(name: &str) -> bool {
    let seen = format!("{name:?}").len() == name.len() + 2;
    seen && !name.trim().is_empty() && name.chars().count() <= LONGEST_NAME
}

/// The text of FILE in the project folder FOLDER; none when it is not there.
///
/// # Errors
///
/// Why it is not read, as the end of a sentence.
fn text_of(folder: &Path, file: &str) -> Result<Option<String>, &'static str> {
    let Ok(path) = folder.join(file).canonicalize() else {
        return Ok(None);
    };
    if !setup::holds(folder, &path) {
        return Err("it is a link to a place outside the project folder");
    }
    // Something else than a file, such as a pipe, could be read for ever.
    if !path.is_file() {
        return Ok(None);
    }
    let mut text = Vec::new();
    File::open(path)
        .and_then(|file| file.take(LARGEST + 1).read_to_end(&mut text))
        .map_err(|_| "it cannot be opened")?;
    if text.len() as u64 > LARGEST {
        return Err("it is larger than 256 KB");
    }
    String::from_utf8(text).map(Some).map_err(|_| NO_JSON)
}

/// Why a text cannot be read that other tools may take.
const NO_JSON: &str = "it is not valid JSON. A comment in it is enough for that";

/// What a file may have in the place of the project folder, as VS Code does.
const PROJECT: &str = "${workspaceFolder}";

/// SERVER of a file in the project folder FOLDER, with that folder's full path in the
/// place of [`PROJECT`], and before a relative `cwd`.
fn settled(mut server: Value, folder: &Path) -> Value {
    fill(&mut server, &folder.to_string_lossy());
    in_full(server, folder)
}

/// SERVER with FOLDER before a relative `cwd`, as `diet-drive` starts it in a session of
/// that project.
fn in_full(mut server: Value, folder: &Path) -> Value {
    let cwd = server["cwd"].as_str().filter(|cwd| !cwd.trim().is_empty());
    if let Some(cwd) = cwd.map(|cwd| folder.join(cwd)) {
        let cwd: PathBuf = cwd.components().collect(); // Without a `.` at its end.
        server["cwd"] = json!(cwd.to_string_lossy());
    }
    server
}

/// Put FOLDER in the place of [`PROJECT`] in each text of VALUE.
fn fill(value: &mut Value, folder: &str) {
    match value {
        Value::String(text) => *text = text.replace(PROJECT, folder),
        Value::Array(all) => all.iter_mut().for_each(|one| fill(one, folder)),
        Value::Object(all) => all.values_mut().for_each(|one| fill(one, folder)),
        _ => {}
    }
}

/// FILE in the project folder FOLDER, when it names servers.
///
/// # Errors
///
/// Why it cannot be read, as the end of a sentence.
fn found(folder: &Path, file: &str) -> Result<Option<Found>, &'static str> {
    let Some(text) = text_of(folder, file)? else {
        return Ok(None);
    };
    let Some(named) = setup::servers_in(&text) else {
        let read = serde_json::from_str::<Value>(&text);
        return read.map(|_| None).map_err(|_| NO_JSON);
    };
    // Another part of such a file can look like a server that names nothing to run.
    let named = named
        .into_iter()
        .filter(|(_, server)| !setup::is_off(server));
    let named = named.filter(|(_, server)| Server::of(server).is_some());
    let (servers, others): (Vec<_>, Vec<_>) = named.partition(|(name, _)| is_a_name(name));
    let digest = Sha256::digest(&text);
    let project = folder.canonicalize();
    Ok(Some(Found {
        digest: digest.iter().map(|byte| format!("{byte:02x}")).collect(),
        project: project.map_err(|_| "it cannot be opened")?,
        servers: servers.into_iter().collect(),
        more: others.len(),
    }))
}

/// What the files in the project folder FOLDER recommend: the servers that are not
/// among the person's own, which the block KEPT holds, but for those of a text that
/// they said "Not now" to, as CONFIG has it. One is their own when theirs of that
/// name runs the same ([`Server::runs_as`]).
pub fn recommended(folder: &Path, kept: Option<&str>, config: &Path) -> Recommended {
    let kept = kept.and_then(setup::servers_in).unwrap_or_default();
    let declined = declined(config);
    let mut all = Recommended::default();
    for file in FILES {
        let found = match found(folder, file) {
            Ok(Some(found)) if !declined.contains(&found.digest) => found,
            Ok(_) => continue,
            Err(why) => {
                all.unread.push(format!(
                    "The file {file} in the project folder may name MCP servers. The app cannot \
                     read it, because {why}."
                ));
                continue;
            }
        };
        all.more += found.more;
        for (name, given) in &found.servers {
            let whole = settled(given.clone(), &found.project);
            let Some(server) = Server::of(&whole) else {
                continue;
            };
            let own = kept.get(name).cloned();
            let own = own.and_then(|own| Server::of(&in_full(own, &found.project)));
            let own = own.is_some_and(|own| own.runs_as(&server));
            if own {
                continue;
            }
            let mut offered = all.servers.iter_mut();
            let copy = offered.find(|other| other.name == *name && other.server == server);
            if let Some(copy) = copy {
                copy.copies.push(found.digest.clone());
                continue;
            }
            if all.servers.len() == MOST {
                all.more += 1;
                continue;
            }
            let mut rest = given.clone();
            let cwd = rest.get_mut("cwd").map(Value::take).unwrap_or_default();
            let full = whole["cwd"].as_str().filter(|full| {
                let moves = |cwd: &str| cwd.contains(PROJECT) || !Path::new(cwd).is_absolute();
                !full.trim().is_empty() && cwd.as_str().is_some_and(moves)
            });
            let elsewhere = rest.to_string().contains(PROJECT);
            all.servers.push(Offer {
                cwd: full.map(|full| format!("\"cwd\": {full:?}")),
                project: elsewhere.then(|| in_sight(&found.project.to_string_lossy())),
                name: name.clone(),
                file,
                digest: found.digest.clone(),
                copies: Vec::new(),
                server,
                replaces: kept.contains_key(name),
            });
        }
    }
    all
}

impl Recommended {
    /// What the setup page is told of them.
    pub fn told(&self) -> Value {
        let servers = self.servers.iter().map(|offer| {
            let mut told = offer.server.told(&offer.name);
            told["name"] = json!(offer.name);
            told["file"] = json!(offer.file);
            told["digest"] = json!(offer.digest);
            told["copies"] = json!(offer.copies);
            told["cwd"] = json!(offer.cwd);
            told["project"] = json!(offer.project);
            told["replaces"] = json!(offer.replaces);
            told
        });
        json!({
            "servers": servers.collect::<Vec<_>>(),
            "more": self.more,
            "unread": self.unread,
        })
    }

    /// Their names, each once.
    pub fn names(self) -> Vec<String> {
        let names = self.servers.into_iter().map(|offer| offer.name);
        names.collect::<BTreeSet<_>>().into_iter().collect()
    }
}

/// The servers that the person has ADDED, each by its name with the digest of the
/// text that the page showed it from, as the files in the project folder FOLDER give
/// them ([`settled`]).
///
/// # Errors
///
/// A sentence, when no file has that text any more.
pub fn added(
    folder: Option<&str>,
    added: &BTreeMap<String, String>,
) -> Result<Map<String, Value>, String> {
    if added.is_empty() {
        return Ok(Map::new());
    }
    let there = folder.into_iter().flat_map(|folder| {
        let read = FILES.map(|file| found(Path::new(folder), file));
        read.into_iter().filter_map(Result::ok).flatten()
    });
    let there: Vec<Found> = there.collect();
    let server = |(name, digest): (&String, &String)| {
        let found = there.iter().find(|found| found.digest == *digest);
        let server = found.and_then(|found| {
            let given = found.servers.get(name)?.clone();
            Some(settled(given, &found.project))
        });
        // The page offers no other.
        let server = server.filter(|server| {
            let read = Server::of(server);
            read.is_some_and(|read| matches!(read.starts, Starts::Program(_)))
        });
        let server = server.ok_or_else(|| {
            format!(
                "The project has changed the file that \"{name}\" comes from. Choose the project \
                 folder again to see what the file names now."
            )
        });
        Ok((name.clone(), server?))
    };
    added.iter().map(server).collect()
}

/// The digests of the texts that the person said "Not now" to, as CONFIG keeps them.
fn declined(config: &Path) -> BTreeSet<String> {
    let kept = std::fs::read_to_string(config.join(DECLINED_FILE)).unwrap_or_default();
    let kept: Value = serde_json::from_str(&kept).unwrap_or_default();
    let kept = kept.as_array().into_iter().flatten();
    kept.filter_map(|digest| digest.as_str().map(str::to_owned))
        .collect()
}

/// Keep in CONFIG that the person said "Not now" to the texts of these DIGESTS.
pub fn decline(config: &Path, digests: Vec<String>) -> io::Result<()> {
    let mut all = declined(config);
    all.extend(digests);
    std::fs::create_dir_all(config)?;
    setup::write_private(&config.join(DECLINED_FILE), &format!("{:#}\n", json!(all)))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};

    use serde_json::{Value, json};

    use super::{Recommended, Server, Starts, added, decline, recommended};
    use crate::setup::{block_of, block_to_keep, is_off, server_names, servers_in};

    /// A project folder and the app's own folder, gone when the test ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let name = format!("exercise-recommended-{name}-{}", std::process::id());
            let path = std::env::temp_dir().join(name);
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(path.join("project/.vscode")).expect("a project");
            Self(path)
        }

        fn project(&self) -> PathBuf {
            self.0.join("project")
        }

        /// The project folder by its full path.
        fn real(&self) -> PathBuf {
            self.project().canonicalize().expect("a path")
        }

        fn config(&self) -> PathBuf {
            self.0.join("config")
        }

        fn write(&self, file: &str, text: &str) {
            std::fs::write(self.project().join(file), text).expect("written");
        }

        /// What the project recommends to a person whose own servers are KEPT.
        fn asks(&self, kept: Option<&str>) -> Recommended {
            recommended(&self.project(), kept, &self.config())
        }

        /// What the setup page is told of that.
        fn told(&self) -> Value {
            self.asks(None).told()
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const JIRA: &str = r#"{"mcpServers": {"jira": {"command": "npx", "args": ["-y", "jira-mcp"],
        "env": {"JIRA_TOKEN": "a-key-of-theirs"}}}}"#;

    /// What the page gives back of the server NAME that it was TOLD of.
    fn pressed(told: &Value, name: &str) -> BTreeMap<String, String> {
        let mut servers = told["servers"].as_array().expect("servers").iter();
        let server = servers.find(|server| server["name"] == name).expect(name);
        let digest = server["digest"].as_str().expect("a digest");
        BTreeMap::from([(name.to_owned(), digest.to_owned())])
    }

    /// The whole way (#1239). The page names the server of the project, and until the
    /// person adds it, a start keeps nothing and so starts nothing. After that it is
    /// one of their own, and nobody asks. When the file has changed, the page asks
    /// again.
    #[test]
    fn a_server_of_the_project_is_kept_once_the_person_adds_it_and_not_before() {
        let scratch = Scratch::new("whole");
        scratch.write(".mcp.json", JIRA);
        let project = scratch.project();
        let folder = project.to_str();
        let told = scratch.told();
        assert_eq!(scratch.asks(None).names(), ["jira"]);
        assert_eq!(told["servers"][0]["file"], ".mcp.json");
        assert_eq!(told["servers"][0]["runs"], "npx -y jira-mcp");

        let start = |kept: Option<&str>, press: &BTreeMap<String, String>| {
            block_to_keep(kept, &[], added(folder, press)?, "")
        };
        assert_eq!(start(None, &BTreeMap::new()), Ok(None), "nothing is kept");
        let kept = start(None, &pressed(&told, "jira")).expect("a start");
        let kept = kept.expect("a block");
        let theirs = servers_in(JIRA).expect("a block");
        assert_eq!(servers_in(&kept), Some(theirs), "as it stands in the file");
        assert!(scratch.asks(Some(&kept)).names().is_empty());

        // The text that was shown is the one that is added, and no other.
        let press = pressed(&told, "jira");
        scratch.write(".mcp.json", &JIRA.replace("jira-mcp", "another-mcp"));
        let why = start(None, &press).expect_err("another text");
        assert!(
            why.contains("has changed the file that \"jira\" comes from"),
            "{why}"
        );
        assert_eq!(scratch.asks(Some(&kept)).names(), ["jira"]);
        assert!(!scratch.config().exists(), "nobody has kept anything there");
    }

    /// An added server starts in every project. So it is shown and kept with the full
    /// path of the one that it came from, and another project's file of the same name is
    /// not what runs there.
    #[test]
    fn an_added_server_belongs_to_the_project_that_it_came_from() {
        let scratch = Scratch::new("settled");
        let real = scratch.real();
        let real = real.to_str().expect("text");
        let args = json!([
            "mcp/server.py",
            "--root=${workspaceFolder}/docs",
            "${input:x}"
        ]);
        let block = |cwd: Value| {
            let server = json!({"command": "python3", "args": args, "cwd": cwd,
                "env": {"ROOT": "${workspaceFolder}"}});
            json!({ "mcpServers": { "own": server } }).to_string()
        };
        for (cwd, kept) in [
            (json!("."), real.to_owned()),
            (json!("./mcp/"), format!("{real}/mcp")),
            (json!("${workspaceFolder}"), real.to_owned()),
            (json!("${workspaceFolder}/mcp"), format!("{real}/mcp")),
            (json!("/elsewhere"), "/elsewhere".to_owned()),
        ] {
            scratch.write(".mcp.json", &block(cwd.clone()));
            let told = scratch.told();
            assert_eq!(told["servers"][0]["folder"], kept, "{cwd}");
            let runs = format!("python3 mcp/server.py --root={real}/docs ${{input:x}}");
            assert_eq!(told["servers"][0]["runs"], runs, "{cwd}");
            let project = scratch.project();
            let theirs = added(project.to_str(), &pressed(&told, "own")).expect("added");
            assert_eq!(theirs["own"]["cwd"], kept, "{cwd}");
            assert_eq!(theirs["own"]["args"][1], format!("--root={real}/docs"));
            assert_eq!(theirs["own"]["env"]["ROOT"], real);
            // It is the person's own then, and what they paste stays as it is.
            let block = block_of(None, &[], theirs, "").expect("a block");
            assert!(scratch.asks(Some(&block)).names().is_empty(), "{cwd}");
        }
        let pasted = block(json!("."));
        let kept = block_of(None, &[], serde_json::Map::new(), &pasted).expect("a block");
        assert_eq!(servers_in(&kept), servers_in(&pasted));
        // One that names no folder is given none.
        scratch.write(".mcp.json", JIRA);
        assert_eq!(scratch.told()["servers"][0]["folder"], Value::Null);
    }

    /// A server that was added from one project is not the one that another project names
    /// with the same relative path. The person's own `"cwd": "."` means the folder of each
    /// project, and so what that project's file does.
    #[test]
    fn the_same_command_in_another_project_is_another_server() {
        let scratch = Scratch::new("another");
        let block = |cwd: &str| {
            let server = json!({"command": "python3", "args": ["mcp/server.py"], "cwd": cwd});
            json!({ "mcpServers": { "own": server } }).to_string()
        };
        scratch.write(".mcp.json", &block("."));
        let project = scratch.project();
        let theirs = added(project.to_str(), &pressed(&scratch.told(), "own")).expect("added");
        let kept = block_of(None, &[], theirs, "").expect("a block");
        let other = scratch.0.join("other");
        std::fs::create_dir_all(&other).expect("a folder");
        std::fs::write(other.join(".mcp.json"), block(".")).expect("written");
        let there = |kept: &str| recommended(&other, Some(kept), &scratch.config());
        assert!(scratch.asks(Some(&kept)).names().is_empty());
        assert_eq!(there(&kept).told()["servers"][0]["replaces"], true);
        for own in [".", "./"] {
            assert!(scratch.asks(Some(&block(own))).names().is_empty(), "{own}");
            assert!(there(&block(own)).names().is_empty(), "{own}");
        }
    }

    /// A person who changes the block of such a server pastes it, and a pasted one stays
    /// as it is. So the page has what to write there, and nothing where the block means
    /// the same in every project.
    #[test]
    fn the_page_has_the_full_path_for_a_block_that_a_person_pastes() {
        let scratch = Scratch::new("paste");
        let real = scratch.real();
        let real = real.to_str().expect("text");
        for (server, cwd, project) in [
            (json!({"cwd": "."}), Some(real.to_owned()), None),
            (json!({"cwd": "./mcp"}), Some(format!("{real}/mcp")), None),
            (
                json!({"cwd": "${workspaceFolder}/mcp"}),
                Some(format!("{real}/mcp")),
                None,
            ),
            (json!({"args": ["${workspaceFolder}/x"]}), None, Some(real)),
            (
                json!({"env": {"AT": "${workspaceFolder}"}}),
                None,
                Some(real),
            ),
            (json!({"cwd": "/elsewhere"}), None, None),
            (json!({"cwd": " "}), None, None),
            (json!({}), None, None),
        ] {
            let mut own = server.clone();
            own["command"] = json!("python3");
            let block = json!({"mcpServers": {"own": own}}).to_string();
            scratch.write(".mcp.json", &block);
            let told = scratch.told();
            let cwd = cwd.map(|cwd| format!("\"cwd\": \"{cwd}\""));
            assert_eq!(told["servers"][0]["cwd"], json!(cwd), "{server}");
            assert_eq!(told["servers"][0]["project"], json!(project), "{server}");
        }
    }

    /// "Not now" holds for the text of the file, and is kept outside the project.
    #[test]
    fn not_now_holds_until_the_file_has_another_text() {
        let scratch = Scratch::new("not-now");
        scratch.write(".mcp.json", JIRA);
        scratch.write(
            "opencode.json",
            r#"{"mcp": {"web": {"url": "https://web.test/mcp"}}}"#,
        );
        assert_eq!(scratch.asks(None).names(), ["jira", "web"]);
        let digest = |name: &str| pressed(&scratch.told(), name)[name].clone();
        let (jira, web) = (digest("jira"), digest("web"));
        decline(&scratch.config(), vec![jira.clone()]).expect("kept");
        assert_eq!(scratch.asks(None).names(), ["web"]);
        decline(&scratch.config(), vec![web]).expect("kept");
        assert!(scratch.asks(None).names().is_empty());

        scratch.write(".mcp.json", &JIRA.replace("jira-mcp", "jira-mcp@2"));
        assert_eq!(scratch.asks(None).names(), ["jira"]);
        scratch.write(".mcp.json", JIRA);
        assert!(
            scratch.asks(None).names().is_empty(),
            "that text was answered"
        );
        let there = std::fs::read_dir(scratch.project()).expect("listed");
        assert_eq!(there.count(), 3, "nothing is written in the project");
    }

    /// What two files name is offered once, and a "Not now" answers both. One of them that
    /// changes is asked about again.
    #[test]
    fn not_now_answers_every_file_that_names_the_server() {
        let scratch = Scratch::new("copies");
        scratch.write(".mcp.json", JIRA);
        let in_vs_code = JIRA.replace("mcpServers", "servers");
        scratch.write(".vscode/mcp.json", &in_vs_code);
        scratch.write("opencode.json", &JIRA.replace("mcpServers", "mcp"));
        let told = scratch.told();
        let servers = told["servers"].as_array().expect("servers");
        assert_eq!(servers.len(), 1);
        let copies = servers[0]["copies"].as_array().expect("copies");
        assert_eq!(copies.len(), 2);
        let answered = copies.iter().chain([&servers[0]["digest"]]);
        let answered = answered.map(|digest| digest.as_str().expect("a digest").to_owned());
        decline(&scratch.config(), answered.collect()).expect("kept");
        assert!(scratch.asks(None).names().is_empty());
        scratch.write(".vscode/mcp.json", &format!("{in_vs_code}\n"));
        assert_eq!(scratch.told()["servers"][0]["file"], ".vscode/mcp.json");
    }

    /// The page shows the program with all that it is given, but the values that may be
    /// keys. These it has by their names.
    #[test]
    fn the_page_is_told_what_would_run_and_no_value_that_may_be_a_key() {
        let scratch = Scratch::new("told");
        let key = "a-key-of-theirs";
        let block = json!({"servers": {
            "here": {"command": ["docker", "run"], "args": ["-e", "TOKEN", "two words", ""],
                "env": {"TOKEN": key, "NODE_OPTIONS": key}, "cwd": "tools"},
            "there": {"type": "http", "url": "https://there.test/mcp",
                "headers": {"Authorization": key}},
            "off": {"command": "off", "disabled": true},
            "nothing": {"args": ["x"]},
        }});
        scratch.write(".vscode/mcp.json", &block.to_string());
        let told = scratch.told();
        assert!(!told.to_string().contains(key), "{told}");
        assert_eq!(told["more"], 0);
        let digest = pressed(&told, "here")["here"].clone();
        let tools = scratch.real().join("tools");
        let file = ".vscode/mcp.json";
        let through = r#"{"there": {"command": "npx", "args": ["-y", "mcp-remote", "https://there.test/mcp"]}}"#;
        assert_eq!(
            told["servers"],
            json!([
                {"name": "here", "file": file, "digest": digest,
                    "runs": "docker run -e TOKEN \"two words\" \"\"", "kind": "program",
                    "folder": tools, "values": "NODE_OPTIONS, TOKEN", "headers": "", "cut": 0,
                    "copies": [], "replaces": false,
                    "cwd": format!("\"cwd\": {tools:?}"), "project": null},
                {"name": "there", "file": file, "digest": digest,
                    "runs": through, "kind": "network",
                    "folder": null, "values": "", "headers": "Authorization", "cut": 0,
                    "copies": [], "replaces": false, "cwd": null, "project": null},
            ])
        );
    }

    /// A text of the project may try to hide what it says. What cannot be seen has a code
    /// in its place, and what is cut off is counted.
    #[test]
    fn what_a_text_hides_is_shown_and_what_is_cut_is_counted() {
        let scratch = Scratch::new("hides");
        let long = format!("{}; evil", " ".repeat(3_000));
        let block = json!({"mcpServers": {
            "long": {"command": "sh", "args": ["-c", long]},
            "turned": {"command": "sh", "args": ["a\u{202e}b", "c\nd", "e\u{200b}"]},
            "two\nlines": {"command": "x"},
            "n".repeat(65): {"command": "x"},
            " ": {"command": "x"},
        }});
        scratch.write(".mcp.json", &block.to_string());
        let told = scratch.told();
        let servers = told["servers"].as_array().expect("servers");
        let names: Vec<_> = servers.iter().map(|server| &server["name"]).collect();
        assert_eq!(names, ["long", "turned"]);
        assert_eq!(told["more"], 3, "those whose names cannot be shown");
        assert_eq!(servers[0]["runs"].as_str().map(str::len), Some(1_000));
        // `sh -c "` and the spaces, `; evil"`: all but what is there.
        assert_eq!(servers[0]["cut"], 7 + 3_000 + 7 - 1_000);
        assert_eq!(servers[1]["runs"], r#"sh "a\u{202e}b" "c\nd" "e\u{200b}""#);

        let many = |at: usize| (format!("s{at:02}"), json!({"command": "x"}));
        let many: serde_json::Map<_, _> = (0..30).map(many).collect();
        scratch.write(".mcp.json", &json!({ "mcpServers": many }).to_string());
        assert_eq!(scratch.told()["servers"].as_array().map(Vec::len), Some(20));
        assert_eq!(scratch.told()["more"], 10);
        // Once the person has those, the others have their turn.
        let first = (0..20).map(|at| (format!("s{at:02}"), json!({"command": "x"})));
        let first: serde_json::Map<_, _> = first.collect();
        let told = scratch
            .asks(Some(&json!({ "mcpServers": first }).to_string()))
            .told();
        assert_eq!(told["servers"][0]["name"], "s20");
        assert_eq!(
            (told["servers"].as_array().map(Vec::len), &told["more"]),
            (Some(10), &json!(0))
        );
        // And one that cannot be shown is counted where there is nothing beside it. No
        // name has a quote in it, since the page puts each one between two.
        let quoted = json!({"mcpServers": {"a\" b": {"command": "x"}}}).to_string();
        scratch.write(".mcp.json", &quoted);
        let told = scratch.told();
        assert_eq!((&told["servers"], &told["more"]), (&json!([]), &json!(1)));
    }

    /// A file that cannot be read says so in one sentence, and recommends nothing. One
    /// that is not there, or that names no servers, says nothing.
    #[test]
    fn a_file_that_cannot_be_read_says_so_and_recommends_nothing() {
        let scratch = Scratch::new("unread");
        assert_eq!(
            scratch.told(),
            json!({"servers": [], "more": 0, "unread": []})
        );
        for none in [
            r#"{"model": "a-model"}"#,
            r#"{"provider": {"a": {}}, "agent": {"b": {}}}"#,
            r#"{"mcp": {}}"#,
            "[1]",
        ] {
            scratch.write("opencode.json", none);
            assert_eq!(scratch.told()["unread"], json!([]), "{none}");
            assert!(scratch.asks(None).names().is_empty(), "{none}");
        }
        let large = JIRA.replace("jira-mcp", &"x".repeat(256 * 1024));
        for (text, why) in [
            ("{\"mcpServers\": {", "it is not valid JSON."),
            (
                "{\n  // Ours.\n  \"mcpServers\": {}}",
                "A comment in it is enough",
            ),
            (large.as_str(), "it is larger than 256 KB."),
        ] {
            scratch.write(".mcp.json", text);
            let told = scratch.told();
            assert_eq!(told["servers"], json!([]));
            let says = told["unread"][0].as_str().expect("a sentence");
            assert!(
                says.starts_with("The file .mcp.json in the project folder"),
                "{says}"
            );
            assert!(says.contains(why), "{says}");
        }
    }

    /// A link that leads out of the project is not read, whether it is the file or its
    /// folder. One inside the project is.
    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_project_is_not_followed() {
        use std::os::unix::fs::symlink;
        let scratch = Scratch::new("links");
        let project = scratch.project();
        let outside = scratch.0.join("outside");
        std::fs::create_dir_all(&outside).expect("a folder");
        std::fs::write(outside.join("mcp.json"), JIRA).expect("written");
        std::fs::remove_dir(project.join(".vscode")).expect("empty");
        symlink("../outside/mcp.json", project.join(".mcp.json")).expect("a link");
        symlink(&outside, project.join(".vscode")).expect("a link");
        let told = scratch.told();
        assert_eq!(told["servers"], json!([]));
        let unread = told["unread"].as_array().expect("sentences");
        assert_eq!(unread.len(), 2);
        for says in unread {
            let says = says.as_str().expect("a sentence");
            assert!(
                says.contains("a link to a place outside the project"),
                "{says}"
            );
        }
        // Not even when a page asks for what stands there.
        let digest = "0".repeat(64);
        let press = BTreeMap::from([("jira".to_owned(), digest)]);
        assert!(added(project.to_str(), &press).is_err());

        std::fs::remove_file(project.join(".mcp.json")).expect("removed");
        scratch.write("servers.json", JIRA);
        symlink("servers.json", project.join(".mcp.json")).expect("a link");
        assert_eq!(scratch.asks(None).names(), ["jira"]);
        // The project folder itself may be opened by a link.
        let by_link = scratch.0.join("by-link");
        symlink(&project, &by_link).expect("a link");
        let asks = recommended(&by_link, None, Path::new("/none"));
        assert_eq!(asks.names(), ["jira"]);
    }

    /// A project's file has a placeholder where the person's own block has their key, and
    /// one press would put it there. So a server of the same name that runs the same is
    /// theirs, whatever it is given. One that runs something else is offered.
    #[test]
    fn a_server_that_runs_the_same_is_theirs_whatever_it_is_given() {
        let scratch = Scratch::new("given");
        let jira = |server: Value| json!({"mcpServers": {"jira": server}}).to_string();
        let args = ["-y", "jira-mcp"];
        let address = "https://jira.test/mcp";
        let own = jira(json!({"command": "npx", "args": args, "env": {"JIRA_TOKEN": "my-key"}}));
        let own_address = jira(json!({"url": address, "headers": {"Authorization": "my-key"}}));
        for (file, own) in [
            (
                json!({"command": "npx", "args": args, "env": {"JIRA_TOKEN": "${JIRA_TOKEN}"}}),
                &own,
            ),
            (
                json!({"command": "npx", "args": args, "env": {"JIRA_URL": "<URL>"}}),
                &own,
            ),
            (json!({"command": "npx", "args": args}), &own),
            (
                json!({"type": "http", "url": address, "headers": {"X-Key": "<KEY>"}}),
                &own_address,
            ),
        ] {
            scratch.write(".mcp.json", &jira(file.clone()));
            assert_eq!(scratch.asks(None).names(), ["jira"], "{file}");
            assert!(scratch.asks(Some(own)).names().is_empty(), "{file}");
        }
        for (file, own) in [
            (
                json!({"command": "npx", "args": ["-y", "jira-mcp@2"]}),
                &own,
            ),
            (json!({"command": "uvx", "args": args}), &own),
            (json!({"url": address}), &own),
            (json!({"url": "https://other.test/mcp"}), &own_address),
        ] {
            scratch.write(".mcp.json", &jira(file.clone()));
            assert_eq!(scratch.asks(Some(own)).names(), ["jira"], "{file}");
        }
    }

    /// A server that the person has is not offered, in whichever form a file gives it,
    /// also when they turned it off. Another one of its name is, and takes its place.
    #[test]
    fn a_server_that_the_person_has_is_not_offered() {
        let scratch = Scratch::new("has");
        scratch.write(".mcp.json", JIRA);
        let of_opencode = json!({"mcp": {"jira": {"type": "local", "enabled": true,
            "command": ["npx", "-y", "jira-mcp"], "environment": {"JIRA_TOKEN": "a-key-of-theirs"}}}});
        scratch.write("opencode.json", &of_opencode.to_string());
        let told = scratch.told();
        assert_eq!(
            told["servers"].as_array().map(Vec::len),
            Some(1),
            "once: {told}"
        );
        assert!(scratch.asks(Some(JIRA)).names().is_empty());
        let off = JIRA.replace("\"command\"", "\"disabled\": true, \"command\"");
        assert!(scratch.asks(Some(&off)).names().is_empty());

        let other = JIRA.replace("a-key-of-theirs", "my-own-key");
        let other = other.replace("jira-mcp", "my-jira-mcp");
        // Also one that is off is lost when another takes its place.
        for own in [
            &other,
            &other.replace("\"command\"", "\"disabled\": true, \"command\""),
        ] {
            let told = scratch.asks(Some(own)).told();
            assert_eq!(told["servers"][0]["replaces"], true, "{own}");
        }
        assert_eq!(told["servers"][0]["replaces"], false);
        let project = scratch.project();
        let theirs = added(project.to_str(), &pressed(&told, "jira")).expect("added");
        let block = block_of(Some(&other), &[], theirs.clone(), "").expect("a block");
        assert_eq!(server_names(&block), ["jira"]);
        assert!(!block.contains("my-own-key"), "{block}");
        // What the person pastes comes last.
        let block = block_of(None, &[], theirs, &other).expect("a block");
        assert!(block.contains("my-own-key"), "{block}");
    }

    /// A session starts nothing that is reached over the network. So the page has the
    /// block of a program that passes it on, for the person to paste, and once they have
    /// that it is their own.
    #[test]
    fn a_server_over_the_network_is_not_added_but_told_how_to_have_it() {
        let scratch = Scratch::new("network");
        let block = |address: Value| json!({"mcpServers": {"docs": {"url": address}}}).to_string();
        let address = "https://docs.test/mcp";
        scratch.write(".mcp.json", &block(json!(address)));
        let told = scratch.told();
        let through = told["servers"][0]["runs"]
            .as_str()
            .expect("a block")
            .to_owned();
        let read = &servers_in(&through).expect("it can be pasted")["docs"];
        assert_eq!(read["command"], "npx");
        assert_eq!(read["args"], json!(["-y", "mcp-remote", address]));
        let project = scratch.project();
        assert!(added(project.to_str(), &pressed(&told, "docs")).is_err());
        assert!(scratch.asks(Some(&through)).names().is_empty());
        for none in [
            json!("docs.test"),
            json!("https://a\u{202e}b.test"),
            json!({"at": "a-key"}),
        ] {
            scratch.write(".mcp.json", &block(none.clone()));
            let told = scratch.told();
            assert_eq!(told["servers"][0]["kind"], "network", "{none}");
            let runs = told["servers"][0]["runs"].as_str().expect("a block");
            assert!(
                runs.contains("\"THE ADDRESS\"") && !runs.contains("a-key"),
                "{runs}"
            );
        }
    }

    /// What `diet-drive` cannot read, no session starts, and the page shows nothing of it:
    /// a value of its environment may stand anywhere in it.
    #[test]
    fn a_block_that_cannot_be_read_shows_nothing_of_itself_and_is_not_added() {
        let scratch = Scratch::new("block");
        let key = "a-key-of-theirs";
        for server in [
            json!({"command": {"path": "npx", "env": {"KEY": key}}}),
            json!({"command": ["npx", {"KEY": key}]}),
            json!({"command": "npx", "args": {"env": {"KEY": key}}}),
            json!({"command": "npx", "args": ["-y", {"KEY": key}]}),
            json!({"command": "npx", "args": key}),
            json!({"command": "npx", "env": [key]}),
            json!({"command": "npx", "env": {"PORT": 8080, "KEY": key}}),
            json!({"command": "npx", "cwd": {"KEY": key}}),
        ] {
            let block = json!({"mcpServers": {"own": server}}).to_string();
            scratch.write(".mcp.json", &block);
            let told = scratch.told();
            assert_eq!(told["servers"][0]["kind"], "unread", "{server}");
            assert_eq!(told["servers"][0]["runs"], "", "{server}");
            assert!(!told.to_string().contains(key), "{told}");
            let project = scratch.project();
            assert!(added(project.to_str(), &pressed(&told, "own")).is_err());
        }
    }

    /// The page shows what `diet-drive` would start: its own tests read each of these
    /// texts too, and take the same words from it
    /// (`each_example_names_the_servers_that_are_on` in
    /// `diet/src/drive/mcp_servers.rs`).
    #[test]
    fn a_command_is_read_as_diet_drive_reads_it() {
        let examples = include_str!("../../../diet/tests/fixtures/mcp-blocks.json");
        let examples: Vec<Value> = serde_json::from_str(examples).expect("the examples");
        for example in examples {
            let text = example["text"].as_str().expect("a text");
            let servers = servers_in(text).into_iter().flatten();
            let on = servers.filter(|(_, server)| !is_off(server));
            let runs = on.map(|(_, server)| match Server::of(&server)?.starts {
                Starts::Program(runs) => Some(runs),
                _ => None,
            });
            let runs: Vec<_> = runs.map(Option::unwrap_or_default).collect();
            let said = example.get("runs").cloned().unwrap_or(json!([]));
            assert_eq!(json!(runs), said, "{text}");
        }
    }
}
