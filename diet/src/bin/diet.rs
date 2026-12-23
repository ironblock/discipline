//! `diet` — the command-line face of the library.
//!
//! One authorized implementation per format, and everything else crosses this
//! boundary to reach it. The research phase ended with roughly five hundred
//! lines of duplicated transport and parsing across Rust and Python -- the
//! same request shapes, the same answer parsing, the same decline rules,
//! re-implemented in whichever language the instrument of the day was written
//! in. The cost was not the lines: it was **two readers that could disagree**,
//! a grader in Python and a capture path in Rust parsing one answer
//! differently, and a whole gate that existed only to referee them.
//!
//! Every subcommand emits a **structured result** on stdout -- JSON, in the
//! record's own value space -- rather than prose. A caller that has to parse
//! an error message is a caller that has re-implemented the format.
//!
//! Each subcommand is one format's [`Format::project`], the same function the
//! conformance harness calls. There is no second projection to agree with.

use std::fmt::Write as _;
use std::process::ExitCode;

#[cfg(test)]
use diet::formats::Format;
use diet::formats::record::json::{self, Value};

#[path = "diet/log.rs"]
mod log;
#[path = "diet/replay.rs"]
mod replay;

/// Exit code for a usage error, kept distinct from a format failure so that a
/// caller can tell "you invoked me wrong" from "your input is wrong".
const EXIT_USAGE: u8 = 2;
/// Exit code for input that is not what the subcommand says it is.
const EXIT_INPUT: u8 = 1;

/// What a verb does with the file it is given.
///
/// Until the capture lanes arrived every verb read one format, and the table
/// below could be a pair. A lane is not a format: routing a drive reads a
/// record and answers with a census, so the answer is not that record's
/// value and the format table must not claim it. The column says which kind
/// a verb is, so that `every_format_has_a_command` can still insist every
/// format is exposed without also insisting every verb is a format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Operation {
    /// Read a document of this format and answer with its value.
    Format(&'static str),
    /// Route an archived drive and answer with the router's census.
    Route,
    /// Read a foreign harness's session log (#28) and answer with a census
    /// and the record it becomes.
    ///
    /// Listed here for `usage()` and so `every_format_has_a_command...` can
    /// still say a lane with no format resolves to none, but NOT dispatched
    /// through the table below: `replay` takes two required flags ahead of
    /// its one positional, a shape `[command, path]` cannot hold, so `main`
    /// reads it off the front of `args` before the shape every other verb
    /// shares is read at all. Ruled on #76 -- not a second binary.
    Replay,
}

/// The verb each operation is exposed under.
///
/// A table, not a match: this crate keeps no match arm on a string literal,
/// and `every_format_has_a_command` refuses a
/// format that this table forgets.
const COMMANDS: &[(&str, Operation)] = &[
    ("classify-decline", Operation::Format("decline")),
    ("parse-interview", Operation::Format("interview")),
    ("check-record", Operation::Format("record")),
    ("check-log", Operation::Format("log")),
    (
        "check-operating-points",
        Operation::Format("operating_points"),
    ),
    ("check-regimen", Operation::Format("regimen")),
    ("check-phase", Operation::Format("phase")),
    ("parse-shell", Operation::Format("shell")),
    ("parse-audit", Operation::Format("audit")),
    ("parse-rows", Operation::Format("rows")),
    ("route", Operation::Route),
    ("replay", Operation::Replay),
];

fn usage() -> String {
    let mut out = String::from("usage: diet <command> <path>\n\ncommands:\n");
    for (command, operation) in COMMANDS {
        let _ = match operation {
            Operation::Format(format) => {
                writeln!(out, "  {command:<18} read a `{format}` document")
            }
            Operation::Route => writeln!(
                out,
                "  {command:<18} route an archived drive and report its census"
            ),
            Operation::Replay => writeln!(
                out,
                "  {command:<18} read a foreign harness's session log (#28)\n\
                 {:<20} usage: diet replay --adapter <name> --regimen <path> <log.jsonl>",
                ""
            ),
        };
    }
    // Dispatched before the table, like `replay` (#757).
    out.push_str(
        "  log find           the lines of a log that pass every filter (#757)\n\
         \x20                    usage: diet log find <log> [key=value | key~text]...\n",
    );
    out.push_str("\nEvery command writes a JSON result to stdout. Exit 0 when the\n");
    out.push_str("document is what the command says it is, 1 when it is not, 2 on\n");
    out.push_str("a usage error. `replay` is the exception: see `diet replay` with no\n");
    out.push_str("arguments for its own usage and exit codes.\n");
    out
}

/// A verb with a shape of its own, run on the rest of its arguments.
type Verb = fn(&[String]) -> ExitCode;

/// The verbs with a shape of their own: `replay` (#28) takes flags ahead of
/// one positional, `log find` (#757) a path and any number of filters,
/// rather than `[command, path]`.
const VERBS: &[(&str, Verb)] = &[("replay", replay::run), ("log", log::run)];

/// A verb of [`VERBS`], run on the rest of `args`: read off the front before
/// the `[command, path]` shape is assumed at all.
fn own_shape(args: &[String]) -> Option<ExitCode> {
    let (_, run) = VERBS
        .iter()
        .find(|(verb, _)| args.first().is_some_and(|first| first == verb))?;
    Some(run(&args[1..]))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();

    if let Some(code) = own_shape(&args) {
        return code;
    }

    let [command, path] = args.as_slice() else {
        eprint!("{}", usage());
        return ExitCode::from(EXIT_USAGE);
    };

    let Some((_, operation)) = COMMANDS.iter().find(|(verb, _)| verb == command) else {
        eprintln!("diet: `{command}` is not a command\n");
        eprint!("{}", usage());
        return ExitCode::from(EXIT_USAGE);
    };

    // Bytes, not text: a format returns a verdict on whatever is on disk, and
    // "this file is not UTF-8" is one of its verdicts rather than a crash.
    let source = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("diet: cannot read {path}: {err}");
            return ExitCode::from(EXIT_USAGE);
        }
    };
    let not_utf8 = |err: std::str::Utf8Error| format!("not UTF-8: {err}");
    let (subject, outcome) = match operation {
        Operation::Format(name) => {
            let Some(format) = diet::formats::format(name) else {
                eprintln!("diet: `{name}` is not a format this binary carries");
                return ExitCode::from(EXIT_USAGE);
            };
            // The format's own decode: a log may end inside a character as
            // well as inside an event (#230).
            let text = (format.decode)(&source).map_err(not_utf8);
            (format.name, text.and_then(|text| (format.project)(text)))
        }
        Operation::Route => (
            "route",
            std::str::from_utf8(&source)
                .map_err(not_utf8)
                .and_then(route),
        ),
        // `main` returns through the early `replay` branch above before this
        // shape is ever read, for every `args` whose first token is
        // `"replay"` -- which is the only way `COMMANDS` resolves this
        // operation. Reaching it here would mean that branch stopped
        // agreeing with this table, not that a real invocation got here.
        Operation::Replay => {
            unreachable!("`replay` is dispatched before `command`/`path` are ever read from `args`")
        }
    };

    let (ok, key, held) = match outcome {
        Ok(value) => (true, "value", value),
        Err(reason) => (false, "error", Value::String(reason)),
    };
    let result = Value::Object(std::collections::BTreeMap::from([
        ("format".to_owned(), Value::String(subject.to_owned())),
        ("path".to_owned(), Value::String(path.clone())),
        ("ok".to_owned(), Value::Boolean(ok)),
        (key.to_owned(), held),
    ]));
    let mut rendered = String::new();
    json::render(&result, &mut rendered);
    println!("{rendered}");

    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(EXIT_INPUT)
    }
}

/// The format `command` reads, if it is a command that reads one. Only the
/// test below asks: `main` dispatches on the operation itself.
#[cfg(test)]
fn format_for(command: &str) -> Option<&'static Format> {
    let (_, operation) = COMMANDS.iter().find(|(verb, _)| *verb == command)?;
    match operation {
        Operation::Format(name) => diet::formats::format(name),
        Operation::Route | Operation::Replay => None,
    }
}

/// Route a drive: read it as a record, replay it, answer with the census.
///
/// The census is the answer because it is the claim this lane makes -- how
/// many forks a drive spent against how many the naive design would have --
/// and a caller that had to count the decisions itself would be a second
/// implementation of the router.
fn route(text: &str) -> Result<Value, String> {
    let record = diet::formats::record::parse(text).map_err(|err| err.to_string())?;
    let replayed = diet::capture::router::replay(&record).map_err(|err| err.to_string())?;
    replayed.census.value().map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use super::{COMMANDS, Operation, format_for};
    use diet::formats::FORMATS;

    // A format with no command is a format the boundary does not expose, so
    // anything that wants it re-implements it -- which is the one thing this
    // binary exists to prevent.
    #[test]
    fn every_format_has_a_command_and_every_command_a_format() {
        let exposed: std::collections::BTreeSet<&str> = COMMANDS
            .iter()
            .filter_map(|(_, operation)| match operation {
                Operation::Format(name) => Some(*name),
                Operation::Route | Operation::Replay => None,
            })
            .collect();
        let declared: std::collections::BTreeSet<&str> =
            FORMATS.iter().map(|format| format.name).collect();
        assert_eq!(
            exposed, declared,
            "the CLI and FORMATS disagree about which formats exist"
        );
        for (command, operation) in COMMANDS {
            match operation {
                Operation::Format(name) => assert_eq!(
                    format_for(command).map(|format| format.name),
                    Some(*name),
                    "`{command}` does not resolve to `{name}`"
                ),
                // A lane's verb has no format, and must not borrow one: a
                // census answered under a format's name would read as that
                // format's value.
                Operation::Route | Operation::Replay => assert!(
                    format_for(command).is_none(),
                    "`{command}` is a lane, and it resolved to a format"
                ),
            }
        }
    }

    #[test]
    fn an_unknown_command_is_not_a_format() {
        assert!(format_for("parse-everything").is_none());
        assert!(format_for("").is_none());
    }
}
