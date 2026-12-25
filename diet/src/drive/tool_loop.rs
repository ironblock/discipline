//! The tool loop's parts (#298's integration): the `bash` tool, a call
//! assembled from its streamed fragments, what a regimen declares for the
//! loop, the question that a session may ask before a call, and the receipt.
//!
//! [`super::session`] runs the loop: a step is a request (#29 D11), and each
//! call that it makes runs through the session's [`Confinement`] and leaves
//! one `tool_call` line. This module builds; the session holds the lock, the
//! clock and the log.
//!
//! **Nothing judges what a call does.** A session asks the operator before
//! each command, each `write` and `edit`, and each call to a tool of an MCP
//! server, or it asks before none of them ([`APPROVAL`]). The sandbox is what
//! protects the machine.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::client::shape::{Message, ToolDefinition};
use crate::client::vocabulary;
use crate::formats::log;
use crate::formats::record::json::{self, Value};
use crate::formats::regimen::{self, Regimen};
use crate::isolation::{Confinement, Policy};

use super::output::OutputCap;
use super::standard::Replaced;

/// The one tool the loop runs.
pub const BASH: &str = "bash";

levers! {
    /// Whether the session asks the operator before the model does something.
    /// `"ask"` waits for their yes before each command, each `write` and `edit`,
    /// and each call to a tool of an MCP server, until they say yes to
    /// everything. `"none"`, the default, asks before nothing. `serve
    /// --approval` beats it. A regimen that says either runs the model's
    /// commands, and `serve` needs a `--worktree` with it.
    pub APPROVAL = "approval";

    /// The regimen key for reading a tool call the model writes as text (#560):
    /// `"on"` recovers one, Qwen Code's way, when a turn makes no native call;
    /// `"off"`, the default, reads such a turn as an answer, as Pi and
    /// `OpenCode` 2 do (`docs/harness-baseline.md`).
    pub TOOL_CALL_TEXT_FALLBACK = "tool_call_text_fallback";

    /// The table of limits on the tool loop. Its `max_steps` is the most steps
    /// one turn may take.
    pub LIMITS = "limits";

    /// The most steps one turn may take: at the top level, or inside
    /// [`LIMITS`].
    pub MAX_STEPS = "max_steps";

    /// The regimen key for the default timeout, in milliseconds (#613): a
    /// positive whole number, 0 for none, read leniently.
    pub BASH_TIMEOUT_MS = "bash_timeout_ms";

    /// The tools a session offers (#557): `bash` (the default), or `standard`,
    /// which adds read, write, edit, grep and glob.
    pub TOOL_SURFACE = "tool_surface";

    /// The table for the cap on tool output (#554): `cap = false` keeps each
    /// output whole, and `max_lines` and `max_bytes` set the limits.
    pub TOOL_OUTPUT = "tool_output";
}

/// What the drive's own git reads run under: no fsmonitor hook, no pager, no
/// signature check (`gpg.program`), no external diff, and no hook, since a read
/// that refreshes the index rewrites it and runs `post-index-change`. Global
/// options, so they come before the subcommand.
pub const GIT_CONFIG: &[&str] = &[
    "-c",
    "core.fsmonitor=",
    "-c",
    "core.pager=cat",
    "-c",
    "core.hooksPath=/dev/null",
    "-c",
    "log.showSignature=false",
    "-c",
    "diff.external=",
    "-c",
    "format.pretty=medium",
    "-c",
    "core.attributesFile=/dev/null",
    "-c",
    "diff.ignoreSubmodules=all",
];

/// The `bash` tool's description (#558), by the harness vote: where Pi and
/// `OpenCode` 2 agree (a command run in the working directory), theirs;
/// where they differ, Qwen Code's; each sentence held to what this harness
/// does -- a fresh `bash -c` per call in the worktree, only the policy's
/// variables, no timeout, a call that returns when its leader exits (#551),
/// a confinement that may refuse -- and no rule it does not enforce.
pub const BASH_DESCRIPTION: &str = "Executes a bash command (as `bash -c <command>`) in the \
     working directory. Returns its standard output, then its standard error.\n\n\
     - Each call runs in a fresh shell that starts in the working directory: `cd` and exported \
     variables do not carry over to the next call, and only the environment variables the \
     session passes are set.\n\
     - There is no timeout. A command that does not exit on its own, such as a server or a \
     watcher, holds the call until the turn is cancelled: start it in the background with `&` \
     and redirect its output to a file.\n\
     - The call returns when the command exits. A process left running in the background keeps \
     running, but nothing it prints after the call returns is shown.\n\
     - The command may run in a sandbox: writes outside the working directory, some reads, and \
     network access can be refused.";

/// The `bash` tool's description where background commands are on
/// (#614): #558's, its advice to background with `&` replaced by the
/// harness's own background, Qwen Code's shape.
pub const BASH_DESCRIPTION_BACKGROUND: &str = "Executes a bash command (as `bash -c <command>`) \
     in the working directory. Returns its standard output, then its standard error.\n\n\
     - Each call runs in a fresh shell that starts in the working directory: `cd` and exported \
     variables do not carry over to the next call, and only the environment variables the \
     session passes are set.\n\
     - There is no timeout. A command that does not exit on its own, such as a server or a \
     watcher, holds the call until the turn is cancelled: run it with `is_background: true`.\n\
     - With `is_background: true` the call returns at once with the job's id, its output file \
     and its status file, and the command keeps running. To stop it, call the `task_stop` tool \
     with the job's id: it is a tool, not a shell command. When the job ends a notification \
     says so.\n\
     - The command may run in a sandbox: writes outside the working directory, some reads, and \
     network access can be refused.";

/// The default timeout when the regimen names none (#613): `OpenCode` 2's
/// and Qwen Code's 120000 ms, where Pi has none and so breaks no tie.
pub const DEFAULT_TIMEOUT_MS: u64 = 120_000;

/// The default timeout the regimen declares (#613): `None` for 0, else its
/// whole number of milliseconds, else [`DEFAULT_TIMEOUT_MS`].
#[must_use]
pub fn bash_timeout_ms(regimen: &Regimen) -> Option<u64> {
    match regimen.get(BASH_TIMEOUT_MS) {
        Some(regimen::Value::Integer(0)) => None,
        Some(regimen::Value::Integer(n)) if *n > 0 => Some(n.unsigned_abs()),
        _ => Some(DEFAULT_TIMEOUT_MS),
    }
}

/// What a call's own `timeout` says (#613, #931).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallTimeout {
    /// None given: the session's default holds.
    Unset,
    /// 0: no timeout, as `OpenCode` 2's call
    /// (`oc:packages/core/src/tool/plugin/shell.ts:54-56` at `v2.0.32`) and
    /// Qwen Code's setting have it.
    Never,
    /// Its milliseconds.
    After(u64),
}

impl CallTimeout {
    /// The timeout the call runs under, `default` when it gave none.
    #[must_use]
    pub fn or(self, default: Option<u64>) -> Option<u64> {
        match self {
            Self::Unset => default,
            Self::Never => None,
            Self::After(ms) => Some(ms),
        }
    }
}

/// A call's own `timeout` (#613): none, 0 for no timeout, or its
/// milliseconds, with no upper bound: Pi
/// (`pi:packages/coding-agent/src/core/tools/bash.ts:40-43` at `v1.3.0`) and
/// `OpenCode` 2 (`oc:packages/core/src/tool/plugin/shell.ts:54-56` at
/// `v2.0.32`) agree on none (#931). Refused with Qwen Code's words
/// (`tools/shell.ts:5813-5826`) when it is not a whole number of
/// milliseconds, and when it is negative.
///
/// # Errors
///
/// The words the model is answered with.
pub fn timeout_of(arguments: &str) -> Result<CallTimeout, &'static str> {
    let Some(value) = serde_json::from_str::<serde_json::Value>(arguments)
        .ok()
        .and_then(|value| value.get("timeout").cloned())
    else {
        return Ok(CallTimeout::Unset);
    };
    let Some(ms) = value.as_i64().filter(|_| value.is_i64() || value.is_u64()) else {
        return Err("Timeout must be an integer number of milliseconds.");
    };
    match ms {
        0 => Ok(CallTimeout::Never),
        ms if ms < 0 => Err("Timeout must be 0 or a positive number."),
        ms => Ok(CallTimeout::After(ms.unsigned_abs())),
    }
}

/// `ms` in the words Qwen Code's description gives its default: `(2
/// minutes)`, or seconds, or nothing for an odd number.
fn in_words(ms: u64) -> String {
    let plural = |n: u64, unit: &str| format!(" ({n} {unit}{})", if n == 1 { "" } else { "s" });
    if ms.is_multiple_of(60_000) {
        plural(ms / 60_000, "minute")
    } else if ms.is_multiple_of(1000) {
        plural(ms / 1000, "second")
    } else {
        String::new()
    }
}

/// The `bash` tool's description once calls time out (#613): #558's, its
/// "no timeout" line replaced by Qwen Code's timeout sentence
/// (`tools/shell.ts:5684`), where Pi (seconds, no default) and `OpenCode`
/// 2 (milliseconds, 120000) differ; with background commands (#614), its
/// advice to background a longer command.
#[must_use]
pub fn bash_description(background: bool, timeout: Option<u64>) -> String {
    let timeout_line = match timeout {
        Some(ms) => format!(
            "- You can specify an optional timeout in milliseconds, 0 for none. If not \
             specified, commands will timeout after {ms}ms{}. A command at its timeout is \
             ended, and what it printed is returned.{}",
            in_words(ms),
            if background {
                " For longer commands, use `is_background: true` instead of a larger timeout."
            } else {
                ""
            }
        ),
        None => "- You can specify an optional timeout in milliseconds, 0 for none. If not \
                 specified, a command runs until it exits or the turn is cancelled."
            .to_owned(),
    };
    let running = if background {
        BACKGROUND_RUNNING
    } else {
        "- The call returns when the command exits. A process left running in the background \
         keeps running, but nothing it prints after the call returns is shown."
    };
    format!(
        "Executes a bash command (as `bash -c <command>`) in the working directory. Returns its \
         standard output, then its standard error.\n\n\
         - Each call runs in a fresh shell that starts in the working directory: `cd` and \
         exported variables do not carry over to the next call, and only the environment \
         variables the session passes are set.\n{timeout_line}\n{running}\n\
         - The command may run in a sandbox: writes outside the working directory, some reads, \
         and network access can be refused."
    )
}

/// The timed background `bash` line on a running job, in the maintainer's
/// words: it names `task_stop` as a tool, which the model had run as a shell
/// command.
pub const BACKGROUND_RUNNING: &str = "- With `is_background: true` the call returns at once with \
     the job's id, its output file and its status file, and the command keeps running, with no \
     timeout. To stop it, call the `task_stop` tool with the job's id: it is a tool, not a shell \
     command. When the job ends a notification says so.";

/// [`BACKGROUND_RUNNING`] as a log before it sent the line, so its heads
/// still rebuild (the digest decides).
pub const BACKGROUND_RUNNING_BEFORE_THE_TASK_STOP_TOOL: &str = "- With `is_background: true` the \
     call returns at once with the job's id, its output file and its status file, and the command \
     keeps running, with no timeout; `task_stop` stops it, and when it ends a notification says \
     so.";

/// `tools` with a timed background `bash`, if it is there, described as it
/// was before [`BACKGROUND_RUNNING`].
#[must_use]
pub fn with_bash_before_the_task_stop_tool(
    tools: &[ToolDefinition],
) -> Option<Vec<ToolDefinition>> {
    let at = tools.iter().position(|tool| {
        tool.name == BASH
            && tool
                .description
                .as_deref()
                .is_some_and(|text| text.contains(BACKGROUND_RUNNING))
    })?;
    let mut earlier = tools.to_vec();
    earlier[at].description = earlier[at].description.as_deref().map(|text| {
        text.replace(
            BACKGROUND_RUNNING,
            BACKGROUND_RUNNING_BEFORE_THE_TASK_STOP_TOOL,
        )
    });
    Some(earlier)
}

/// The `bash` tool once calls time out (#613): #614's, with `timeout`, no
/// upper bound and 0 for none (#931), and [`bash_description`].
#[must_use]
pub fn bash_tool_timed(background: bool, timeout: Option<u64>) -> ToolDefinition {
    let mut tool = bash_tool_with(background);
    tool.description = Some(bash_description(background, timeout));
    if let Value::Object(schema) = &mut tool.schema
        && let Some(Value::Object(properties)) = schema.get_mut("properties")
    {
        properties.insert(
            "timeout".to_owned(),
            Value::Object(BTreeMap::from([
                (
                    "description".to_owned(),
                    Value::String("Optional timeout in milliseconds, 0 for none".to_owned()),
                ),
                ("minimum".to_owned(), Value::Integer(0)),
                ("type".to_owned(), Value::String("integer".to_owned())),
            ])),
        );
    }
    tool
}

/// The `bash` tool's one argument's description (#558): Pi's and
/// `OpenCode` 2's, which agree.
pub const BASH_COMMAND_DESCRIPTION: &str = "Shell command to execute";

/// The `bash` tool as a request declares it: one string argument,
/// `command`, the shape I0 captured a real server calling, with its
/// description (#558).
#[must_use]
pub fn bash_tool() -> ToolDefinition {
    bash_tool_with(false)
}

/// The `bash` tool, with `is_background` (#614) when background commands
/// are on.
#[must_use]
pub fn bash_tool_with(background: bool) -> ToolDefinition {
    let text = |s: &str| Value::String(s.to_owned());
    let command = Value::Object(BTreeMap::from([
        ("description".to_owned(), text(BASH_COMMAND_DESCRIPTION)),
        ("type".to_owned(), text("string")),
    ]));
    let mut properties = BTreeMap::from([("command".to_owned(), command)]);
    if background {
        properties.insert(
            super::background::IS_BACKGROUND.to_owned(),
            Value::Object(BTreeMap::from([
                (
                    "description".to_owned(),
                    text(super::background::IS_BACKGROUND_DESCRIPTION),
                ),
                ("type".to_owned(), text("boolean")),
            ])),
        );
    }
    ToolDefinition {
        name: BASH.to_owned(),
        description: Some(
            if background {
                BASH_DESCRIPTION_BACKGROUND
            } else {
                BASH_DESCRIPTION
            }
            .to_owned(),
        ),
        schema: Value::Object(BTreeMap::from([
            ("properties".to_owned(), Value::Object(properties)),
            ("required".to_owned(), Value::Array(vec![text("command")])),
            ("type".to_owned(), text("object")),
        ])),
    }
}

/// The `bash` tool as it was declared before #558, the definition I0
/// captured: no description, and its argument's words from then. What a
/// log written before #558 sent, so its heads still rebuild.
#[must_use]
pub fn bash_tool_before_its_description() -> ToolDefinition {
    let text = |s: &str| Value::String(s.to_owned());
    let command = Value::Object(BTreeMap::from([
        ("description".to_owned(), text("the command to run in bash")),
        ("type".to_owned(), text("string")),
    ]));
    ToolDefinition {
        description: None,
        schema: Value::Object(BTreeMap::from([
            (
                "properties".to_owned(),
                Value::Object(BTreeMap::from([("command".to_owned(), command)])),
            ),
            ("required".to_owned(), Value::Array(vec![text("command")])),
            ("type".to_owned(), text("object")),
        ])),
        ..bash_tool()
    }
}

/// A call the model made, assembled from its fragments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    /// Its index in the response.
    pub index: u64,
    /// Its id, as the first fragment carrying one said, or the one that the
    /// drive gave it ([`Calls::into_calls`]).
    pub id: String,
    /// The function's name, as the first fragment carrying one said. Empty if
    /// none did.
    pub name: String,
    /// The arguments text, every fragment in order.
    pub arguments: String,
}

/// A response's calls, built fragment by fragment.
#[derive(Debug, Default)]
pub struct Calls(BTreeMap<u64, Call>);

impl Calls {
    /// Add one fragment.
    pub fn piece(&mut self, index: u64, id: Option<&str>, name: Option<&str>, arguments: &str) {
        let call = self.0.entry(index).or_insert_with(|| Call {
            index,
            id: String::new(),
            name: String::new(),
            arguments: String::new(),
        });
        if call.id.is_empty()
            && let Some(id) = id
        {
            id.clone_into(&mut call.id);
        }
        if call.name.is_empty()
            && let Some(name) = name
        {
            name.clone_into(&mut call.name);
        }
        call.arguments.push_str(arguments);
    }

    /// Whether no fragment arrived.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The calls of the answer to `request`, by index, each under an id that no
    /// call before it has, in `conversation` or in the answer. The server's own
    /// stands where it is one. A call that came with none, or with one that a
    /// call has already (#431), gets `drive-<request>-<index>`: a result says
    /// which call it answers by the id alone. What the server sent stays on the
    /// log's `delta` lines.
    #[must_use]
    pub fn into_calls(self, request: u64, conversation: &[Message]) -> Vec<Call> {
        let mut taken: BTreeSet<String> = conversation
            .iter()
            .flat_map(|message| &message.tool_calls)
            .map(|call| call.id.clone())
            .collect();
        let mut calls: Vec<Call> = self.0.into_values().collect();
        for call in &mut calls {
            if call.id.is_empty() || taken.contains(&call.id) {
                let given = format!("drive-{request}-{}", call.index);
                // The conversation may have come from another session, whose
                // requests were numbered from the start too.
                call.id = std::iter::once(given.clone())
                    .chain((2..=u32::MAX).map(|n| format!("{given}-{n}")))
                    .find(|id| !taken.contains(id))
                    .unwrap_or(given);
            }
            taken.insert(call.id.clone());
        }
        calls
    }
}

/// The command a `bash` call's arguments carry: exactly the object
/// `{"command": "<text>"}`, or nothing when they are not the JSON the tool
/// takes (refused `unparsable`).
#[must_use]
pub fn command_of(arguments: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(arguments).ok()?;
    let object = value.as_object()?;
    // `command`, `is_background` (#614) when it is a boolean, and
    // `timeout` (#613), whose value `timeout_of` judges.
    let others = object
        .iter()
        .filter(|(key, _)| key.as_str() != "command" && key.as_str() != "timeout");
    for (key, value) in others {
        if key != super::background::IS_BACKGROUND || !value.is_boolean() {
            return None;
        }
    }
    object
        .get("command")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
}

/// Whether a `bash` call's arguments ask for the background (#614).
#[must_use]
pub fn background_of(arguments: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(arguments)
        .ok()
        .and_then(|value| value.get(super::background::IS_BACKGROUND)?.as_bool())
        .unwrap_or(false)
}

/// The argv the drive runs a `bash` call's command as, and what its
/// `tool_call` line records as the model's own.
#[must_use]
pub fn argv_of(command: &str) -> Vec<String> {
    vec![BASH.to_owned(), "-c".to_owned(), command.to_owned()]
}

/// git, read-only, in `worktree` with nothing but `PATH` and `HOME` and
/// [`GIT_CONFIG`].
pub(crate) fn git_reading(worktree: &Path, args: &[&str]) -> Option<std::process::Output> {
    let mut command = Command::new("git");
    command.env_clear();
    for key in ["PATH", "HOME"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    command.args(GIT_CONFIG).args(args).current_dir(worktree);
    crate::isolation::said_by(&mut command).ok()
}

/// What a refused call shows the model, in the ordinary register: `detail` is
/// the call's arguments.
#[must_use]
pub fn refusal_text(reason: log::ToolRefusal, detail: &str) -> String {
    match reason {
        log::ToolRefusal::Declined => {
            "(the drive did not run this call: the user declined it.)\n".to_owned()
        }
        // With the parser's own error: the model finds its call in the
        // conversation as what could be read of it, which looks right.
        log::ToolRefusal::Unparsable => {
            let read = serde_json::from_str::<serde_json::Value>(detail);
            let why = read
                .err()
                .map_or_else(String::new, |why| format!(": {why}"));
            format!(
                "(the drive did not run this call: its arguments are not the JSON object \
                 {{\"command\": \"...\"}} the `{BASH}` tool takes{why}.)\n"
            )
        }
        _ => format!("(the drive did not run this call: {}.)\n", reason.tag()),
    }
}

/// What each call of an answer that the output cap ended is told (#1205), in a
/// session that declares `tools`. None of them ran, as in Pi and `OpenCode` 2
/// (`pi:packages/agent/src/agent-loop.ts:478`,
/// `oc:packages/ai/src/protocols/openai-chat.ts:1196`). The same long file would
/// be cut off again, so the model is told how to write one in parts, as Qwen
/// Code tells it (`qc:packages/core/src/core/coreToolScheduler.ts:490`).
///
/// It is short enough to stay as it is in a step that a rebuild collapses
/// ([`crate::meditation::render::collapsed`]).
#[must_use]
pub fn cut_off_text(tools: &[ToolDefinition]) -> String {
    let declared = |name: &str| tools.iter().any(|tool| tool.name == name);
    let in_parts = if declared(super::standard::WRITE) && declared(super::standard::EDIT) {
        "first `write` only its first part, then add the rest with `edit`"
    } else {
        "first write only its first part, then add the rest"
    };
    format!(
        "This call did not run. Your answer reached the output limit and was cut off, and none of \
         its calls ran, whole or not. Nothing was changed. Make your calls again with less in \
         each answer, since smaller parts will fit. For a long file, {in_parts}, one part in \
         each answer."
    )
}

/// What a call of `name` is told, a tool that the session does not have beside
/// its own `tools`. Pi, `OpenCode` 2 and Qwen Code each answer such a call, and
/// the model goes on (`pi:packages/agent/src/agent-loop.ts:720`,
/// `oc:packages/core/src/session/runner/publish-llm-event.ts:569`). Their words
/// differ, so Qwen Code's, with the three names that are nearest to it
/// (`qc:packages/core/src/core/coreToolScheduler.ts:2778,2846-2880`).
#[must_use]
pub fn no_such_tool_text(name: &str, tools: &[ToolDefinition]) -> String {
    let mut names: Vec<&str> = tools.iter().map(|tool| tool.name.as_str()).collect();
    names.sort_by_key(|near| (!name.starts_with(near), letters_between(name, near)));
    let near: Vec<String> = names
        .iter()
        .take(3)
        .map(|near| format!("\"{near}\""))
        .collect();
    let one_of = if near.len() > 1 { "one of: " } else { "" };
    format!(
        "Tool \"{name}\" not found in registry. Tools must use the exact names that are \
         registered. Did you mean {one_of}{}?",
        near.join(", ")
    )
}

/// How many letters are to be put in, taken out or changed to make `one` out
/// of `other`: Levenshtein's distance.
fn letters_between(one: &str, other: &str) -> usize {
    let other: Vec<char> = other.chars().collect();
    let mut row: Vec<usize> = (0..=other.len()).collect();
    for (at, letter) in one.chars().enumerate() {
        let mut corner = std::mem::replace(&mut row[0], at + 1);
        for (to, theirs) in other.iter().enumerate() {
            let changed = corner + usize::from(letter != *theirs);
            corner = row[to + 1];
            row[to + 1] = changed.min(row[to] + 1).min(corner + 1);
        }
    }
    row[other.len()]
}

/// The working directory a call's line records: `worktree` as a `~` path
/// when it lies under `home`, never expanded to a user; else as given.
#[must_use]
pub fn cwd_label(worktree: &Path, home: Option<&Path>) -> String {
    if let Some(home) = home.filter(|home| !home.as_os_str().is_empty())
        && let Ok(rest) = worktree.strip_prefix(home)
    {
        let rest = rest.to_string_lossy();
        return if rest.is_empty() {
            "~".to_owned()
        } else {
            format!("~/{rest}")
        };
    }
    worktree.to_string_lossy().into_owned()
}

/// What a regimen declares for the loop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declared {
    /// `[limits] max_steps`.
    pub max_steps: Option<u32>,
    /// `approval = "ask"`: the operator is asked before the model does
    /// something.
    pub asks: bool,
    /// `tool_call_text_fallback = "on"`: a call written as text is
    /// recovered when a turn makes no native call (#560).
    pub text_fallback: bool,
    /// `[tool_output]`: the cap on what the model is shown of a tool's
    /// output (#554), the convention's default when the table is absent.
    pub output_cap: OutputCap,
    /// `tool_surface`: the tools the model is offered (#557).
    pub surface: ToolSurface,
    /// Whether background commands are on (#614): always, in a served
    /// session.
    pub background: bool,
    /// The default timeout of a call, in milliseconds (#613); `None`,
    /// none.
    pub timeout_ms: Option<u64>,
}

/// The tool surface lever (#557): the tools the model is offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ToolSurface {
    /// `bash` alone: today's, the default.
    #[default]
    Bash,
    /// `bash`, then the standard set: `read`, `write`, `edit`.
    Standard,
}

impl ToolSurface {
    /// The tools a request declares under this surface, with background
    /// commands (#614) when `background`: `bash` with `is_background`, and
    /// `task_stop` last.
    #[must_use]
    pub fn tools_with(self, background: bool) -> Vec<ToolDefinition> {
        let mut tools = vec![bash_tool_with(background)];
        if self == Self::Standard {
            tools.extend(super::standard::definitions());
        }
        if background {
            tools.push(super::background::task_stop_tool());
        }
        tools
    }

    /// [`Self::tools_with`], once calls time out (#613): `bash` with
    /// `timeout`, its description naming `timeout`'s default.
    #[must_use]
    pub fn tools_timed(self, background: bool, timeout: Option<u64>) -> Vec<ToolDefinition> {
        let mut tools = self.tools_with(background);
        tools[0] = bash_tool_timed(background, timeout);
        tools
    }

    /// The tools a request declares under this surface, in order.
    #[must_use]
    pub fn tools(self) -> Vec<ToolDefinition> {
        let mut tools = vec![bash_tool()];
        if self == Self::Standard {
            tools.extend(super::standard::definitions());
        }
        tools
    }

    /// The read tool the surface offers, by name, when it offers one.
    #[must_use]
    pub fn read_tool(self) -> Option<String> {
        (self == Self::Standard).then(|| super::standard::READ.to_owned())
    }
}

/// `tool_surface` read: `bash` (the default) or `standard`.
///
/// # Errors
///
/// Any other value.
pub fn tool_surface(regimen: &Regimen) -> Result<ToolSurface, String> {
    match regimen.get(TOOL_SURFACE) {
        None => Ok(ToolSurface::Bash),
        Some(regimen::Value::String(word)) if word == "bash" => Ok(ToolSurface::Bash),
        Some(regimen::Value::String(word)) if word == "standard" => Ok(ToolSurface::Standard),
        Some(_) => Err(format!(
            "`{TOOL_SURFACE}` takes \"bash\" (the default) or \"standard\""
        )),
    }
}

/// `[tool_output]` read: the default cap when absent; `cap = false` turns it
/// off (the output kept whole); `max_lines` and `max_bytes` set the limits.
///
/// # Errors
///
/// A table of the wrong shape: `cap` not a boolean, or a limit not a
/// positive integer.
pub fn output_cap(regimen: &Regimen) -> Result<OutputCap, String> {
    let Some(value) = regimen.get(TOOL_OUTPUT) else {
        return Ok(OutputCap::DEFAULT);
    };
    let regimen::Value::Table(table) = value else {
        return Err(format!("`{TOOL_OUTPUT}` is not a table"));
    };
    match table.get("cap") {
        None | Some(regimen::Value::Boolean(true)) => {}
        Some(regimen::Value::Boolean(false)) => return Ok(OutputCap::Keep),
        Some(_) => return Err(format!("`[{TOOL_OUTPUT}] cap` is not a boolean")),
    }
    let OutputCap::Capped {
        max_lines: default_lines,
        max_bytes: default_bytes,
    } = OutputCap::DEFAULT
    else {
        unreachable!("the default caps");
    };
    let limit = |key: &str, default: usize| match table.get(key) {
        None => Ok(default),
        Some(regimen::Value::Integer(n)) if *n > 0 => Ok(usize::try_from(*n).unwrap_or(usize::MAX)),
        Some(_) => Err(format!("`[{TOOL_OUTPUT}] {key}` is not a positive integer")),
    };
    Ok(OutputCap::Capped {
        max_lines: limit("max_lines", default_lines)?,
        max_bytes: limit("max_bytes", default_bytes)?,
    })
}

/// Whether a session asks, as [`APPROVAL`] and `serve --approval` say it:
/// `"ask"`, or `"none"`. `None` for any other word.
#[must_use]
pub fn asks(word: &str) -> Option<bool> {
    match word {
        "ask" => Some(true),
        "none" => Some(false),
        _ => None,
    }
}

/// What `regimen` declares for the loop, or `None` when it runs no commands
/// (no [`APPROVAL`]).
///
/// # Errors
///
/// A key of the wrong shape: `approval` neither of its two words, or
/// `max_steps` not a positive integer.
pub fn declared(regimen: &Regimen) -> Result<Option<Declared>, String> {
    let output_cap = output_cap(regimen)?;
    let surface = tool_surface(regimen)?;
    let in_limits = match regimen.get(LIMITS) {
        None => None,
        Some(regimen::Value::Table(limits)) => match limits.get(MAX_STEPS) {
            None => None,
            Some(regimen::Value::Integer(steps)) if *steps > 0 => {
                Some(u32::try_from(*steps).unwrap_or(u32::MAX))
            }
            Some(_) => {
                return Err(format!(
                    "`[{LIMITS}] {MAX_STEPS}` is not a positive integer"
                ));
            }
        },
        Some(_) => return Err(format!("`{LIMITS}` is not a table")),
    };
    // The top-level key (#569), leniently, before `[limits]`.
    let max_steps = crate::drive::regimen::top_level_max_steps(regimen).or(in_limits);
    let asks = match regimen.get(APPROVAL) {
        None => None,
        Some(regimen::Value::String(word)) if asks(word).is_some() => asks(word),
        Some(_) => return Err(format!("`{APPROVAL}` is \"ask\" or \"none\"")),
    };
    let text_fallback = match regimen.get(TOOL_CALL_TEXT_FALLBACK) {
        None => false,
        Some(regimen::Value::String(state)) if state == "off" => false,
        Some(regimen::Value::String(state)) if state == "on" => true,
        Some(_) => {
            return Err(format!(
                "`{TOOL_CALL_TEXT_FALLBACK}` takes \"off\" (the default) or \"on\""
            ));
        }
    };
    // A call hook's lever with a value it does not take is refused at start.
    super::call_hook::check(regimen)?;
    Ok(asks.map(|asks| Declared {
        max_steps,
        asks,
        text_fallback,
        output_cap,
        surface,
        background: true,
        timeout_ms: bash_timeout_ms(regimen),
    }))
}

/// Where the drive keeps what outlives a session: `$XDG_STATE_HOME`, else
/// `$HOME/.local/state`.
#[must_use]
pub fn state_home() -> Option<PathBuf> {
    std::env::var_os("XDG_STATE_HOME")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|home| !home.is_empty())
                .map(|home| PathBuf::from(home).join(".local").join("state"))
        })
}

/// How the operator answered the questions before a call.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    /// Yes, to one call.
    pub once: u64,
    /// Yes, to everything until the session ends.
    pub session: u64,
    /// No.
    pub declined: u64,
}

/// What each writable directory holding no repository held at the
/// session's start (#830): every file under it, by its path relative to the
/// directory, with its length and modification time -- what
/// [`reference_modified`] compares it with at the end. A directory too large
/// to list, or unreadable, has none, and is reported as not judged.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Baseline(BTreeMap<String, Option<Listing>>);

/// A directory's files: each relative path, its length and its mtime.
type Listing = BTreeMap<String, (u64, Option<std::time::SystemTime>)>;

/// The most files a baseline lists before it gives up on a directory.
const BASELINE_FILES: usize = 200_000;

/// How deep under a writable directory a repository is looked for.
const REPOSITORY_DEPTH: usize = 3;

/// The baseline of `policy`'s writable directories (#830), taken when the
/// session opens: a listing of each that is no repository and holds none.
#[must_use]
pub fn reference_baseline(policy: &Policy) -> Baseline {
    Baseline(
        policy
            .writable
            .iter()
            // The session's own TMPDIR is scratch, not a reference.
            .filter(|dir| policy.tmpdir.as_ref() != Some(*dir))
            .filter_map(|dir| {
                let path = crate::isolation::policy::home_expanded(dir);
                (path.is_dir() && repositories(&path).is_empty())
                    .then(|| (dir.clone(), listing(&path)))
            })
            .collect(),
    )
}

/// The git repositories at or under `path`, at most [`REPOSITORY_DEPTH`]
/// directories down, in path order; none is looked into.
fn repositories(path: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        if dir.join(".git").exists() {
            out.push(dir.to_path_buf());
            return;
        }
        if depth == 0 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut children: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .map(|entry| entry.path())
            .filter(|child| child.file_name().is_some_and(|name| name != "node_modules"))
            .collect();
        children.sort();
        for child in children {
            walk(&child, depth - 1, out);
        }
    }
    let mut out = Vec::new();
    walk(path, REPOSITORY_DEPTH, &mut out);
    out
}

/// Every file under `path`, or `None` past [`BASELINE_FILES`] or when it
/// cannot be read.
fn listing(path: &Path) -> Option<Listing> {
    let mut out = Listing::new();
    let mut pending = vec![path.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).ok()?.filter_map(Result::ok) {
            let kind = entry.file_type().ok()?;
            let at = entry.path();
            if kind.is_dir() {
                pending.push(at);
            } else {
                let meta = entry.metadata().ok()?;
                let relative = at.strip_prefix(path).ok()?.to_string_lossy().into_owned();
                out.insert(relative, (meta.len(), meta.modified().ok()));
                if out.len() > BASELINE_FILES {
                    return None;
                }
            }
        }
    }
    Some(out)
}

/// `git status --porcelain` in `repo`, with git's programs off.
pub(crate) fn porcelain(repo: &Path) -> String {
    let mut command = Command::new("git");
    command.env_clear();
    for key in ["PATH", "HOME"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    command
        .args(GIT_CONFIG)
        .args(["status", "--porcelain"])
        .current_dir(repo);
    match crate::isolation::said_by(&mut command) {
        Ok(output) if output.status.success() => {
            String::from_utf8_lossy(&output.stdout).into_owned()
        }
        Ok(output) => format!(
            "git status failed: {}",
            String::from_utf8_lossy(&output.stderr).trim_end()
        ),
        Err(why) => format!("git status could not run: {why}"),
    }
}

/// `then` against `now`, in git's porcelain letters: each file deleted
/// (` D`), then modified (` M`), then added (`??`), in path order.
fn compared(then: &Listing, now: &Listing) -> String {
    let mut out = String::new();
    for path in then.keys().filter(|path| !now.contains_key(*path)) {
        let _ = writeln!(out, " D {path}");
    }
    for (path, was) in then {
        if now.get(path).is_some_and(|is| is != was) {
            let _ = writeln!(out, " M {path}");
        }
    }
    for path in now.keys().filter(|path| !then.contains_key(*path)) {
        let _ = writeln!(out, "?? {path}");
    }
    out
}

/// What became of each of `policy`'s writable directories (#301
/// 5981929426; #830), keyed as the regimen wrote it:
/// - a git checkout: its `git status --porcelain`;
/// - a directory of checkouts (T1's `~/git/reference/Babylon`): each
///   repository under it, keyed `<dir>/<repository>`, with its own status;
/// - a directory holding no repository: its files against `baseline`,
///   their state at the session's start, in the same letters;
/// - one that cannot be judged: `not judged: <why>`, never left out.
#[must_use]
pub fn reference_modified(policy: &Policy, baseline: &Baseline) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for dir in &policy.writable {
        // The session's own TMPDIR is scratch, named on its own.
        if policy.tmpdir.as_ref() == Some(dir) {
            continue;
        }
        let path = crate::isolation::policy::home_expanded(dir);
        if !path.is_dir() {
            out.insert(dir.clone(), "not judged: no such directory".to_owned());
            continue;
        }
        let found = repositories(&path);
        if found.as_slice() == [path.clone()] {
            out.insert(dir.clone(), porcelain(&path));
            continue;
        }
        if !found.is_empty() {
            for repo in found {
                let under = repo
                    .strip_prefix(&path)
                    .unwrap_or(&repo)
                    .to_string_lossy()
                    .into_owned();
                out.insert(
                    format!("{}/{under}", dir.trim_end_matches('/')),
                    porcelain(&repo),
                );
            }
            continue;
        }
        let said = match (baseline.0.get(dir), listing(&path)) {
            (Some(Some(then)), Some(now)) => compared(then, &now),
            (Some(None), _) | (_, None) => {
                format!("not judged: more than {BASELINE_FILES} files, or unreadable")
            }
            (None, _) => "not judged: no record of it at the session's start".to_owned(),
        };
        out.insert(dir.clone(), said);
    }
    out
}

/// The session's receipt (#298 point 9): how the operator answered the
/// questions before a call, the environment a command received, and what
/// became of each writable reference checkout.
#[must_use]
pub fn receipt(counts: Counts, policy: &Policy, reference: &BTreeMap<String, String>) -> Value {
    let text = |s: &str| Value::String(s.to_owned());
    let count = |n: u64| Value::Integer(i64::try_from(n).unwrap_or(i64::MAX));
    let mut fields = BTreeMap::from([
        (
            "approvals".to_owned(),
            Value::Object(BTreeMap::from([
                ("once".to_owned(), count(counts.once)),
                ("session".to_owned(), count(counts.session)),
                ("declined".to_owned(), count(counts.declined)),
            ])),
        ),
        (
            "env_passthrough".to_owned(),
            Value::Array(policy.environment.iter().map(|name| text(name)).collect()),
        ),
        (
            "reference_modified".to_owned(),
            Value::Object(
                reference
                    .iter()
                    .map(|(dir, said)| (dir.clone(), text(said)))
                    .collect(),
            ),
        ),
    ]);
    // The Unix sockets its commands could connect to.
    if !policy.unix_sockets.is_empty() {
        fields.insert(
            "unix_sockets".to_owned(),
            Value::Array(policy.unix_sockets.iter().map(|path| text(path)).collect()),
        );
    }
    // The run's own secrets (#942): how many, and the digest of the sorted
    // list, never the paths, which name the operator's private files.
    if !policy.run_secrets.is_empty() {
        let mut sorted = policy.run_secrets.clone();
        sorted.sort();
        fields.insert(
            "run_secrets".to_owned(),
            Value::Object(BTreeMap::from([
                ("count".to_owned(), count(sorted.len() as u64)),
                (
                    "sha256".to_owned(),
                    text(&crate::digest::sha256_hex(sorted.join("\n").as_bytes())),
                ),
            ])),
        );
    }
    // The session's own TMPDIR, where its commands' scratch went.
    if let Some(tmpdir) = &policy.tmpdir {
        fields.insert("tmpdir".to_owned(), text(tmpdir));
    }
    Value::Object(fields)
}

/// What the loop runs a call under, held by the session for its length.
// Each flag is one of the regimen's own on-or-off switches, as it wrote it.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug)]
pub struct Tools {
    /// The confinement, opened at start.
    pub confinement: Confinement,
    /// What the writable directories held at start, for the receipt's
    /// `reference_modified` (#830).
    pub baseline: Baseline,
    /// The policy it was opened for.
    pub policy: Policy,
    /// The worktree, absolute: where commands run.
    pub worktree: PathBuf,
    /// The worktree as a call's line records it ([`cwd_label`]).
    pub cwd: String,
    /// The step bound: the `max_steps`-th request's calls do not run.
    pub max_steps: Option<u32>,
    /// Who is asked before the model does something, in a session that asks
    /// (`approval = "ask"`); `None` in one that asks before nothing.
    pub asks: Option<Decider>,
    /// Whether a call the model writes as text is recovered when a turn
    /// makes no native call (#560).
    pub text_fallback: bool,
    /// The cap on what the model is shown of a tool's output (#554).
    pub output_cap: OutputCap,
    /// The recording's directory, where a capped output is kept whole;
    /// `None` when the session keeps no recording.
    pub recording: Option<PathBuf>,
    /// The session's read tool, by name, when it offers one: what the cap's
    /// notice tells the model to read the whole output with.
    pub read_tool: Option<String>,
    /// The tools the model is offered (#557).
    pub surface: ToolSurface,
    /// Whether background commands are on (#614): `bash` takes
    /// `is_background`, and `task_stop` is offered.
    pub background: bool,
    /// A call's default timeout, in milliseconds (#613); `None`, none.
    pub timeout_ms: Option<u64>,
    /// The roots the model is shown in place of where it ran: a scenario's
    /// on a canned substrate (`--shown-root`); none, otherwise.
    pub shown_roots: super::shown::ShownRoots,
    /// The call hooks the regimen turned on ([`super::call_hook`]): each
    /// acts just before a `bash`, `edit` or `write` call and on its result.
    pub call_hooks: Vec<Box<dyn super::call_hook::CallHook>>,
}

vocabulary! {
    /// Who answers the questions of a session that asks.
    Decider {
        /// Nobody, so each answer is a no (the gym, #298 point 9).
        Decline => "decline",
        /// An operator, through `serve`'s `POST /approve` (point 8). The loop
        /// waits, with no timeout.
        Operator => "operator",
    }
}

vocabulary! {
    /// An operator's answer to a question.
    Decision {
        /// Yes, this once.
        Once => "once",
        /// Yes, to this and to everything that comes, whatever it is, until
        /// the session ends.
        Session => "session",
        /// No.
        Decline => "decline",
    }
}

/// A question that waits on the operator before a call is made: what
/// `/events` shows as `event: waiting` (#298 point 8), and what `GET /state`
/// has as its `approval` (#756). It has the call's tool and arguments, and
/// what a person needs to know beside them, so that whoever puts it to them
/// needs nothing else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    /// The request whose response carried the call.
    pub request: u64,
    /// The call's id: what `POST /approve` names.
    pub id: String,
    /// The tool's name.
    pub name: String,
    /// The arguments, as the model wrote them.
    pub arguments: String,
    /// What is said beside them.
    pub about: About,
    /// How many times the operator was asked about the call before, and said yes to
    /// what was not so any more by then.
    pub again: u32,
}

/// What a question says of a call beside its tool and its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum About {
    /// Of a command, a `write` or an `edit`: the folder that it runs in, as a
    /// command's line records it, and what a `write` or an `edit` would replace,
    /// where there is something.
    Here(String, Option<Replaced>),
    /// Of a tool of an MCP server: the server's name, and what the server
    /// calls the tool for a person.
    Tool(String, String),
}

impl Prompt {
    /// The question as one line of JSON: the `waiting` event's data.
    #[must_use]
    pub fn render(&self) -> String {
        let mut out = String::new();
        json::render(&self.value(), &mut out);
        out
    }

    /// The same as a value. It has the `request`, `id`, `name` and `arguments`
    /// that the call's `tool_call` line will have, and beside them:
    ///
    /// - of a command, a `write` and an `edit`, the `cwd`;
    /// - of a `write` over a file that is there, `replaces`, an object with that
    ///   file's `text`;
    /// - of an `edit`, `replaces` too, whose `text` is the file's own lines: whole
    ///   ones, from the first place that it changes to the last one, with three
    ///   before them and three after them;
    /// - an empty object in either's place where the text cannot be shown;
    /// - of a tool of an MCP server, the `server` and the tool's `title`;
    /// - `again`, where the operator has said yes to the call already and what the
    ///   question said was not so any more: how many times that was.
    #[must_use]
    pub fn value(&self) -> Value {
        let text = |s: &str| Value::String(s.to_owned());
        let mut fields = named(self.request, &self.id);
        let mut put = |key: &str, value: Value| fields.insert(key.to_owned(), value);
        put("name", text(&self.name));
        put("arguments", text(&self.arguments));
        match &self.about {
            About::Here(cwd, replaced) => {
                put("cwd", text(cwd));
                if let Some(replaced) = replaced {
                    let now = match replaced {
                        Replaced::Text(now) => BTreeMap::from([("text".to_owned(), text(now))]),
                        Replaced::Unseen(_) => BTreeMap::new(),
                    };
                    put("replaces", Value::Object(now));
                }
            }
            About::Tool(server, title) => {
                put("server", text(server));
                put("title", text(title));
            }
        }
        if self.again > 0 {
            put("again", Value::Integer(i64::from(self.again)));
        }
        Value::Object(fields)
    }
}

/// The `answered` event's data once the prompt on the call `id` of `request` is
/// decided: `{request, id}`.
#[must_use]
pub fn answered(request: u64, id: &str) -> String {
    let mut out = String::new();
    json::render(&Value::Object(named(request, id)), &mut out);
    out
}

/// Which call a prompt is about: its `request` and its `id`.
fn named(request: u64, id: &str) -> BTreeMap<String, Value> {
    let request = i64::try_from(request).unwrap_or(i64::MAX);
    BTreeMap::from([
        ("request".to_owned(), Value::Integer(request)),
        ("id".to_owned(), Value::String(id.to_owned())),
    ])
}

#[cfg(test)]
pub(in crate::drive) mod tests {
    use super::*;
    use crate::client::shape::{Role, ToolCall};

    /// A tool that is not there is answered with the three names that are nearest
    /// to it, and first with one that it begins with.
    #[test]
    fn a_tool_that_is_not_there_is_told_the_nearest_names() {
        let tools = ToolSurface::Standard.tools_with(true);
        let near = |name: &str| {
            let told = no_such_tool_text(name, &tools);
            let (_, near) = told.split_once("Did you mean one of: ").expect(name);
            near.to_owned()
        };
        assert_eq!(near("raed"), r#""read", "bash", "grep"?"#);
        assert!(near("task_stopp").starts_with(r#""task_stop", "#));
        // `task_stop` has more of its letters.
        assert!(near("grep_task_stop").starts_with(r#""grep", "task_stop", "#));
        for (one, other, letters) in [
            ("", "", 0),
            ("read", "read", 0),
            ("", "read", 4),
            ("raed", "read", 2),
            ("glob", "globs", 1),
            ("sitting", "kitten", 3),
        ] {
            assert_eq!(letters_between(one, other), letters, "{one}, {other}");
            assert_eq!(letters_between(other, one), letters, "{other}, {one}");
        }
    }

    /// `tool_surface` (#557): absent or `bash`, today's single tool;
    /// `standard`, `bash` and the standard set, with `read` as the read tool
    /// a capped output's notice names; anything else refused.
    #[test]
    fn the_tool_surface_is_bash_or_standard() {
        let read = |text: &str| tool_surface(&regimen::parse(text).expect("a regimen"));
        assert_eq!(read(""), Ok(ToolSurface::Bash));
        assert_eq!(read("tool_surface = \"bash\"\n"), Ok(ToolSurface::Bash));
        assert_eq!(
            read("tool_surface = \"standard\"\n"),
            Ok(ToolSurface::Standard)
        );
        assert!(read("tool_surface = \"everything\"\n").is_err());
        let names = |surface: ToolSurface| -> Vec<String> {
            surface.tools().into_iter().map(|tool| tool.name).collect()
        };
        assert_eq!(names(ToolSurface::Bash), ["bash"]);
        assert_eq!(
            names(ToolSurface::Standard),
            ["bash", "read", "write", "edit", "grep", "glob"]
        );
        assert_eq!(ToolSurface::Bash.read_tool(), None);
        assert_eq!(ToolSurface::Standard.read_tool().as_deref(), Some("read"));
    }

    /// `[tool_output]` (#554): absent, the convention's default cap; `cap =
    /// false`, the output kept whole; limits set by `max_lines` and
    /// `max_bytes`; anything else refused.
    #[test]
    fn the_tool_output_table_reads_as_the_default_cap_keep_or_its_limits() {
        let read = |text: &str| output_cap(&regimen::parse(text).expect("a regimen"));
        assert_eq!(read(""), Ok(OutputCap::DEFAULT));
        assert_eq!(read("[tool_output]\ncap = false\n"), Ok(OutputCap::Keep));
        assert_eq!(
            read("[tool_output]\nmax_lines = 100\n"),
            Ok(OutputCap::Capped {
                max_lines: 100,
                max_bytes: 51_200
            })
        );
        assert_eq!(
            read("[tool_output]\nmax_lines = 10\nmax_bytes = 2048\n"),
            Ok(OutputCap::Capped {
                max_lines: 10,
                max_bytes: 2048
            })
        );
        for refused in [
            "tool_output = 4000\n",
            "[tool_output]\ncap = \"no\"\n",
            "[tool_output]\nmax_lines = 0\n",
            "[tool_output]\nmax_bytes = \"lots\"\n",
        ] {
            assert!(read(refused).is_err(), "{refused}");
        }
    }

    pub(in crate::drive) fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "diet-tool-loop-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch dir");
        dir
    }

    /// A command of the model's can write the project's `.git/config`, and git runs
    /// the programs that it names. The drive reads git by itself, outside the sandbox,
    /// and none of them runs there: neither the one that says which files have changed,
    /// nor the hook of a git that writes its index anew. A plain git runs both.
    #[cfg(unix)]
    #[test]
    fn the_drives_own_git_runs_no_program_that_the_project_names() {
        use std::os::unix::fs::PermissionsExt as _;
        let tree = scratch("own-git");
        let git = |args: &[&str]| {
            let mut git = Command::new("git");
            git.args(["-c", "user.name=t", "-c", "user.email=t@example.com"]);
            let said = git.args(args).current_dir(&tree).output();
            assert!(said.expect("git runs").status.success(), "{args:?}");
        };
        // The index has the times of the file from before it is written.
        let saved = || std::fs::write(tree.join("a"), "a\n").expect("written");
        saved();
        git(&["init", "--quiet"]);
        git(&["add", "a"]);
        git(&["commit", "--quiet", "--message", "one"]);
        let (hooks, ran) = (tree.join(".git/named"), tree.join(".git/ran"));
        std::fs::create_dir(&hooks).expect("a folder");
        for name in ["fsmonitor", "post-index-change"] {
            let at = hooks.join(name);
            let script = format!("#!/bin/sh\necho {name} >> '{}'\n", ran.display());
            std::fs::write(&at, script).expect("written");
            let runs = std::fs::Permissions::from_mode(0o755);
            std::fs::set_permissions(&at, runs).expect("it runs");
        }
        git(&["config", "core.hooksPath", &hooks.to_string_lossy()]);
        // git gives this one to a shell.
        let asked = format!("'{}'", hooks.join("fsmonitor").display());
        git(&["config", "core.fsmonitor", &asked]);
        let _ = std::fs::remove_file(&ran);
        for _ in 0..2 {
            std::thread::sleep(std::time::Duration::from_millis(20));
            saved();
            assert_eq!(porcelain(&tree), "");
            saved();
            for args in [&["status"][..], &["ls-files", "--others"]] {
                let said = git_reading(&tree, args).expect("it runs");
                assert!(said.status.success(), "{args:?}: {said:?}");
            }
        }
        assert!(!ran.exists(), "{:?}", std::fs::read_to_string(&ran));
        std::thread::sleep(std::time::Duration::from_millis(20));
        saved();
        git(&["status"]);
        let ran = std::fs::read_to_string(&ran).expect("a plain git runs them");
        for name in ["fsmonitor", "post-index-change"] {
            assert!(ran.contains(name), "{ran}");
        }
        let _ = std::fs::remove_dir_all(&tree);
    }

    #[test]
    fn a_calls_fragments_assemble_in_order_and_its_first_id_and_name_stand() {
        let mut calls = Calls::default();
        calls.piece(0, Some("a"), Some("bash"), "{");
        calls.piece(1, Some("b"), Some("bash"), "{}");
        calls.piece(0, None, None, "\"command\":\"ls\"}");
        assert_eq!(
            calls.into_calls(9, &[]),
            [
                Call {
                    index: 0,
                    id: "a".to_owned(),
                    name: "bash".to_owned(),
                    arguments: "{\"command\":\"ls\"}".to_owned()
                },
                Call {
                    index: 1,
                    id: "b".to_owned(),
                    name: "bash".to_owned(),
                    arguments: "{}".to_owned()
                },
            ]
        );
    }

    /// The first call that comes with an id keeps it. One that comes with
    /// none, or with one that a call in the conversation or before it in the
    /// answer has, gets one of the drive's own, which is free too.
    #[test]
    fn a_call_with_no_id_or_with_one_that_is_taken_is_given_its_own() {
        let ids = |sent: &[Option<&str>], conversation: &[Message]| -> Vec<String> {
            let mut calls = Calls::default();
            for (index, id) in (0..).zip(sent) {
                calls.piece(index, *id, Some(BASH), "{}");
            }
            let calls = calls.into_calls(9, conversation);
            calls.into_iter().map(|call| call.id).collect()
        };
        let sent = [None, Some("a"), Some(""), Some("a"), Some("b")];
        assert_eq!(
            ids(&sent, &[]),
            ["drive-9-0", "a", "drive-9-2", "drive-9-3", "b"]
        );
        let mut said = Message::new(Role::Assistant, String::new());
        said.tool_calls = ["b", "drive-9-0"]
            .map(|id| ToolCall {
                id: id.to_owned(),
                name: BASH.to_owned(),
                arguments: "{}".to_owned(),
            })
            .to_vec();
        assert_eq!(
            ids(&[None, Some("a"), Some("b")], &[said]),
            ["drive-9-0-2", "a", "drive-9-2"]
        );
    }

    #[test]
    fn the_bash_tools_arguments_are_one_command_string_and_nothing_else() {
        assert_eq!(command_of("{\"command\":\"ls\"}"), Some("ls".to_owned()));
        assert_eq!(command_of("{\"command\":1}"), None);
        assert_eq!(command_of("{\"command\":\"ls\",\"x\":1}"), None);
        assert_eq!(command_of("{\"command\":\"ls\""), None);
        assert_eq!(command_of("[\"ls\"]"), None);
    }

    #[test]
    fn the_bash_tool_renders_as_i0_declared_it_with_its_own_words() {
        let mut out = String::new();
        json::render(&bash_tool().schema, &mut out);
        assert_eq!(
            out,
            "{\"properties\":{\"command\":{\"description\":\"Shell command to execute\",\
             \"type\":\"string\"}},\"required\":[\"command\"],\"type\":\"object\"}"
        );
    }

    /// Before #558, `bash` was I0's definition byte for byte, and no
    /// description.
    /// A call's own timeout (#613): none, 0 for no timeout, a whole number
    /// of milliseconds with no upper bound (#931), or refused in Qwen Code's
    /// words.
    #[test]
    fn a_calls_timeout_is_read_or_refused_in_qwens_words() {
        assert_eq!(timeout_of(r#"{"command":"ls"}"#), Ok(CallTimeout::Unset));
        assert_eq!(
            timeout_of(r#"{"command":"ls","timeout":5000}"#),
            Ok(CallTimeout::After(5000))
        );
        assert_eq!(
            timeout_of(r#"{"command":"ls","timeout":3600000}"#),
            Ok(CallTimeout::After(3_600_000))
        );
        assert_eq!(
            timeout_of(r#"{"command":"ls","timeout":0}"#),
            Ok(CallTimeout::Never)
        );
        assert_eq!(CallTimeout::Never.or(Some(120_000)), None);
        assert_eq!(CallTimeout::Unset.or(Some(120_000)), Some(120_000));
        assert_eq!(
            timeout_of(r#"{"command":"ls","timeout":-1}"#),
            Err("Timeout must be 0 or a positive number.")
        );
        assert_eq!(
            timeout_of(r#"{"command":"ls","timeout":"soon"}"#),
            Err("Timeout must be an integer number of milliseconds.")
        );
        assert_eq!(
            timeout_of(r#"{"command":"ls","timeout":1.5}"#),
            Err("Timeout must be an integer number of milliseconds.")
        );
        assert_eq!(
            command_of(r#"{"command":"ls","timeout":5000}"#).as_deref(),
            Some("ls")
        );
    }

    /// The description (#613) names the default in Qwen Code's words, or
    /// that there is none, and with background commands its advice.
    #[test]
    fn the_timed_description_names_the_default_and_the_background() {
        let with = bash_description(true, Some(120_000));
        assert!(
            with.contains("If not specified, commands will timeout after 120000ms (2 minutes).")
        );
        assert!(with.contains("use `is_background: true` instead of a larger timeout"));
        assert!(!with.contains("There is no timeout"));
        assert!(
            with.contains("0 for none") && !with.contains("600000"),
            "{with}"
        );
        let without = bash_description(false, None);
        assert!(without.contains("a command runs until it exits or the turn is cancelled"));
        assert!(!without.contains("is_background"));
        let tool = bash_tool_timed(false, Some(30_000));
        let mut out = String::new();
        json::render(&tool.schema, &mut out);
        assert!(
            out.contains(
                "\"timeout\":{\"description\":\"Optional timeout in milliseconds, 0 for none\",\
             \"minimum\":0,\"type\":\"integer\"}"
            ),
            "{out}"
        );
        assert_eq!(
            bash_timeout_ms(&crate::formats::regimen::parse("").expect("a regimen")),
            Some(120_000)
        );
    }

    /// What a timed background session sends (`tools_timed`, live serve's
    /// surface) names `task_stop` as a tool, in the maintainer's words, with
    /// a timeout or with none.
    #[test]
    fn a_timed_background_bash_names_task_stop_as_a_tool() {
        const LINE: &str = "- With `is_background: true` the call returns at once with the job's \
             id, its output file and its status file, and the command keeps running, with no \
             timeout. To stop it, call the `task_stop` tool with the job's id: it is a tool, not \
             a shell command. When the job ends a notification says so.";
        for timeout in [None, Some(120_000)] {
            let tools = ToolSurface::Bash.tools_timed(true, timeout);
            let description = tools[0].description.clone().expect("a description");
            assert!(description.contains(LINE), "{description}");
            assert!(
                !description.contains("`task_stop` stops it"),
                "{description}"
            );
        }
    }

    #[test]
    fn the_bash_tool_before_its_description_is_i0s() {
        let tool = bash_tool_before_its_description();
        assert_eq!(tool.name, BASH);
        assert_eq!(tool.description, None);
        let mut out = String::new();
        json::render(&tool.schema, &mut out);
        assert_eq!(
            out,
            "{\"properties\":{\"command\":{\"description\":\"the command to run in bash\",\
             \"type\":\"string\"}},\"required\":[\"command\"],\"type\":\"object\"}"
        );
    }

    #[test]
    fn the_regimen_declares_the_loop_by_its_approval() {
        let read = |text: &str| declared(&regimen::parse(text).expect("a regimen"));
        assert_eq!(read("arm = \"x\"\n"), Ok(None));
        let loop_of = |asks, max_steps| Declared {
            max_steps,
            asks,
            text_fallback: false,
            output_cap: OutputCap::DEFAULT,
            surface: ToolSurface::Bash,
            background: true,
            timeout_ms: Some(DEFAULT_TIMEOUT_MS),
        };
        assert_eq!(
            read("approval = \"ask\"\n[limits]\nmax_steps = 4\n"),
            Ok(Some(loop_of(true, Some(4))))
        );
        assert_eq!(
            read("approval = \"none\"\n"),
            Ok(Some(loop_of(false, None)))
        );
        assert!(read("approval = \"always\"\n").is_err());
        assert!(read("approval = true\n").is_err());
        // #560: the text fallback, `off` unless declared `on`.
        let on = read("approval = \"none\"\ntool_call_text_fallback = \"on\"\n")
            .expect("declared")
            .expect("runs commands");
        assert!(on.text_fallback);
        assert!(read("approval = \"none\"\ntool_call_text_fallback = \"yes\"\n").is_err());
        // #1149: the per-call changes, `off` unless declared `on`, and
        // refused at start for any other word, commands or none.
        assert!(
            read("approval = \"none\"\ncall_changes = \"on\"\n")
                .expect("declared")
                .is_some()
        );
        assert!(read("approval = \"none\"\ncall_changes = \"yes\"\n").is_err());
        assert!(read("call_changes = \"yes\"\n").is_err());
        // #1150: the edit lever likewise, and only where the surface offers
        // `edit`: `bash` alone has none to refuse.
        assert!(
            read(
                "approval = \"none\"\ntool_surface = \"standard\"\nedit_requires_shown = \"on\"\n",
            )
            .expect("declared")
            .is_some()
        );
        assert!(read("approval = \"none\"\nedit_requires_shown = \"on\"\n").is_err());
        assert!(
            read("approval = \"none\"\nedit_requires_shown = \"off\"\n").is_ok(),
            "off asks nothing of the surface"
        );
        assert!(read("approval = \"none\"\nedit_requires_shown = \"yes\"\n").is_err());
        assert!(read("edit_requires_shown = \"yes\"\n").is_err());
        assert!(read("approval = \"none\"\n[limits]\nmax_steps = 0\n").is_err());
    }

    /// A scratch git checkout at `dir`, its programs off as the receipt's.
    fn checkout(dir: &Path) {
        std::fs::create_dir_all(dir).expect("a checkout's directory");
        let init = Command::new("git")
            .args(["init", "-q"])
            .current_dir(dir)
            .status()
            .expect("git runs");
        assert!(init.success());
    }

    /// The Unix sockets a session's commands could connect to are named on
    /// its receipt (the browser-testing design).
    #[test]
    fn the_receipt_names_the_unix_sockets_its_commands_could_reach() {
        let mut policy = Policy::merged_usr();
        policy.unix_sockets = vec!["/private/tmp/cd-1.sock".to_owned()];
        let receipt = receipt(Counts::default(), &policy, &BTreeMap::new());
        let Value::Object(fields) = receipt else {
            panic!("a receipt is an object")
        };
        assert_eq!(
            fields.get("unix_sockets"),
            Some(&Value::Array(vec![Value::String(
                "/private/tmp/cd-1.sock".to_owned()
            )]))
        );
    }

    /// The session's own TMPDIR is named on the receipt and is not a
    /// reference: a scratch file there is no change to report.
    #[test]
    fn the_receipt_names_the_sessions_tmpdir_and_reports_nothing_of_its_scratch() {
        let mut policy = Policy::merged_usr();
        let tmp = policy.session_tmpdir().expect("a TMPDIR");
        let baseline = reference_baseline(&policy);
        std::fs::write(tmp.join("scratch"), "x").expect("scratch");
        assert!(reference_modified(&policy, &baseline).is_empty());
        let receipt = receipt(Counts::default(), &policy, &BTreeMap::new());
        let Value::Object(fields) = receipt else {
            panic!("a receipt is an object")
        };
        assert_eq!(
            fields.get("tmpdir"),
            Some(&Value::String(tmp.to_string_lossy().into_owned()))
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_writable_reference_checkouts_changes_are_its_porcelain_status() {
        let dir = scratch("reference");
        let reference = dir.join("reference");
        checkout(&reference);
        std::fs::write(reference.join("touched.txt"), "x").expect("a change");
        let mut policy = Policy::unconfined();
        policy.writable = vec![reference.to_string_lossy().into_owned()];
        let baseline = reference_baseline(&policy);
        let modified = reference_modified(&policy, &baseline);
        assert_eq!(
            modified,
            BTreeMap::from([(
                reference.to_string_lossy().into_owned(),
                "?? touched.txt\n".to_owned()
            )]),
            "the checkout, and its status as git prints it"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #830, from T1 on the floor: a writable directory holding checkouts --
    /// `~/git/reference/Babylon`, three repositories side by side -- names
    /// each repository under it with its own status, a file added and one
    /// edited during the session; an untouched one is named, clean.
    #[test]
    fn a_writable_directory_of_checkouts_names_each_repository_and_its_changes() {
        let dir = scratch("reference-tree");
        let tree = dir.join("Babylon");
        let lite = tree.join("Babylon-Lite");
        let docs = tree.join("Documentation");
        checkout(&lite);
        checkout(&docs);
        std::fs::write(lite.join("vite.config.ts"), "export default {}\n").expect("a file");
        let commit = |repo: &Path| {
            for args in [
                &["add", "-A"][..],
                &[
                    "-c",
                    "user.name=t",
                    "-c",
                    "user.email=t@example.com",
                    "commit",
                    "-qm",
                    "base",
                ][..],
            ] {
                let ran = Command::new("git").args(args).current_dir(repo).status();
                assert!(ran.expect("git runs").success());
            }
        };
        commit(&lite);
        let mut policy = Policy::unconfined();
        policy.writable = vec![tree.to_string_lossy().into_owned()];
        let baseline = reference_baseline(&policy);
        std::fs::write(
            lite.join("vite.config.ts"),
            "export default { plugins: [] }\n",
        )
        .expect("an edit");
        std::fs::write(lite.join("scene252.ts"), "// new\n").expect("an addition");
        let modified = reference_modified(&policy, &baseline);
        let key = |repo: &str| format!("{}/{repo}", tree.to_string_lossy());
        assert_eq!(
            modified,
            BTreeMap::from([
                (
                    key("Babylon-Lite"),
                    " M vite.config.ts\n?? scene252.ts\n".to_owned()
                ),
                (key("Documentation"), String::new()),
            ]),
            "each repository under the writable path, never {{}}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #830: a writable directory holding no repository is compared against
    /// its files at the session's start -- added, modified, deleted, in
    /// git's porcelain letters -- and one that cannot be judged says so.
    #[test]
    fn a_writable_directory_without_a_repository_is_compared_with_its_start() {
        let dir = scratch("reference-plain");
        let plain = dir.join("plain");
        std::fs::create_dir_all(plain.join("lab")).expect("a plain dir");
        std::fs::write(plain.join("kept.txt"), "same").expect("a file");
        std::fs::write(plain.join("lab/edited.txt"), "before").expect("a file");
        std::fs::write(plain.join("gone.txt"), "x").expect("a file");
        let missing = dir.join("never-made");
        let mut policy = Policy::unconfined();
        policy.writable = vec![
            plain.to_string_lossy().into_owned(),
            missing.to_string_lossy().into_owned(),
        ];
        let baseline = reference_baseline(&policy);
        std::fs::write(plain.join("lab/edited.txt"), "after, and longer").expect("an edit");
        std::fs::write(plain.join("added.txt"), "new").expect("an addition");
        std::fs::remove_file(plain.join("gone.txt")).expect("a deletion");
        let modified = reference_modified(&policy, &baseline);
        assert_eq!(
            modified[&plain.to_string_lossy().into_owned()],
            " D gone.txt\n M lab/edited.txt\n?? added.txt\n"
        );
        assert!(
            modified[&missing.to_string_lossy().into_owned()].starts_with("not judged:"),
            "{modified:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_cwd_is_recorded_as_a_tilde_path_under_home_and_never_expanded() {
        let home = Path::new("/var/lib/drive");
        assert_eq!(
            cwd_label(Path::new("/var/lib/drive/git/x"), Some(home)),
            "~/git/x"
        );
        assert_eq!(cwd_label(Path::new("/srv/x"), Some(home)), "/srv/x");
        assert_eq!(cwd_label(Path::new("/srv/x"), None), "/srv/x");
    }
}
