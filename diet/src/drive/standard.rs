//! The standard tool surface (#557): `read`, `write`, `edit`, `grep` and
//! `glob` beside `bash`, as the harnesses compared offer them.
//!
//! By the maintainer's rule each aspect follows Pi and `OpenCode` 2 where
//! they agree and Qwen Code where they do not (at the commits
//! `docs/harness-baseline.md` reads):
//!
//! * **names** -- `read`, `write`, `edit`, `grep`: Pi and `OpenCode` 2
//!   agree. File-name search they name differently (`find`, `glob`), so
//!   Qwen Code's `glob`.
//! * **parameters** -- `write`'s `path` and `content`, and `read`'s `path`,
//!   `offset` (a 1-based line) and `limit`: they agree. `edit`'s differ, so
//!   Qwen Code's: `file_path`, `old_string`, `new_string`, `replace_all`;
//!   `grep`'s too: `pattern`, `glob`, `path`, `limit`. `glob` takes
//!   `pattern`, `path` and `limit`, as both do.
//! * **rules** -- neither requires a read before an edit or an absolute
//!   path, so neither does this by default; a relative path resolves
//!   against the worktree. A read before an edit is a lever, off by default
//!   ([`super::edit_requires_shown`], #1150): on, `edit` refuses a file whose text
//!   the context does not show, as Qwen Code's prior-read check refuses one
//!   unread (`qc:packages/core/src/tools/priorReadEnforcement.ts`, 296-316
//!   at `c0c697c8`). Its scope is narrower than Qwen Code's: `write` over an
//!   existing file is not checked, though Qwen Code checks it
//!   (`write-file.ts`, "overwriting"); a directory or a special file gets
//!   the same refusal, where Qwen Code gives each its own words; and a file
//!   read by a symlinked path and edited by its real one is refused, since a
//!   file's key resolves the worktree's own symlink alone. Both cap a read at 2000 lines or 50 KiB. Where they differ,
//!   Qwen Code's: a search always case-insensitive, capped at 1000 lines or
//!   25,000 characters; file names newest first, at most 100.
//! * **descriptions and results** -- they differ, so Qwen Code's
//!   (`qc:packages/core/src/tools/edit.ts`, `write-file.ts`,
//!   `read-file.ts`), its tool names swapped for these and the sentences
//!   stating rules this surface does not enforce removed.
//!
//! **Containment:** every tool runs as a helper command through the
//! session's own confinement ([`crate::isolation::Confinement::run_with_input`]), so the
//! kernel judges each path as it judges a `bash` command's. A session that asks
//! before the model does something asks before a `write` and an `edit`, and
//! [`ahead`] is what it knows of one by then. A cancel stops them as it stops
//! `bash`, but for a write that has begun ([`write_text`]).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use crate::client::shape::ToolDefinition;
use crate::client::vocabulary;
use crate::digest::sha256_hex;
use crate::formats::record::json::Value;

/// A call's arguments: the model's output, a foreign format, read with
/// `serde_json` (a `null` for an optional parameter is omitted).
type Args = serde_json::Map<String, serde_json::Value>;

use super::paths::Listed;
use super::tool_loop::Tools;

/// The read tool's name.
pub const READ: &str = "read";
/// The write tool's name.
pub const WRITE: &str = "write";
/// The edit tool's name.
pub const EDIT: &str = "edit";
/// The content search tool's name.
pub const GREP: &str = "grep";
/// The file-name search tool's name.
pub const GLOB: &str = "glob";

/// The most lines a read shows (Pi and `OpenCode` 2).
const READ_MAX_LINES: usize = 2000;
/// The most bytes a read shows (Pi and `OpenCode` 2).
const READ_MAX_BYTES: usize = 51_200;
/// Lines of context around an edit's snippet (Qwen Code `editHelper.ts`).
const SNIPPET_CONTEXT_LINES: usize = 4;
/// A changed region longer than this shows no snippet.
const SNIPPET_MAX_LINES: usize = 1000;

/// Whether `name` is a standard tool this module runs.
#[must_use]
pub fn is_standard(name: &str) -> bool {
    [READ, WRITE, EDIT, GREP, GLOB].contains(&name)
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

pub(crate) fn property(kind: &str, description: &str) -> Value {
    Value::Object(BTreeMap::from([
        ("description".to_owned(), text(description)),
        ("type".to_owned(), text(kind)),
    ]))
}

pub(crate) fn definition(
    name: &str,
    description: &str,
    properties: &[(&str, Value)],
    required: &[&str],
) -> ToolDefinition {
    ToolDefinition {
        name: name.to_owned(),
        description: Some(description.to_owned()),
        schema: Value::Object(BTreeMap::from([
            (
                "properties".to_owned(),
                Value::Object(
                    properties
                        .iter()
                        .map(|(key, value)| ((*key).to_owned(), value.clone()))
                        .collect(),
                ),
            ),
            (
                "required".to_owned(),
                Value::Array(required.iter().map(|key| text(key)).collect()),
            ),
            ("type".to_owned(), text("object")),
        ])),
    }
}

/// The standard tools, in the order a request declares them after `bash`.
#[must_use]
pub fn definitions() -> Vec<ToolDefinition> {
    vec![
        read_tool(),
        write_tool(),
        edit_tool(),
        grep_tool(),
        glob_tool(),
    ]
}

/// `read`: Qwen Code's description, its rules this surface does not
/// enforce (an absolute path) and what it cannot read (PDFs, notebooks,
/// media) removed; Pi's and `OpenCode` 2's parameters.
#[must_use]
pub fn read_tool() -> ToolDefinition {
    definition(
        READ,
        "Reads and returns the content of a specified file. If the file is large, the content \
         will be truncated. For text files, the tool's response will clearly indicate if \
         truncation has occurred and will provide details on how to read more of the file \
         using the 'offset' and 'limit' parameters. Handles text and images (PNG, JPG, GIF, \
         WEBP). For text files, it can read specific line ranges.",
        &[
            (
                "path",
                property(
                    "string",
                    "The path to the file to read, absolute or relative to the working directory.",
                ),
            ),
            (
                "offset",
                property(
                    "integer",
                    "Optional: the 1-based line number to start reading from. Use with 'limit' \
                     to paginate through large files.",
                ),
            ),
            (
                "limit",
                property(
                    "integer",
                    "Optional: maximum number of lines to read. Use with 'offset' to paginate \
                     through large files. If omitted, reads the entire file (if feasible, up to \
                     a default limit).",
                ),
            ),
        ],
        &["path"],
    )
}

/// `write`: Qwen Code's description, its read-first and absolute-path rules
/// removed; Pi's and `OpenCode` 2's parameters.
#[must_use]
pub fn write_tool() -> ToolDefinition {
    definition(
        WRITE,
        "Writes content to a specified file in the local filesystem. If the file does not \
         exist it is created, with its parent directories; if it exists it is overwritten.",
        &[
            (
                "path",
                property(
                    "string",
                    "The path to the file to write to, absolute or relative to the working \
                     directory.",
                ),
            ),
            (
                "content",
                property("string", "The content to write to the file."),
            ),
        ],
        &["path", "content"],
    )
}

/// `edit`: Qwen Code's description and parameters, its read-first and
/// absolute-path rules and its user-modification note removed.
#[must_use]
pub fn edit_tool() -> ToolDefinition {
    definition(
        EDIT,
        "Replaces text within a file. By default, replaces a single occurrence. Set \
         `replace_all` to true when you intend to modify every instance of `old_string`. This \
         tool requires providing significant context around the change to ensure precise \
         targeting.\n\nExpectation for required parameters:\n1. `old_string` MUST be the exact \
         literal text to replace (including all whitespace, indentation, newlines, and \
         surrounding code etc.).\n2. `new_string` MUST be the exact literal text to replace \
         `old_string` with (also including all whitespace, indentation, newlines, and \
         surrounding code etc.). Ensure the resulting code is correct and idiomatic.\n3. NEVER \
         escape `old_string` or `new_string`, that would break the exact literal text \
         requirement.\n**Important:** If ANY of the above are not satisfied, the tool will \
         fail. CRITICAL for `old_string`: Must uniquely identify the single instance to change. \
         Include at least 3 lines of context BEFORE and AFTER the target text, matching \
         whitespace and indentation precisely. If this string matches multiple locations, or \
         does not match exactly, the tool will fail.",
        &[
            (
                "file_path",
                property(
                    "string",
                    "The path to the file to modify, absolute or relative to the working \
                     directory.",
                ),
            ),
            (
                "old_string",
                property(
                    "string",
                    "The exact literal text to replace, preferably unescaped. For single \
                     replacements (default), include at least 3 lines of context BEFORE and \
                     AFTER the target text, matching whitespace and indentation precisely. If \
                     this string is not the exact literal text (i.e. you escaped it) or does not \
                     match exactly, the tool will fail.",
                ),
            ),
            (
                "new_string",
                property(
                    "string",
                    "The exact literal text to replace `old_string` with, preferably unescaped. \
                     Provide the EXACT text. Ensure the resulting code is correct and idiomatic.",
                ),
            ),
            (
                "replace_all",
                property(
                    "boolean",
                    "Replace all occurrences of old_string (default false).",
                ),
            ),
        ],
        &["file_path", "old_string", "new_string"],
    )
}

/// `grep`: Qwen Code's description, its tool name ours; Qwen Code's
/// parameters (Pi and `OpenCode` 2 differ).
#[must_use]
pub fn grep_tool() -> ToolDefinition {
    definition(
        GREP,
        "A powerful search tool built on ripgrep\n\n  Usage:\n  - ALWAYS use the grep tool for \
         search tasks. NEVER invoke `grep` or `rg` as a Bash command. The grep tool has been \
         optimized for correct permissions and access.\n  - Supports full regex syntax (e.g., \
         \"log.*Error\", \"function\\s+\\w+\")\n  - Filter files with glob parameter (e.g., \
         \"*.js\", \"**/*.tsx\")\n  - Pattern syntax: Uses ripgrep (not grep) - special regex \
         characters need escaping (use `interface\\{\\}` to find `interface{}` in Go code)\n",
        &[
            (
                "pattern",
                property(
                    "string",
                    "The regular expression pattern to search for in file contents",
                ),
            ),
            (
                "glob",
                property(
                    "string",
                    "Glob pattern to filter files (e.g. \"*.js\", \"*.{ts,tsx}\") - maps to rg --glob",
                ),
            ),
            (
                "path",
                property(
                    "string",
                    "File or directory to search in (rg PATH). Defaults to current working \
                     directory.",
                ),
            ),
            (
                "limit",
                property(
                    "integer",
                    "Limit output to first N lines/entries. Must be a positive integer. Optional \
                     - shows all matches if not specified.",
                ),
            ),
        ],
        &["pattern"],
    )
}

/// `glob`: Qwen Code's name and description; `pattern`, `path` and
/// `limit` as Pi and `OpenCode` 2 both take them, the descriptions Qwen
/// Code's where it has them.
#[must_use]
pub fn glob_tool() -> ToolDefinition {
    definition(
        GLOB,
        "Fast file pattern matching tool that works with any codebase size\n- Supports glob \
         patterns like \"**/*.js\" or \"src/**/*.ts\"\n- Returns matching file paths sorted by \
         modification time\n- Use this tool when you need to find files by name patterns",
        &[
            (
                "pattern",
                property("string", "The glob pattern to match files against"),
            ),
            (
                "path",
                property(
                    "string",
                    "The directory to search in. If not specified, the current working \
                     directory will be used. IMPORTANT: Omit this field to use the default \
                     directory. DO NOT enter \"undefined\" or \"null\" - simply omit it for the \
                     default behavior. Must be a valid directory path if provided.",
                ),
            ),
            (
                "limit",
                property(
                    "integer",
                    "Optional: the most file paths to return (at most 100).",
                ),
            ),
        ],
        &["pattern"],
    )
}

/// The most match lines a grep shows (Qwen Code's
/// `DEFAULT_TRUNCATE_TOOL_OUTPUT_LINES`).
const GREP_MAX_LINES: usize = 1000;
/// The most characters a grep shows (Qwen Code's
/// `DEFAULT_TRUNCATE_TOOL_OUTPUT_THRESHOLD`).
const GREP_MAX_CHARS: usize = 25_000;
/// The most paths a glob shows (Qwen Code's `MAX_FILE_COUNT`).
const GLOB_MAX_FILES: usize = 100;

/// ripgrep, found once on the drive's own `PATH` and run by its absolute
/// path, so a command can plant no `rg` in front of it; `None` when the
/// machine has none.
fn ripgrep() -> Option<&'static Path> {
    static FOUND: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    if cfg!(test) && std::env::var_os("DIET_TEST_NO_RIPGREP").is_some() {
        return None;
    }
    FOUND
        .get_or_init(|| {
            std::env::var_os("PATH").and_then(|path| {
                std::env::split_paths(&path)
                    .map(|dir| dir.join("rg"))
                    .find(|candidate| candidate.is_file())
            })
        })
        .as_deref()
}

vocabulary! {
    /// Each way a standard tool reports a failure of its own (#894): every
    /// [`Done::Failed`] names one, so the surface's reading of its own
    /// results ([`shows_file`]) and that reading's test take each in turn
    /// (#1149).
    Failure {
        /// The arguments are not a JSON object.
        NotAnObject => "not-an-object",
        /// A required argument is missing.
        Missing => "missing",
        /// An argument that names text is not text.
        NotText => "not-text",
        /// A count (`offset`, `limit`) is not a positive integer.
        NotACount => "not-a-count",
        /// `edit`'s `replace_all` is not a boolean.
        NotABoolean => "not-a-boolean",
        /// `edit`'s `file_path` and `path` name different files.
        TwoFiles => "two-files",
        /// A path begins with `~` (#734).
        Tilde => "tilde",
        /// `read`'s file could not be read.
        Unreadable => "unreadable",
        /// `read`'s image is past the attachment bound.
        ImageTooLarge => "image-too-large",
        /// `read`'s file is not text.
        Binary => "binary",
        /// `read`'s `offset` is past the file's end.
        BeyondEnd => "beyond-end",
        /// `write`'s file could not be written.
        Unwritable => "unwritable",
        /// `edit`'s `old_string` is empty.
        EmptyOldString => "empty-old-string",
        /// `edit`'s `old_string` is not in the file.
        NotFound => "not-found",
        /// `edit`'s `old_string` is in the file more than once, and
        /// `replace_all` is off.
        Ambiguous => "ambiguous",
        /// `edit`'s `old_string` and `new_string` are the same.
        Unchanged => "unchanged",
        /// `edit`'s file could not be read.
        EditUnreadable => "edit-unreadable",
        /// `edit`'s file could not be written.
        EditUnwritable => "edit-unwritable",
        /// `edit`'s file is one whose text the context does not show, under
        /// `edit_requires_shown` (#1150): refused before it runs.
        NotShown => "not-shown",
        /// The tool named is no standard tool.
        Unknown => "unknown",
        /// A search could not run, or did not finish.
        Search => "search",
    }
}

impl Failure {
    /// This failure, reported in `text`.
    fn with(self, text: impl Into<String>) -> Failed {
        Failed {
            kind: self,
            text: text.into(),
        }
    }
}

/// A standard tool's own failure (#894): its kind, and what it reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failed {
    /// Its kind.
    pub kind: Failure,
    /// What the model is shown.
    pub text: String,
}

/// How a standard tool's call ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Done {
    /// It returned this result.
    Shown(String),
    /// It failed, and reported this, the error and its kind (#894): the
    /// model is shown it as any result, and the step warrants read it as a
    /// failure, where content a result quotes never is one.
    Failed(Failed),
    /// `read` returned an image (#557): its bytes, delivered to the model as
    /// an image part of the tool's result, as Pi and `OpenCode` 2 deliver it.
    Image {
        /// Its media type, from its signature.
        media_type: &'static str,
        /// Its bytes.
        bytes: Vec<u8>,
    },
    /// A stop killed its helper, after it had printed this.
    Cancelled(String),
}

/// A call's arguments, as an object.
fn arguments(raw: &str) -> Result<Args, Failed> {
    match serde_json::from_str::<serde_json::Value>(raw.trim()) {
        Ok(serde_json::Value::Object(args)) => Ok(args),
        Ok(_) => Err(Failure::NotAnObject.with("the arguments are not a JSON object")),
        Err(why) => {
            Err(Failure::NotAnObject.with(format!("the arguments are not a JSON object: {why}")))
        }
    }
}

fn required<'a>(args: &'a Args, key: &str) -> Result<&'a str, Failed> {
    match args.get(key) {
        Some(serde_json::Value::String(value)) => Ok(value),
        Some(serde_json::Value::Null) | None => {
            Err(Failure::Missing.with(format!("params must have required property '{key}'")))
        }
        Some(_) => Err(Failure::NotText.with(format!("params/{key} must be string"))),
    }
}

fn optional_count(args: &Args, key: &str) -> Result<Option<usize>, Failed> {
    match args.get(key) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(value) => value
            .as_u64()
            .filter(|n| *n >= 1)
            .map(|n| Some(usize::try_from(n).unwrap_or(usize::MAX)))
            .ok_or_else(|| {
                Failure::NotACount.with(format!("params/{key} must be a positive integer"))
            }),
    }
}

/// `path` as the helper opens it: absolute as given, relative against the
/// worktree.
fn located(tools: &Tools, path: &str) -> PathBuf {
    let path = Path::new(path);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        tools.worktree.join(path)
    }
}

/// A helper's run under the session's confinement: its output, or why it
/// failed; `Err(None)` when a stop killed it.
fn confined(
    tools: &Tools,
    argv: &[&str],
    input: Option<&[u8]>,
    stop: &dyn Fn() -> bool,
) -> Result<crate::isolation::Ran, Option<String>> {
    let argv: Vec<String> = argv.iter().map(|part| (*part).to_owned()).collect();
    let ran = tools
        .confinement
        .run_with_input(&tools.policy, &tools.worktree, &argv, input, stop)
        .map_err(|why| Some(why.to_string()))?;
    if ran.cancelled {
        return Err(None);
    }
    Ok(ran)
}

/// The text a failed helper said.
fn said(ran: &crate::isolation::Ran) -> String {
    let stderr = ran.stderr.trim();
    if stderr.is_empty() {
        format!(
            "exit {}",
            ran.exit
                .map_or("by signal".to_owned(), |code| code.to_string())
        )
    } else {
        stderr.to_owned()
    }
}

/// A file's bytes through a confined `cat`.
fn read_bytes(
    tools: &Tools,
    at: &Path,
    stop: &dyn Fn() -> bool,
) -> Result<Vec<u8>, Option<String>> {
    let ran = confined(
        tools,
        &["/bin/cat", "--", &at.to_string_lossy()],
        None,
        stop,
    )?;
    if ran.exit != Some(0) {
        return Err(Some(said(&ran)));
    }
    // Whole: from its spill when it passed what a call holds (#734).
    ran.whole_stdout().map_err(|why| {
        Some(format!(
            "{why}. Use bash for a part of it, for example with sed, grep or tail."
        ))
    })
}

/// What a search found, whole, as text (#734): from its spill when it passed
/// what a call holds.
fn whole_text(ran: &crate::isolation::Ran) -> Result<String, String> {
    ran.whole_stdout()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .map_err(|why| {
            format!("what it found was not read, because {why}. Use a narrower pattern or path.")
        })
}

/// The image formats Pi and `OpenCode` 2 both read (JPEG, PNG, GIF, WebP),
/// by signature, never by extension.
fn image_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// Puts the text that comes in, of `$3` bytes, in place of the text of the file
/// `$1`: all of it, or none. The text is written beside the file, under the name
/// `$2`, and takes its place once it is whole. This is Qwen Code's way
/// (`qc:packages/core/src/utils/atomicFileWrite.ts` at `c0c697c8`). Pi and
/// `OpenCode` 2 write in place, and then a full disk leaves a part of the text,
/// and nothing of the old one.
///
/// What takes the file's place is a copy of it with the new text, so it is all
/// that the file is besides. Where no copy can be that, nothing is changed, and
/// it ends with [`IN_PLACE`]. So it does for a file of another owner, for one with
/// a second name or mounted by itself, and in a folder that takes no new file.
const REPLACE: &str = r#"
set -f
# The size of a file, then its rights, its names, its owner and its group.
is() { set -- $(ls -ldn -- "$1" 2>/dev/null); is="$5 ${1%[@+.]} $2 $3 $4"; }
# On a Mac, a file's access list may forbid to remove it, and then its copy's does.
gone() { rm -f -- "$t" 2>/dev/null || { chmod -N "$t"; rm -f -- "$t"; } 2>/dev/null; }
in_place() { gone; exit 9; }
refuse() {
    gone; why=${why##*: }; [ -e "$f" ] && now=unchanged || now='not there'
    echo "${why:-Not all of the text came}. The file is $now." >&2; exit 1
}
f=$1 t= why= was=
# The file that a link leads to. The x keeps a line break at the end of its name.
if [ -L "$f" ]; then f=$(readlink -f -- "$f" 2>/dev/null && echo x) || in_place; f=${f%?x}; fi
[ -n "${f##*/}" ] || in_place
d=${f%/*}
if [ -e "$f" ]; then
    [ -f "$f" ] && [ -r "$f" ] && [ -w "$f" ] && [ -w "$d" ] || in_place
    is "$f"; was=$is t=$d/$2
    # Without room the copy is shorter. Else it lacks something that is no text.
    why=$(cp -a -- "$f" "$t" 2>&1) || { is "$t"; [ "${is%% *}" = "${was%% *}" ] && in_place; refuse; }
else
    mkdir -p -- "$d" 2>/dev/null && [ -w "$d" ] || in_place
    t=$d/$2
fi
why=$({ cat > "$t"; } 2>&1); is "$t"
[ "${is%% *}" = "$3" ] || refuse
[ -z "$was" ] || [ "${is#* }" = "${was#* }" ] || in_place
mv -f -- "$t" "$f" 2>/dev/null || in_place
[ -z "$was" ] || echo existed
"#;

/// How [`REPLACE`] ends where only a write in place keeps what the file is.
const IN_PLACE: i32 = 9;

/// `content` written to `at` through a confined helper: whether the file
/// existed before. The file has all of it, or is as it was ([`REPLACE`]).
///
/// A stop does not end a write that has begun, as it does not in Pi,
/// `OpenCode` 2 and Qwen Code: it takes an instant, and the turn stops after it.
fn write_text(
    tools: &Tools,
    at: &Path,
    content: &[u8],
    stop: &dyn Fn() -> bool,
) -> Result<bool, Option<String>> {
    if stop() {
        return Err(None);
    }
    // Hidden, and with a `~` at its end, as editors name such a copy: watchers,
    // builds and lists of ignored files pass over it.
    let moment = format!("{:?} {}", std::time::SystemTime::now(), std::process::id());
    let beside = format!(".diet-{}~", &sha256_hex(moment.as_bytes())[..12]);
    let (at, bytes) = (at.to_string_lossy(), content.len().to_string());
    let replaced = ["/bin/sh", "-c", REPLACE, "sh", &at, &beside, &bytes];
    let mut ran = confined(tools, &replaced, Some(content), &|| false)?;
    if ran.exit == Some(IN_PLACE) {
        let in_place = "if [ -e \"$1\" ]; then echo existed; fi; \
                        mkdir -p -- \"$(dirname -- \"$1\")\" && cat > \"$1\"";
        let in_place = ["/bin/sh", "-c", in_place, "sh", &at];
        ran = confined(tools, &in_place, Some(content), stop)?;
    }
    if ran.exit != Some(0) {
        return Err(Some(said(&ran)));
    }
    Ok(ran.stdout.trim() == "existed")
}

/// Run the standard tool `name` with `raw` arguments under `tools`.
#[must_use]
pub fn run(name: &str, raw: &str, tools: &Tools, stop: &dyn Fn() -> bool) -> Done {
    let result = arguments(raw).and_then(|args| match name {
        READ => Ok(read(&args, tools, stop)),
        WRITE => Ok(write(&args, tools, stop)),
        EDIT => Ok(edit(&args, tools, stop)),
        GREP => Ok(grep(&args, tools, stop)),
        GLOB => Ok(glob(&args, tools, stop)),
        _ => Err(Failure::Unknown.with(format!("`{name}` is not a standard tool"))),
    });
    match result {
        Ok(done) => done,
        Err(why) => Done::Failed(why),
    }
}

/// What a `write` or an `edit` would replace, of a file that is there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Replaced {
    /// Its text.
    Text(String),
    /// Text that cannot be shown: it is longer than a `read` shows, not UTF-8, or
    /// kept from the model. This is another word once the file is another one.
    Unseen(String),
}

impl Replaced {
    fn of(bytes: &[u8]) -> Self {
        let short = bytes.len() <= READ_MAX_BYTES;
        let text = std::str::from_utf8(bytes).ok().filter(|_| short);
        text.map_or_else(
            || Self::Unseen(crate::digest::sha256_hex(bytes)),
            |text| Self::Text(text.to_owned()),
        )
    }
}

/// How many lines a question shows before the ones that an `edit` changes, and
/// after them.
const AROUND: usize = 3;

/// What is known of a `write` or an `edit` without doing it: what it would replace.
/// That is all of the file that a `write` names, where there is one. For an `edit`
/// it is the whole lines from the first place that it changes to the last one, with
/// [`AROUND`] before them and after them.
///
/// # Errors
///
/// What the call comes to, as [`run`] gives it, where it cannot be done.
pub fn ahead(
    name: &str,
    raw: &str,
    tools: &Tools,
    stop: &dyn Fn() -> bool,
) -> Result<Option<Replaced>, Done> {
    let args = arguments(raw).map_err(Done::Failed)?;
    if name == EDIT {
        let ready = prepared(&args, tools, stop)?;
        let lines = lines_around(&ready.current, &ready.changes);
        return Ok(Some(Replaced::of(lines)));
    }
    let (_, _, at) = target(&args, tools).map_err(Done::Failed)?;
    // Through a link to the file, as the write goes.
    let there = std::fs::metadata(&at)
        .ok()
        .filter(std::fs::Metadata::is_file);
    Ok(there.map(|there| {
        let short = usize::try_from(there.len()).is_ok_and(|bytes| bytes <= READ_MAX_BYTES);
        let bytes = short.then(|| read_bytes(tools, &at, stop).ok()).flatten();
        bytes.map_or_else(
            || Replaced::Unseen(format!("{} {:?}", there.len(), there.modified().ok())),
            |bytes| Replaced::of(&bytes),
        )
    }))
}

/// The whole lines of `bytes` that hold the ones at `at`, with [`AROUND`] before them
/// and after them.
fn lines_around<'a>(bytes: &'a [u8], at: &std::ops::Range<usize>) -> &'a [u8] {
    let begins = |at: usize| {
        let before = bytes[..at].iter().rposition(|byte| *byte == b'\n');
        before.map_or(0, |end| end + 1)
    };
    let ends = |at: usize| {
        let end = bytes[at..].iter().position(|byte| *byte == b'\n');
        end.map_or(bytes.len(), |end| at + end + 1)
    };
    let from = (0..AROUND).fold(begins(at.start), |from, _| begins(from.saturating_sub(1)));
    let to = (0..AROUND).fold(ends(at.end - 1), |to, _| ends(to));
    &bytes[from..to]
}

/// A helper's failure as the call's result, of `kind`, or the cancel.
fn failed(why: Option<String>, kind: Failure, describe: impl FnOnce(String) -> String) -> Done {
    why.map_or_else(
        || Done::Cancelled(String::new()),
        |why| Done::Failed(kind.with(describe(why))),
    )
}

fn read(args: &Args, tools: &Tools, stop: &dyn Fn() -> bool) -> Done {
    let (path, offset, limit) = match (
        required(args, "path"),
        optional_count(args, "offset"),
        optional_count(args, "limit"),
    ) {
        (Ok(path), Ok(offset), Ok(limit)) => (path, offset, limit),
        (Err(why), _, _) | (_, Err(why), _) | (_, _, Err(why)) => return Done::Failed(why),
    };
    if let Some(refused) = refused_tilde(path) {
        return Done::Failed(Failure::Tilde.with(refused));
    }
    let bytes = match read_bytes(tools, &located(tools, path), stop) {
        Ok(bytes) => bytes,
        Err(why) => return failed(why, Failure::Unreadable, |why| read_error(path, &why)),
    };
    if let Some(media_type) = image_type(&bytes) {
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > super::attach::MAX_BYTES {
            return Done::Failed(Failure::ImageTooLarge.with(image_too_large(path)));
        }
        return Done::Image { media_type, bytes };
    }
    let Ok(content) = String::from_utf8(bytes) else {
        return Done::Failed(Failure::Binary.with(binary_file(path)));
    };
    let lines: Vec<&str> = content.split_inclusive('\n').collect();
    let total = lines.len();
    let start = offset.unwrap_or(1) - 1;
    if start >= total && total > 0 {
        return Done::Failed(
            Failure::BeyondEnd.with(format!("{}{total} lines total)", beyond_end(start + 1))),
        );
    }
    let wanted = limit.unwrap_or(READ_MAX_LINES).min(READ_MAX_LINES);
    let mut shown = String::new();
    let mut end = start;
    for line in lines.iter().skip(start).take(wanted) {
        if shown.len() + line.len() > READ_MAX_BYTES && end > start {
            break;
        }
        shown.push_str(line);
        end += 1;
    }
    if start == 0 && end == total {
        Done::Shown(shown)
    } else {
        Done::Shown(format!(
            "Showing lines {}-{end} of {total} total lines.\n\n---\n\n{shown}",
            start + 1
        ))
    }
}

/// What a `write` names: the file, its text, and where the file is.
fn target<'a>(args: &'a Args, tools: &Tools) -> Result<(&'a str, &'a str, PathBuf), Failed> {
    let (path, content) = (required(args, "path")?, required(args, "content")?);
    match refused_tilde(path) {
        Some(refused) => Err(Failure::Tilde.with(refused)),
        None => Ok((path, content, located(tools, path))),
    }
}

fn write(args: &Args, tools: &Tools, stop: &dyn Fn() -> bool) -> Done {
    let (path, content, at) = match target(args, tools) {
        Ok(target) => target,
        Err(why) => return Done::Failed(why),
    };
    match write_text(tools, &at, content.as_bytes(), stop) {
        Ok(existed) => Done::Shown(wrote(path, existed)),
        Err(why) => failed(why, Failure::Unwritable, |why| {
            format!("Error writing to file: {why}")
        }),
    }
}

/// A read's failure to read `path`, for `why` (Qwen Code's words).
fn read_error(path: &str, why: &str) -> String {
    format!("Error reading file {path}: {why}")
}

/// A read's refusal of an image past the attachment bound.
fn image_too_large(path: &str) -> String {
    format!(
        "Cannot read image file {path}: it is larger than {} bytes",
        super::attach::MAX_BYTES
    )
}

/// A read's refusal of a file that is not text.
fn binary_file(path: &str) -> String {
    format!("Cannot read binary file: {path}")
}

/// How a read's refusal of an `offset` past the file's end begins; the
/// file's line count and `)` follow.
fn beyond_end(offset: usize) -> String {
    format!("Offset {offset} is beyond end of file (")
}

/// A write's success: over a file that `existed`, or a new one.
fn wrote(path: &str, existed: bool) -> String {
    if existed {
        format!("Successfully overwrote file: {path}.")
    } else {
        format!("Successfully created and wrote to new file: {path}.")
    }
}

/// An `edit` of `path` refused before it runs, under `edit_requires_shown`
/// (#1150): the context shows none of the file's text. Qwen Code's words for
/// a file never read (`qc:packages/core/src/tools/priorReadEnforcement.ts`,
/// 305-310 at `c0c697c8`), its session the context and its read tool this
/// surface's: the maintainer's wording, approved on 2026-11-22.
#[must_use]
pub fn unshown(path: &str) -> Done {
    Done::Failed(Failure::NotShown.with(format!(
        "File {path} has not been read in this context. Use the {READ} tool first to load the \
         current content (a partial read with offset / limit is fine \u{2014} you only need to \
         have seen the bytes you intend to edit) before editing it."
    )))
}

/// How an edit's success begins; its snippet may follow.
fn edited(path: &str) -> String {
    format!("The file: {path} has been updated.")
}

/// The file a `read`, `write` or `edit` result `shown` shows the model the
/// text of (#1149, #1150), by this surface's own reading of what it wrote:
/// a read that is not one of its own failures, a write's or an edit's
/// success. `shown` is the result as the tool wrote it, `rewrite` what its
/// paths went through since ([`super::shown::ShownRoots::text`]); a capped
/// one is read from its head. A failure that its arguments make (a missing
/// path, an offset of 0, a `~`) is read off the arguments; one met at run
/// time, off the words above, each naming the call's own path. `None` for
/// any other tool or result, and arguments that name no file.
#[must_use]
pub fn shows_file(
    name: &str,
    raw: &str,
    shown: &str,
    rewrite: &dyn Fn(&str) -> String,
) -> Option<String> {
    let shown = super::output::from_the_head(shown);
    let args = arguments(raw).ok()?;
    let (path, succeeded) = match name {
        READ => {
            let path = required(&args, "path").ok()?;
            let offset = optional_count(&args, "offset").ok()?;
            optional_count(&args, "limit").ok()?;
            let failed = shown.starts_with(&rewrite(&read_error(path, "")))
                || shown == rewrite(&image_too_large(path))
                || shown == rewrite(&binary_file(path))
                || offset.is_some_and(|offset| shown.starts_with(&beyond_end(offset)));
            (path, !failed)
        }
        WRITE => {
            let path = required(&args, "path").ok()?;
            required(&args, "content").ok()?;
            (
                path,
                shown == rewrite(&wrote(path, true)) || shown == rewrite(&wrote(path, false)),
            )
        }
        EDIT => {
            let path = edit_path(&args).ok()?;
            (path, shown.starts_with(&rewrite(&edited(path))))
        }
        _ => return None,
    };
    (succeeded && refused_tilde(path).is_none()).then(|| path.to_owned())
}

/// The file a `read`, `write` or `edit` call names, as its arguments name it
/// (#1149, #1150): what a successful one shows the model the text of. `None`
/// for any other tool, or arguments that name no file.
#[must_use]
pub fn shown_file(name: &str, raw: &str) -> Option<String> {
    let args = arguments(raw).ok()?;
    match name {
        READ | WRITE => required(&args, "path").ok().map(str::to_owned),
        EDIT => edit_path(&args).ok().map(str::to_owned),
        _ => None,
    }
}

/// `edit`'s file (N8): its `file_path`, or `path`, the name `read` and
/// `write` take it under; both, when they name the same file. Two different
/// files are refused, and neither is refused as a missing `file_path`.
fn edit_path(args: &Args) -> Result<&str, Failed> {
    let given = |key: &str| match args.get(key) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(value)) => Ok(Some(value.as_str())),
        Some(_) => Err(Failure::NotText.with(format!("params/{key} must be string"))),
    };
    match (given("file_path")?, given("path")?) {
        (Some(file_path), Some(path)) if file_path != path => Err(Failure::TwoFiles.with(format!(
            "params/file_path and params/path name different files: '{file_path}' and \
                 '{path}'"
        ))),
        (Some(file), _) | (None, Some(file)) => Ok(file),
        (None, None) => {
            Err(Failure::Missing.with("params must have required property 'file_path'"))
        }
    }
}

/// An `edit` that can be made: the file as it is, and as it is to be.
struct Edit<'a> {
    path: &'a str,
    at: PathBuf,
    current: Vec<u8>,
    /// From the first place that it changes to the end of the last one.
    changes: std::ops::Range<usize>,
    updated: Vec<u8>,
}

/// The `edit` that `args` ask for, with nothing written; or what the call comes
/// to, where it cannot be made.
fn prepared<'a>(args: &'a Args, tools: &Tools, stop: &dyn Fn() -> bool) -> Result<Edit<'a>, Done> {
    let refused = |kind: Failure, why: String| Err(Done::Failed(kind.with(why)));
    let path = edit_path(args).map_err(Done::Failed)?;
    let old = required(args, "old_string").map_err(Done::Failed)?;
    let new = required(args, "new_string").map_err(Done::Failed)?;
    let replace_all = match args.get("replace_all") {
        None | Some(serde_json::Value::Null) => false,
        Some(serde_json::Value::Bool(all)) => *all,
        Some(_) => {
            let why = "params/replace_all must be boolean".to_owned();
            return refused(Failure::NotABoolean, why);
        }
    };
    // Pi and `OpenCode` 2 both refuse an empty `old_string` (Qwen Code would
    // create a file); the refusal's words are `OpenCode` 2's.
    if old.is_empty() {
        let why = "old_string must not be empty. Use write to create or overwrite a file.";
        return refused(Failure::EmptyOldString, why.to_owned());
    }
    if let Some(why) = refused_tilde(path) {
        return refused(Failure::Tilde, why);
    }
    let at = located(tools, path);
    // The file's bytes, edited as bytes (#734): nothing outside a match
    // changes, though the file is not UTF-8 everywhere.
    let current = read_bytes(tools, &at, stop).map_err(|why| {
        failed(why, Failure::EditUnreadable, |why| {
            format!("Error executing edit: {why}")
        })
    })?;
    let places = found_at(&current, old.as_bytes());
    let occurrences = places.len();
    let (Some(first), Some(last)) = (places.first(), places.last()) else {
        let why = format!(
            "Failed to edit, 0 occurrences found for old_string in {path}. No edits made. The \
             exact text in old_string was not found. Ensure you're not escaping content \
             incorrectly and check whitespace, indentation, and context. Use {READ} tool to \
             verify."
        );
        return refused(Failure::NotFound, why);
    };
    if !replace_all && occurrences > 1 {
        let why = format!(
            "Failed to edit. Found {occurrences} occurrences for old_string in {path} but \
             replace_all was not enabled."
        );
        return refused(Failure::Ambiguous, why);
    }
    if old == new {
        let why = format!(
            "No changes to apply. The old_string and new_string are identical in file: {path}"
        );
        return refused(Failure::Unchanged, why);
    }
    let updated = replaced(
        &current,
        old.as_bytes(),
        new.as_bytes(),
        if replace_all { usize::MAX } else { 1 },
    );
    Ok(Edit {
        path,
        at,
        changes: *first..last + old.len(),
        current,
        updated,
    })
}

fn edit(args: &Args, tools: &Tools, stop: &dyn Fn() -> bool) -> Done {
    let Edit {
        path,
        at,
        current,
        updated,
        ..
    } = match prepared(args, tools, stop) {
        Ok(ready) => ready,
        Err(done) => return done,
    };
    if let Err(why) = write_text(tools, &at, &updated, stop) {
        return failed(why, Failure::EditUnwritable, |why| {
            format!("Error executing edit: {why}")
        });
    }
    let mut message = edited(path);
    if let Some(snippet) = snippet(
        &String::from_utf8_lossy(&current),
        &String::from_utf8_lossy(&updated),
    ) {
        message.push(' ');
        message.push_str(&snippet);
    }
    Done::Shown(message)
}

/// Where `needle` starts in `bytes`, each match after the last one ends:
/// `str::matches`' non-overlapping order, over bytes (#734).
fn found_at(bytes: &[u8], needle: &[u8]) -> Vec<usize> {
    let mut at = Vec::new();
    let mut from = 0;
    while let Some(found) = bytes.get(from..).and_then(|rest| {
        rest.windows(needle.len())
            .position(|window| window == needle)
    }) {
        at.push(from + found);
        from += found + needle.len();
    }
    at
}

/// `bytes` with its first `most` matches of `old` replaced by `new`, and
/// every other byte as it was (#734).
fn replaced(bytes: &[u8], old: &[u8], new: &[u8], most: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut from = 0;
    for at in found_at(bytes, old).into_iter().take(most) {
        out.extend_from_slice(&bytes[from..at]);
        out.extend_from_slice(new);
        from = at + old.len();
    }
    out.extend_from_slice(&bytes[from..]);
    out
}

/// A path beginning `~`, refused by `read`, `write` and `edit` (#734):
/// Qwen Code, breaking Pi's and `OpenCode` 2's tie, expands `~` only in
/// its searches and refuses a path that is not absolute in these
/// (`read-file.ts:651`), so the refusal is its words, naming the absolute
/// path meant. `None` for any other path.
fn refused_tilde(path: &str) -> Option<String> {
    let expanded = tilde_expanded(path)?;
    Some(format!(
        "File path must be absolute, but was relative: {path}. You must provide an absolute \
         path: {}.",
        expanded.display()
    ))
}

/// `path` with a leading `~` or `~/` as the home directory, Qwen Code's
/// `expandTilde` (`utils/paths.ts:96-115`); `None` when it has none, or
/// no home is known.
fn tilde_expanded(path: &str) -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    if path == "~" {
        return Some(home);
    }
    path.strip_prefix("~/").map(|rest| home.join(rest))
}

/// A search's `path` as the helper opens it: `~` expanded (#734), Qwen
/// Code's searches' `resolvePath`, then as [`located`].
fn searched_path(tools: &Tools, path: &str) -> PathBuf {
    tilde_expanded(path).unwrap_or_else(|| located(tools, path))
}

/// Qwen Code's notice on a search ripgrep could not finish (exit 2), after
/// the matches it did return (`tools/ripGrep.ts:36-37, 414-415`).
const INCOMPLETE_NOTICE: &str =
    "Search did not complete: the results above may not include all matches.";

/// Qwen Code's snippet of an edited file (`editHelper.ts`
/// `extractEditSnippet`): the changed lines and four around them, or
/// nothing when the change spans more than a thousand lines.
fn snippet(old: &str, new: &str) -> Option<String> {
    if old == new || new.is_empty() {
        return None;
    }
    let old_lines: Vec<&str> = old.split('\n').collect();
    let new_lines: Vec<&str> = new.split('\n').collect();
    let total = new_lines.len();
    let mut first = 0;
    while first < old_lines.len().min(total) && old_lines[first] == new_lines[first] {
        first += 1;
    }
    let (mut old_end, mut new_end) = (old_lines.len(), total);
    while old_end > first && new_end > first && old_lines[old_end - 1] == new_lines[new_end - 1] {
        old_end -= 1;
        new_end -= 1;
    }
    let (change_start, change_end) = (first + 1, new_end.max(first + 1));
    if change_end - change_start > SNIPPET_MAX_LINES {
        return None;
    }
    let start = change_start.saturating_sub(SNIPPET_CONTEXT_LINES).max(1);
    let end = (change_end + SNIPPET_CONTEXT_LINES).min(total);
    Some(format!(
        "Showing lines {start}-{end} of {total} from the edited file:\n\n---\n\n{}",
        new_lines[start - 1..end].join("\n")
    ))
}

/// Where a search ran, in Qwen Code's words.
fn searched_in(path: Option<&str>, word: &str) -> String {
    path.map_or_else(
        || "in the workspace directory".to_owned(),
        |path| format!("{word} \"{path}\""),
    )
}

fn optional_text<'a>(args: &'a Args, key: &str) -> Result<Option<&'a str>, Failed> {
    match args.get(key) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(value)) => Ok(Some(value)),
        Some(_) => Err(Failure::NotText.with(format!("params/{key} must be string"))),
    }
}

/// The search a `grep` call runs: ripgrep when the machine has it, always
/// case-insensitive as Qwen Code's own (`--ignore-case`); otherwise the
/// system `grep`, the filter as its `--include`.
fn grep_argv(rg: Option<&Path>, pattern: &str, filter: Option<&str>, target: &str) -> Vec<String> {
    let mut searched: Vec<String> = match rg {
        Some(rg) => [
            rg.to_string_lossy().as_ref(),
            "--line-number",
            "--with-filename",
            "--no-heading",
            "--color",
            "never",
            "--ignore-case",
            // Hidden files searched (#734): Pi and `OpenCode` 2 agree, and
            // `.git` left out, as `OpenCode` 2 leaves it.
            "--hidden",
            "--glob",
            "!**/.git/**",
        ]
        .iter()
        .map(|part| (*part).to_owned())
        .collect(),
        None => vec![
            "/usr/bin/grep".to_owned(),
            "-rnHIiE".to_owned(),
            "--exclude-dir=.git".to_owned(),
        ],
    };
    match (rg, filter) {
        (Some(_), Some(filter)) => searched.extend(["--glob".to_owned(), filter.to_owned()]),
        (None, Some(filter)) => searched.push(format!("--include={filter}")),
        (_, None) => {}
    }
    if rg.is_some() {
        searched.push("--regexp".to_owned());
        searched.push(pattern.to_owned());
        searched.extend(["--".to_owned(), target.to_owned()]);
    } else {
        searched.extend(["--".to_owned(), pattern.to_owned(), target.to_owned()]);
    }
    searched
}

fn grep(args: &Args, tools: &Tools, stop: &dyn Fn() -> bool) -> Done {
    let (pattern, filter, path, limit) = match (
        required(args, "pattern"),
        optional_text(args, "glob"),
        optional_text(args, "path"),
        optional_count(args, "limit"),
    ) {
        (Ok(pattern), Ok(filter), Ok(path), Ok(limit)) => (pattern, filter, path, limit),
        (Err(why), ..) | (_, Err(why), ..) | (_, _, Err(why), _) | (.., Err(why)) => {
            return Done::Failed(why);
        }
    };
    let target = path.map_or_else(
        || ".".to_owned(),
        |path| searched_path(tools, path).to_string_lossy().into_owned(),
    );
    let searched = grep_argv(ripgrep(), pattern, filter, &target);
    let searched: Vec<&str> = searched.iter().map(String::as_str).collect();
    let ran = confined(tools, &searched, None, stop);
    let ran = match ran {
        Ok(ran) => ran,
        Err(why) => {
            return failed(why, Failure::Search, |why| {
                format!("Error during grep search operation: {why}")
            });
        }
    };
    let location = searched_in(path, "in path");
    let filtered = filter.map_or_else(String::new, |filter| format!(" (filter: \"{filter}\")"));
    let stdout = match whole_text(&ran) {
        Ok(stdout) => stdout,
        Err(why) => {
            return Done::Failed(
                Failure::Search.with(format!("Error during grep search operation: {why}")),
            );
        }
    };
    // Exit 2 with matches is a search that could not finish -- an entry it
    // could not read (#734): Pi and `OpenCode` 2 differ, so Qwen Code's,
    // the matches kept and its notice after them; with none, its message
    // (`tools/ripGrep.ts:246-255, 579-581`).
    let incomplete = ran.exit == Some(2);
    match ran.exit {
        Some(0) => {}
        Some(2) if !stdout.trim().is_empty() => {}
        Some(2) => {
            return Done::Failed(Failure::Search.with(format!(
                "Search did not complete for pattern \"{pattern}\" {location}{filtered}. No \
                 valid matches were returned; do not treat this as no matches. Error: {}",
                said(&ran)
            )));
        }
        Some(1) => {
            return Done::Shown(format!(
                "No matches found for pattern \"{pattern}\" {location}{filtered}."
            ));
        }
        _ => {
            return Done::Failed(Failure::Search.with(format!(
                "Error during grep search operation: {}",
                said(&ran)
            )));
        }
    }
    // `grep -r .` names files `./a`; ripgrep names them `a`.
    let matches: Vec<&str> = stdout
        .lines()
        .map(|line| line.strip_prefix("./").unwrap_or(line))
        .collect();
    let total = matches.len();
    let term = if total == 1 { "match" } else { "matches" };
    let mut out =
        format!("Found {total} {term} for pattern \"{pattern}\" {location}{filtered}:\n---\n");
    let wanted = limit.unwrap_or(GREP_MAX_LINES).min(GREP_MAX_LINES);
    let mut included = 0;
    for line in matches.iter().take(wanted) {
        if out.len() + line.len() + 1 > GREP_MAX_CHARS && included > 0 {
            break;
        }
        if included > 0 {
            out.push('\n');
        }
        out.push_str(line);
        included += 1;
    }
    if included < total {
        let omitted = total - included;
        let lines = if omitted == 1 { "line" } else { "lines" };
        let _ = write!(out, "\n---\n[{omitted} {lines} truncated] ...");
    }
    if incomplete {
        let _ = write!(out, "\n---\n[{INCOMPLETE_NOTICE}]");
    }
    Done::Shown(out)
}

/// Qwen Code's order (`glob.ts` `sortFileEntries`): files changed in the
/// last day newest first, then the rest by path.
fn newest_first(found: &mut [(PathBuf, Option<std::time::SystemTime>)]) {
    let now = std::time::SystemTime::now();
    let day = std::time::Duration::from_secs(24 * 60 * 60);
    let recent = |modified: Option<std::time::SystemTime>| {
        modified.is_some_and(|at| now.duration_since(at).is_ok_and(|age| age < day))
    };
    found.sort_by(|(a, at), (b, bt)| match (recent(*at), recent(*bt)) {
        (true, true) => bt.cmp(at),
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        (false, false) => a.cmp(b),
    });
}

/// How a command that lists files begins: ripgrep's, or the system `find`'s
/// under `root`. Hidden files are listed (#734): Pi and `OpenCode` 2 differ,
/// so Qwen Code's `dot: true`. `.git` is left out, as `OpenCode` 2 leaves it.
fn files_command(rg: Option<&Path>, root: &str) -> Vec<String> {
    match rg {
        Some(rg) => vec![
            rg.to_string_lossy().into_owned(),
            "--files".to_owned(),
            "--hidden".to_owned(),
            "--glob".to_owned(),
            "!**/.git/**".to_owned(),
        ],
        None => [
            "/usr/bin/find",
            root,
            "-type",
            "f",
            "-not",
            "-path",
            "*/.git/*",
        ]
        .map(str::to_owned)
        .to_vec(),
    }
}

/// The most of a listing that is kept, in bytes: about a million paths, more
/// than a project holds and less than a whole disk.
const LISTED_MOST: u64 = 64 * 1024 * 1024;

/// The files of the session's project, each by its path from the project's
/// folder, as [`GLOB`] finds them: with ripgrep, all but those the project's
/// own ignore rules name. A `stop` ends the reading, and what it had listed
/// by then is the answer, which says that it is cut.
///
/// # Errors
///
/// Why the files could not be listed.
pub fn project_files(tools: &Tools, stop: &dyn Fn() -> bool) -> Result<Listed, String> {
    listed(tools, ripgrep(), LISTED_MOST, stop)
}

/// [`project_files`], by ripgrep at `rg` or by `find`, of whose listing the
/// first `most` bytes are kept.
fn listed(
    tools: &Tools,
    rg: Option<&Path>,
    most: u64,
    stop: &dyn Fn() -> bool,
) -> Result<Listed, String> {
    let mut command = files_command(rg, ".");
    // Each path ends in a NUL, since a line break may stand within one.
    if rg.is_some() {
        command.extend(["--null", "--", "."].map(str::to_owned));
    } else {
        command.push("-print0".to_owned());
    }
    let ran = tools
        .confinement
        .run_with_input(&tools.policy, &tools.worktree, &command, None, stop)
        .map_err(|why| why.to_string())?;
    let mut kept = Vec::new();
    match &ran.stdout_spill {
        Some(spill) => std::fs::File::open(&spill.path)
            .and_then(|whole| whole.take(most).read_to_end(&mut kept)),
        None => ran.raw_stdout.as_slice().take(most).read_to_end(&mut kept),
    }
    .map_err(|why| why.to_string())?;
    // A folder it may not read ends it with a failure, beside every file it
    // did list (#734).
    if kept.is_empty() && !ran.cancelled && ran.exit.is_none_or(|code| code > 1) {
        return Err(said(&ran));
    }
    // A stop, or the most that is kept, may leave half a path at the end.
    let whole = kept.iter().rposition(|byte| *byte == 0).unwrap_or(0);
    let files = String::from_utf8_lossy(&kept[..whole]);
    Ok(Listed {
        files: files
            .split('\0')
            .filter(|file| !file.is_empty())
            .map(|file| file.strip_prefix("./").unwrap_or(file).to_owned())
            .collect(),
        cut: ran.cancelled || ran.stdout_bytes > most,
    })
}

fn glob(args: &Args, tools: &Tools, stop: &dyn Fn() -> bool) -> Done {
    let (pattern, path, limit) = match (
        required(args, "pattern"),
        optional_text(args, "path"),
        optional_count(args, "limit"),
    ) {
        (Ok(pattern), Ok(path), Ok(limit)) => (pattern, path, limit),
        (Err(why), ..) | (_, Err(why), _) | (.., Err(why)) => return Done::Failed(why),
    };
    let root = path.map_or_else(|| tools.worktree.clone(), |path| searched_path(tools, path));
    let root_text = root.to_string_lossy().into_owned();
    // ripgrep matches a glob with a `/` against the path from its working
    // directory, the worktree (#734): a root under it is searched by that
    // path, the pattern under it; one outside it as it was.
    let (searched, anchored) = match root.strip_prefix(&tools.worktree) {
        Ok(under) if under.as_os_str().is_empty() => (".".to_owned(), pattern.to_owned()),
        Ok(under) if pattern.contains('/') => {
            let under = under.to_string_lossy().into_owned();
            (under.clone(), format!("{under}/{pattern}"))
        }
        Ok(under) => (under.to_string_lossy().into_owned(), pattern.to_owned()),
        Err(_) => (root_text.clone(), pattern.to_owned()),
    };
    let rg = ripgrep();
    let mut command = files_command(rg, &root_text);
    if rg.is_some() {
        command.extend(["--glob", &anchored, "--", &searched].map(str::to_owned));
    } else {
        command.extend(["-path".to_owned(), format!("*{pattern}")]);
    }
    let command: Vec<&str> = command.iter().map(String::as_str).collect();
    let ran = match confined(tools, &command, None, stop) {
        Ok(ran) => ran,
        Err(why) => {
            return failed(why, Failure::Search, |why| {
                format!("Error during glob search operation: {why}")
            });
        }
    };
    let location = path.map_or_else(
        || "in the workspace directory".to_owned(),
        |_| format!("within {root_text}"),
    );
    let stdout = match whole_text(&ran) {
        Ok(stdout) => stdout,
        Err(why) => {
            return Done::Failed(
                Failure::Search.with(format!("Error during glob search operation: {why}")),
            );
        }
    };
    // Exit 2 with files listed keeps them (#734), as `grep` keeps its
    // matches.
    if ran.exit.is_some_and(|code| code > 2) || (ran.exit == Some(2) && stdout.trim().is_empty()) {
        return Done::Failed(Failure::Search.with(format!(
            "Error during glob search operation: {}",
            said(&ran)
        )));
    }
    let mut found: Vec<(PathBuf, Option<std::time::SystemTime>)> = stdout
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| {
            let file = Path::new(line.strip_prefix("./").unwrap_or(line));
            let file = if file.is_absolute() {
                file.to_path_buf()
            } else {
                tools.worktree.join(file)
            };
            let modified = std::fs::metadata(&file)
                .and_then(|meta| meta.modified())
                .ok();
            (file, modified)
        })
        .collect();
    if found.is_empty() {
        return Done::Shown(format!(
            "No files found matching pattern \"{pattern}\" {location}"
        ));
    }
    newest_first(&mut found);
    let total = found.len();
    let shown = limit.unwrap_or(GLOB_MAX_FILES).min(GLOB_MAX_FILES);
    let listed: Vec<String> = found
        .iter()
        .take(shown)
        .map(|(file, _)| file.to_string_lossy().into_owned())
        .collect();
    let mut out = format!(
        "Found {total} file(s) matching \"{pattern}\" {location}, sorted by modification time \
         (newest first):\n---\n{}",
        listed.join("\n")
    );
    if total > shown {
        let omitted = total - shown;
        let files = if omitted == 1 { "file" } else { "files" };
        let _ = write!(out, "\n---\n[{omitted} {files} truncated] ...");
    }
    Done::Shown(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drive::session::tests::tools;
    use crate::drive::tool_loop::tests::scratch;
    use crate::isolation::Confinement;

    fn lines_of(from: usize, to: usize, prefix: &str) -> String {
        use std::fmt::Write as _;
        (from..=to).fold(String::new(), |mut out, n| {
            let _ = writeln!(out, "{prefix}{n}");
            out
        })
    }

    fn unconfined(tree: &Path) -> Tools {
        tools(Confinement::Unconfined, tree, None)
    }

    fn shown(done: Done) -> String {
        match done {
            Done::Shown(text) | Done::Failed(Failed { text, .. }) => text,
            Done::Cancelled(_) => panic!("cancelled"),
            Done::Image { media_type, .. } => panic!("an image: {media_type}"),
        }
    }

    fn call(name: &str, args: &serde_json::Value, tools: &Tools) -> String {
        shown(run(name, &args.to_string(), tools, &|| false))
    }

    /// #1150: the refusal of an unshown edit, as the model reads it, its kind
    /// the edit lever's own.
    #[test]
    fn an_unshown_edit_is_refused_in_qwen_codes_words() {
        let Done::Failed(failed) = unshown("src/app.py") else {
            panic!("a refusal");
        };
        assert_eq!(failed.kind, Failure::NotShown);
        assert_eq!(
            failed.text,
            "File src/app.py has not been read in this context. Use the read tool first to load \
             the current content (a partial read with offset / limit is fine \u{2014} you only \
             need to have seen the bytes you intend to edit) before editing it."
        );
    }

    /// #894: a tool's own failure is `Failed`; what it returns on success
    /// is `Shown`, error-shaped content and no matches included.
    #[test]
    fn a_tools_own_failure_is_failed_and_its_results_are_shown() {
        let tree = scratch("std-failed");
        let tools = unconfined(&tree);
        std::fs::write(tree.join("a.py"), "print(f'error: x')\n").expect("the file");
        let kind = |name: &str, args: serde_json::Value| match run(
            name,
            &args.to_string(),
            &tools,
            &|| false,
        ) {
            Done::Shown(_) => "shown",
            Done::Failed(_) => "failed",
            Done::Image { .. } => "image",
            Done::Cancelled(_) => "cancelled",
        };
        let edit = |old: &str| serde_json::json!({"file_path": "a.py", "old_string": old, "new_string": "y"});
        assert_eq!(kind(EDIT, edit("nowhere")), "failed");
        assert_eq!(
            kind(EDIT, serde_json::json!({"file_path": "a.py"})),
            "failed"
        );
        assert_eq!(
            kind(READ, serde_json::json!({"path": "missing.py"})),
            "failed"
        );
        assert_eq!(kind(READ, serde_json::json!({"path": "a.py"})), "shown");
        assert_eq!(kind(EDIT, edit("x")), "shown");
        assert_eq!(kind(GLOB, serde_json::json!({"pattern": "*.rs"})), "shown");
        std::fs::remove_dir_all(&tree).ok();
    }

    /// `write` creates a file and its parent directories, then overwrites
    /// it, saying which in Qwen Code's words; a relative path resolves
    /// against the worktree.
    #[test]
    fn write_creates_then_overwrites_relative_to_the_worktree() {
        let tree = scratch("std-write");
        let tools = unconfined(&tree);
        let args = serde_json::json!({"path": "a/b/c.txt", "content": "one\n"});
        assert_eq!(
            call(WRITE, &args, &tools),
            "Successfully created and wrote to new file: a/b/c.txt."
        );
        assert_eq!(
            std::fs::read_to_string(tree.join("a/b/c.txt")).expect("written"),
            "one\n"
        );
        let args = serde_json::json!({"path": "a/b/c.txt", "content": "two\n"});
        assert_eq!(
            call(WRITE, &args, &tools),
            "Successfully overwrote file: a/b/c.txt."
        );
        assert_eq!(
            std::fs::read_to_string(tree.join("a/b/c.txt")).expect("written"),
            "two\n"
        );
        let _ = std::fs::remove_dir_all(&tree);
    }

    /// `read` returns a file whole, a range with Qwen Code's header, refuses
    /// an offset past the end and a binary file, and names a missing
    /// parameter.
    #[test]
    fn read_returns_the_whole_a_range_with_its_header_or_the_refusal() {
        let tree = scratch("std-read");
        let tools = unconfined(&tree);
        let numbered: String = lines_of(1, 10, "");
        std::fs::write(tree.join("n.txt"), &numbered).expect("written");
        std::fs::write(tree.join("bin"), [0xff_u8, 0xfe, 0x00, 0x01]).expect("written");
        assert_eq!(
            call(READ, &serde_json::json!({"path": "n.txt"}), &tools),
            numbered
        );
        assert_eq!(
            call(
                READ,
                &serde_json::json!({"path": "n.txt", "offset": 3, "limit": 2}),
                &tools
            ),
            "Showing lines 3-4 of 10 total lines.\n\n---\n\n3\n4\n"
        );
        assert_eq!(
            call(
                READ,
                &serde_json::json!({"path": "n.txt", "offset": 11}),
                &tools
            ),
            "Offset 11 is beyond end of file (10 lines total)"
        );
        assert_eq!(
            call(READ, &serde_json::json!({"path": "bin"}), &tools),
            "Cannot read binary file: bin"
        );
        assert_eq!(
            call(READ, &serde_json::json!({"offset": null}), &tools),
            "params must have required property 'path'"
        );
        assert!(
            call(READ, &serde_json::json!({"path": "gone"}), &tools)
                .starts_with("Error reading file gone: ")
        );
        let _ = std::fs::remove_dir_all(&tree);
    }

    /// An image is read as its bytes and its type, by signature and not by
    /// name, for the result message (#557); a file that only looks like one
    /// by name is read as what it is.
    #[test]
    fn read_returns_an_image_by_its_signature() {
        let tree = scratch("std-read-image");
        let tools = unconfined(&tree);
        let png = b"\x89PNG\r\n\x1a\nnot really a picture".to_vec();
        let jpeg = [0xff_u8, 0xd8, 0xff, 0xe0, 0x00];
        std::fs::write(tree.join("shot.bin"), &png).expect("written");
        std::fs::write(tree.join("photo"), jpeg).expect("written");
        std::fs::write(tree.join("fake.png"), "words\n").expect("written");
        let read = |path: &str| {
            run(
                READ,
                &serde_json::json!({"path": path}).to_string(),
                &tools,
                &|| false,
            )
        };
        assert_eq!(
            read("shot.bin"),
            Done::Image {
                media_type: "image/png",
                bytes: png
            }
        );
        assert_eq!(
            read("photo"),
            Done::Image {
                media_type: "image/jpeg",
                bytes: jpeg.to_vec()
            }
        );
        assert_eq!(shown(read("fake.png")), "words\n");
        assert_eq!(image_type(b"GIF89a.."), Some("image/gif"));
        assert_eq!(image_type(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(image_type(b"RIFF\0\0\0\0WAVE"), None);
        let _ = std::fs::remove_dir_all(&tree);
    }

    /// A read is capped at 2000 lines, with the header saying where it
    /// stopped.
    #[test]
    fn read_stops_at_two_thousand_lines() {
        let tree = scratch("std-read-cap");
        let tools = unconfined(&tree);
        let lines: String = lines_of(1, 2500, "");
        std::fs::write(tree.join("long.txt"), lines).expect("written");
        let shown = call(READ, &serde_json::json!({"path": "long.txt"}), &tools);
        assert!(
            shown.starts_with("Showing lines 1-2000 of 2500 total lines.\n\n---\n\n1\n"),
            "{}",
            &shown[..80]
        );
        assert!(shown.ends_with("\n2000\n"));
        let _ = std::fs::remove_dir_all(&tree);
    }

    /// What a search found is not shown in part as if it were all, and the model
    /// is told what helps.
    #[test]
    fn a_search_that_finds_too_much_says_so() {
        let tree = scratch("found-much");
        let found = ["/bin/echo", "src/a.rs:1:x"];
        let mut ran = confined(&unconfined(&tree), &found, None, &|| false).expect("it ran");
        assert_eq!(whole_text(&ran), Ok("src/a.rs:1:x\n".to_owned()));
        for (bytes, why) in [
            (5_000_000, "there was no room for a copy of it"),
            (
                3 << 30,
                "it is longer than 256 MB, the most that is read here at once",
            ),
        ] {
            ran.stdout_bytes = bytes;
            let said = format!(
                "what it found was not read, because {why}. Use a narrower pattern or path."
            );
            assert_eq!(whole_text(&ran), Err(said));
        }
        ran.stdout_bytes = 13;
        ran.missing = Some(crate::isolation::Missing::End);
        let said = whole_text(&ran).expect_err("its end may be missing");
        assert!(said.contains("its end was not read in time"), "{said}");
        let _ = std::fs::remove_dir_all(&tree);
    }

    /// A file longer than what is read here at once is not read in part and
    /// taken for the whole: an `edit` would write that part back, and the rest
    /// of the file would be gone. This one takes no room on the disk.
    #[test]
    fn a_file_that_is_too_long_is_neither_read_nor_edited() {
        use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
        let tree = scratch("too-long");
        let tools = unconfined(&tree);
        let bytes = crate::formats::log::OUTPUT_FILE_MOST + 100;
        let mut file = std::fs::File::create(tree.join("long.log")).expect("a file");
        file.write_all(b"its first line\n").expect("written");
        file.seek(SeekFrom::Start(bytes - 5)).expect("far");
        file.write_all(b"last\n").expect("written");
        let too_long = "it is longer than 256 MB, the most that is read here at once. Use bash \
                        for a part of it, for example with sed, grep or tail.";
        assert_eq!(
            call(READ, &serde_json::json!({"path": "long.log"}), &tools),
            format!("Error reading file long.log: {too_long}")
        );
        let edit = serde_json::json!({
            "file_path": "long.log", "old_string": "first", "new_string": "only"
        });
        assert_eq!(
            call(EDIT, &edit, &tools),
            format!("Error executing edit: {too_long}")
        );
        let mut file = std::fs::File::open(tree.join("long.log")).expect("a file");
        assert_eq!(file.metadata().expect("its size").len(), bytes);
        let mut first = [0; 14];
        file.read_exact(&mut first).expect("read");
        assert_eq!(&first, b"its first line");
        let _ = std::fs::remove_dir_all(&tree);
    }

    /// N8 (the maintainer, 2026-11-11): `edit` takes its file as `path`, the
    /// name `read` and `write` use, as well as `file_path` (drive g: `params
    /// must have required property 'file_path'`); the same file under both
    /// is that file, and two different files are still refused.
    #[test]
    fn edit_takes_its_file_as_path_too_but_not_two_different_files() {
        let tree = scratch("std-edit-path");
        let tools = unconfined(&tree);
        std::fs::write(tree.join("f.txt"), "one\n").expect("written");
        std::fs::write(tree.join("g.txt"), "one\n").expect("written");
        let edit = |args: serde_json::Value| call(EDIT, &args, &tools);
        let done =
            edit(serde_json::json!({"path": "f.txt", "old_string": "one", "new_string": "two"}));
        assert!(
            done.starts_with("The file: f.txt has been updated."),
            "{done}"
        );
        assert_eq!(
            std::fs::read_to_string(tree.join("f.txt")).expect("read"),
            "two\n"
        );
        let both = edit(serde_json::json!({
            "path": "f.txt", "file_path": "f.txt", "old_string": "two", "new_string": "three"
        }));
        assert!(
            both.starts_with("The file: f.txt has been updated."),
            "{both}"
        );
        let two = edit(serde_json::json!({
            "path": "f.txt", "file_path": "g.txt", "old_string": "one", "new_string": "x"
        }));
        assert!(!two.contains("has been updated"), "{two}");
        assert_eq!(
            std::fs::read_to_string(tree.join("g.txt")).expect("read"),
            "one\n"
        );
        assert_eq!(
            edit(serde_json::json!({"old_string": "one", "new_string": "x"})),
            "params must have required property 'file_path'"
        );
        let _ = std::fs::remove_dir_all(&tree);
    }

    /// `edit` replaces one occurrence and shows Qwen Code's snippet; refuses,
    /// in Qwen Code's words, text not found, text found more than once
    /// without `replace_all`, and identical strings; replaces every one with
    /// `replace_all`; and refuses an empty `old_string`, as Pi and
    /// `OpenCode` 2 do.
    #[test]
    fn edit_replaces_exactly_or_refuses_in_qwen_codes_words() {
        let tree = scratch("std-edit");
        let tools = unconfined(&tree);
        let body: String = lines_of(1, 20, "line ") + "x\nx\n";
        std::fs::write(tree.join("f.txt"), &body).expect("written");
        let edit = |old: &str, new: &str, all: bool| {
            call(
                EDIT,
                &serde_json::json!({"file_path": "f.txt", "old_string": old, "new_string": new, "replace_all": all}),
                &tools,
            )
        };
        let done = edit("line 10\n", "line ten\n", false);
        assert!(done.starts_with("The file: f.txt has been updated. Showing lines 6-14 of 23 from the edited file:\n\n---\n\nline 6\n"), "{done}");
        assert!(done.contains("line ten\n"));
        assert!(
            std::fs::read_to_string(tree.join("f.txt"))
                .expect("read")
                .contains("line ten\n")
        );
        assert!(edit("nowhere", "x", false).starts_with(
            "Failed to edit, 0 occurrences found for old_string in f.txt. No edits made."
        ));
        assert!(edit("read tool", "x", false).ends_with("Use read tool to verify."));
        assert_eq!(
            edit("x\n", "y\n", false),
            "Failed to edit. Found 2 occurrences for old_string in f.txt but replace_all was not enabled."
        );
        assert_eq!(
            edit("line 1\n", "line 1\n", false),
            "No changes to apply. The old_string and new_string are identical in file: f.txt"
        );
        assert!(edit("x\n", "y\n", true).starts_with("The file: f.txt has been updated."));
        assert!(
            std::fs::read_to_string(tree.join("f.txt"))
                .expect("read")
                .ends_with("y\ny\n")
        );
        assert_eq!(
            edit("", "z", false),
            "old_string must not be empty. Use write to create or overwrite a file."
        );
        let _ = std::fs::remove_dir_all(&tree);
    }

    /// `grep`, case-insensitive as Qwen Code's always is: Qwen Code's
    /// header and `path:line:text` lines, its glob filter, its no-match
    /// sentence, and its truncation notice at a limit.
    #[test]
    fn grep_finds_matches_in_qwen_codes_shape() {
        let tree = scratch("std-grep");
        let tools = unconfined(&tree);
        std::fs::create_dir_all(tree.join("src")).expect("a dir");
        std::fs::write(tree.join("src/a.rs"), "fn main() {}\nlet Needle = 1;\n").expect("written");
        std::fs::write(tree.join("src/b.txt"), "a needle here\n").expect("written");
        let found = call(GREP, &serde_json::json!({"pattern": "needle"}), &tools);
        assert!(
            found.starts_with(
                "Found 2 matches for pattern \"needle\" in the workspace directory:\n---\n"
            ),
            "{found}"
        );
        assert!(found.contains("src/a.rs:2:let Needle = 1;"), "{found}");
        assert!(found.contains("src/b.txt:1:a needle here"), "{found}");
        let filtered = call(
            GREP,
            &serde_json::json!({"pattern": "needle", "glob": "*.rs"}),
            &tools,
        );
        assert!(filtered.starts_with("Found 1 match for pattern \"needle\" in the workspace directory (filter: \"*.rs\"):"), "{filtered}");
        assert_eq!(
            call(GREP, &serde_json::json!({"pattern": "haystack"}), &tools),
            "No matches found for pattern \"haystack\" in the workspace directory."
        );
        let limited = call(
            GREP,
            &serde_json::json!({"pattern": "needle", "limit": 1}),
            &tools,
        );
        assert!(
            limited.ends_with("\n---\n[1 line truncated] ..."),
            "{limited}"
        );
        let _ = std::fs::remove_dir_all(&tree);
    }

    /// `glob`: absolute paths, files changed in the last day newest first
    /// and the rest by path, Qwen Code's header, its no-match sentence and
    /// its truncation notice.
    #[test]
    fn glob_lists_files_newest_first_in_qwen_codes_shape() {
        let tree = scratch("std-glob");
        let tools = unconfined(&tree);
        std::fs::write(tree.join("old.md"), "a").expect("written");
        std::thread::sleep(std::time::Duration::from_millis(1100));
        std::fs::write(tree.join("new.md"), "b").expect("written");
        std::fs::write(tree.join("skip.txt"), "c").expect("written");
        let found = call(GLOB, &serde_json::json!({"pattern": "*.md"}), &tools);
        let (head, list) = found.split_once("\n---\n").expect("the header");
        assert_eq!(
            head,
            "Found 2 file(s) matching \"*.md\" in the workspace directory, sorted by modification time (newest first):"
        );
        let listed: Vec<String> = list.lines().map(str::to_owned).collect();
        assert_eq!(
            listed,
            [
                tree.join("new.md").to_string_lossy().into_owned(),
                tree.join("old.md").to_string_lossy().into_owned()
            ]
        );
        assert_eq!(
            call(GLOB, &serde_json::json!({"pattern": "*.rs"}), &tools),
            "No files found matching pattern \"*.rs\" in the workspace directory"
        );
        let limited = call(
            GLOB,
            &serde_json::json!({"pattern": "*.md", "limit": 1}),
            &tools,
        );
        assert!(
            limited.ends_with("\n---\n[1 file truncated] ..."),
            "{limited}"
        );
        let _ = std::fs::remove_dir_all(&tree);
    }

    /// A stop kills a standard tool's helper as it kills `bash` (#551).
    #[test]
    fn a_stop_cancels_a_standard_tool() {
        let tree = scratch("std-stop");
        let tools = unconfined(&tree);
        let done = run(READ, r#"{"path":"x"}"#, &tools, &|| true);
        assert!(matches!(done, Done::Cancelled(_)), "{done:?}");
        let _ = std::fs::remove_dir_all(&tree);
    }

    /// Every definition carries Qwen Code's description, adapted: no rule
    /// this surface does not enforce, no other harness's tool name.
    #[test]
    fn the_descriptions_name_no_rule_or_tool_this_surface_lacks() {
        for tool in definitions() {
            let said = tool.description.expect("a description");
            for absent in [
                "absolute path",
                "read_file",
                "MUST use the",
                "has not been read",
            ] {
                assert!(!said.contains(absent), "{}: {absent}", tool.name);
            }
        }
    }

    /// Containment (#557): under the Mac's own Seatbelt, a standard tool is
    /// held to the session's policy as `bash` is -- a write inside the
    /// worktree lands, one outside it is refused by the kernel and comes
    /// back as the tool's error, and nothing is written there.
    #[test]
    fn under_seatbelt_a_write_outside_the_worktree_is_refused() {
        if crate::isolation::Platform::here() != crate::isolation::Platform::MacOs {
            return;
        }
        let tree = scratch("std-seatbelt-tree");
        let outside = scratch("std-seatbelt-outside");
        let policy = crate::isolation::Policy::merged_usr();
        let mut sandboxed = unconfined(&tree);
        sandboxed.confinement =
            crate::isolation::open_on(&policy, crate::isolation::Platform::MacOs)
                .expect("Seatbelt");
        sandboxed.policy = policy;
        let inside = call(
            WRITE,
            &serde_json::json!({"path": "in.txt", "content": "ok"}),
            &sandboxed,
        );
        assert_eq!(
            inside,
            "Successfully created and wrote to new file: in.txt."
        );
        let away = outside.join("away.txt");
        let refused = call(
            WRITE,
            &serde_json::json!({"path": away.to_string_lossy(), "content": "no"}),
            &sandboxed,
        );
        assert!(refused.starts_with("Error writing to file: "), "{refused}");
        assert!(!away.exists(), "the write escaped the sandbox");
        // A search runs under it too, and finds what the tree holds.
        let found = call(GREP, &serde_json::json!({"pattern": "ok"}), &sandboxed);
        assert!(found.contains("in.txt:1:ok"), "{found}");
        let _ = std::fs::remove_dir_all(&tree);
        let _ = std::fs::remove_dir_all(&outside);
    }

    /// `tree` with no confinement, and in the sandbox that this host has.
    fn confined_here(tree: &Path) -> Vec<Tools> {
        let mut all = vec![unconfined(tree)];
        let policy = crate::isolation::Policy::merged_usr();
        match crate::isolation::open(&policy) {
            Ok(confinement) => {
                let tools = unconfined(tree);
                all.push(Tools {
                    confinement,
                    policy,
                    ..tools
                });
            }
            Err(why) => {
                let must = std::env::var_os("DIET_REQUIRE_SANDBOX").is_some();
                assert!(!must, "the sandbox must open here: {why}");
            }
        }
        all
    }

    fn names_in(folder: &Path) -> Vec<String> {
        let files = std::fs::read_dir(folder).expect("a folder");
        let mut names: Vec<String> = files
            .map(|file| file.expect("a file").file_name().into_string())
            .collect::<Result<_, _>>()
            .expect("text");
        names.sort();
        names
    }

    fn write_call(path: &str, content: &str) -> String {
        serde_json::json!({"path": path, "content": content}).to_string()
    }

    /// A write changes a file's text and nothing else of it: not its rights, nor
    /// a link to it, nor its second name. It takes the file's place in one step
    /// where it can, and leaves nothing beside it.
    #[test]
    fn a_write_changes_the_text_of_a_file_and_nothing_else_of_it() {
        use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
        let tree = scratch("std-whole");
        for tools in confined_here(&tree) {
            for (kind, rights, in_place) in [
                ("plain", 0o644, false),
                ("a program", 0o755, false),
                ("private", 0o600, false),
                ("linked", 0o644, false),
                ("with a second name", 0o644, true),
                ("in a shut folder", 0o644, true),
            ] {
                let folder = tree.join(kind);
                std::fs::create_dir_all(&folder).expect("a folder");
                let (file, other) = (folder.join("the file"), folder.join("other"));
                std::fs::write(&file, "one\n").expect("written");
                let mode = std::fs::Permissions::from_mode;
                std::fs::set_permissions(&file, mode(rights)).expect("its rights");
                let mut named = &file;
                if kind == "linked" {
                    std::os::unix::fs::symlink("the file", &other).expect("a link");
                    named = &other;
                }
                if in_place {
                    std::fs::hard_link(&file, &other).expect("a second name");
                }
                if kind == "in a shut folder" {
                    std::fs::remove_file(&other).expect("removed");
                    std::fs::set_permissions(&folder, mode(0o555)).expect("shut");
                }
                let is = || {
                    let is = std::fs::metadata(&file).expect("the file");
                    ((is.mode(), is.nlink(), is.uid(), is.gid()), is.ino())
                };
                let beside = names_in(&folder);
                let edit = serde_json::json!({
                    "path": named, "old_string": "two", "new_string": "three"
                });
                let write = write_call(&named.to_string_lossy(), "two\n");
                for (tool, args, text) in
                    [(WRITE, write, "two\n"), (EDIT, edit.to_string(), "three\n")]
                {
                    let (was, inode) = is();
                    let said = shown(run(tool, &args, &tools, &|| false));
                    assert!(!said.starts_with("Error"), "{kind}: {said}");
                    assert_eq!(std::fs::read_to_string(&file).expect("read"), text);
                    assert_eq!(names_in(&folder), beside, "{kind}");
                    let (now, new_inode) = is();
                    assert_eq!(now, was, "{kind}");
                    // The file and its copy are there together, so their inodes
                    // differ. The copy of a later write may get that of a file
                    // that is gone. To root every folder is open.
                    if kind != "in a shut folder" {
                        assert_eq!(new_inode == inode, in_place, "{kind}, {tool}");
                    }
                }
                if named == &other {
                    let link = std::fs::symlink_metadata(&other).expect("the link");
                    assert!(link.is_symlink(), "the link gave way to a file");
                }
                std::fs::set_permissions(&folder, mode(0o755)).expect("open");
                std::fs::remove_dir_all(&folder).expect("removed");
            }
        }
        let _ = std::fs::remove_dir_all(&tree);
    }

    /// A write that finds no room leaves the file as it was, says so, and leaves
    /// nothing beside it. Here no file may get longer than 64 KB, or 32: `ulimit`
    /// counts in blocks of either size.
    #[test]
    fn a_write_that_finds_no_room_leaves_the_file_as_it_was() {
        let (tree, runner) = (scratch("std-no-room"), scratch("std-no-room-runner"));
        let mut tools = unconfined(&tree);
        let small = "ulimit -f 64; trap '' XFSZ; exec \"$@\"";
        tools.confinement = crate::drive::session::tests::stand_in(&runner, small);
        let long = lines_of(1, 20_000, "line ");
        for (name, was, text) in [
            ("long", Some(&*long), &*long),
            ("long", Some(&*long), "one\n"),
            ("short", Some("one\n"), &*long),
            ("new", None, &*long),
        ] {
            let file = tree.join(name);
            if let Some(was) = was {
                std::fs::write(&file, was).expect("written");
            }
            let names = names_in(&tree);
            let said = shown(run(WRITE, &write_call(name, text), &tools, &|| false));
            let is = if was.is_some() {
                "unchanged"
            } else {
                "not there"
            };
            assert_eq!(
                said,
                format!("Error writing to file: File too large. The file is {is}.")
            );
            assert!(
                std::fs::read_to_string(&file).ok().as_deref() == was,
                "{name}"
            );
            assert_eq!(names_in(&tree), names);
        }
        let edit =
            serde_json::json!({"path": "long", "old_string": "line 7\n", "new_string": "x\n"});
        assert_eq!(
            call(EDIT, &edit, &tools),
            "Error executing edit: File too large. The file is unchanged."
        );
        assert!(std::fs::read_to_string(tree.join("long")).expect("read") == long);
        for dir in [&tree, &runner] {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    /// A stop that comes in the middle of a write lets it come to its end, and one
    /// that came before it writes nothing.
    #[test]
    fn a_stop_leaves_no_part_of_a_file() {
        let tree = scratch("std-stopped");
        let file = tree.join("f.txt");
        let (old, new) = ("old\n".repeat(1_000_000), "new\n".repeat(4_000_000));
        for tools in confined_here(&tree) {
            std::fs::write(&file, &old).expect("written");
            let bytes = || std::fs::metadata(&file).map_or(0, |file| file.len());
            let begun = || bytes() != 4_000_000 || names_in(&tree).len() > 1;
            let args = write_call("f.txt", &new);
            let before = run(WRITE, &args, &tools, &|| true);
            assert!(matches!(before, Done::Cancelled(_)), "{before:?}");
            assert!(std::fs::read_to_string(&file).expect("read") == old);
            let Done::Shown(said) = run(WRITE, &args, &tools, &begun) else {
                panic!("it was stopped with {} bytes", bytes());
            };
            assert_eq!(said, "Successfully overwrote file: f.txt.");
            assert!(std::fs::read_to_string(&file).expect("read") == new);
            assert_eq!(names_in(&tree), ["f.txt"]);
        }
        let _ = std::fs::remove_dir_all(&tree);
    }

    /// Where the drive ends in the middle of a write, its helper gets a part of the
    /// text alone. The file stays as it was, and nothing is left beside it.
    #[test]
    fn a_text_that_comes_in_part_is_not_written() {
        let tree = scratch("std-in-part");
        std::fs::write(tree.join("there"), "one\n").expect("written");
        for tools in confined_here(&tree) {
            for (name, is) in [("there", "unchanged"), ("new", "not there")] {
                let at = tree.join(name).to_string_lossy().into_owned();
                let replace = ["/bin/sh", "-c", REPLACE, "sh", &at, ".diet-1~", "2000"];
                let ran = confined(&tools, &replace, Some(b"half a te"), &|| false);
                let ran = ran.expect("it ran");
                let said = format!("Not all of the text came. The file is {is}.\n");
                assert_eq!((ran.exit, ran.stderr), (Some(1), said));
            }
            assert_eq!(names_in(&tree), ["there"]);
            let text = std::fs::read_to_string(tree.join("there")).expect("read");
            assert_eq!(text, "one\n");
        }
        let _ = std::fs::remove_dir_all(&tree);
    }

    /// PROBE: an edit of one line of a file that is not UTF-8 everywhere
    /// changes only that line.
    #[test]
    fn probe_edit_leaves_bytes_outside_the_match_alone() {
        let tree = scratch("probe-edit-latin1");
        let tools = unconfined(&tree);
        // "café" in Latin-1, then a line to edit.
        std::fs::write(tree.join("legacy.c"), b"/* caf\xe9 */\nint keep = 1;\n").expect("written");
        let done = call(
            EDIT,
            &serde_json::json!({"file_path": "legacy.c", "old_string": "keep = 1", "new_string": "keep = 2"}),
            &tools,
        );
        eprintln!("PROBE edit said: {done}");
        let after = std::fs::read(tree.join("legacy.c")).expect("read");
        eprintln!("PROBE bytes after: {after:?}");
        assert_eq!(after, b"/* caf\xe9 */\nint keep = 2;\n".to_vec());
        let _ = std::fs::remove_dir_all(&tree);
    }

    /// PROBE: `glob` finds a workflow file under `.github/`, and a file the
    /// tree's `.gitignore` names.
    #[test]
    fn probe_glob_finds_dot_dirs_and_ignored_files() {
        let tree = scratch("probe-glob-hidden");
        let tools = unconfined(&tree);
        std::fs::create_dir_all(tree.join(".github/workflows")).expect("a dir");
        std::fs::write(tree.join(".github/workflows/ci.yml"), "on: push\n").expect("written");
        std::fs::write(tree.join(".eslintrc.json"), "{}\n").expect("written");
        std::fs::write(tree.join(".gitignore"), "dist/\n").expect("written");
        std::fs::create_dir_all(tree.join("dist")).expect("a dir");
        std::fs::write(tree.join("dist/out.js"), "x\n").expect("written");
        std::fs::create_dir_all(tree.join(".git")).expect("a git dir");
        eprintln!("PROBE ripgrep: {:?}", ripgrep());
        for pattern in ["**/*.yml", ".github/**/*.yml", ".eslintrc*", "**/*.js"] {
            let found = call(GLOB, &serde_json::json!({"pattern": pattern}), &tools);
            eprintln!("PROBE glob {pattern:?}: {found}");
        }
        let found = call(GREP, &serde_json::json!({"pattern": "push"}), &tools);
        eprintln!("PROBE grep push: {found}");
        let found = call(
            GREP,
            &serde_json::json!({"pattern": "push", "path": ".github"}),
            &tools,
        );
        eprintln!("PROBE grep push in .github: {found}");
        // Hidden files found, ripgrep or not (#734); `.git` never searched.
        std::fs::write(tree.join(".git/config"), "push\n").expect("written");
        let globbed = call(
            GLOB,
            &serde_json::json!({"pattern": ".github/**/*.yml"}),
            &tools,
        );
        assert!(globbed.contains(".github/workflows/ci.yml"), "{globbed}");
        let globbed = call(GLOB, &serde_json::json!({"pattern": ".eslintrc*"}), &tools);
        assert!(globbed.contains(".eslintrc.json"), "{globbed}");
        let grepped = call(GREP, &serde_json::json!({"pattern": "push"}), &tools);
        assert!(
            grepped.contains(".github/workflows/ci.yml:1:on: push"),
            "{grepped}"
        );
        assert!(!grepped.contains(".git/config"), "{grepped}");
        let _ = std::fs::remove_dir_all(&tree);
    }

    /// The project's files are the ones `glob` finds: a hidden file, never
    /// `.git`'s, and with ripgrep none that the project's ignore rules name.
    /// One whose name holds a line break is one file.
    #[test]
    fn the_projects_files_are_the_ones_glob_finds() {
        let tree = scratch("project-files");
        let tools = unconfined(&tree);
        for (file, text) in [
            (".git/config", ""),
            (".github/ci.yml", "on: push\n"),
            (".gitignore", "dist/\n"),
            ("dist/out.js", ""),
            ("my notes/a\nb.md", ""),
            ("src/main.rs", ""),
        ] {
            let at = tree.join(file);
            std::fs::create_dir_all(at.parent().expect("a folder")).expect("a dir");
            std::fs::write(at, text).expect("written");
        }
        let sorted = |rg| {
            let listed = listed(&tools, rg, LISTED_MOST, &|| false);
            let mut listed = listed.expect("the files are listed");
            assert!(!listed.cut);
            listed.files.sort();
            listed.files
        };
        let ignored = "dist/out.js";
        let every = [
            ".github/ci.yml",
            ".gitignore",
            ignored,
            "my notes/a\nb.md",
            "src/main.rs",
        ];
        assert_eq!(sorted(None), every);
        if let Some(rg) = ripgrep() {
            assert_eq!(
                sorted(Some(rg)),
                every
                    .map(str::to_owned)
                    .into_iter()
                    .filter(|file| file != ignored)
                    .collect::<Vec<_>>()
            );
        }
        let _ = std::fs::remove_dir_all(&tree);
    }

    /// A reading that is stopped answers with the paths it had listed, says
    /// that it was cut, and leaves out the one it was in the middle of.
    #[test]
    fn a_reading_that_is_stopped_answers_with_the_paths_it_had() {
        use std::os::unix::fs::PermissionsExt as _;
        let tree = scratch("project-files-stopped");
        let tools = unconfined(&tree);
        let slow = tree.join("slow");
        std::fs::write(
            &slow,
            "#!/bin/sh\nprintf 'src/main.rs\\0src/hal'\ntouch listed\nexec sleep 60\n",
        )
        .expect("written");
        std::fs::set_permissions(&slow, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        let listing = tree.join("listed");
        let read = listed(&tools, Some(&slow), LISTED_MOST, &|| listing.exists());
        let files = vec!["src/main.rs".to_owned()];
        assert_eq!(read, Ok(Listed { files, cut: true }));
        // So does one that lists more than is kept.
        std::fs::write(tree.join("src.md"), "").expect("written");
        let read = listed(&tools, None, 12, &|| false).expect("listed");
        assert!(read.cut);
        assert_eq!(read.files.len(), 1, "{:?}", read.files);
        let _ = std::fs::remove_dir_all(&tree);
    }

    /// PROBE: one unreadable file beside a match.
    #[test]
    fn probe_grep_keeps_matches_beside_an_unreadable_file() {
        use std::os::unix::fs::PermissionsExt as _;
        let tree = scratch("probe-grep-unreadable");
        let tools = unconfined(&tree);
        std::fs::write(tree.join("a.txt"), "needle\n").expect("written");
        std::fs::create_dir_all(tree.join("locked")).expect("a dir");
        std::fs::write(tree.join("locked/b.txt"), "needle\n").expect("written");
        std::fs::set_permissions(tree.join("locked"), std::fs::Permissions::from_mode(0o000))
            .expect("chmod");
        let found = call(GREP, &serde_json::json!({"pattern": "needle"}), &tools);
        eprintln!("PROBE grep beside unreadable: {found}");
        let globbed = call(GLOB, &serde_json::json!({"pattern": "*.txt"}), &tools);
        eprintln!("PROBE glob beside unreadable: {globbed}");
        std::fs::set_permissions(tree.join("locked"), std::fs::Permissions::from_mode(0o755))
            .expect("chmod");
        let _ = std::fs::remove_dir_all(&tree);
        assert!(found.contains("a.txt:1:needle"), "{found}");
        assert!(globbed.contains("a.txt"), "{globbed}");
    }

    /// PROBE: a `~` path.
    #[test]
    fn probe_tilde_path() {
        let tree = scratch("probe-tilde");
        let tools = unconfined(&tree);
        let said = call(
            WRITE,
            &serde_json::json!({"path": "~/probe-tilde-note.txt", "content": "x\n"}),
            &tools,
        );
        eprintln!("PROBE write ~: {said}");
        eprintln!(
            "PROBE literal ~ dir in the tree: {}",
            tree.join("~/probe-tilde-note.txt").exists()
        );
        let read = call(
            READ,
            &serde_json::json!({"path": "~/probe-tilde-note.txt"}),
            &tools,
        );
        eprintln!("PROBE read ~: {read:?}");
        // Refused, naming the absolute path, and no literal `~` written
        // (#734): Qwen Code's tie-break.
        let home = std::env::var("HOME").expect("a home");
        let refusal = format!(
            "File path must be absolute, but was relative: ~/probe-tilde-note.txt. You must \
             provide an absolute path: {home}/probe-tilde-note.txt."
        );
        assert_eq!(said, refusal);
        assert_eq!(read, refusal);
        let edited = call(
            EDIT,
            &serde_json::json!({"file_path": "~/probe-tilde-note.txt", "old_string": "x", "new_string": "y"}),
            &tools,
        );
        assert_eq!(edited, refusal);
        assert!(!tree.join("~").exists());
        assert!(
            !std::path::Path::new(&home)
                .join("probe-tilde-note.txt")
                .exists()
        );
        // A search's `~` is the home directory.
        assert_eq!(
            searched_path(&tools, "~/x"),
            std::path::Path::new(&home).join("x")
        );
        let _ = std::fs::remove_dir_all(&tree);
    }
}
