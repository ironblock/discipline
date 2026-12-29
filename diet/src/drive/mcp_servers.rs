//! The MCP servers that a session is started with (#1184), and their tools.
//!
//! `serve --mcp FILE` reads the block that the page of a server gives, the one
//! that other clients take: `{"mcpServers": {"NAME": {"command": ..., "args":
//! [...], "env": {...}}}}`. The session starts each server, asks for its tools
//! once, and offers them after its own. The list stands to the session's end,
//! because it is part of the prefix that the model server caches.
//! [`super::mcp`] is the other direction: a server of this program's own.
//!
//! **What may start** is what the operator named in that file: a server runs
//! outside the sandbox, with the operator's own rights. So no file of the
//! project decides what runs, where the model's commands write too. None is
//! looked for that names a server. A program that is named without a folder is
//! looked for on the `PATH`, but in no folder of the project. And a server
//! starts in an empty folder, unless its block names another (`cwd`). Pi,
//! `OpenCode` 2 and Qwen Code start it in the session's folder. There `npx`
//! runs a file of the project that has the name of the program, and `python -m`
//! one that has the name of a module.
//!
//! **A session that asks before the model does something** asks before each
//! call, whatever the tool says of itself ([`Servers::ahead`]).
//!
//! By the rule of [`super::standard`], each aspect follows Pi and `OpenCode` 2
//! where they agree and Qwen Code where they do not (at the commits that
//! `docs/harness-baseline.md` reads):
//!
//! * **names** -- they differ, so Qwen Code's: `mcp__<server>__<tool>`, a
//!   character that a model server may refuse as `_`, at most 63 characters
//!   ([`offered_as`]).
//! * **descriptions and parameters** -- the server's own words.
//! * **results** -- its texts, and its structured content only where it gave
//!   nothing else: they agree. Each links a resource in words of its own, so
//!   Qwen Code's. What is no text is named with its kind and its size, and not
//!   sent.
//! * **errors** -- the text that the tool gave with one: they agree. Qwen
//!   Code's words stand before it here, or nothing would tell the model that
//!   it is one: a request has no other place for that.
//! * **limits** -- a session gives a server 30 seconds to start and to list its
//!   tools, as `OpenCode` 2 and Qwen Code do. A call has 10 minutes: they differ,
//!   so Qwen Code's. A person who tries the servers waits as long as they want
//!   to, and at most 10 minutes: they may have to sign in first.
//!
//! **A server's arguments and its environment may hold keys.** Nothing here
//! writes the block of a server. Where the server repeats a key of it,
//! `[hidden]` stands in its place ([`keys_in`]): in what it says of itself, in
//! its tools and in their results. What else it was given may show there. A
//! tool could not work with a folder hidden, and a person could not see what
//! keeps a server from starting.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::client::compatible::without_images;
use crate::client::shape::{Message, ToolDefinition};
use crate::client::stream::{hiding, repeated};
use crate::formats::log;
use crate::formats::record::json as spelled;
use crate::meditation::render::{
    COLLAPSED_KEEPS_CHARS, READ_ALREADY, read_already, with_separators,
};

use super::mcp_link::{LONGEST, Link, Unanswered};
use super::tool_loop::About;

/// The versions of MCP that this client speaks, the newest first. A server
/// answers with the one it takes.
const PROTOCOLS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// How the name of the folder begins that servers start in, unless their blocks
/// name another. It goes with the process ([`crate::isolation::remove_own`]).
pub const DIR_NAMED: &str = "diet-servers-";

/// How long a server has to start and to list its tools.
const TO_START: Duration = Duration::from_secs(30);

/// How long it has for that when a person tries it: it may have to be downloaded
/// first, or it may wait until they have signed in.
const TO_SIGN_IN: Duration = Duration::from_secs(10 * 60);

/// How long a call may take.
const TO_ANSWER: Duration = Duration::from_secs(10 * 60);

/// How the name of each tool of a server begins.
const SERVERS_TOOL: &str = "mcp__";

/// The longest name of a tool, Qwen Code's.
const LONGEST_NAME: usize = 63;

/// How deep a tool's parameters may nest. What is deeper is not described, so
/// that the definition reads back ([`crate::formats::record::MAX_DEPTH`]).
const DEEPEST: usize = 28;

/// How many characters are kept of a line that a server says of itself.
const SAID: usize = 500;

/// How long a key is at the least. A shorter word would be hidden wherever it
/// stands in a sentence.
const SHORTEST_KEY: usize = 8;

/// How long a run of letters and digits is at the least that looks like a key.
const SHORTEST_RUN: usize = 16;

/// The media type that a server's definitions are kept under: one to a line.
const KEPT_AS: &str = "application/x-ndjson";

/// A server as the operator named it.
#[derive(Clone, PartialEq, Eq)]
pub struct Named {
    /// Its name.
    pub name: String,
    program: String,
    arguments: Vec<String>,
    environment: BTreeMap<String, String>,
    folder: Option<String>,
    /// The session is started without it ([`without`]).
    left_out: bool,
    /// Why no session can start it, as its block gives it.
    unusable: Option<String>,
}

/// Its name alone: the rest may hold keys.
impl fmt::Debug for Named {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Named").field(&self.name).finish()
    }
}

/// Why a text names no servers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unread {
    /// A sentence for the operator, which shows nothing of the text but a
    /// server's name. It names no flag, since the desktop app shows it to a
    /// person who gives none.
    pub why: String,
    /// Where the text stops being JSON, when it is none: how many UTF-16 units
    /// stand before that, as a web page counts them.
    pub at: Option<usize>,
}

impl From<String> for Unread {
    fn from(why: String) -> Self {
        Self { why, at: None }
    }
}

/// The servers that `text` names, by their names in order. It is the block that
/// the page of a server gives, or what stands inside it, as some pages give it:
/// without `mcpServers`, or without the braces around it. A hard space, which a
/// web page may put in the place of one, is read as a space. One that it says is
/// off (`disabled`, or `enabled: false`) is left out, and a key that this
/// program has no use for is passed over, since other clients take more. One
/// that no session can start is among them, and says why as it is started.
///
/// # Errors
///
/// [`Unread`].
pub fn named(text: &str) -> Result<Vec<Named>, Unread> {
    let text = &text.replace('\u{a0}', " ");
    let bare = text.trim_start().starts_with('"');
    let whole = if bare {
        format!("{{{}}}", text.trim_end().trim_end_matches(','))
    } else {
        text.to_owned()
    };
    let read: Value =
        serde_json::from_str(&whole).map_err(|why| broken(text, (&whole, bare), &why))?;
    let Some(servers) = servers_in(&read) else {
        return Err(Unread::from(NO_BLOCK.to_owned()));
    };
    let off = |server: &Value| server["disabled"] == true || server["enabled"] == false;
    let on = servers.iter().filter(|(_, server)| !off(server));
    let mut servers = on
        .map(|(name, server)| {
            if name.trim().is_empty() || name.chars().any(char::is_control) {
                return Err("One of the servers has a name that cannot be shown.".to_owned());
            }
            Ok(one(name, server).unwrap_or_else(|why| Named::unusable(name, why)))
        })
        .collect::<Result<Vec<_>, _>>()?;
    servers.sort_by(|one, other| one.name.cmp(&other.name));
    Ok(servers)
}

/// What a text is told that is no block at all.
const NO_BLOCK: &str = "The text is not the block that the page of an MCP server gives, which \
                        begins with {\"mcpServers\": {\"NAME\": {\"command\": …}}}.";

/// The servers of a block that was read, by their names. VS Code has them under
/// `servers`, and may have that under `mcp`, as GitHub's page gives its own.
/// `OpenCode` has them under `mcp` themselves.
fn servers_in(read: &Value) -> Option<&serde_json::Map<String, Value>> {
    // A server may have the name `mcp`, in a block that is given without
    // `mcpServers`.
    let a_server = |one: &Value| one.get("command").is_some() || address_of(one).is_some();
    let inner = read.get("mcp").filter(|inner| !a_server(inner));
    let under = [Some(read), inner].into_iter().flatten();
    let mut blocks = under
        .flat_map(|one| ["mcpServers", "servers"].map(|name| one.get(name)))
        .flatten();
    if let Some(block) = blocks.next() {
        return block.as_object();
    }
    let servers = inner.unwrap_or(read).as_object();
    servers.filter(|servers| servers.values().all(Value::is_object))
}

/// The address that a server of a block is reached by over the network.
fn address_of(server: &Value) -> Option<&Value> {
    let named = ["url", "httpUrl", "serverUrl"];
    named.iter().find_map(|name| server.get(name))
}

/// Where `text` stops being JSON, and what to do about it. `why` was said of
/// the `whole`: `text` itself, or, when it was `bare`, `text` in braces.
fn broken(text: &str, (whole, bare): (&str, bool), why: &serde_json::Error) -> Unread {
    let lines = whole
        .split_inclusive('\n')
        .take(why.line().saturating_sub(1));
    let at = lines.map(str::len).sum::<usize>() + why.column().saturating_sub(1);
    let at = if why.is_eof() {
        text.len()
    } else {
        at.saturating_sub(usize::from(bare)).min(text.len())
    };
    let at = (0..=at).rev().find(|at| text.is_char_boundary(*at));
    let (before, after) = text.split_at(at.unwrap_or_default());
    let comment = after.starts_with("//") || after.starts_with("/*");
    if !bare && !comment && !text.trim_start().starts_with('{') {
        return Unread::from(NO_BLOCK.to_owned());
    }
    let line = before.split('\n').count();
    let column = before
        .rsplit('\n')
        .next()
        .map_or(0, |line| line.chars().count())
        + 1;
    let place = format!("the marked place (line {line}, column {column})");
    let said = why.to_string();
    let what_to_do = match said.split(" at line ").next().unwrap_or_default() {
        _ if why.is_eof() => "Its end is missing. Copy all of it, up to its last brace.".to_owned(),
        _ if comment => format!("Take out the comment at {place}."),
        "trailing comma" => format!("Take out the comma before {place}."),
        "key must be a string" => {
            format!("Put the name at {place} into straight double quotes.")
        }
        "expected value" | "expected ident" => {
            format!("There is no value at {place}. A text needs straight double quotes.")
        }
        "expected `,` or `}`" => format!("Put a comma or `}}` before {place}."),
        "expected `,` or `]`" => format!("Put a comma or `]` before {place}."),
        "expected `:`" => format!("Put a colon before {place}."),
        "trailing characters" => {
            format!("The block ends before {place}. Put all servers into one block.")
        }
        "invalid escape" => format!("Write the backslash before {place} twice."),
        said if said.starts_with("control character") => {
            format!("Take out the line break before {place}.")
        }
        said => format!("It breaks at {place}: {said}."),
    };
    Unread {
        why: format!("This is not valid JSON. {what_to_do}"),
        at: Some(before.encode_utf16().count()),
    }
}

/// The server `name` of a block, or why no session can start it: a sentence
/// that shows nothing of the block. `OpenCode` gives the program and its
/// arguments in one list, and calls the environment by its whole name.
fn one(name: &str, server: &Value) -> Result<Named, String> {
    let kind = server["type"].as_str();
    let here = kind.is_none_or(|kind| kind == "stdio" || kind == "local");
    let text = |key: &str| match &server[key] {
        Value::Null => Ok(None),
        Value::String(text) => Ok(Some(text.clone()).filter(|text| !text.trim().is_empty())),
        _ => Err(format!("Its `{key}` is no text.")),
    };
    let texts = |key: &str| match &server[key] {
        Value::Null => Ok(Vec::new()),
        given => given
            .as_array()
            .and_then(|given| {
                given
                    .iter()
                    .map(|one| Some(one.as_str()?.to_owned()))
                    .collect()
            })
            .ok_or_else(|| format!("Its `{key}` is no list of texts. Each needs double quotes.")),
    };
    let mut command = match &server["command"] {
        Value::Array(_) => texts("command")?,
        _ => text("command")?.into_iter().collect(),
    };
    if command
        .first()
        .is_none_or(|program| program.trim().is_empty())
    {
        let address = address_of(server);
        return Err(if address.is_some() || !here {
            over_the_network(name, address.and_then(Value::as_str))
        } else {
            "It names no `command`, which is the program to start.".to_owned()
        });
    }
    let program = command.remove(0);
    command.extend(texts("args")?);
    let mut environment = BTreeMap::new();
    for key in ["environment", "env"]
        .into_iter()
        .filter(|key| !server[key].is_null())
    {
        let given: Option<Vec<_>> = server[key].as_object().and_then(|given| {
            let text =
                |(name, value): (&String, &Value)| Some((name.clone(), value.as_str()?.to_owned()));
            given.iter().map(text).collect()
        });
        environment.extend(given.ok_or_else(|| {
            format!("Its `{key}` is no object of texts. Each value needs double quotes.")
        })?);
    }
    Ok(Named {
        name: name.to_owned(),
        program,
        arguments: command,
        environment,
        folder: text("cwd")?,
        left_out: false,
        unusable: None,
    })
}

/// What the server `name` is told, which is reached over the network at
/// `address`: a block that can be pasted in the place of its own. An address
/// that is none, or that holds a key, is left to the person.
fn over_the_network(name: &str, address: Option<&str>) -> String {
    let shown = address.filter(|address| {
        let mut keys = Vec::new();
        keys_in("url", address, &mut keys);
        address.starts_with("http") && address.contains("://") && keys.is_empty()
    });
    let with_it = if shown.is_some() {
        ""
    } else {
        ", with its address"
    };
    let (name, shown) = (
        Value::from(name),
        Value::from(shown.unwrap_or("THE ADDRESS")),
    );
    format!(
        "It is reached over the network, and a session starts only programs that run here. Put \
         this in its place{with_it}: {{{name}: {{\"command\": \"npx\", \"args\": [\"-y\", \
         \"mcp-remote\", {shown}]}}}}"
    )
}

/// The `servers` of a block, of which a session starts all but those that
/// `left_out` names. The log says of each of those that it was left out.
///
/// # Errors
///
/// When the block has no server of such a name.
pub fn without(mut servers: Vec<Named>, left_out: &[String]) -> Result<Vec<Named>, String> {
    for name in left_out {
        let server = servers.iter_mut().find(|server| server.name == *name);
        server
            .ok_or_else(|| format!("No server there has the name `{name}`."))?
            .left_out = true;
    }
    Ok(servers)
}

/// The keys that a server was given, as it may repeat them ([`repeated`]).
struct Keys(Vec<String>);

impl fmt::Debug for Keys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Keys({})", self.0.len())
    }
}

impl Keys {
    /// `said` without them.
    fn hidden(&self, said: &str) -> String {
        hiding(said, &self.0)
    }
}

/// Add to `keys` each key in `value`, which a server is given as `name`. It is
/// judged by its name ([`says_a_key`]) and by its look ([`looks_like_a_key`]).
/// Each text in a JSON value is judged by its own name, since a server's
/// headers may be given in one. A path stays, and so does an address but for
/// the keys in it: a tool's results name both.
fn keys_in(name: &str, value: &str, keys: &mut Vec<String>) {
    let value = value.trim();
    if let Ok(json @ (Value::Object(_) | Value::Array(_))) = serde_json::from_str(value) {
        return keys_in_json(name, &json, keys);
    }
    if is_a_path(value) {
        return;
    }
    let a_key = |name: &str, value: &str| says_a_key(name) && value.len() >= SHORTEST_KEY;
    if a_key(name, value) && !value.contains("://") {
        keys.push(value.to_owned());
    }
    // A password in an address may hold what divides the parts below.
    if let Some((_, address)) = value.split_once("://") {
        passwords_in(address, keys);
    }
    // It may have parts with names of their own: `Authorization: Bearer KEY`,
    // `host=db;password=KEY`.
    let divides = |c: char| c.is_whitespace() || "\"';,".contains(c);
    // What names the next part, and whether a scheme stands between them.
    let (mut of, mut scheme) = ("", false);
    for part in value.split(divides).filter(|one| !one.is_empty()) {
        if part.contains("://") {
            keys_in_an_address(part, keys);
            (of, scheme) = ("", false);
            continue;
        }
        let pair = part.split_once(['=', ':']);
        let pair = pair.filter(|(_, held)| !held.trim_matches('=').is_empty());
        let whole = Some((of, part)).filter(|_| pair.is_none() || !of.is_empty());
        for (own, held) in whole.into_iter().chain(pair) {
            let told = if own.is_empty() { name } else { own };
            let looks = looks_like_a_key(held) && !says_an_id(told);
            if !is_a_path(held) && (looks || a_key(own, held)) {
                keys.push(held.to_owned());
            }
        }
        // A header's name also names what follows a word after it, which is a
        // scheme: `Bearer`, or any other that a server asks for.
        let (own, held) = pair.unwrap_or((of, part));
        let word = held.chars().all(|c| c.is_ascii_alphabetic() || c == '-');
        (of, scheme) = if word && !scheme && says_a_key(own) {
            (own, true)
        } else if part.ends_with([':', '=']) || part.eq_ignore_ascii_case("bearer") {
            (part, false)
        } else {
            ("", false)
        };
    }
}

/// [`keys_in`], for each text in `value`, which is JSON, by its own name.
fn keys_in_json(name: &str, value: &Value, keys: &mut Vec<String>) {
    match value {
        Value::String(text) => keys_in(name, text, keys),
        Value::Array(items) => items.iter().for_each(|item| keys_in_json(name, item, keys)),
        Value::Object(members) => {
            for (name, value) in members {
                keys_in_json(name, value, keys);
            }
        }
        _ => {}
    }
}

/// Add to `keys` each key in `address`: its password, and what is one in its
/// path or its query.
fn keys_in_an_address(address: &str, keys: &mut Vec<String>) {
    let (_, rest) = address.split_once("://").unwrap_or_default();
    passwords_in(rest, keys);
    let (place, query) = rest.split_once(['?', '#']).unwrap_or((rest, ""));
    let (host, path) = place.split_once('/').unwrap_or((place, ""));
    // One may stand before the host with no user beside it.
    let person = host.split_once('@').map_or("", |(person, _)| person);
    let mut before = "";
    for part in std::iter::once(person).chain(path.split('/')) {
        if looks_like_a_key(part) && !names_an_id(before) {
            keys.push(part.to_owned());
        }
        before = part;
    }
    for (name, value) in query.split(['&', '#']).filter_map(|it| it.split_once('=')) {
        let looks = looks_like_a_key(value) && !says_an_id(name);
        if looks || (says_a_key(name) && value.len() >= SHORTEST_KEY) {
            keys.push(value.to_owned());
        }
    }
}

/// Add to `keys` the password in `address`, which stands there without its
/// scheme: what is between the first colon and an `@`. One that nobody escaped
/// may hold any character. A program that cannot read such an address says it
/// whole, and one that can may say an escaped password as it was before.
fn passwords_in(address: &str, keys: &mut Vec<String>) {
    let Some((user, after)) = address.split_once(':') else {
        return;
    };
    let digits = after.trim_start_matches(|c: char| c.is_ascii_digit());
    let a_port = digits.is_empty() || digits.starts_with(['/', '?', '#']);
    if a_port || user.contains(['/', '?', '#', '[']) {
        return;
    }
    for (at, _) in after.match_indices('@') {
        let password = &after[..at];
        keys.push(format!("{user}:{password}"));
        let bare = super::serve::unescaped(password).unwrap_or_default();
        for password in [password, &bare] {
            // One that is the user's name would hide the name everywhere.
            if password.len() >= SHORTEST_KEY && password != user {
                keys.push(password.to_owned());
            }
        }
    }
}

/// Whether what follows `before` in the path of an address is an id: a word
/// there says of what, as in `commit/…` and in `spreadsheets/d/…`. It may be a
/// key where that is a word for one or for a hook, or no word at all: the host,
/// a number or a version.
fn names_an_id(before: &str) -> bool {
    let letters = |c: char| c.is_alphabetic() || c == '-' || c == '_';
    let word = before == "d" || before.len() > 2 && before.chars().all(letters);
    let hook = words(before).last().is_some_and(|last| {
        let one = last.strip_suffix('S').unwrap_or(last);
        one.ends_with("HOOK") || one == "MCP"
    });
    word && !hook && !says_a_key(before)
}

/// The words of `name`, in capitals: `apiKey` has two, as `API_KEY` has.
fn words(name: &str) -> Vec<String> {
    let mut spaced = String::with_capacity(name.len());
    let mut before = ' ';
    for letter in name.chars() {
        if before.is_lowercase() && letter.is_uppercase() {
            spaced.push(' ');
        }
        spaced.push(letter.to_ascii_uppercase());
        before = letter;
    }
    let words = spaced.split(|c: char| !c.is_alphanumeric());
    words
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Whether `name` says that what it names is a key.
fn says_a_key(name: &str) -> bool {
    words(name).iter().any(|word| {
        let one = word.strip_suffix('S').unwrap_or(word);
        let ends = [
            "KEY",
            "TOKEN",
            "SECRET",
            "PASS",
            "PASSWORD",
            "PASSWD",
            "PASSPHRASE",
            "AUTH",
            "AUTHORIZATION",
            "CREDENTIAL",
        ];
        ends.iter()
            .any(|end| one.ends_with(end) || word.ends_with(end))
            || ["PAT", "PWD", "JWT", "COOKIE", "BEARER"].contains(&one)
    })
}

/// Whether `name` says that what it names is an id, which results name.
fn says_an_id(name: &str) -> bool {
    let words = words(name);
    words
        .last()
        .is_some_and(|last| ["ID", "IDS", "UUID"].contains(&last.as_str()))
}

/// Whether `text` holds a run of letters and digits that looks drawn by
/// chance. One such character in three follows one of another kind: a digit, a
/// capital or a small letter. In a name they stand in words.
fn looks_like_a_key(text: &str) -> bool {
    let kind = |c: char| (c.is_ascii_digit(), c.is_ascii_uppercase());
    let mut runs = text.split(|c: char| !c.is_ascii_alphanumeric());
    runs.any(|run| {
        let pairs = run.chars().zip(run.chars().skip(1));
        let changes = pairs.filter(|(one, next)| kind(*one) != kind(*next));
        run.len() >= SHORTEST_RUN
            && run.contains(|c: char| c.is_ascii_digit())
            && changes.count() * 3 >= run.len()
    })
}

/// Whether `value` is a path. A key may begin with `/` too, but no folder of
/// the machine has its name.
fn is_a_path(value: &str) -> bool {
    let first = value
        .strip_prefix('/')
        .and_then(|rest| rest.split('/').next());
    ["~/", "./", "../"]
        .iter()
        .any(|start| value.starts_with(start))
        || first.is_some_and(|first| Path::new("/").join(first).exists())
}

impl Named {
    /// The server `name`, which no session can start, and `why`.
    fn unusable(name: &str, why: String) -> Self {
        Self {
            name: name.to_owned(),
            program: String::new(),
            arguments: Vec::new(),
            environment: BTreeMap::new(),
            folder: None,
            left_out: false,
            unusable: Some(why),
        }
    }

    /// Where its block still has a placeholder: `env.NAME`, `args`, `command` or
    /// `cwd`. One is `${TOKEN}` or `${input:token}`, `{env:TOKEN}` as `OpenCode`
    /// writes it, or a text that is `<TOKEN>` and nothing else. Nothing fills one
    /// in here, so the server is started with it as it stands.
    #[must_use]
    pub fn unfilled(&self) -> Vec<String> {
        let holds = |text: &String| {
            let mut after = text.split("${").skip(1).chain(text.split("{env:").skip(1));
            let inside = text.trim().strip_prefix('<');
            let inside = inside.and_then(|inside| inside.strip_suffix('>'));
            after.any(|after| after.find('}').is_some_and(|end| end > 0))
                || inside.is_some_and(|name| !name.is_empty() && !name.contains(['<', '>']))
        };
        let environment = self.environment.iter().filter(|(_, value)| holds(value));
        let elsewhere = [
            ("args", self.arguments.iter().any(holds)),
            ("command", holds(&self.program)),
            ("cwd", self.folder.as_ref().is_some_and(holds)),
        ];
        environment
            .map(|(name, _)| format!("env.{name}"))
            .chain(
                elsewhere
                    .into_iter()
                    .filter(|(_, it_does)| *it_does)
                    .map(|(place, _)| place.to_owned()),
            )
            .collect()
    }

    /// What starts the server, under `guard`: in the folder `empty`, or in the
    /// one that its block names, which counts from the project folder, with the
    /// drive's own environment and what `env` names.
    ///
    /// # Errors
    ///
    /// When its program is not on the `PATH`, when the folder is not there, or
    /// when its block gives none.
    fn command(
        &self,
        mut guard: Command,
        (project, empty): (&Path, &Path),
    ) -> Result<Command, String> {
        if let Some(why) = &self.unusable {
            return Err(why.clone());
        }
        let program = if self.program.contains('/') {
            PathBuf::from(&self.program)
        } else {
            let own = self.environment.get("PATH").map(std::ffi::OsString::from);
            let path = own.or_else(|| std::env::var_os("PATH")).unwrap_or_default();
            // Not in the project folder, where any file may take its name.
            let real = |path: &Path| std::fs::canonicalize(path).ok();
            let inside = |folder: &Path| {
                real(folder)
                    .zip(real(project))
                    .is_some_and(|(folder, project)| folder.starts_with(project))
            };
            let there = |program: &str| {
                std::env::split_paths(&path)
                    .filter(|folder| folder.is_absolute() && !inside(folder))
                    .map(|folder| folder.join(program))
                    .find(|program| program.is_file())
            };
            there(&self.program).ok_or_else(|| {
                // Somebody may have given the whole command in one text, and a
                // key may stand behind the first space.
                let mut words = self.program.split_whitespace();
                let first = words.next().unwrap_or_default();
                match words.next() {
                    None => format!("The program `{first}` was not found on the PATH."),
                    Some(_) if there(first).is_some() => format!(
                        "Its `command` is more than a program. Leave `{first}` there, and put \
                         what follows into its `args`."
                    ),
                    Some(_) => format!("The program `{first} …` was not found on the PATH."),
                }
            })?
        };
        let folder = self.folder.as_ref().map(|folder| project.join(folder));
        if let Some(folder) = folder.as_ref().filter(|folder| !folder.is_dir()) {
            let folder = folder.display();
            return Err(format!("Its `cwd` is a folder that is not there: {folder}"));
        }
        guard
            .arg(program)
            .args(&self.arguments)
            .current_dir(folder.as_deref().unwrap_or(empty))
            // What the drive tells itself is no business of a server's.
            .env_remove(crate::isolation::SCRUBBED)
            .env_remove(super::probe::SECRETS)
            .envs(&self.environment);
        Ok(guard)
    }

    /// The keys that the server is given: in its environment, and in its
    /// arguments, where the option before one names it. A password that is a
    /// word, and stands in plain sight beside it, is none: it would hide the name
    /// of a user or of a database everywhere.
    fn keys(&self) -> Keys {
        let (mut keys, mut plain) = (Vec::new(), vec![self.name.as_str(), &self.program]);
        let mut judged = |name: &str, value| {
            let before = keys.len();
            keys_in(name, value, &mut keys);
            if keys.len() == before {
                plain.push(value);
            }
        };
        for (name, value) in &self.environment {
            judged(name, value);
        }
        let option = |argument: &str| argument.starts_with('-');
        let mut before = "";
        for argument in &self.arguments {
            let named = option(before) && !option(argument);
            // `--header=Authorization: Bearer KEY`
            let own = argument.split_once('=').filter(|_| option(argument));
            let unnamed = (if named { before } else { "" }, argument.as_str());
            let (name, value) = own.unwrap_or(unnamed);
            judged(name, value);
            before = argument;
        }
        let words = plain
            .iter()
            .flat_map(|text| text.split(|c: char| !c.is_alphanumeric()));
        let words: BTreeSet<&str> = words.collect();
        let in_sight = |key: &str| key.chars().all(char::is_alphabetic) && words.contains(key);
        let keys = keys.iter().map(String::as_str).filter(|key| !in_sight(key));
        Keys(repeated(keys))
    }
}

/// A tool of a server.
#[derive(Debug)]
struct Offered {
    /// Its name, as the server has it.
    tool: String,
    /// What the server calls it for a person: a title, or else that name.
    title: String,
    /// The tool as the session's requests declare it.
    definition: ToolDefinition,
}

/// A server that was to start, and what came of it.
#[derive(Debug)]
struct Server {
    name: String,
    /// To the server. One that did not start is let go of at once.
    link: Option<Link>,
    /// The name and the version that its program gives for itself.
    program: Option<String>,
    program_version: Option<String>,
    /// Its tools, or why it did not start.
    offers: Result<Vec<Offered>, String>,
    /// The last lines that it wrote to its standard error, when it did not.
    said: Option<String>,
    /// It did not, and was still waited for when its time was over, or when the
    /// person stopped waiting.
    late: bool,
    keys: Keys,
}

/// About how many tokens the tools of `servers`, those of a session whose log is
/// read, added to each of its requests.
#[must_use]
pub fn tokens_of(servers: &[log::McpServer]) -> u64 {
    let offered = servers
        .iter()
        .filter_map(|server| server.offers.as_ref().ok());
    offered.map(|tools| tools.tokens).sum()
}

/// The servers of a session.
#[derive(Debug, Default)]
pub struct Servers {
    all: Vec<Server>,
    /// How long a call may take.
    to_answer: Duration,
}

/// A server that stopped while its session ran.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gone {
    /// Its name.
    pub server: String,
    /// Its exit status, when it exited.
    pub exit: Option<u64>,
    /// The last lines that it wrote to its standard error.
    pub said: Option<String>,
}

/// What came of a call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Called {
    /// What the model is shown of it, and whether it failed.
    Shown(String, bool),
    /// It was stopped.
    Stopped,
    /// Its arguments are no JSON object, so nothing was called.
    NotAnObject,
    /// Its server had stopped before, so nothing was called.
    Gone,
}

/// Whether the person who tries the servers has stopped waiting for them.
pub type Stop<'a> = &'a (dyn Fn() -> bool + Sync);

impl Servers {
    /// Start each of `named` under what `guard` begins
    /// ([`super::mcp_link::guard`]), and ask all of them at once for their
    /// tools. One that does not start says why, and holds up no other.
    /// `folders` are the project folder, and an empty one that nobody else
    /// writes in.
    #[must_use]
    pub fn start(named: &[Named], guard: &dyn Fn() -> Command, folders: (&Path, &Path)) -> Self {
        Self::start_within(named, guard, folders, (TO_START, TO_ANSWER), &|| false)
    }

    /// [`Self::start`] for a person who tries them. Each has the time that a
    /// sign-in takes, and the waiting ends when `stop` says so.
    #[must_use]
    pub fn tried(
        named: &[Named],
        guard: &dyn Fn() -> Command,
        folders: (&Path, &Path),
        stop: Stop<'_>,
    ) -> Self {
        Self::start_within(named, guard, folders, (TO_SIGN_IN, TO_ANSWER), stop)
    }

    fn start_within(
        named: &[Named],
        guard: &dyn Fn() -> Command,
        folders: (&Path, &Path),
        (to_start, to_answer): (Duration, Duration),
        stop: Stop<'_>,
    ) -> Self {
        let until = Instant::now() + to_start;
        let mut servers: Vec<Server> = std::thread::scope(|scope| {
            let begun: Vec<_> = named
                .iter()
                .map(|named| {
                    let command = if named.left_out {
                        Err("The session was started without it.".to_owned())
                    } else {
                        named.command(guard(), folders)
                    };
                    let link = command.and_then(|command| {
                        // One may open a page in the browser as it starts.
                        if stop() {
                            return Err(unlisted(Unanswered::Stopped, to_start));
                        }
                        let failed = |why| format!("It could not be started: {why}.");
                        Link::open(command).map_err(failed)
                    });
                    scope.spawn(move || Server::begin(named, link, (until, to_start), stop))
                })
                .collect();
            let begun = begun.into_iter().zip(named);
            begun
                .map(|(server, named)| {
                    let failed = |_| Server::failed(named, "Its start failed.".to_owned());
                    server.join().unwrap_or_else(failed)
                })
                .collect()
        });
        let mut taken = BTreeSet::new();
        for server in &mut servers {
            for offered in server.offers.iter_mut().flatten() {
                let name = offered_as(&server.name, &offered.tool);
                // The tools of two servers may come to the same name.
                let again = (2..).map(|n| format!("{}_{n}", shortened(&name, 5)));
                let free = std::iter::once(name.clone())
                    .chain(again)
                    .find(|name| !taken.contains(name));
                offered.definition.name = free.unwrap_or(name);
                taken.insert(offered.definition.name.clone());
            }
        }
        Self {
            all: servers,
            to_answer,
        }
    }

    /// The servers' tools, as a session's requests declare them.
    #[must_use]
    pub fn definitions(&self) -> Vec<ToolDefinition> {
        let offered = self
            .all
            .iter()
            .filter_map(|server| server.offers.as_ref().ok());
        offered
            .flatten()
            .map(|offered| offered.definition.clone())
            .collect()
    }

    /// The servers, as a log's start names them.
    #[must_use]
    pub fn logged(&self) -> Vec<log::McpServer> {
        self.all
            .iter()
            .map(|server| log::McpServer {
                name: server.name.clone(),
                program: server.program.clone(),
                program_version: server.program_version.clone(),
                offers: match &server.offers {
                    Ok(offered) => {
                        let kept = kept(offered);
                        Ok(log::McpTools {
                            names: offered
                                .iter()
                                .map(|offered| offered.definition.name.clone())
                                .collect(),
                            titles: offered.iter().map(|it| it.title.clone()).collect(),
                            tokens: tokens(&kept),
                            sha256: crate::digest::sha256_hex(kept.as_bytes()),
                        })
                    }
                    Err(why) => Err(why.clone()),
                },
                said: server.said.clone(),
            })
            .collect()
    }

    /// The definitions of each server's tools, as a recording keeps them, each
    /// with its media type.
    #[must_use]
    pub fn kept(&self) -> Vec<(Vec<u8>, String)> {
        let offered = self
            .all
            .iter()
            .filter_map(|server| server.offers.as_ref().ok());
        offered
            .map(|offered| (kept(offered).into_bytes(), KEPT_AS.to_owned()))
            .collect()
    }

    /// About how many tokens the definitions add to each request.
    #[must_use]
    pub fn tokens(&self) -> u64 {
        let offered = self
            .all
            .iter()
            .filter_map(|server| server.offers.as_ref().ok());
        offered.map(|offered| tokens(&kept(offered))).sum()
    }

    /// Why no session works with them in a context window of `window` tokens,
    /// which has room for about `room` tokens of their tools
    /// ([`super::session::room_for_tools`]), in sentences for the operator.
    /// `None` when they fit. It names no flag, since the desktop app shows it.
    #[must_use]
    pub fn crowding(&self, window: u64, room: u64) -> Option<String> {
        let number = |tokens: u64| with_separators(usize::try_from(tokens).unwrap_or(usize::MAX));
        let each: Vec<String> = self
            .all
            .iter()
            .filter_map(|server| Some((&server.name, tokens(&kept(server.offers.as_ref().ok()?)))))
            .map(|(name, tokens)| format!("`{name}` {}", number(tokens)))
            .collect();
        let all = self.tokens();
        let has = match room {
            0 => "no room for tools".to_owned(),
            room => format!("room for about {} tokens of tools", number(room)),
        };
        (all > room).then(|| {
            format!(
                "The tools of the MCP servers leave the model too little room to work in. They \
                 add about {} tokens to every request ({}). The context window is {} tokens, and \
                 beside the rest of a request it has {has}. Leave a server out, or take a model \
                 with a larger window.",
                number(all),
                each.join(", "),
                number(window)
            )
        })
    }

    /// Whether `name` is a tool of one of them.
    #[must_use]
    pub fn offer(&self, name: &str) -> bool {
        self.found(name).is_some()
    }

    fn found(&self, name: &str) -> Option<(&Server, &Offered)> {
        self.all.iter().find_map(|server| {
            let offered = server.offers.as_ref().ok()?;
            let named = offered
                .iter()
                .find(|offered| offered.definition.name == name);
            Some((server, named?))
        })
    }

    /// What a question says of a call to the tool that is offered as `name`,
    /// before it is made. `None` when no server offers one.
    ///
    /// # Errors
    ///
    /// What came of the call, where it cannot be made.
    #[must_use]
    pub fn ahead(&self, name: &str, arguments: &str) -> Option<Result<About, Called>> {
        let (server, offered) = self.found(name)?;
        let can = taken(server.link.as_ref()?, arguments);
        Some(can.map(|_| About::Tool(server.name.clone(), offered.title.clone())))
    }

    /// Call the tool that is offered as `name` with `arguments`, until `stop`
    /// says so. `None` when no server offers one.
    #[must_use]
    pub fn call(&self, name: &str, arguments: &str, stop: &dyn Fn() -> bool) -> Option<Called> {
        let (server, offered) = self.found(name)?;
        let link = server.link.as_ref()?;
        Some(self.called((server, link), offered, arguments, stop))
    }

    fn called(
        &self,
        (server, link): (&Server, &Link),
        offered: &Offered,
        arguments: &str,
        stop: &dyn Fn() -> bool,
    ) -> Called {
        let arguments = match taken(link, arguments) {
            Ok(arguments) => arguments,
            Err(why) => return why,
        };
        let params = json!({"name": offered.tool, "arguments": arguments});
        let until = Instant::now() + self.to_answer;
        let failed = |why: String| Called::Shown(why, true);
        let hide = |said: &str| server.keys.hidden(said);
        match link.ask("tools/call", &params, until, stop) {
            Ok(result) => {
                let (text, wrong) = shown(&result, &offered.tool);
                Called::Shown(hide(&text), wrong)
            }
            Err(Unanswered::Stopped) => Called::Stopped,
            Err(Unanswered::Refused { message, .. }) => {
                failed(reported(&offered.tool, &hide(&message)))
            }
            Err(Unanswered::Gone) => failed(format!(
                "(the MCP server `{}` stopped before it answered this call. What the call was to \
                 do may be done, or a part of it.)\n",
                server.name
            )),
            Err(Unanswered::Late) => failed(format!(
                "(the MCP server `{}` did not answer this call within {}, and the call was given \
                 up. What it was to do may be done, or a part of it.)\n",
                server.name,
                in_words(self.to_answer)
            )),
            Err(Unanswered::Unreadable) => failed(format!(
                "(the MCP server `{}` answered this call, and its answer cannot be read. What the \
                 call was to do may be done.)\n",
                server.name
            )),
            Err(Unanswered::TooLong) => failed(format!(
                "(the MCP server `{}` answered this call with more than {} MiB, which is not \
                 read.)\n",
                server.name,
                LONGEST / (1024 * 1024)
            )),
        }
    }

    /// The server whose tool is offered as `name`, when it has stopped.
    #[must_use]
    pub fn stopped(&self, name: &str) -> Option<Gone> {
        let (server, _) = self.found(name)?;
        let gone = server.link.as_ref().is_some_and(Link::gone);
        gone.then(|| server.stopped())
    }

    /// How many servers there are.
    #[must_use]
    pub fn count(&self) -> usize {
        self.all.len()
    }

    /// Wait until the server at `at` stops by itself. `None` for one that did
    /// not start, and once the session lets go of it.
    #[must_use]
    pub fn until_gone(&self, at: usize) -> Option<Gone> {
        let server = self.all.get(at)?;
        server.link.as_ref()?.until_gone().then(|| server.stopped())
    }

    /// Let go of every server: each ends, with what it started
    /// ([`Self::until_ended`]).
    pub fn end(&self) {
        self.links().for_each(Link::let_go);
    }

    /// Wait until the servers that were let go of have ended. A session or a
    /// try that starts the same ones next may need what they hold, such as a
    /// port.
    pub fn until_ended(&self) {
        self.links().for_each(Link::until_ended);
    }

    /// How many of them have not ended.
    #[must_use]
    pub fn running(&self) -> usize {
        self.links().filter(|link| !link.ended()).count()
    }

    fn links(&self) -> impl Iterator<Item = &Link> {
        let links = self.all.iter().map(|server| server.link.as_ref());
        links.flatten()
    }

    /// The names of those that did not start and were still waited for when
    /// their time was over, or when the person stopped waiting. A session that
    /// starts them again waits again.
    pub fn late(&self) -> impl Iterator<Item = &str> {
        let late = self.all.iter().filter(|server| server.late);
        late.map(|server| server.name.as_str())
    }
}

/// A start that is refused drops the servers that it had started. They have
/// ended by then, as they have after a session ([`Servers::until_ended`]).
impl Drop for Servers {
    fn drop(&mut self) {
        self.end();
        self.until_ended();
    }
}

impl Server {
    /// `named`, which did not start, and `why`.
    fn failed(named: &Named, why: String) -> Self {
        Self {
            name: named.name.clone(),
            link: None,
            program: None,
            program_version: None,
            offers: Err(why),
            said: None,
            late: false,
            keys: named.keys(),
        }
    }

    /// Ask the server at the other end of `link` for its tools, until `until`,
    /// which comes `within` its start, or until `stop` says so.
    fn begin(
        named: &Named,
        link: Result<Link, String>,
        (until, within): (Instant, Duration),
        stop: Stop<'_>,
    ) -> Self {
        let mut server = Self::failed(named, String::new());
        let link = match link {
            Ok(link) => link,
            Err(why) => {
                // One that cannot be started has no use for more time.
                server.late = why == unlisted(Unanswered::Stopped, within);
                server.offers = Err(why);
                return server;
            }
        };
        match server.listed(&link, (until, within), stop) {
            Ok(offers) => server.offers = Ok(offers),
            Err(why) => {
                server.late = Instant::now() >= until || stop();
                server.offers = Err(server.of_itself(&why));
                server.said = server.last_words(&link);
                link.let_go();
            }
        }
        server.link = Some(link);
        server
    }

    /// The server's first exchange: what it says of itself, and its tools; or
    /// why it does not list them.
    fn listed(
        &mut self,
        link: &Link,
        (until, within): (Instant, Duration),
        stop: Stop<'_>,
    ) -> Result<Vec<Offered>, String> {
        let ask = |method: &str, params: Value| link.ask(method, &params, until, stop);
        let hello = json!({
            "protocolVersion": PROTOCOLS[0],
            "capabilities": {},
            "clientInfo": {"name": "diet-drive", "version": env!("CARGO_PKG_VERSION")},
        });
        let hello = ask("initialize", hello).map_err(|why| unlisted(why, within))?;
        let said = |key: &str| Some(self.of_itself(hello["serverInfo"][key].as_str()?));
        (self.program, self.program_version) = (said("name"), said("version"));
        let speaks = hello["protocolVersion"].as_str().unwrap_or("no version");
        if !PROTOCOLS.contains(&speaks) {
            return Err(format!(
                "It speaks MCP {speaks}, which this program does not know."
            ));
        }
        link.tell("notifications/initialized", &json!({}));
        let mut offered: Vec<Offered> = Vec::new();
        let mut page = json!({});
        loop {
            let tools = match ask("tools/list", page) {
                // A server may offer something else than tools.
                Err(Unanswered::Refused { code: -32601, .. }) => break,
                tools => tools.map_err(|why| unlisted(why, within))?,
            };
            for tool in tools["tools"].as_array().into_iter().flatten() {
                let Some(name) = tool["name"].as_str() else {
                    continue;
                };
                let description = tool["description"].as_str().unwrap_or_default();
                // It had its place among the annotations first.
                let titles = [&tool["title"], &tool["annotations"]["title"]];
                let titles = titles.iter().filter_map(|title| title.as_str());
                let title = titles
                    .map(|title| title.split_whitespace().collect::<Vec<_>>().join(" "))
                    .find(|title| !title.is_empty());
                offered.push(Offered {
                    tool: name.to_owned(),
                    title: self.of_itself(title.as_deref().unwrap_or(name)),
                    definition: ToolDefinition {
                        name: name.to_owned(),
                        description: Some(self.keys.hidden(description)),
                        schema: parameters(&tool["inputSchema"], &self.keys),
                    },
                });
            }
            // Some end with an empty one.
            match tools["nextCursor"].as_str() {
                None | Some("") => break,
                Some(next) => page = json!({"cursor": next}),
            }
        }
        Ok(offered)
    }

    /// What the server `said` of itself, as the log holds it.
    fn of_itself(&self, said: &str) -> String {
        self.keys.hidden(said).chars().take(SAID).collect()
    }

    /// The last lines that the server wrote to its standard error.
    fn last_words(&self, link: &Link) -> Option<String> {
        let said: Vec<String> = link
            .said()
            .iter()
            .map(|line| self.of_itself(line))
            .collect();
        Some(said.join("\n")).filter(|said| !said.is_empty())
    }

    /// The server, which has stopped.
    fn stopped(&self) -> Gone {
        let link = self.link.as_ref();
        Gone {
            server: self.name.clone(),
            exit: link.and_then(Link::exit),
            said: link.and_then(|link| self.last_words(link)),
        }
    }
}

/// The `arguments` of a call that the server at `link` can be asked for: an
/// object, and a server that is there. Else what came of the call.
fn taken(link: &Link, arguments: &str) -> Result<Value, Called> {
    // Some models send nothing at all for a tool that takes nothing.
    let given = match arguments.trim() {
        "" => Ok(json!({})),
        given => serde_json::from_str::<Value>(given),
    };
    let Some(arguments) = given.ok().filter(Value::is_object) else {
        return Err(Called::NotAnObject);
    };
    if link.gone() {
        return Err(Called::Gone);
    }
    Ok(arguments)
}

/// Why a server that had `within` to start did not list its tools.
fn unlisted(why: Unanswered, within: Duration) -> String {
    match why {
        Unanswered::Gone => "It stopped before it listed its tools.".to_owned(),
        Unanswered::Late => format!("It did not list its tools within {}.", in_words(within)),
        Unanswered::Stopped => "It had not listed its tools when you stopped waiting.".to_owned(),
        Unanswered::TooLong => {
            format!("It sent more than {} MiB at once.", LONGEST / (1024 * 1024))
        }
        Unanswered::Unreadable => "Its answer cannot be read.".to_owned(),
        Unanswered::Refused { message, .. } => format!("It refused to start: {message}"),
    }
}

/// `limit` as a sentence has it.
fn in_words(limit: Duration) -> String {
    match limit.as_secs() {
        seconds if seconds >= 120 => format!("{} minutes", seconds / 60),
        seconds => format!("{seconds} seconds"),
    }
}

/// The name that `tool` of `server` is offered as, Qwen Code's: where a model
/// server would refuse it, with `_` in the place of each other character, and
/// shortened, with a digest of the whole.
fn offered_as(server: &str, tool: &str) -> String {
    let whole = format!("{SERVERS_TOOL}{server}__{tool}");
    let taken = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    if whole.len() <= LONGEST_NAME && whole.chars().all(taken) {
        return whole;
    }
    let digest = whole.encode_utf16().fold(2_166_136_261_u32, |hash, unit| {
        (hash ^ u32::from(unit)).wrapping_mul(16_777_619)
    });
    let safe: String = whole
        .encode_utf16()
        .map(|unit| char::from_u32(unit.into()).filter(|c| taken(*c)))
        .map(|taken| taken.unwrap_or('_'))
        .collect();
    format!("{}_{}", shortened(&safe, 8), base36(digest))
}

/// `name`, which is ASCII, with room for `more` characters after it.
fn shortened(name: &str, more: usize) -> &str {
    &name[..name.len().min(LONGEST_NAME - more)]
}

/// `number` in base 36, of seven digits.
fn base36(mut number: u32) -> String {
    let mut digits = [b'0'; 7];
    for digit in digits.iter_mut().rev() {
        *digit = b"0123456789abcdefghijklmnopqrstuvwxyz"[(number % 36) as usize];
        number /= 36;
    }
    digits.iter().map(|digit| char::from(*digit)).collect()
}

/// A tool's parameters as a request declares them: the server's own schema,
/// an object's with its properties, in the values that a log can hold. That
/// leaves a `null` out, which a schema has where a parameter may be left out,
/// and writes a number without an exponent. A schema of anything but an object
/// is no tool's, and a model server may refuse each request that has one, so
/// the tool takes no parameters then.
fn parameters(schema: &Value, keys: &Keys) -> spelled::Value {
    let of_an_object = match &schema["type"] {
        Value::Null => true,
        Value::Array(kinds) => kinds.iter().any(|kind| kind == "object"),
        kind => kind == "object",
    };
    let schema = Some(schema).filter(|schema| schema.is_object() && of_an_object);
    let mut members = match schema.and_then(|schema| spelling(schema, keys, 0)) {
        Some(spelled::Value::Object(members)) => members,
        _ => BTreeMap::new(),
    };
    let object = spelled::Value::String("object".to_owned());
    members.insert("type".to_owned(), object);
    if !matches!(members.get("properties"), Some(spelled::Value::Object(_))) {
        let none = spelled::Value::Object(BTreeMap::new());
        members.insert("properties".to_owned(), none);
    }
    spelled::Value::Object(members)
}

/// `value`, `deep` in its schema, as a log can hold it; nothing for a `null`.
fn spelling(value: &Value, keys: &Keys, deep: usize) -> Option<spelled::Value> {
    let next = |value| spelling(value, keys, deep + 1);
    Some(match value {
        Value::Null => return None,
        Value::Bool(flag) => spelled::Value::Boolean(*flag),
        Value::String(text) => spelled::Value::String(keys.hidden(text)),
        Value::Number(number) => {
            if let Some(whole) = number.as_i64() {
                return Some(spelled::Value::Integer(whole));
            }
            let mut digits = number.as_f64()?.to_string();
            if !digits.contains('.') {
                digits.push_str(".0");
            }
            spelled::Value::Decimal(spelled::Decimal::new(&digits)?)
        }
        // A schema that says nothing takes anything.
        Value::Object(_) | Value::Array(_) if deep >= DEEPEST => {
            spelled::Value::Object(BTreeMap::new())
        }
        Value::Object(members) => spelled::Value::Object(
            members
                .iter()
                .filter_map(|(key, value)| {
                    let value = match value {
                        // As PHP writes an object with no members.
                        Value::Array(none) if key == "properties" && none.is_empty() => {
                            Some(spelled::Value::Object(BTreeMap::new()))
                        }
                        value => next(value),
                    };
                    Some((keys.hidden(key), value?))
                })
                .collect(),
        ),
        Value::Array(items) => spelled::Value::Array(items.iter().filter_map(next).collect()),
    })
}

/// The definitions of a server's tools as a recording keeps them: one to a
/// line, in their order.
fn kept(offered: &[Offered]) -> String {
    let mut out = String::new();
    for Offered { definition, .. } in offered {
        let text = |text: &str| spelled::Value::String(text.to_owned());
        let mut members = BTreeMap::from([
            ("name".to_owned(), text(&definition.name)),
            ("parameters".to_owned(), definition.schema.clone()),
        ]);
        if let Some(description) = &definition.description {
            members.insert("description".to_owned(), text(description));
        }
        spelled::render(&spelled::Value::Object(members), &mut out);
        out.push('\n');
    }
    out
}

/// Whether sessions that were started with `one` and with `other` offer the
/// same tools of MCP servers.
#[must_use]
pub fn the_same(one: &[log::McpServer], other: &[log::McpServer]) -> bool {
    let offered = |servers: &[log::McpServer]| -> Vec<String> {
        let offers = servers
            .iter()
            .filter_map(|server| server.offers.as_ref().ok());
        offers
            .filter(|offers| !offers.names.is_empty())
            .map(|offers| offers.sha256.clone())
            .collect()
    };
    offered(one) == offered(other)
}

/// The definitions that [`Servers::kept`] kept as `text`; `None` when it is
/// not that.
#[must_use]
pub fn definitions_in(text: &str) -> Option<Vec<ToolDefinition>> {
    if text.is_empty() {
        return Some(Vec::new());
    }
    let read = spelled::objects(text).ok()?.into_iter();
    read.map(|mut members| {
        let mut text = |key: &str| match members.remove(key) {
            Some(spelled::Value::String(text)) => Some(text),
            _ => None,
        };
        let (name, description) = (text("name")?, text("description"));
        Some(ToolDefinition {
            name,
            description,
            schema: members.remove("parameters")?,
        })
    })
    .collect()
}

/// About how many tokens a request has more by the definitions in `kept`: a
/// third of the bytes that it sends them in. A message is estimated at a quarter
/// of its characters. But a chat template writes a definition as JSON or in
/// tags, which have more tokens than words have, and a letter that takes several
/// bytes is often a token of its own.
fn tokens(kept: &str) -> u64 {
    let around = r#"{"type":"function","function":}"#.len() * kept.lines().count();
    u64::try_from((kept.len() + around).div_ceil(3)).unwrap_or(u64::MAX)
}

/// What the model is shown of `result`, which `tool` returned, and whether the
/// tool reports an error with it.
fn shown(result: &Value, tool: &str) -> (String, bool) {
    let parts = result["content"].as_array();
    let parts = parts.map(|parts| parts.iter().map(|part| said(part, tool)));
    let mut text = parts.map_or_else(String::new, |parts| parts.collect::<Vec<_>>().join("\n"));
    let structured = &result["structuredContent"];
    if text.is_empty() && !structured.is_null() {
        text = structured.to_string();
    }
    if result["isError"] == true {
        return (reported(tool, &text), true);
    }
    (text, false)
}

/// An error that `tool` reports as `text`, as the model is told of it.
fn reported(tool: &str, text: &str) -> String {
    if text.trim().is_empty() {
        format!("MCP tool '{tool}' reported an error.")
    } else {
        format!("MCP tool '{tool}' reported an error: {text}")
    }
}

/// One part of a result as text: the text it is, or what it is.
fn said(part: &Value, tool: &str) -> String {
    let text = |value: &Value| value.as_str().map(str::to_owned);
    let kind = part["type"].as_str().unwrap_or("unknown");
    let resource = &part["resource"];
    let unshown = |what: &str, held: &Value, data: &Value| {
        let kind = held["mimeType"]
            .as_str()
            .unwrap_or("application/octet-stream");
        let bytes = with_separators(bytes_of(data.as_str().unwrap_or_default()));
        format!(
            "[Tool '{tool}' provided {what} of the type {kind}, {bytes} bytes. It is not shown here.]"
        )
    };
    match kind {
        "text" => text(&part["text"]).unwrap_or_default(),
        "image" => unshown("an image", part, &part["data"]),
        "audio" => unshown("audio", part, &part["data"]),
        "resource" => text(&resource["text"])
            .unwrap_or_else(|| unshown("a resource", resource, &resource["blob"])),
        "resource_link" => {
            let uri = part["uri"].as_str().unwrap_or_default();
            let named = part["title"].as_str().or_else(|| part["name"].as_str());
            format!("Resource Link: {} at {uri}", named.unwrap_or(uri))
        }
        _ => {
            format!("[Tool '{tool}' provided content of the kind '{kind}'. It is not shown here.]")
        }
    }
}

/// `message`, the result of a call of `tool`, as a step that a rebuild of the
/// context keeps collapsed carries it. For a tool of the session's own that is
/// [`crate::meditation::render::collapsed`]'s, which sends the model to the same
/// call again. A server's tool may do more than show something: the call would
/// write a second note. So the line for its result names the file that holds
/// it, in the folder `kept_in` where the session keeps one ([`kept_at`]).
///
/// Where a result is `unseen`, the server refused its image, and no line says that
/// the model has seen it: the words stay that it was sent.
#[must_use]
pub fn collapsed(
    tool: &str,
    message: &Message,
    (kept_in, unseen): (Option<&str>, bool),
) -> Message {
    if !is_a_servers(tool) {
        let own = crate::meditation::render::collapsed;
        return if unseen {
            own(&without_images(message))
        } else {
            own(message)
        };
    }
    let mut rides = message.clone();
    let shown = &message.content;
    // The path may make the line of one that rode collapsed before a long one.
    let whole = !shown.starts_with(READ_ALREADY);
    if whole && shown.chars().count() > COLLAPSED_KEEPS_CHARS {
        let there = kept_at(shown, kept_in);
        let there = there.map(|path| format!(" It is kept whole in {path}."));
        rides.content = read_already(shown, &there.unwrap_or_default());
    }
    rides
}

/// Where the result `shown` of a server's tool is kept whole: where its own
/// notice says, when it was too long to show, and else in the folder `kept_in`
/// by its digest.
#[must_use]
pub fn kept_at(shown: &str, kept_in: Option<&str>) -> Option<String> {
    let saved = super::output::saved_at(shown).map(str::to_owned);
    let digest = || crate::digest::sha256_hex(shown.as_bytes());
    saved.or_else(|| Some(format!("{}/{}", kept_in?, digest())))
}

/// Whether a server's tool is offered under `name`, in this session or in one
/// before it.
#[must_use]
pub fn is_a_servers(name: &str) -> bool {
    name.starts_with(SERVERS_TOOL)
}

/// How many bytes `base64` holds.
fn bytes_of(base64: &str) -> usize {
    let digits = base64.bytes().filter(|byte| !byte.is_ascii_whitespace());
    digits.filter(|byte| *byte != b'=').count() * 3 / 4
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// What the test's own server is started with
    /// (`tests/fixtures/mcp-server.py`), and what it is given.
    fn stand_in(arguments: &[&str], environment: &[(&str, &str)]) -> Value {
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/mcp-server.py");
        let arguments: Vec<&str> = ["-I", script].iter().chain(arguments).copied().collect();
        let environment: BTreeMap<&str, &str> = environment.iter().copied().collect();
        json!({"command": "python3", "args": arguments, "env": environment})
    }

    fn block(servers: &Value) -> Vec<Named> {
        named(&json!({"mcpServers": servers}).to_string()).expect("a block")
    }

    /// `servers` as they start for the project folder `project`, with no guard
    /// over them, given `limits` to start and to answer a call.
    fn started(servers: &Value, project: &Path, limits: (Duration, Duration)) -> Servers {
        let guard = || Command::new("/usr/bin/env");
        Servers::start_within(&block(servers), &guard, (project, project), limits, &never)
    }

    const LONG: (Duration, Duration) = (TO_START, TO_ANSWER);

    fn never() -> bool {
        false
    }

    fn folder(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("diet-mcp-servers-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("a folder");
        std::fs::canonicalize(folder).expect("a path")
    }

    /// The block as the page of a server gives it. A server that is off is
    /// left out, keys that this program does not use are passed over, and the
    /// servers stand in the order of their names.
    #[test]
    fn a_block_names_the_servers_that_are_on() {
        let text = json!({"mcpServers": {
            "web": {"type": "stdio", "command": "npx", "args": ["-y", "web-mcp"], "timeout": 60},
            "notes": {"command": "/opt/notes", "env": {"LEVEL": "info"}, "cwd": "/tmp"},
            "old": {"command": "old", "disabled": true},
            "older": {"url": "https://a.test/mcp", "enabled": false},
        }, "inputs": []})
        .to_string();
        let servers = named(&text).expect("a block");
        let names: Vec<&str> = servers.iter().map(|server| server.name.as_str()).collect();
        assert_eq!(names, ["notes", "web"]);
        assert_eq!(servers[0].program, "/opt/notes");
        assert_eq!(servers[0].folder.as_deref(), Some("/tmp"));
        assert_eq!(servers[1].arguments, ["-y", "web-mcp"]);
        assert_eq!(named(r#"{"mcpServers": {}}"#), Ok(Vec::new()));
    }

    /// Some pages give what stands inside the block. VS Code gives it under a
    /// name of its own, which may stand under another, and so does `OpenCode`,
    /// whose servers are written in another way too. A web page may put a hard
    /// space where one was.
    #[test]
    fn a_block_is_read_as_it_is_meant() {
        let whole = r#"{"mcpServers": {"notes":
            {"command": "notes", "args": ["-y"], "env": {"LEVEL": "info"}}}}"#;
        let whole = named(whole).expect("a block");
        let notes = r#""notes": {"command": "notes", "args": ["-y"], "env": {"LEVEL": "info"}}"#;
        let of_opencode = r#""notes": {"type": "local", "command": ["notes", "-y"],
            "environment": {"LEVEL": "info"}, "enabled": true}"#;
        for text in [
            format!("{{{notes}}}"),
            notes.to_owned(),
            format!("\n  {notes},\n"),
            format!("{{\"servers\": {{{notes}}}, \"inputs\": []}}"),
            format!("{{\"mcp\": {{\"inputs\": [], \"servers\": {{{notes}}}}}}}"),
            format!("{{\"$schema\": \"a\", \"mcp\": {{{of_opencode}}}, \"model\": \"b\"}}"),
            format!("{{{of_opencode}}}"),
            format!("{{{}}}", notes.replace(' ', "\u{a0}")),
        ] {
            assert_eq!(named(&text).as_ref(), Ok(&whole), "{text}");
        }
        // One may have the name that others put around their servers.
        let named_so = named(r#"{"mcp": {"command": "notes"}}"#).expect("a block");
        assert_eq!((named_so[0].name.as_str(), named_so.len()), ("mcp", 1));
    }

    /// The desktop app reads a block too, for the names that it shows and to add
    /// one to another (`servers_in` in `exercise/src-tauri/src/setup.rs`), and to
    /// show what a server of a project's file runs (`Server::of` in
    /// `recommended.rs` there). Tests there read the same examples.
    #[test]
    fn each_example_names_the_servers_that_are_on() {
        let examples = include_str!("../../tests/fixtures/mcp-blocks.json");
        let examples: Vec<Value> = serde_json::from_str(examples).expect("the examples");
        for example in examples {
            let text = example["text"].as_str().expect("a text");
            let servers = named(text).ok();
            let names = servers.as_ref().map(|servers| {
                let names = servers.iter().map(|server| server.name.as_str());
                names.collect::<Vec<_>>()
            });
            assert_eq!(json!(names), example["servers"], "{text}");
            // The program with its arguments, and nothing for one that no session starts.
            let runs = |server: &Named| {
                let program = Some(server.program.clone()).filter(|_| server.unusable.is_none());
                let words = program.into_iter().chain(server.arguments.clone());
                words.collect::<Vec<_>>()
            };
            let runs: Vec<_> = servers.iter().flatten().map(runs).collect();
            let said = example.get("runs").cloned().unwrap_or(json!([]));
            assert_eq!(json!(runs), said, "{text}");
        }
    }

    /// A text that is not quite JSON says what to do about it, in words that a
    /// person who pasted it can use, and where, for the page to mark the place.
    #[test]
    fn a_text_that_is_not_quite_json_says_what_to_do_about_it() {
        for (text, says, from) in [
            (
                "{\n  \"mcpServers\": {\n    \"é\": {\"command\": \"x\",}\n  }\n}",
                "Take out the comma before the marked place (line 3, column 26).",
                "}\n  }\n}",
            ),
            (
                "{\"notes\": {\"command\": \"x\"\n  \"args\": []}}",
                "Put a comma or `}` before the marked place (line 2, column 3).",
                "\"args\": []}}",
            ),
            (
                "{\"notes\": {\"args\": [\"x\" \"y\"]}}",
                "Put a comma or `]` before the marked place (line 1, column 25).",
                "\"y\"]}}",
            ),
            (
                "{\"notes\" {}}",
                "Put a colon before the marked place (line 1, column 10).",
                "{}}",
            ),
            (
                "{\u{201c}notes\u{201d}: {}}",
                "Put the name at the marked place (line 1, column 2) into straight double quotes.",
                "\u{201c}notes\u{201d}: {}}",
            ),
            (
                "{\"notes\": {\"command\": x}}",
                "There is no value at the marked place (line 1, column 23). A text needs straight \
                 double quotes.",
                "x}}",
            ),
            (
                "{\"notes\": {\"command\": \"x\ny\"}}",
                "Take out the line break before the marked place (line 2, column 1).",
                "y\"}}",
            ),
            (
                r#"{"notes": {"command": "C:\Notes"}}"#,
                "Write the backslash before the marked place (line 1, column 27) twice.",
                "Notes\"}}",
            ),
            (
                "{\n  // The notes.\n  \"notes\": {}}",
                "Take out the comment at the marked place (line 2, column 3).",
                "// The notes.\n  \"notes\": {}}",
            ),
            (
                "{\"mcpServers\": {\n  \"notes\": {\"command\": \"x\"}",
                "Its end is missing. Copy all of it, up to its last brace.",
                "",
            ),
            (
                "{\"notes\": {\"command\": \"x\"}}\n{\"web\": {\"command\": \"y\"}}",
                "The block ends before the marked place (line 2, column 1). Put all servers into \
                 one block.",
                "{\"web\": {\"command\": \"y\"}}",
            ),
            (
                "{\"notes\": {\"timeout\": 01}}",
                "It breaks at the marked place (line 1, column 24): invalid number.",
                "1}}",
            ),
            // One without braces is counted as the person sees it, and a hard
            // space as the space that it is read as.
            (
                "\"notes\":\u{a0}{\"command\": \"x\",}",
                "Take out the comma before the marked place (line 1, column 26).",
                "}",
            ),
            (
                "\"notes\": {\"command\": \"x\"",
                "Its end is missing. Copy all of it, up to its last brace.",
                "",
            ),
        ] {
            let Unread { why, at } = named(text).expect_err(text);
            assert_eq!(why, format!("This is not valid JSON. {says}"));
            let units: Vec<u16> = text.encode_utf16().skip(at.expect("a place")).collect();
            assert_eq!(String::from_utf16_lossy(&units), from, "{text}");
        }
        // A command is none of it, and is no block either.
        assert_eq!(named("npx -y notes-mcp"), Err(NO_BLOCK.to_owned().into()));
    }

    /// What is no such block is refused in a sentence, which shows nothing of
    /// it.
    #[test]
    fn a_refused_block_shows_nothing_of_itself() {
        let key = "a-key-of-theirs";
        for (text, says) in [
            (
                format!("{{\"mcpServers\": {{\"notes\": \"{key}"),
                "This is not valid JSON",
            ),
            (
                format!("{{\"command\": \"{key}\", \"args\": []}}"),
                "begins with",
            ),
            (format!("{{\"mcpServers\": [\"{key}\"]}}"), "begins with"),
            (
                format!("{{\"mcp\": {{\"servers\": \"{key}\"}}}}"),
                "begins with",
            ),
            (format!("[\"{key}\"]"), "begins with"),
            (format!("npx {key}"), "begins with"),
            (
                format!("{{\"\\n{key}\": {{}}}}"),
                "a name that cannot be shown",
            ),
        ] {
            let why = named(&text).expect_err(&text).why;
            assert!(why.contains(says), "{says}: {why}");
            assert!(!why.contains(key), "{why}");
        }
        let servers = block(&json!({"notes": {"command": key, "args": [key], "env": {"K": key}}}));
        assert_eq!(format!("{servers:?}"), "[Named(\"notes\")]");
    }

    /// A server that no session can start says why itself, in a sentence that
    /// shows nothing of its block, and refuses none of the others.
    #[test]
    fn a_server_that_cannot_be_started_says_why_and_leaves_the_others() {
        let key = "a-key-of-theirs";
        let remote = "It is reached over the network, and a session starts only programs that run \
                      here. Put this in its place, with its address: {\"broken\": {\"command\": \
                      \"npx\", \"args\": [\"-y\", \"mcp-remote\", \"THE ADDRESS\"]}}";
        let whole = "It is reached over the network, and a session starts only programs that run \
                     here. Put this in its place: {\"broken\": {\"command\": \"npx\", \"args\": \
                     [\"-y\", \"mcp-remote\", \"https://notes.test/mcp\"]}}";
        let hidden = format!("https://notes.test/mcp?apiKey={key}");
        let no_command = "It names no `command`, which is the program to start.";
        for (server, says) in [
            (json!({"url": "https://notes.test/mcp"}), whole),
            (json!({"type": "remote", "url": hidden}), remote),
            (json!({"url": key}), remote),
            (json!({"type": "http", "httpUrl": key}), remote),
            (
                json!({"type": "sse", "headers": {"Authorization": key}}),
                remote,
            ),
            (json!({"args": [key]}), no_command),
            (json!({"type": "local", "command": []}), no_command),
            (json!({"type": "local", "command": ["", key]}), no_command),
            (json!({"command": " "}), no_command),
            (json!({"command": {"at": key}}), "Its `command` is no text."),
            (
                json!({"command": ["npx", 1]}),
                "Its `command` is no list of texts. Each needs double quotes.",
            ),
            (
                json!({"command": "npx", "args": [key, 1]}),
                "Its `args` is no list of texts. Each needs double quotes.",
            ),
            (
                json!({"command": "npx", "env": {"PORT": 8080, "KEY": key}}),
                "Its `env` is no object of texts. Each value needs double quotes.",
            ),
            (
                json!({"command": "npx", "env": [key]}),
                "Its `env` is no object of texts. Each value needs double quotes.",
            ),
            (
                json!({"command": "npx", "cwd": {"at": key}}),
                "Its `cwd` is no text.",
            ),
        ] {
            let servers = block(&json!({"broken": server, "notes": {"command": "notes"}}));
            assert_eq!(servers.len(), 2, "{server}");
            assert_eq!(servers[0].unusable.as_deref(), Some(says), "{server}");
            assert_eq!(servers[1].unusable, None);
            let folder = Path::new("/");
            let started = servers[0].command(Command::new("env"), (folder, folder));
            assert_eq!(started.expect_err("it says why"), says);
        }
    }

    /// Where a placeholder still stands in a block is named, once for a place
    /// and with nothing of what stands there. A program is named as far as it is
    /// one, since a key may follow it.
    #[test]
    fn what_nobody_filled_in_is_named_by_its_place() {
        let servers = block(&json!({
            "docker": {"command": "docker", "args": ["run", "-e", "TOKEN", "--x=${input:x}", "${Y}"],
                "env": {"TOKEN": "${input:token}", "LEVEL": "info", "HOME_OF": "~/${USER}/x"}},
            "github": {"command": "gh", "args": ["--key", " <A KEY> "], "env": {"PAT": "<YOUR_TOKEN>"}},
            "opencode": {"command": ["notes", "--key={env:KEY}"], "environment": {"LEVEL": "{env:}"}},
            "local": {"command": "${ROOT}/notes", "cwd": "${workspaceFolder}"},
            "notes": {"command": "notes", "args": ["$HOME", "${}", "{TOKEN}", "$ {X}", "<>",
                "<b>bold</b>", "a <TOKEN>", "YOUR_TOKEN"]},
        }));
        let places: Vec<Vec<String>> = servers.iter().map(Named::unfilled).collect();
        assert_eq!(places[0], ["env.HOME_OF", "env.TOKEN", "args"]);
        assert_eq!(places[1], ["env.PAT", "args"]);
        assert_eq!(places[2], ["command", "cwd"]);
        assert!(places[3].is_empty(), "{places:?}");
        assert_eq!(places[4], ["args"]);
        let folder = Path::new("/no-project");
        for (program, says) in [
            (
                "no-such-program",
                "The program `no-such-program` was not found on the PATH.",
            ),
            (
                "no-such-program --key a-key",
                "The program `no-such-program …` was not found on the PATH.",
            ),
            (
                "sh -c a-key",
                "Its `command` is more than a program. Leave `sh` there, and put what follows \
                 into its `args`.",
            ),
        ] {
            let servers = block(&json!({"notes": {"command": program}}));
            let started = servers[0].command(Command::new("env"), (folder, folder));
            assert_eq!(started.expect_err("it is not there"), says);
        }
        let nowhere = json!({"notes": {"command": "sh", "cwd": "no/such/folder"}});
        let started = block(&nowhere)[0].command(Command::new("env"), (folder, folder));
        assert_eq!(
            started.expect_err("it is not there"),
            "Its `cwd` is a folder that is not there: /no-project/no/such/folder"
        );
    }

    /// The names expected here are the ones that Qwen Code's own functions give
    /// (`packages/core/src/utils/tool-name-utils.ts` at `c0c697c8`).
    #[test]
    fn a_name_that_a_model_server_would_refuse_is_offered_as_qwen_code_offers_it() {
        let long = "a-server-with-a-long-name";
        for (server, tool, name) in [
            ("my-notes", "find_one", "mcp__my-notes__find_one"),
            ("my notes", "find", "mcp__my_notes__find_1tw2c0r"),
            (
                "notes",
                "notes.find/all",
                "mcp__notes__notes_find_all_0vbehve",
            ),
            (
                "B\u{fc}ro \u{1f5d2}",
                "suche",
                "mcp__B_ro_____suche_128x8b5",
            ),
            (
                long,
                "and_a_tool_with_a_long_name_as_well",
                "mcp__a-server-with-a-long-name__and_a_tool_with_a_long__15ua1cc",
            ),
            (
                long,
                "and_a_tool_with_a_long_name_as_wells",
                "mcp__a-server-with-a-long-name__and_a_tool_with_a_long__193ybzh",
            ),
        ] {
            assert_eq!(offered_as(server, tool), name);
            // A call of it goes back under the same name.
            assert_eq!(crate::client::arguments::a_name(name), name);
        }
    }

    /// The tools of two servers may come to the same name. The second then has
    /// a number after it, and a call to it goes to its own server.
    #[test]
    fn two_tools_never_have_one_name() {
        let folder = folder("names");
        let servers = json!({
            "my": stand_in(&[], &[("MORE", "notes__fail")]),
            "my__notes": stand_in(&[], &[]),
        });
        let servers = started(&servers, &folder, LONG);
        let names: Vec<String> = servers
            .definitions()
            .into_iter()
            .map(|tool| tool.name)
            .collect();
        assert_eq!(names.iter().collect::<BTreeSet<_>>().len(), 17, "{names:?}");
        let error = "MCP tool 'fail' reported an error: There is no such note.";
        assert_eq!(
            servers.call("mcp__my__notes__fail_2", "{}", &never),
            Some(Called::Shown(error.to_owned(), true))
        );
        let _ = std::fs::remove_dir_all(folder);
    }

    /// The parameters are the server's own, in the values that a log can hold,
    /// and an object's even where the server says less. They read back, however
    /// deep they nest.
    #[test]
    fn parameters_are_the_servers_own_and_read_back() {
        let none = Keys(Vec::new());
        let written = |schema: &Value| {
            let mut out = String::new();
            spelled::render(&parameters(schema, &none), &mut out);
            out
        };
        assert_eq!(
            written(&json!({"type": "object", "properties": {
                "at": {"type": ["string", "null"], "default": null},
                "of": {"enum": ["a", null], "maximum": 1e3, "minimum": -0.5, "default": 7},
            }, "required": ["at"]})),
            r#"{"properties":{"at":{"type":["string","null"]},"of":{"default":7,"enum":["a"],"maximum":1000.0,"minimum":-0.5}},"required":["at"],"type":"object"}"#
        );
        let bare = r#"{"properties":{},"type":"object"}"#;
        for schema in [
            Value::Null,
            json!({}),
            json!("text"),
            json!({"type": null}),
            json!({"type": "string", "maxLength": 9}),
            json!({"type": ["array", "null"], "items": {}}),
            json!({"type": "object", "properties": []}),
            json!({"type": "object", "properties": "none"}),
        ] {
            assert_eq!(written(&schema), bare, "{schema}");
        }
        assert_eq!(
            written(&json!({"type": ["object", "null"], "properties": {
                "in": {"type": "object", "properties": []},
            }})),
            r#"{"properties":{"in":{"properties":{},"type":"object"}},"type":"object"}"#
        );
        let deep = (0..200).fold(
            json!({"type": "string"}),
            |inner, _| json!({"items": inner}),
        );
        let definition = ToolDefinition {
            name: "mcp__notes__find".to_owned(),
            description: Some("Finds \"a\" note.\nOr two.".to_owned()),
            schema: parameters(&deep, &none),
        };
        let offered = [Offered {
            tool: "find".to_owned(),
            title: "find".to_owned(),
            definition: definition.clone(),
        }];
        assert_eq!(definitions_in(&kept(&offered)), Some(vec![definition]));
        assert_eq!(definitions_in(&kept(&[])), Some(Vec::new()));
        assert_eq!(definitions_in("no definition\n"), None);
    }

    /// A result as the model is shown it. What is no text is named with its
    /// kind and its size, and an error is told as one.
    #[test]
    fn a_result_is_shown_as_text_and_the_rest_of_it_is_named() {
        let text = |text: &str| json!({"type": "text", "text": text});
        for (result, says, wrong) in [
            (
                json!({"content": [text("one"), text("two")]}),
                "one\ntwo",
                false,
            ),
            (
                json!({"content": [text("one")], "structuredContent": {"a": 1}}),
                "one",
                false,
            ),
            (
                json!({"content": [], "structuredContent": {"a": 1}}),
                r#"{"a":1}"#,
                false,
            ),
            (json!({"content": []}), "", false),
            (json!({}), "", false),
            (
                json!({"content": [{"type": "image", "mimeType": "image/png", "data": "QUJDREVGRw=="},
                    {"type": "audio", "data": "QUJD"}, {"type": "new"}]}),
                "[Tool 'find' provided an image of the type image/png, 7 bytes. It is not shown \
                 here.]\n[Tool 'find' provided audio of the type application/octet-stream, 3 \
                 bytes. It is not shown here.]\n[Tool 'find' provided content of the kind 'new'. \
                 It is not shown here.]",
                false,
            ),
            (
                json!({"content": [
                    {"type": "resource", "resource": {"uri": "a:1", "text": "a note"}},
                    {"type": "resource", "resource": {"uri": "a:2", "mimeType": "font/woff",
                        "blob": "A".repeat(6000)}},
                    {"type": "resource_link", "uri": "a:3", "name": "3", "title": "The third"},
                    {"type": "resource_link", "uri": "a:4", "name": "4"}]}),
                "a note\n[Tool 'find' provided a resource of the type font/woff, 4,500 bytes. It \
                 is not shown here.]\nResource Link: The third at a:3\nResource Link: 4 at a:4",
                false,
            ),
            (
                json!({"content": [text("no such note")], "isError": true}),
                "MCP tool 'find' reported an error: no such note",
                true,
            ),
            (
                json!({"isError": true}),
                "MCP tool 'find' reported an error.",
                true,
            ),
        ] {
            assert_eq!(shown(&result, "find"), (says.to_owned(), wrong), "{result}");
        }
    }

    /// A value that is a key by its name is hidden, however the block gives it:
    /// after an option, in a header, in JSON or in an address.
    #[test]
    fn a_key_is_hidden_however_a_block_gives_it() {
        let address = |user: &str, password: &str| {
            ["postgres://", user, ":", password, "@db.test/notes"].concat()
        };
        let headers = json!({"Authorization": "Bearer sk-a-tenth", "Version": "2022-06-28"});
        let more = json!({"X-Auth-Token": "sk-a-seventeenth"});
        let servers = block(&json!({"notes": {
            "command": "notes",
            "args": ["-y", "--api-key", "sk-a-first", "--token=sk-a-second", "-e",
                "NOTES_SECRET=sk-a-third", "--root", "/srv/notes", address("me", "sk-a-fourth"),
                "https://a.test/mcp?apiKey=sk-a-fifth", "--header",
                "Authorization: Bearer sk-a-sixth", "--header", "X-Auth-Token:sk-a-seventh",
                "--header", "Authorization:Bearer sk-a-thirteenth",
                "--header", "Authorization: ApiKey sk-a-fourteenth",
                "--header=Authorization: Splunk sk-a-fifteenth", format!("--headers={more}")],
            "env": {"NOTES_KEY": "sk-\"an\"-eighth", "GITHUB_PAT": "sk-a-ninth",
                "OPENAPI_MCP_HEADERS": headers.to_string(), "DB_PWD": "sk-an-eleventh",
                "AUTHORIZATION": "ApiKey sk-a-sixteenth",
                "DSN": "host=db.test;user=somebody;password=sk-a-twelfth",
                "LEVEL": "verbose", "AUTH": "on", "MAX_TOKENS": "4096",
                "GIT_AUTHOR_NAME": "A. Somebody", "PATH": "/usr/bin:/bin",
                "DB_USER_AND_NAME": address("postgres", "postgres")},
        }}));
        let keys = servers[0].keys();
        for number in [
            "a-first",
            "a-second",
            "a-third",
            "a-fourth",
            "a-fifth",
            "a-sixth",
            "a-seventh",
            "\"an\"-eighth",
            "a-ninth",
            "a-tenth",
            "an-eleventh",
            "a-twelfth",
            "a-thirteenth",
            "a-fourteenth",
            "a-fifteenth",
            "a-sixteenth",
            "a-seventeenth",
        ] {
            let key = format!("sk-{number}");
            assert_eq!(keys.hidden(&key), "[hidden]", "{key}");
            let sentence = format!("the token {key} was refused");
            assert_eq!(keys.hidden(&sentence), "the token [hidden] was refused");
        }
        assert_eq!(
            keys.hidden(r#"{"a":"sk-\"an\"-eighth"}"#),
            r#"{"a":"[hidden]"}"#
        );
        assert_eq!(
            keys.hidden(&address("me", "sk-a-fourth")),
            "postgres://[hidden]@db.test/notes"
        );
        let others = "on: 4096 verbose lines of https://a.test/mcp in /srv/notes, by A. Somebody \
                      and somebody, --api-key, 2022-06-28, db.test, postgres";
        assert_eq!(keys.hidden(others), others);
    }

    /// A password that is a word, and is the name of the user or of something else
    /// in the block too, stays, since it would hide that name everywhere. Any
    /// other is hidden, and so is one that is no word, wherever it stands again.
    #[test]
    fn a_password_that_is_a_word_in_plain_sight_is_not_hidden() {
        let hidden = |server: Value, said: &str| {
            let servers = block(&json!({"notes": server}));
            servers[0].keys().hidden(said)
        };
        let says = "The database postgres belongs to the role postgres.";
        for server in [
            json!({"command": "x", "env": {"PGPASSWORD": "postgres", "PGUSER": "postgres"}}),
            json!({"command": "npx", "args": ["-y", "@a/server-postgres", "--password=postgres"]}),
            json!({"command": "postgres-mcp", "env": {"PGPASSWORD": "postgres"}}),
        ] {
            assert_eq!(hidden(server, says), says);
        }
        for (server, key) in [
            (
                json!({"command": "x", "env": {"PGPASSWORD": "postgres"}}),
                "postgres",
            ),
            (
                json!({"command": "x", "args": ["a-key-of-1234"], "env": {"API_KEY": "a-key-of-1234"}}),
                "a-key-of-1234",
            ),
        ] {
            assert_eq!(hidden(server, key), "[hidden]");
        }
    }

    /// A password may stand in an address as it is, with what divides one there.
    /// A program that cannot read the address says it whole. One that can may
    /// say a password that was escaped as it was before. A port is none.
    #[test]
    fn a_password_in_an_address_is_hidden_whatever_it_holds() {
        let address = |scheme: &str, password: &str| {
            [
                scheme,
                "://me@corp:",
                password,
                "@db.test:5432/notes?mail=me%40a.test",
            ]
            .concat()
        };
        for scheme in ["postgres", "https"] {
            for (password, said) in [
                ("one-two-three", "one-two-three"),
                ("one/two?three", "one/two?three"),
                ("one@two#three", "one@two#three"),
                ("one;two, 'three", "one;two, 'three"),
                ("one%2Ftwo%40three", "one/two@three"),
                ("12345678", "12345678"),
            ] {
                let mut keys = Vec::new();
                keys_in("NOTES_DB", &address(scheme, password), &mut keys);
                let keys = Keys(repeated(keys.iter().map(String::as_str)));
                assert_eq!(
                    keys.hidden(&format!("cannot read {}", address(scheme, password))),
                    format!("cannot read {scheme}://[hidden]@db.test:5432/notes?mail=me%40a.test")
                );
                assert_eq!(keys.hidden(&format!("({said})")), "([hidden])");
            }
        }
        for address in [
            "https://a.test:8080/notes/@somebody/and-more@b.test",
            "https://a.test/@somebody/notes:and-more@b.test",
            "mongodb://one.test:27017,two.test:27017/notes",
            "http://[::1]:8080/notes/@somebody",
            &["ssh://somebody", "@a.test:2222/notes"].concat(),
        ] {
            let mut keys = Vec::new();
            keys_in("NOTES", address, &mut keys);
            assert!(keys.is_empty(), "{address}: {keys:?}");
        }
    }

    /// A key that no name tells of is known by its look, a long run of letters
    /// and digits with no words in it. A path stays whatever its name says, and
    /// so does an id. Of an address only the part that is a key goes. What
    /// follows a word there is an id.
    #[test]
    fn a_key_is_known_by_its_look_and_a_path_stays() {
        let drawn = "k7Hq2ZpX9vRt4LmW8sBn";
        let found = |name: &str, value: &str| {
            let mut keys = Vec::new();
            keys_in(name, value, &mut keys);
            keys
        };
        let none: [String; 0] = [];
        for value in [
            drawn.to_owned(),
            format!("part-{drawn}_and.more"),
            "3f2a9c01b7de4458a6c0e1f29b84d7aa".to_owned(),
        ] {
            assert_eq!(found("NOTES_SETTING", &value), [value.as_str()]);
        }
        for place in [
            "hooks.a.test/services/T0/KEY",
            "a.test/api/webhooks/1234/KEY",
            "a.test/IncomingWebhook/KEY",
            "a.test/api/mcp/KEY/sse",
            "a.test/s/KEY/mcp",
            "rpc.a.test/v2/KEY",
            "rpc.a.test/KEY",
            "a.test/with/key/KEY",
            "KEY@a.test/notes",
            "a.test/notes?sig=KEY",
            "a.test/notes#KEY=KEY",
        ] {
            let address = ["https://", &place.replace("KEY", drawn)].concat();
            assert!(
                found("NOTES_URL", &address).contains(&drawn.to_owned()),
                "{place}"
            );
        }
        for place in [
            "docs.a.test/spreadsheets/d/ID/edit?gid=0#gid=0",
            "drive.a.test/drive/folders/ID",
            "git.a.test/notes/notes-mcp/commit/ID",
            "git.a.test/api/v3/repos/notes/notes/git/commits/ID",
            "a.test/open?id=ID",
            "a.test/open?sheetId=ID&gid=0",
        ] {
            for id in [drawn, "3f2a9c01b7de4458a6c0e1f29b84d7aa3f2a9c01"] {
                let address = ["https://", &place.replace("ID", id)].concat();
                assert_eq!(found("NOTES_URL", &address), none, "{place}");
            }
        }
        for (name, value) in [
            ("MODEL", "claude-sonnet-4-5-20250929"),
            ("MODEL", "Qwen3-235B-A22B-Instruct-2507-FP8"),
            ("SPACE", "123e4567-e89b-12d3-a456-426614174000"),
            ("CLUSTER", "my-company-production-cluster-2"),
            ("DATABASE_ID", "3f2a9c01b7de4458a6c0e1f29b84d7aa"),
            ("NOTES", "Use the notes of today, and no others."),
            ("CREDENTIALS_FILE", "/usr/local/share/notes/service.json"),
            ("KEY_FOLDER", "~/3f2a9c01b7de4458a6c0e1f29b84d7aa/keys"),
            ("API_KEY_SERVER", "https://keys.a.test/v1/lookup"),
        ] {
            assert_eq!(found(name, value), none, "{name}={value}");
        }
        // No folder of the machine begins this one.
        let secret = "/k7Hq2Zp/X9vRt4";
        assert_eq!(found("SECRET", secret), [secret]);
    }

    /// The last twenty lines of a server's standard error are kept, with none
    /// that is empty: one that stops often says why before its last line.
    #[test]
    fn the_last_twenty_lines_of_a_server_are_kept() {
        let folder = folder("lines");
        let says = "for i in $(seq 1 30); do printf '  line %s\\n\\n' $i >&2; done; \
                    printf 'the last, %0600d' 0 >&2; exit 1";
        let servers = json!({"notes": {"command": "sh", "args": ["-c", says]}});
        let logged = started(&servers, &folder, LONG).logged();
        let said = logged[0].said.as_deref().expect("its last lines");
        let lines: Vec<&str> = said.lines().collect();
        assert_eq!((lines.len(), lines[0]), (20, "  line 12"));
        assert!(lines[19].starts_with("the last, 000"), "{said}");
        assert_eq!(lines[19].len(), 500, "a long line is cut");
        let _ = std::fs::remove_dir_all(folder);
    }

    /// The messages in the file `heard`, once `last` is among their methods.
    fn heard(heard: &Path, last: &str) -> Vec<Value> {
        let give_up = Instant::now() + Duration::from_secs(20);
        loop {
            let text = std::fs::read_to_string(heard).unwrap_or_default();
            let whole = text
                .split_inclusive('\n')
                .filter(|line| line.ends_with('\n'));
            let messages: Vec<Value> = whole
                .map(|line| serde_json::from_str(line).expect("JSON"))
                .collect();
            if messages.iter().any(|message| message["method"] == last) {
                return messages;
            }
            assert!(Instant::now() < give_up, "{last} never came: {messages:#?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// A server that does not list its tools in time does not start, is named as
    /// late, and its input ends. A call that is not answered in time is given up.
    /// The server is told so, and answers the next one.
    #[test]
    fn a_server_and_a_call_have_a_limit() {
        let folder = folder("limits");
        let (notes, slow) = (folder.join("notes"), folder.join("slow"));
        let servers = json!({
            "notes": stand_in(&[], &[("HEARD", &notes.to_string_lossy())]),
            "slow": stand_in(&["silent"], &[("HEARD", &slow.to_string_lossy())]),
        });
        let limits = (Duration::from_secs(5), Duration::from_millis(400));
        let servers = started(&servers, &folder, limits);
        let logged = servers.logged();
        assert!(logged[0].offers.is_ok(), "{logged:?}");
        assert_eq!(
            logged[1].offers,
            Err("It did not list its tools within 5 seconds.".to_owned())
        );
        assert_eq!(servers.late().collect::<Vec<_>>(), ["slow"]);
        heard(&slow, "the end");

        let called = servers.call("mcp__notes__wait", "{}", &never);
        let Some(Called::Shown(text, true)) = called else {
            panic!("{called:?}");
        };
        assert!(
            text.contains("did not answer this call within 0 seconds"),
            "{text}"
        );
        let called = servers.call("mcp__notes__echo", r#"{"text":"on"}"#, &never);
        assert_eq!(called, Some(Called::Shown("on".to_owned(), false)));
        servers.end();
        let heard = heard(&notes, "the end");
        let of = |method: &str| heard.iter().find(|message| message["method"] == method);
        let given_up = of("tools/call").expect("the call");
        let told = of("notifications/cancelled").expect("that it was given up");
        assert_eq!(told["params"]["requestId"], given_up["id"]);
        assert!(of("notifications/initialized").is_some());
        // What it asked was answered.
        assert!(
            heard.iter().any(|message| message["result"] == json!({})),
            "{heard:#?}"
        );
        let _ = std::fs::remove_dir_all(folder);
    }

    /// A person who tries the servers can stop waiting. The one that has said
    /// nothing by then is named as late, as one is whose time was over, and its
    /// input ends. One that was not started by then is not started at all, and is
    /// late too. One that cannot be started is not: more time would not help it.
    #[test]
    fn a_try_ends_when_the_person_stops_waiting() {
        let folder = folder("stopped");
        let slow = folder.join("slow");
        let given = [("HEARD", &*slow.to_string_lossy())];
        let named = block(&json!({
            "slow": stand_in(&["silent"], &given),
            "wrong": {"command": "no-such-mcp"},
        }));
        let guard = || Command::new("/usr/bin/env");
        let tried = |stop: Stop| {
            let servers = Servers::tried(&named, &guard, (&folder, &folder), stop);
            let whys = [
                "It had not listed its tools when you stopped waiting.",
                "The program `no-such-mcp` was not found on the PATH.",
            ];
            for (server, why) in servers.logged().into_iter().zip(whys) {
                assert_eq!(server.offers, Err(why.to_owned()));
            }
            assert_eq!(servers.late().collect::<Vec<_>>(), ["slow"]);
        };
        tried(&|| true);
        assert!(!slow.exists(), "it was started");
        // It has been asked by then.
        tried(&|| slow.exists());
        heard(&slow, "the end");
        let _ = std::fs::remove_dir_all(folder);
    }

    /// A session lets go of its servers as it ends, and not only as `serve`
    /// does: a long record is written in between. Nothing is logged after the
    /// end.
    #[test]
    fn a_session_ends_its_servers_as_it_ends() {
        use crate::client::stream::Canned;
        use crate::drive::session::tests::{deltas, template, wait_until};
        use crate::drive::session::{Event, Session, Settlement};
        let folder = folder("end");
        let notes = folder.join("notes");
        let servers = json!({"notes": stand_in(&[], &[("HEARD", &notes.to_string_lossy())])});
        let servers = started(&servers, &folder, LONG);
        let session = Session::open(Canned::new([deltas(&["hi"])]), template())
            .with_mcp_servers(servers, None);
        let running = |session: &Session<Canned>| {
            let status = session.status();
            let spelled::Value::Object(status) = status else {
                panic!("{status:?}");
            };
            status["mcp_servers"].clone()
        };
        assert_eq!(running(&session), spelled::Value::Integer(1));
        session.end(None).expect("ended");
        heard(&notes, "the end");
        session.until_mcp_servers_end();
        assert_eq!(running(&session), spelled::Value::Integer(0));
        let ended = |log: &[crate::drive::session::Logged]| {
            matches!(log.last(), Some(last) if matches!(last.event,
                Event::Settled { to: Settlement::Ended, .. }))
        };
        wait_until(&session, "the end", ended);
        std::thread::sleep(Duration::from_millis(300));
        assert!(ended(&session.events_from(0)));
        let _ = std::fs::remove_dir_all(folder);
    }

    /// Each way not to start has its sentence, with what the server says of it
    /// and without its key. None of these is late. One that has no tools starts.
    /// One that the operator leaves out is not started, and the log names it.
    #[test]
    fn a_server_that_does_not_start_says_why() {
        let folder = folder("ways");
        let given = [("NOTES_KEY", "a-key-of-theirs")];
        let servers = json!({
            "bare": stand_in(&["bare"], &given),
            "broken": stand_in(&["broken"], &given),
            "no-file": {"command": folder.join("none")},
            "old": stand_in(&["old"], &given),
            "refusing": stand_in(&["refusing"], &given),
        });
        let begun = started(&servers, &folder, LONG);
        assert_eq!(begun.late().next(), None);
        let logged = begun.logged();
        let bare = logged[0].offers.as_ref().expect("it starts");
        assert_eq!((bare.names.len(), bare.tokens), (0, 0));
        assert_eq!(logged[0].program.as_deref(), Some("stand-in[hidden]"));
        let whys: Vec<&str> = logged[1..]
            .iter()
            .map(|server| {
                server
                    .offers
                    .as_ref()
                    .expect_err("it does not start")
                    .as_str()
            })
            .collect();
        assert_eq!(whys[0], "It stopped before it listed its tools.");
        // `env` stands for the guard here, and says so itself.
        assert_eq!(whys[1], whys[0]);
        assert_eq!(
            whys[2],
            "It speaks MCP 2023-01-01, which this program does not know."
        );
        assert_eq!(
            whys[3],
            "It refused to start: Set NOTES_KEY first. [hidden]"
        );
        let said = logged[1].said.as_deref().unwrap_or_default();
        assert!(said.starts_with("It cannot start with broken "), "{said}");

        let heard = folder.join("heard");
        let servers = json!({
            "bare": stand_in(&["bare"], &[("HEARD", &heard.to_string_lossy())]),
            "broken": stand_in(&["broken"], &given),
        });
        let named = without(block(&servers), &["bare".to_owned()]).expect("one of them");
        let guard = || Command::new("/usr/bin/env");
        let logged = Servers::start(&named, &guard, (&folder, &folder)).logged();
        let why = "The session was started without it.".to_owned();
        assert_eq!(
            (logged[0].name.as_str(), &logged[0].offers),
            ("bare", &Err(why))
        );
        assert_eq!(logged[1].name, "broken");
        assert!(!heard.exists(), "it was started");
        let unknown = without(block(&servers), &["web".to_owned()]);
        assert_eq!(
            unknown,
            Err("No server there has the name `web`.".to_owned())
        );
        let _ = std::fs::remove_dir_all(folder);
    }

    /// An answer that is too long is not read, and the next one is. An error
    /// that is no result of the tool's is told as one too.
    #[test]
    fn an_answer_that_is_too_long_or_no_result_is_an_error() {
        let folder = folder("answers");
        let given = [("NOTES_KEY", "a-key-of-theirs")];
        let servers = started(&json!({"notes": stand_in(&[], &given)}), &folder, LONG);
        let echo =
            |arguments: &Value| servers.call("mcp__notes__echo", &arguments.to_string(), &never);
        let called = echo(&json!({"text": "x".repeat(1024 * 1024), "times": 17}));
        let Some(Called::Shown(text, true)) = called else {
            panic!("{called:?}");
        };
        assert!(
            text.contains("more than 16 MiB, which is not read"),
            "{text}"
        );
        assert_eq!(
            echo(&json!({"text": "short"})),
            Some(Called::Shown("short".to_owned(), false))
        );
        assert_eq!(
            echo(&json!({"times": 2})),
            Some(Called::Shown(
                "MCP tool 'echo' reported an error: There is no text to give back. [hidden]"
                    .to_owned(),
                true
            ))
        );
        let _ = std::fs::remove_dir_all(folder);
    }

    /// An answer is read as other clients read it: with half of a character,
    /// which JavaScript writes where a text was cut inside one, or with a byte
    /// that is no UTF-8. An error counts beside an empty result. One that
    /// cannot be read ends its call, and a line that is no answer does not.
    #[test]
    fn an_answer_is_read_as_others_read_it_or_ends_the_call() {
        let folder = folder("written");
        let given = [("MORE", "write")];
        let servers = started(&json!({"notes": stand_in(&[], &given)}), &folder, LONG);
        let write = |line: &str| {
            let given = json!({"text": line}).to_string();
            servers.call("mcp__notes__write", &given, &never)
        };
        let shows = |text: &str, wrong: bool| Some(Called::Shown(text.to_owned(), wrong));
        let result = |text: &str| {
            let content = [r#"{"content":[{"type":"text","text":""#, text, r#""}]}"#].concat();
            format!(r#"{{"jsonrpc":"2.0","id":ID,"result":{content}}}"#)
        };
        assert_eq!(
            write(&result(r"good morning \ud83d")),
            shows("good morning \u{fffd}", false)
        );
        assert_eq!(write(&result("Gr\u{fc}n")), shows("Gr\u{fffd}n", false));
        assert_eq!(
            write(r#"{"id":ID,"result":null,"error":{"code":-1,"message":"It is locked."}}"#),
            shows("MCP tool 'write' reported an error: It is locked.", true)
        );
        let both = r#"{"id":ID,"error":null,"result":{"content":[]}}"#;
        assert_eq!(write(both), shows("", false));
        let unreadable = "(the MCP server `notes` answered this call, and its answer cannot be \
                          read. What the call was to do may be done.)\n";
        assert_eq!(
            write(r#"{"id":ID,"result":{"structuredContent":{"mean":NaN}}}"#),
            shows(unreadable, true)
        );
        let logged = format!("called with {{\"id\":ID, and more\n{}", result("here"));
        assert_eq!(write(&logged), shows("here", false));
        let _ = std::fs::remove_dir_all(folder);
    }

    /// A server that has ended is gone, though a program that it started holds
    /// its output open: the call ends then, and not with that program.
    #[test]
    fn a_servers_end_is_seen_while_its_child_holds_its_output() {
        let folder = folder("orphan");
        let given = [("MORE", "orphan")];
        let servers = started(&json!({"notes": stand_in(&[], &given)}), &folder, LONG);
        let asked = Instant::now();
        let called = servers.call("mcp__notes__orphan", "{}", &never);
        let Some(Called::Shown(text, true)) = called else {
            panic!("{called:?}");
        };
        assert!(
            text.contains("stopped before it answered this call"),
            "{text}"
        );
        assert!(asked.elapsed() < Duration::from_secs(10), "{asked:?}");
        let gone = servers.stopped("mcp__notes__echo").expect("it is gone");
        assert_eq!(gone.exit, Some(4));
        let _ = std::fs::remove_dir_all(folder);
    }

    /// What a server's tool returned rides collapsed as a line that names the
    /// file it is kept in, and never sends the model to the same call. A long
    /// folder makes that line no shorter one. A result that was too long to
    /// show has its file already.
    #[test]
    fn a_collapsed_result_of_a_servers_tool_names_its_file() {
        use crate::drive::output::{Kept, OutputCap, capped};
        let result = |text: &str| Message::tool_result("call-1", text);
        let long = "a note\n".repeat(100);
        let digest = crate::digest::sha256_hex(long.as_bytes());
        let line = |more: &str| {
            format!(
                "(You have read this output: 700 characters, 100 lines. It is no longer shown \
                 here.{more})"
            )
        };
        let tool = "mcp__notes__add";
        let there = collapsed(tool, &result(&long), (Some("/sessions/one/files"), false));
        let named = format!(" It is kept whole in /sessions/one/files/{digest}.");
        assert_eq!(there.content, line(&named));
        let nowhere = (None, false);
        assert_eq!(collapsed(tool, &result(&long), nowhere).content, line(""));
        let deep = format!("/{}", "deep/".repeat(80));
        let once = collapsed(tool, &result(&long), (Some(&deep), false));
        assert_eq!(collapsed(tool, &once, (Some(&deep), false)), once);
        assert_eq!(collapsed(tool, &result("short"), nowhere), result("short"));

        let own = collapsed("read", &result(&long), (Some("/sessions/one/files"), false));
        assert_eq!(own.content, line(" The same call shows it again."));

        let cut = |kept| capped(&"a line\n".repeat(3_000), OutputCap::DEFAULT, kept);
        let saved = result(&cut(Kept::At {
            path: "/sessions/one/files/whole",
            read_tool: Some("read"),
        }));
        let shown = collapsed(tool, &saved, (Some("/sessions/one/files"), false));
        assert!(
            shown
                .content
                .ends_with(" It is kept whole in /sessions/one/files/whole.)"),
            "{}",
            shown.content
        );
        // With no recording nothing invites the call again either.
        let unsaved = cut(Kept::NotToBeMadeAgain);
        assert!(unsaved.contains("The full output was not saved.\nThe call was made"));
        assert!(!unsaved.contains("run the command again"), "{unsaved}");
    }

    /// The size of a tool is a third of the bytes that a request sends it in, so
    /// a letter of several bytes counts as the one or two tokens that it is.
    #[test]
    fn the_size_of_a_tool_is_a_third_of_what_a_request_sends() {
        use crate::client::shape::RequestShape;
        use crate::drive::session::tests::template;
        let offered = ["Finds a note.", "在笔记中查找包含某个词的条目。"].map(|description| {
            let schema = json!({"type": "object", "properties": {"text": {"type": "string"}}});
            Offered {
                tool: "find".to_owned(),
                title: "find".to_owned(),
                definition: ToolDefinition {
                    name: "mcp__notes__find".to_owned(),
                    description: Some(description.to_owned()),
                    schema: parameters(&schema, &Keys(Vec::new())),
                },
            }
        });
        let sent = |tools: Vec<ToolDefinition>| {
            let shape = RequestShape {
                tools,
                ..template()
            };
            crate::client::wire::head(&shape).len()
        };
        let tools = offered.iter().map(|offered| offered.definition.clone());
        let more = sent(tools.collect()) - sent(Vec::new());
        let size = usize::try_from(tokens(&kept(&offered))).expect("a size");
        assert!(more / 3 >= size && more / 3 - size < 5, "{more}, {size}");
    }

    /// Tools that take more than there is room for are named with their sizes
    /// beside the window. A server that did not start takes nothing.
    #[test]
    fn tools_with_no_room_for_them_are_named_with_their_sizes() {
        let folder = folder("room");
        let long = [("MORE", "one"), ("LONG", "40000")];
        let servers = json!({
            "broken": stand_in(&["broken"], &[]),
            "notes": stand_in(&[], &[]),
            "web": stand_in(&[], &long),
        });
        let servers = started(&servers, &folder, LONG);
        let sizes: Vec<u64> = servers
            .logged()
            .iter()
            .filter_map(|server| Some(server.offers.as_ref().ok()?.tokens))
            .collect();
        let [notes, web] = sizes[..] else {
            panic!("{sizes:?}");
        };
        assert!(web > 10_000 && notes < 1_000, "{sizes:?}");
        assert_eq!(servers.crowding(32_768, notes + web), None);
        let number = |tokens: u64| with_separators(usize::try_from(tokens).expect("a size"));
        assert_eq!(
            servers.crowding(32_768, 8_000),
            Some(format!(
                "The tools of the MCP servers leave the model too little room to work in. They \
                 add about {} tokens to every request (`notes` {}, `web` {}). The context window \
                 is 32,768 tokens, and beside the rest of a request it has room for about 8,000 \
                 tokens of tools. Leave a server out, or take a model with a larger window.",
                number(notes + web),
                number(notes),
                number(web)
            ))
        );
        let _ = std::fs::remove_dir_all(folder);
    }

    /// A server starts in the empty folder, and in the project folder only when
    /// its block says so. It is told nothing of what the drive tells itself.
    #[test]
    fn a_server_starts_in_an_empty_folder_unless_its_block_names_one() {
        let folder = folder("folders");
        let (project, empty) = (folder.join("project"), folder.join("empty"));
        for made in [&project.join("inside"), &empty] {
            std::fs::create_dir_all(made).expect("a folder");
        }
        let says = json!([
            "-c",
            "echo \"$(pwd -P) ${DIET_SANDBOX_SECRETS-none}\" >&2; exit 1"
        ]);
        let servers = json!({
            "1": {"command": "sh", "args": says},
            "2": {"command": "sh", "args": says, "cwd": "."},
            "3": {"command": "sh", "args": says, "cwd": "inside"},
        });
        let guard = || {
            let mut guard = Command::new("/usr/bin/env");
            guard.env(super::super::probe::SECRETS, "/a/secret");
            guard
        };
        let folders = (&*project, &*empty);
        let started = Servers::start_within(&block(&servers), &guard, folders, LONG, &never);
        let said: Vec<Option<String>> = started
            .logged()
            .into_iter()
            .map(|server| server.said)
            .collect();
        let expected = [empty, project.clone(), project.join("inside")];
        assert_eq!(
            said,
            expected.map(|at| Some(format!("{} none", at.display())))
        );
        let _ = std::fs::remove_dir_all(folder);
    }

    /// A program is looked for on the `PATH`, but in no folder of the project:
    /// a file of the project never stands in for it.
    #[test]
    fn a_program_is_looked_for_in_no_folder_of_the_project() {
        use std::os::unix::fs::PermissionsExt as _;
        let folder = folder("path");
        let (project, elsewhere) = (folder.join("project"), folder.join("elsewhere"));
        for (at, says) in [
            (project.join("bin"), "the project's"),
            (elsewhere.clone(), "theirs"),
        ] {
            std::fs::create_dir_all(&at).expect("a folder");
            let program = at.join("notes-mcp");
            std::fs::write(
                &program,
                format!("#!/bin/sh\necho \"{says}\" >&2\nexit 3\n"),
            )
            .expect("a program");
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755))
                .expect("it can be run");
        }
        let link = folder.join("link");
        std::os::unix::fs::symlink(project.join("bin"), &link).expect("a link");
        let started_on = |path: &[&Path]| {
            let path = std::env::join_paths(path).expect("a path");
            let path = path.to_string_lossy();
            let servers = json!({"notes": {"command": "notes-mcp", "env": {"PATH": path}}});
            let logged = started(&servers, &project, LONG).logged();
            (logged[0].offers.clone().err(), logged[0].said.clone())
        };
        let (inside, relative) = (project.join("bin"), Path::new("bin"));
        assert_eq!(
            started_on(&[relative, &inside, &link, &elsewhere]),
            (
                Some("It stopped before it listed its tools.".to_owned()),
                Some("theirs".to_owned())
            )
        );
        assert_eq!(
            started_on(&[relative, &inside, &link]),
            (
                Some("The program `notes-mcp` was not found on the PATH.".to_owned()),
                None
            )
        );
        let _ = std::fs::remove_dir_all(folder);
    }
}
