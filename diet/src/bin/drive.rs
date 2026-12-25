//! `diet-drive` -- run a scripted session and write the record it produced.
//!
//! The half a function call cannot reach. `diet::drive::run` is exercised by
//! unit tests; this runs the same drive as a *program*, writes the archive to
//! a file, and leaves `diet check-record` to return the verdict on it. A lane
//! that only ever called the library would be a lane that never proved a file
//! could be written and read back by a second process.
//!
//! # Two modes, and neither of them guesses
//!
//! With no endpoint it serves the canned script itself: a loopback stub
//! playing [`diet::drive::canned::acts`], no weights, no GPU, no network out.
//! With an endpoint it calls that server. **No model is required and none is
//! invented** -- a run that needs one and has not been given one is the
//! second mode, and it fails with what the server said rather than falling
//! back to the first.
//!
//! # What it will not do
//!
//! Record v0's `regime` needs six facts about the substrate. Regimen v1
//! carries `arm`, `dogma_version` and a substrate *name*; the other four --
//! the model, the quantization, the reasoning state, the hardware -- are read
//! from keys named after the record's own field paths, and a regimen missing
//! any of them is refused. Inventing "unknown" for a regime tag is the
//! incomparable-regime failure this whole schema exists to prevent, and it
//! costs nothing to refuse instead.
//!
//! **Whether those four belong in the regimen format is the regimen owner's
//! call, not this program's.** Until it is made, the key names here are this
//! program's convention and are disclosed as one.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::net::{IpAddr, Ipv4Addr};
use std::process::ExitCode;

use diet::client::Client;
use diet::client::shape::{
    Concurrency, Dialect, Limits, Message, RequestShape, Role, SamplerCard, Serving,
};
use diet::client::stream::{Bearer, Headers, HttpStream};
use diet::client::stub::Stub;
use diet::client::transport::{Endpoint, EndpointError, Http, printable};
use diet::drive::attach::Attaching;
use diet::drive::own_server;
use diet::drive::regimen::{SUBSTRATE_KEYS, regime_of};
use diet::drive::serve::{Config, Credential, Server};
use diet::drive::session::{self, Interview, Session};
use diet::drive::tool_loop::{self, Tools};
use diet::drive::{Gym, Halt, canned, run};
use diet::formats::record::json::{self, Value};
use diet::formats::record::{Reasoning, Regime};
use diet::formats::regimen;
use diet::isolation::{self, Policy as IsolationPolicy};
use diet::meditation::policy::Policy as MeditationPolicy;

/// Exit code for a usage error, kept distinct from a drive that did not run.
const EXIT_USAGE: u8 = 2;
/// Exit code for a drive that halted.
///
/// Taken from [`Halt::EXIT`] rather than written again here: a session that
/// could not start is not a session that failed, and the two files used to
/// spell the same number twice with a comment asserting they matched.
const EXIT_HALT: u8 = Halt::EXIT;
/// Exit code for a regimen that is not one, or does not carry what a regime
/// needs.
const EXIT_INPUT: u8 = 1;
/// Exit code for a record that could not be written where it was asked for.
///
/// Its own code, and not [`EXIT_HALT`]: a drive that ran and could not file
/// its record is not a drive that could not start, and the two collapsed into
/// one number would be counted together.
const EXIT_OUTPUT: u8 = 3;

/// The subcommand that serves an interactive session (#117 R2c, I5).
const SERVE: &str = "serve";

/// The stream-replay server's subcommand (#411).
const REPLAY: &str = "replay";

/// The subcommand that serves MCP over a running `serve` (#758).
const MCP: &str = "mcp";

/// What `serve` runs an MCP server under (#1184), for itself alone.
const MCP_GUARD: &str = "mcp-guard";

/// The subcommand that starts the MCP servers of a block, to list their tools.
const MCP_TOOLS: &str = "mcp-tools";

/// The first-run check (#717).
const CHECK: &str = "check";

/// The subcommand that lists the models a server has.
const MODELS: &str = "models";

/// The scenario runner's subcommand (#760).
const SCENARIO: &str = "scenario";

/// The subcommand that lists the levers a regimen may bind.
const LEVERS: &str = "levers";

/// The registry serve reads its substrate's entries from (#926): the
/// built-in one, or, under `--rehearse-as`, the built-in one with the canned
/// hosted substrate's table declaring the rung's. Set once, at start.
static REHEARSAL_REGISTRY: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// [`REHEARSAL_REGISTRY`] when set, else the built-in registry.
fn registry() -> &'static str {
    REHEARSAL_REGISTRY
        .get()
        .map_or(diet::drive::registry::REGISTRY, String::as_str)
}

/// The paired runner's subcommand (#912).
const PAIR: &str = "pair";

/// The k-arm runner's subcommand (#932).
const ARMS: &str = "arms";

/// The subcommand that writes a batch's table (#914).
const TABLE: &str = "table";

/// The subcommand that projects a log's record offline (#879), its session
/// ended or interrupted (#230).
const RECORD: &str = "record";

/// The subcommand that derives an operator script from a run's log (#908).
const SCRIPT: &str = "script";

/// The subcommand that lists the sessions whose logs a folder keeps.
const SESSIONS: &str = "sessions";

/// The port `diet-drive replay` listens on unless told another.
const REPLAY_PORT: u16 = 7902;

/// serve's usage for the carry's flags (#948).
fn carry_usage(out: &mut String) {
    out.push_str("--carry LOG: start from the refilled trunk and working memory LOG's last\n");
    out.push_str("meditation kept, each checked against its digest; the start line names\n");
    out.push_str("where it came from (#948). What the operator had said before that meditation\n");
    out.push_str("crosses too, and what the trunk does not hold of it comes back to them.\n");
    out.push_str("--carried-worktree SHA256: with --carry, the worktree snapshot the runner\n");
    out.push_str("restored for a log that kept none (written before v26), named `given`.\n");
    out.push_str("--carry-trunk FILE: with --carry, a delivery variant of the carried trunk\n");
    out.push_str("(messages as the recording keeps a trunk), sent in its place; the start\n");
    out.push_str("line names its sha256 beside the trunk it varies (#948).\n");
    out.push_str("--carry-at SEQ: with --carry, the meditation at SEQ in place of the last,\n");
    out.push_str("from any log, a live drive's or a scenario's (#1151). Its worktree snapshot\n");
    out.push_str("is restored into --worktree, which must be empty; and when the refill cut a\n");
    out.push_str("turn, that turn resumes at start: the first request is the kept trunk, then\n");
    out.push_str("the ask, its notes and every step the refill kept, rebuilt from LOG. The\n");
    out.push_str("head of the request LOG sent after the refill checks all of it but its last\n");
    out.push_str("message; LOG's next trunk request before another refill checks that one.\n");
    out.push_str("The ask names where it resumed from (`resumed_meditation_seq`,\n");
    out.push_str("`resumed_turn_steps_kept`, `resumed_steps_sha256`, log v50). A carry naming\n");
    out.push_str("another working directory than this session's is refused unless\n");
    out.push_str("--carried-root reroots it, its `~` spelling too; one replacing nothing is. A\n");
    out.push_str("carried session sends this build's tools and wording, so its baseline is\n");
    out.push_str("a carry with no lever moved, never the recorded continuation.\n");
    out.push_str("--stop-after N: the session stops after its Nth trunk call, or at its\n");
    out.push_str("next refill that changes the request it produces (trunk and steps alike),\n");
    out.push_str("whichever comes first: the next trunk request is never sent, the turn\n");
    out.push_str("settles `stopped` (log v50), and the session ends; a turn that settles, a\n");
    out.push_str("refill made while awaiting, or a fork that settles with the stop come ends\n");
    out.push_str("it too (#1151).\n");
    out.push_str("--carried-root FROM=TO: with --carry, the carried text's worktree root\n");
    out.push_str("FROM, and its `~` spelling under this machine's home, replaced with TO as\n");
    out.push_str("this session shows it (a scenario's placeholder). A drive recorded under\n");
    out.push_str("another home names `~/...` this machine does not: give that spelling as\n");
    out.push_str("its own root, `--carried-root '~/...=TO'`.\n");
    out.push_str("FROM replaced with this session's TO, each whole occurrence; repeatable,\n");
    out.push_str("applied in order; the start line names how many and what was sent (v28).\n");
    out.push_str("--phase-tool-description FILE: the phase tool's description in place of\n");
    out.push_str("the pinned template, where the regimen declares phases; the start line\n");
    out.push_str("names its sha256 (#948).\n");
    out.push_str("--answer-tool FILE, each: a tool the model answers through (#971), one\n");
    out.push_str("JSON object {name, description, parameters, result}, declared after the\n");
    out.push_str("others in the order given, by a name no other tool has; a call holding\n");
    out.push_str("the schema's required keys, each of its type, is shown `result`; the\n");
    out.push_str("start line names each file's sha256, in order (v30).\n");
}

/// serve's usage for going on with an earlier session.
fn resume_usage(out: &mut String) {
    out.push_str(
        "--resume LOG goes on with the session whose log is LOG, from where it stopped,\n",
    );
    out.push_str("in a new session with a log of its own. The new session starts from the same\n");
    out.push_str("conversation and working memory, under this start's own model, prompt and\n");
    out.push_str("tools. Its flags are a new session's, and its --worktree is used as it is on\n");
    out.push_str("the disk. LOG is only read, so --log names another file. A turn that LOG\n");
    out.push_str("stopped in the middle of keeps what it ran. When it had run nothing, its\n");
    out.push_str("message comes back unsent. With no --context-window, the session goes on in\n");
    out.push_str(
        "the window that was named for LOG's. When none was, it takes LOG's last window\n",
    );
    out.push_str("or the one of a new session, whichever is larger, up to what the server\n");
    out.push_str(
        "reports. With no --effort, and none in the regimen, it asks for the level that\n",
    );
    out.push_str("LOG's asked for last.\n");
    out.push_str("When LOG cannot be gone on with, serve says why and starts nothing.\n");
    out.push_str("`diet-drive sessions FOLDER` lists the logs of a folder.\n\n");
}

/// serve's usage for a model server nobody registered, and what reaches one.
fn own_server_usage(out: &mut String) {
    out.push_str("The first form drives any OpenAI-compatible model server. With a --worktree\n");
    out.push_str("and no --regimen, serve runs under the regimen built into this binary\n");
    out.push_str("(diet/drive/own-server.toml), and with no --head too, under its system\n");
    out.push_str("prompt. The model's commands run in --worktree, under the sandbox.\n");
    out.push_str("Nothing about the server is declared: the first line says so.\n");
    out.push_str("--context-window is how many tokens the model holds at once; the context\n");
    out.push_str("is rebuilt before it fills. It beats the regimen's `context_window`. A\n");
    out.push_str("number above the one the server reports is lowered to that. With neither,\n");
    out.push_str("the server's GET /v1/models says, up to 131072, and failing that 128000 is\n");
    out.push_str("assumed, and the first line says which. So name a larger one to take it.\n");
    out.push_str("--effort is how much the model is asked to think, in the server's own words,\n");
    out.push_str("most often low, medium or high. It beats the regimen's `[reasoning]`. With\n");
    out.push_str("neither, no level is sent and the server's default applies. A level that the\n");
    out.push_str("server refuses costs a request or two, and the session goes on without it.\n");
    out.push_str("--header-file names a file of `Name: value` lines sent with every request to\n");
    out.push_str("the endpoint, for a gateway that asks for more than a key. Its values are\n");
    out.push_str("secrets, as the key is: none is logged, and no command reads the file.\n");
    out.push_str("--mcp names a file with the block that the page of an MCP server gives,\n");
    out.push_str(
        "{\"mcpServers\": {\"NAME\": {\"command\": ..., \"args\": [...], \"env\": {...}}}}.\n",
    );
    out.push_str("The session starts each server that the block names, and the model can call\n");
    out.push_str("its tools. A server runs outside the sandbox, with your own rights, and it\n");
    out.push_str("ends with the session. No file of the project starts one, and none starts in\n");
    out.push_str("--worktree unless its block names a `cwd`, which counts from there. The block\n");
    out.push_str("may hold keys, so none of it is logged, and no command reads the file.\n");
    out.push_str("--mcp-without NAME starts the session without that server of the block, and\n");
    out.push_str("the log says so.\n\n");
}

/// serve's usage for the credential that every request presents.
fn credential_usage(out: &mut String) {
    out.push_str("--auth-file names a file holding user:password; every request must then\n");
    out.push_str("present it as Basic auth. --listen off loopback refuses to start without\n");
    out.push_str("it, and a wildcard (0.0.0.0, ::) is refused: name one interface.\n");
    out.push_str("--auth-stdin reads user:password from the first line of standard input. A\n");
    out.push_str("program that starts serve can hold that input open, with a NUL after\n");
    out.push_str("user:password in place of the line's end. When the input then ends, serve\n");
    out.push_str("stops what runs, ends the session as an `end` does, and exits. So no\n");
    out.push_str("session runs on when that program is gone.\n");
}

/// What `serve --help` says of a session that asks before the model does
/// something (#1251).
fn approval_usage(out: &mut String) {
    out.push_str("--approval ask waits for your yes before each command, each `write` and\n");
    out.push_str("`edit`, and each call to a tool of an MCP server. --approval none asks\n");
    out.push_str("before nothing. It beats the regimen's `approval`, and with neither the\n");
    out.push_str("session asks before nothing. GET /events shows a call that waits as\n");
    out.push_str("`event: waiting` {request, id, name, arguments, ...}, then `event: answered`\n");
    out.push_str("{request, id}. POST /approve answers it with {\"call\": ID, \"scope\":\n");
    out.push_str("\"once\"|\"session\"|\"decline\"}: 204, or 409 {\"refused\":\n");
    out.push_str("\"nothing-waiting\"|\"stale\"}. `session` is a yes to everything until the\n");
    out.push_str("session ends.\n");
}

fn serve_usage() -> String {
    let mut out = String::from(
        "usage: diet-drive serve --endpoint URL --model NAME --worktree DIR\n\
         \x20                       (--auth-file FILE | --auth-stdin) [--key-file FILE]\n\
         \x20                       [--header-file FILE] [--context-window N] [--effort LEVEL]\n\
         \x20                       [--mcp FILE [--mcp-without NAME]...] [--resume LOG]\n\
         \x20                       [--approval ask|none] [any flag below]\n\
         \x20      diet-drive serve --endpoint URL --model NAME --head FILE [--key-file FILE]\n\
         \x20                       [--listen IP] [--port N] [--auth-file FILE | --auth-stdin]\n\
         \x20                       [--regimen FILE]\n\
         \x20                       [--log FILE] [--record FILE]\n\
         \x20                       [--allow-origin URL]... [--max-output-tokens N]\n\
         \x20                       [--context-window N] [--header-file FILE]\n\
         \x20                       [--worktree DIR] [--sandbox-unix-socket PATH]...\n\
         \x20                       [--sandbox-secret PATH]... [--carry LOG [--carry-at SEQ] [--carried-worktree SHA256]\n\
         \x20                       [--carry-trunk FILE] [--carried-root FROM=TO]...] [--stop-after N] [--phase-tool-description FILE]\n\
         \x20                       [--answer-tool FILE]...\n\
         \x20                       [--run JSON] [--rehearse-as RUNG]\n\
         \x20      diet-drive serve --profile NAME [--config FILE] [any flag above]\n\n",
    );
    own_server_usage(&mut out);
    resume_usage(&mut out);
    out.push_str("--profile takes the flags from a profile in the per-user config\n");
    out.push_str("($XDG_CONFIG_HOME/discipline/drive.toml, or --config); a flag given\n");
    out.push_str("here beats the profile's (#717).\n\n");
    out.push_str("Serves one interactive session over HTTP + SSE on 127.0.0.1, or on\n");
    out.push_str("--listen's address:\n");
    out.push_str("GET /events streams the session's log, POST /commands takes its\n");
    out.push_str("commands. <FILE> is the trunk's system message. The first line on\n");
    out.push_str("stdout is JSON naming the address it listens on and when it opened.\n");
    out.push_str("--allow-origin admits a page's origin (a development proxy's).\n");
    out.push_str("--ui DIR serves the surface's built bundle on serve's own origin, the page\n");
    out.push_str("at /?drive driving the session with no proxy; unnamed, a ui directory\n");
    out.push_str("beside this binary is served when there is one. The first line names it\n");
    out.push_str("as `page`.\n");
    out.push_str("--shown-root REAL=SHOWN (a canned substrate's only, as `scenario` passes\n");
    out.push_str("it) shows the model SHOWN wherever REAL would appear, fixes background job\n");
    out.push_str("ids and the pid it is shown, and declares both on session.start.\n");
    out.push_str("--rehearse-as RUNG (a rehearsal's only, on `canned-scenario-hosted`, as a\n");
    out.push_str("dry run passes it) runs under RUNG's declarations -- window, output cap,\n");
    out.push_str("efforts, sampler, vision, thinking -- its claim the canned one, and\n");
    out.push_str("names RUNG as `rehearsing_as` on session.start and the record (#926).\n");
    out.push_str("--run JSON names which repeat of which script the session is, as\n");
    out.push_str("`scenario --repeat` passes it: {script_sha256, repeat, of}, and a batch's\n");
    out.push_str("arm and arms; session.start and the record's start carry it (#910, #932).\n");
    out.push_str("--key-file names a file holding the endpoint's key, sent as a bearer\n");
    out.push_str("credential; it is never taken as an argument.\n");
    credential_usage(&mut out);
    out.push_str("--record FILE (needs a regimen) writes the session's record there once it\n");
    out.push_str("ends, projected from its log, beside FILE.unspellable.json naming what\n");
    out.push_str("the record could not spell, and FILE.product.txt, the working memory at\n");
    out.push_str("the end, whose sha256 is the summary's product_sha256; all three digests\n");
    out.push_str("are reported on stdout.\n");
    out.push_str("--max-output-tokens beats the regimen's `max_output_tokens`, which beats the\n");
    out.push_str(
        "default, 64000 (the harness vote, #569); a turn that hits it is logged capped.\n",
    );
    out.push_str("The regimen's top-level `max_steps` beats its `[limits] max_steps`.\n");
    out.push_str("--log FILE writes the session's log there as each line is appended, the\n");
    out.push_str("same lines GET /events streams; nothing is written without it.\n");
    out.push_str("--regimen names the regimen the session runs under; its substrate is\n");
    out.push_str("resolved from the registry, and an unregistered one refuses to start.\n");
    out.push_str("The server's GET /props build_info must be the registry's engine_build_info\n");
    out.push_str("for the substrate exactly, or else name its engine_commit, or serve refuses\n");
    out.push_str("to start. A canned substrate's literal is canned-<acts sha256>, which only\n");
    out.push_str("this crate's own canned server reports.\n");
    out.push_str("A substrate whose entry declares engine_check = \"declared\" (an engine that\n");
    out.push_str("reports no build, TabbyAPI's) is not asked: its engine is the declared one,\n");
    out.push_str("and the client speaks the dialect its entry names (llama.cpp by default).\n");
    out.push_str("--endpoint given as a base URL (no path, or one that ends in /v1, such as\n");
    out.push_str("https://HOST/api/v1) is completed with /chat/completions; any other path is\n");
    out.push_str("used as written.\n");
    out.push_str("--help prints this to stdout and exits 0; a usage error exits 2.\n");
    out.push_str("--worktree DIR, absolute, is where the model's commands run; a regimen\n");
    out.push_str("that says `approval` runs commands and needs it. Each command runs under the\n");
    out.push_str("regimen's confinement, opened at start;\n");
    out.push_str("`isolation = \"vm\"` is refused, and `isolation = \"none\"` needs\n");
    out.push_str("`max_steps`; --auth-file or --auth-stdin is required: every route asks for\n");
    out.push_str("it, and the file joins the session's secrets: under a sandbox no command\n");
    out.push_str("reads it, so none answers its own prompt. Under `isolation = \"none\"` a\n");
    out.push_str("command can read it, and nothing stops that (#436).\n");
    approval_usage(&mut out);
    out.push_str("After the session the receipt is written beside the record (or the log),\n");
    out.push_str("as FILE.receipt.json.\n");
    out.push_str("--sandbox-unix-socket PATH, absolute, each: a Unix socket of the run's\n");
    out.push_str("own (a browser daemon's) the model's commands may connect to, beside the\n");
    out.push_str("regimen's `sandbox_unix_sockets`; the receipt names it (#942).\n");
    out.push_str("--sandbox-secret PATH, absolute, each: a path of the run's own denied to\n");
    out.push_str("every command, beside the regimen's secrets; the receipt counts and digests\n");
    out.push_str("them, never naming one (#942).\n");
    out.push_str("DIET_SANDBOX_SECRETS, when set, is the operator's deny list (colon-separated\n");
    out.push_str("absolute paths, or `none`): denied as --sandbox-secret is to a session that\n");
    out.push_str("runs commands, its count on the start line's `sandbox_secrets` lever; one\n");
    out.push_str("that does not parse refuses the start (#1014).\n");
    carry_usage(&mut out);
    out
}

/// What `serve`'s flags say.
struct ServeArgs {
    endpoint: String,
    model: String,
    /// The system message's file; `None` for the built-in one, which only
    /// the built-in regimen runs with.
    head: Option<String>,
    key_file: Option<String>,
    /// `--header-file`: header lines for every request to the endpoint, as
    /// secret as the key.
    header_file: Option<String>,
    /// `--mcp-without NAME`, each: a server of `--mcp` that it does not start.
    mcp_without: Vec<String>,
    /// `--mcp`: the MCP servers that the session starts (#1184), as secret as
    /// the key.
    mcp_file: Option<String>,
    auth_file: Option<String>,
    /// The credential read from standard input at start (#1047), in place
    /// of `auth_file`: no file holds it.
    auth_stdin: bool,
    /// The regimen's file, or [`own_server::BUILT_IN`] with a worktree and
    /// no `--regimen`: each reader of it reads through
    /// [`own_server::read_regimen`].
    regimen_file: Option<String>,
    log_file: Option<String>,
    record_file: Option<String>,
    listen: IpAddr,
    port: u16,
    allowed_origins: Vec<String>,
    /// `--max-output-tokens`, when given: it beats the regimen's (#569).
    max_output_tokens: Option<u32>,
    /// `--context-window`, when given: it beats the regimen's.
    context_window: Option<u64>,
    /// `--effort`, when given (#1182): it beats the regimen's.
    effort: Option<String>,
    worktree: Option<String>,
    /// `--approval`, when given: it beats the regimen's ([`asking`]).
    approval: Option<String>,
    /// `--ui`, the surface's built bundle to serve (#716).
    ui: Option<String>,
    /// `--shown-root REAL=SHOWN`, each: what a scenario on a canned
    /// substrate shows its model in place of where it ran.
    shown_roots: Vec<String>,
    /// `--run`: which repeat of which script the session is (#910), as JSON.
    run: Option<String>,
    /// `--sandbox-unix-socket PATH`, each: a socket of the run's own its
    /// commands may connect to, beside the regimen's (#942).
    sandbox_unix_sockets: Vec<String>,
    /// `--sandbox-secret PATH`, each: a path of the run's own denied to every
    /// command, beside the regimen's secrets (#942).
    sandbox_secrets: Vec<String>,
    /// `--resume LOG`: the session goes on from where that log stops.
    resume: Option<String>,
    /// `--carry LOG`: the session starts from that log's last meditation's
    /// kept trunk and working object (#948).
    carry: Option<String>,
    /// `--carry-at SEQ`: the meditation at SEQ in place of the last (#1151).
    carry_at: Option<u64>,
    /// `--stop-after N`: the session's stop (#1151).
    stop_after: Option<u64>,
    /// `--carried-worktree SHA256`: the worktree snapshot the runner restored
    /// for a carried session whose log kept none (v26, #948), named `given`.
    carried_worktree: Option<String>,
    /// `--carry-trunk FILE`: a delivery variant of the carried trunk, sent in
    /// its place and named by its sha256 (v27, #948).
    carry_trunk: Option<String>,
    /// `--phase-tool-description FILE`: the phase tool's description in place
    /// of the pinned template, named by its sha256 (v27, #948).
    phase_tool_description: Option<String>,
    /// `--answer-tool FILE`, each: a tool a scenario's tasks are answered
    /// through, in order, each named by its file's sha256 (v30, #971).
    answer_tools: Vec<String>,
    /// `--carried-root FROM=TO`, each: the carried text rerooted from the
    /// first session's worktree into this one's (v28, #948).
    carried_roots: Vec<(String, String)>,
    /// `--rehearse-as`: the rung a rehearsal runs under the declarations of
    /// (#926).
    rehearse_as: Option<String>,
}

/// Whether `regime`'s substrate has canned weights: every answer written in
/// advance.
fn canned_substrate(regime: Option<&diet::formats::record::Regime>) -> bool {
    regime
        .and_then(|regime| regime.substrates.first())
        .and_then(|substrate| diet::drive::registry::identity(registry(), &substrate.id).ok())
        .is_some_and(|identity| {
            matches!(
                identity.weights,
                diet::formats::record::Weights::Canned { .. }
            )
        })
}

/// Whether `regime` runs on the operator's own server, which the registry
/// describes nothing of.
fn on_own_server(regime: &Regime) -> bool {
    diet::drive::registry::identity(registry(), &regime.substrates[0].id)
        .is_ok_and(|identity| identity.server_kind.as_deref() == Some("own"))
}

/// `--shown-root`'s roots, refused unless the substrate is canned: a path
/// rewritten in what a real model is shown would make its record lie about
/// what it saw.
fn shown_roots_for(
    given: &[String],
    regime: Option<&diet::formats::record::Regime>,
) -> Result<diet::drive::shown::ShownRoots, String> {
    let mut roots = diet::drive::shown::ShownRoots::none();
    if given.is_empty() {
        return Ok(roots);
    }
    if !canned_substrate(regime) {
        return Err(
            "--shown-root is a scenario's, and only a canned substrate takes it: a real model \
             is shown where it really ran"
                .to_owned(),
        );
    }
    for root in given {
        roots.add(root)?;
    }
    Ok(roots)
}

/// Whether `args` asks for the usage: `--help` or `-h` where a flag goes.
///
/// Asked for, the usage is an answer, printed to stdout with exit 0; only a
/// usage that is wrong exits 2 (#219 item 8). A flag's value is never read as
/// the question, so `--model --help` is a model named `--help`. Pairs, as
/// `serve_args` reads them: every `serve` flag takes a value, and a flag
/// that took none would need this and `serve_args` to change together.
fn asks_for_help(args: &[String]) -> bool {
    args.iter()
        .step_by(2)
        .any(|flag| flag == "--help" || flag == "-h")
}

/// The registry a rehearsal for `rung` reads (#926): the canned hosted
/// substrate's table declaring what `rung`'s declares of its requests.
///
/// # Errors
///
/// When `rung` is no `api` entry, or declares nothing a rehearsal takes.
fn rehearsal_registry(rung: &str) -> Result<String, String> {
    use diet::drive::registry::{REGISTRY, identity, rehearsing_as};
    let entry = identity(REGISTRY, rung)?;
    if entry.server_kind.as_deref() != Some("api") {
        return Err(format!(
            "a rehearsal is for a hosted API's rung, and `{rung}`'s entry is not `server_kind = \"api\"`"
        ));
    }
    rehearsing_as(REGISTRY, diet::drive::scenario::REHEARSED_ON, rung)
}

/// `serve`'s flags, or nothing when they are not a usage it takes.
#[allow(clippy::too_many_lines)]
fn serve_args(args: &[String]) -> Option<ServeArgs> {
    let mut endpoint = None;
    let mut model = None;
    let mut head = None;
    let mut key_file = None;
    let mut header_file = None;
    let mut mcp_file = None;
    let mut mcp_without = Vec::new();
    let mut auth_file = None;
    let mut regimen_file = None;
    let mut log_file = None;
    let mut record_file = None;
    let mut listen = IpAddr::V4(Ipv4Addr::LOCALHOST);
    let mut port: u16 = 0;
    let mut allowed_origins = Vec::new();
    let mut max_output_tokens = None;
    let mut context_window = None;
    let mut effort = None;
    let mut worktree = None;
    let mut approval = None;
    let mut ui = None;
    let mut shown_roots = Vec::new();
    let mut run = None;
    let mut rehearse_as = None;
    let mut sandbox_unix_sockets = Vec::new();
    let mut sandbox_secrets = Vec::new();
    let mut resume = None;
    let mut carry = None;
    let mut carry_at = None;
    let mut stop_after = None;
    let mut carried_worktree = None;
    let mut carry_trunk = None;
    let mut phase_tool_description = None;
    let mut answer_tools = Vec::new();
    let mut carried_roots = Vec::new();
    let mut auth_stdin = false;
    let mut given = args.iter();
    while let Some(flag) = given.next() {
        // The one flag with no value (#1047).
        if flag == "--auth-stdin" {
            auth_stdin = true;
            continue;
        }
        let value = given.next()?;
        let parsed = if flag == "--endpoint" {
            endpoint = Some(value.clone());
            true
        } else if flag == "--model" {
            model = Some(value.clone());
            true
        } else if flag == "--head" {
            head = Some(value.clone());
            true
        } else if flag == "--key-file" {
            key_file = Some(value.clone());
            true
        } else if flag == "--header-file" {
            header_file = Some(value.clone());
            true
        } else if flag == "--mcp" {
            mcp_file = Some(value.clone());
            true
        } else if flag == "--mcp-without" {
            mcp_without.push(value.clone());
            true
        } else if flag == "--auth-file" {
            auth_file = Some(value.clone());
            true
        } else if flag == "--regimen" {
            regimen_file = Some(value.clone());
            true
        } else if flag == "--log" {
            log_file = Some(value.clone());
            true
        } else if flag == "--record" {
            record_file = Some(value.clone());
            true
        } else if flag == "--listen" {
            value.parse().map(|given| listen = given).is_ok()
        } else if flag == "--ui" {
            ui = Some(value.clone());
            true
        } else if flag == "--shown-root" {
            shown_roots.push(value.clone());
            true
        } else if flag == "--run" {
            run = Some(value.clone());
            true
        } else if flag == "--rehearse-as" {
            rehearse_as = Some(value.clone());
            true
        } else if flag == "--sandbox-unix-socket" {
            sandbox_unix_sockets.push(value.clone());
            true
        } else if flag == "--sandbox-secret" {
            sandbox_secrets.push(value.clone());
            std::path::Path::new(value).is_absolute()
        } else if flag == "--resume" {
            resume = Some(value.clone());
            true
        } else if flag == "--carry" {
            carry = Some(value.clone());
            true
        } else if flag == "--carry-at" {
            value.parse().map(|seq| carry_at = Some(seq)).is_ok()
        } else if flag == "--stop-after" {
            value
                .parse()
                .ok()
                .filter(|calls| *calls > 0)
                .map(|calls| stop_after = Some(calls))
                .is_some()
        } else if flag == "--carry-trunk" {
            carry_trunk = Some(value.clone());
            true
        } else if flag == "--carried-root" {
            match value.split_once('=') {
                // FROM may be a `~/...` spelling, as a drive recorded under
                // another home names its root (#1151's third review).
                Some((from, to))
                    if (std::path::Path::new(from).is_absolute() || from.starts_with("~/"))
                        && std::path::Path::new(to).is_absolute() =>
                {
                    carried_roots.push((from.to_owned(), to.to_owned()));
                    true
                }
                _ => false,
            }
        } else if flag == "--phase-tool-description" {
            phase_tool_description = Some(value.clone());
            true
        } else if flag == "--answer-tool" {
            answer_tools.push(value.clone());
            true
        } else if flag == "--carried-worktree" {
            carried_worktree = Some(value.clone());
            value.len() == 64
                && value
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        } else if flag == "--allow-origin" {
            let origin = is_an_origin(value);
            if origin {
                allowed_origins.push(value.clone());
            }
            origin
        } else if flag == "--port" {
            value.parse().map(|given| port = given).is_ok()
        } else if flag == "--max-output-tokens" {
            value
                .parse()
                .map(|given| max_output_tokens = Some(given))
                .is_ok()
        } else if flag == "--context-window" {
            value
                .parse()
                .ok()
                .filter(|tokens| *tokens > 0)
                .map(|tokens| context_window = Some(tokens))
                .is_some()
        } else if flag == "--effort" {
            effort = Some(value.trim().to_owned());
            !value.trim().is_empty()
        } else if flag == "--worktree" {
            // Absolute, as the gym's is resolved before anything runs: a
            // relative one would be resolved again inside a sandbox.
            worktree = Some(value.clone());
            std::path::Path::new(value).is_absolute()
        } else if flag == "--approval" {
            approval = Some(value.clone());
            tool_loop::asks(value).is_some()
        } else {
            false
        };
        if !parsed {
            return None;
        }
    }
    // Commands to run and no regimen to run them under: the built-in one,
    // whose head is built in too. Any other start names its own head.
    let built_in = regimen_file.is_none() && worktree.is_some();
    let of_no_block = mcp_file.is_none() && !mcp_without.is_empty();
    if head.is_none() && !built_in || of_no_block {
        return None;
    }
    Some(ServeArgs {
        endpoint: endpoint?,
        model: model?,
        head,
        key_file,
        header_file,
        mcp_without,
        mcp_file,
        auth_file,
        auth_stdin,
        regimen_file: if built_in {
            Some(own_server::BUILT_IN.to_owned())
        } else {
            regimen_file
        },
        log_file,
        record_file,
        listen,
        port,
        allowed_origins,
        max_output_tokens,
        context_window,
        effort,
        worktree,
        approval,
        ui,
        shown_roots,
        run,
        rehearse_as,
        sandbox_unix_sockets,
        sandbox_secrets,
        resume,
        carry,
        carry_at,
        stop_after,
        carried_worktree,
        carry_trunk,
        phase_tool_description,
        answer_tools,
        carried_roots,
    })
}

/// A carry at a seq (#1151) with its meditation's worktree restored into
/// `worktree`, from the recording beside `log`, each file checked against
/// its digest. Only the meditation's own snapshot is restored here: one
/// given beside a log written before v26 the runner restored. With no
/// worktree to restore into, the carry names none.
///
/// # Errors
///
/// When `worktree` is not an empty directory, or the snapshot does not
/// restore.
fn restored_worktree(
    mut carry: session::Carry,
    log: &std::path::Path,
    worktree: Option<&str>,
) -> Result<session::Carry, String> {
    let Some((sha256, diet::formats::log::WorktreeFrom::Meditation)) = carry.from.worktree.clone()
    else {
        return Ok(carry);
    };
    let Some(worktree) = worktree.map(std::path::Path::new) else {
        carry.from.worktree = None;
        return Ok(carry);
    };
    let empty = std::fs::read_dir(worktree)
        .map_err(|why| format!("{}: {why}", worktree.display()))?
        .next()
        .is_none();
    if !empty {
        return Err(format!(
            "the carried worktree is restored into an empty --worktree, and {} holds files",
            worktree.display()
        ));
    }
    let recording = log.parent().unwrap_or_else(|| std::path::Path::new("."));
    diet::drive::carry::restore(&sha256, recording, worktree)?;
    Ok(carry)
}

/// `diet-drive serve`: one interactive session, over HTTP + SSE, on loopback
/// unless `--listen` names another address.
///
/// Fail-closed (#117 R2c, I7): off loopback it will not start without a
/// credential, so nothing here binds a session that runs the model beyond the
/// machine it is on for anyone who can reach it. A wildcard is refused: D17's
/// `Host` check answers to the bound address, and a wildcard has none.
#[allow(clippy::too_many_lines)]
fn serve(args: &[String]) -> ExitCode {
    let Some(ServeArgs {
        endpoint,
        model,
        head,
        key_file,
        header_file,
        mcp_without,
        mcp_file,
        auth_file,
        auth_stdin,
        regimen_file,
        log_file,
        record_file,
        listen,
        port,
        allowed_origins,
        max_output_tokens,
        context_window,
        effort,
        worktree,
        approval,
        ui,
        shown_roots,
        run,
        rehearse_as,
        sandbox_unix_sockets,
        sandbox_secrets,
        resume,
        carry,
        carry_at,
        stop_after,
        carried_worktree,
        carry_trunk,
        phase_tool_description,
        answer_tools,
        carried_roots,
    }) = serve_args(args)
    else {
        eprint!("{}", serve_usage());
        return ExitCode::from(EXIT_USAGE);
    };
    // The operator's deny list (#1014), read as the scenario runner reads
    // it (`probe::deny_of`): a list that cannot be read or parsed refuses
    // before anything starts, never half applied.
    let operator_secrets = match operator_deny(std::env::var(diet::drive::probe::SECRETS)) {
        Ok(deny) => deny,
        Err(why) => return fail(EXIT_USAGE, &why),
    };
    if let Some(resume) = &resume
        && let Err((code, why)) = resumes_alone(
            resume,
            carry.is_some(),
            [
                ("--log", log_file.as_deref()),
                ("--record", record_file.as_deref()),
            ],
        )
    {
        return fail(code, &why);
    }
    // The carry (#948), read and checked before anything starts: the run's
    // own secrets are the roots a carried file is named sealed under.
    let carry_log = carry.clone();
    let carry = match (carry.as_deref(), carry_at) {
        (Some(path), at) => {
            match diet::drive::carry::read_at(std::path::Path::new(path), &sandbox_secrets, at) {
                Ok(carry) => Some(carry),
                Err(why) => return fail(EXIT_INPUT, &format!("--carry: {why}")),
            }
        }
        (None, Some(_)) => {
            return fail(
                EXIT_USAGE,
                "--carry-at names a carry's meditation, and there is no --carry",
            );
        }
        (None, None) => None,
    };
    // A given worktree (v26, #948) names what the runner restored for a log
    // that kept none; it never replaces the one a v26 meditation kept.
    let carry = match (carry, carried_worktree) {
        (carry, None) => carry,
        (None, Some(_)) => {
            return fail(
                EXIT_USAGE,
                "--carried-worktree names a carry's worktree, and there is no --carry",
            );
        }
        (Some(carry), Some(_)) if carry.from.worktree.is_some() => {
            return fail(
                EXIT_INPUT,
                "--carried-worktree: the carried log keeps its own worktree",
            );
        }
        (Some(mut carry), Some(sha256)) => {
            carry.from.worktree = Some((sha256, diet::formats::log::WorktreeFrom::Given));
            Some(carry)
        }
    };
    // A carry at a seq restores its meditation's worktree itself (#1151),
    // into an empty --worktree; with none to restore into, it names none.
    let carry = match (carry, carry_log.as_deref(), carry_at) {
        (Some(carry), Some(log), Some(_)) => {
            match restored_worktree(carry, std::path::Path::new(log), worktree.as_deref()) {
                Ok(carry) => Some(carry),
                Err(why) => return fail(EXIT_INPUT, &format!("--carry-at: {why}")),
            }
        }
        (carry, _, _) => carry,
    };
    // The variant's bytes, kept beside this session's log once it opens
    // (#1151's re-review): what a reader of the log rebuilds its trunk from.
    let mut variant_bytes = None;
    // A delivery variant (v27, #948): the carried notes sent another way, a
    // trunk in place of the kept one, named beside the trunk it varies.
    let carry = match (carry, carry_trunk.as_deref()) {
        (carry, None) => carry,
        (None, Some(_)) => {
            return fail(
                EXIT_USAGE,
                "--carry-trunk varies a carry's trunk, and there is no --carry",
            );
        }
        (Some(mut carry), Some(path)) => {
            let bytes = match std::fs::read(path) {
                Ok(bytes) => bytes,
                Err(why) => return fail(EXIT_INPUT, &format!("--carry-trunk {path}: {why}")),
            };
            let trunk = match std::str::from_utf8(&bytes)
                .map_err(|_| "not UTF-8".to_owned())
                .and_then(diet::client::shape::messages_of_json)
            {
                Ok(trunk) => trunk,
                Err(why) => return fail(EXIT_INPUT, &format!("--carry-trunk {path}: {why}")),
            };
            carry.trunk = trunk;
            carry.from.variant_sha256 = Some(diet::digest::sha256_hex(&bytes));
            variant_bytes = Some(bytes);
            Some(carry)
        }
    };
    // The carried text rerooted into this session's worktree (v28, #948):
    // the native summary and the working memory name the worktree it runs in.
    let carry = match (carry, carried_roots.is_empty()) {
        (carry, true) => carry,
        (None, false) => {
            return fail(
                EXIT_USAGE,
                "--carried-root reroots a carry's text, and there is no --carry",
            );
        }
        (Some(mut carry), false) => {
            // Into the worktree as this session shows it (#1151's re-review):
            // a scenario's placeholder, else its path.
            let mut shown = diet::drive::shown::ShownRoots::none();
            for root in &shown_roots {
                let _ = shown.add(root);
            }
            let roots: Vec<(String, String)> = carried_roots
                .iter()
                .map(|(from, to)| (from.clone(), shown.text(to)))
                .collect();
            diet::drive::carry::reroot(&mut carry, &roots);
            Some(carry)
        }
    };
    let phase_tool_description = match phase_tool_description
        .as_deref()
        .map(std::fs::read_to_string)
        .transpose()
    {
        Ok(text) => text.map(|text| {
            let sha256 = diet::digest::sha256_hex(text.as_bytes());
            (text.trim_end().to_owned(), sha256)
        }),
        Err(why) => return fail(EXIT_INPUT, &format!("--phase-tool-description: {why}")),
    };
    // The tools a scenario's tasks are answered through (v30, #971).
    let answer_tools = match answer_tools
        .iter()
        .map(|path| {
            let text = std::fs::read_to_string(path).map_err(|why| why.to_string())?;
            let tool = diet::drive::answer::AnswerTool::read(&text)?;
            Ok::<_, String>((tool, diet::digest::sha256_hex(text.as_bytes())))
        })
        .collect::<Result<Vec<_>, _>>()
    {
        Ok(read) => read,
        Err(why) => return fail(EXIT_INPUT, &format!("--answer-tool: {why}")),
    };
    let run = match run.as_deref().map(diet::formats::log::run_of).transpose() {
        Ok(run) => run,
        Err(why) => return fail(EXIT_USAGE, &format!("--run: {why}")),
    };
    if let Some(rung) = &rehearse_as {
        match rehearsal_registry(rung) {
            Ok(overlaid) => {
                let _ = REHEARSAL_REGISTRY.set(overlaid);
            }
            Err(why) => return fail(EXIT_USAGE, &format!("--rehearse-as: {why}")),
        }
    }
    // The surface's bundle (#716): `--ui`, else a `ui` directory beside the
    // binary, as a release archive or a native shell ships it; else none.
    let ui = match page_bundle(ui.as_deref()) {
        Ok(ui) => ui,
        Err(why) => return fail(EXIT_INPUT, &why),
    };
    let (endpoint, written) = match Endpoint::parse(&endpoint) {
        Ok(endpoint) => (endpoint.clone().for_chat(), endpoint),
        Err(why) => {
            return fail(
                EXIT_INPUT,
                &format!("{} is not an endpoint: {why}", printable(&endpoint)),
            );
        }
    };
    let system = match head.as_deref().map(|head| {
        std::fs::read_to_string(head).map_err(|why| format!("{head} cannot be read: {why}"))
    }) {
        None => own_server::HEAD.to_owned(),
        Some(Ok(system)) => system,
        Some(Err(why)) => return fail(EXIT_INPUT, &why),
    };
    // A per-run nonce first in the head (#932), drawn from the run a
    // repeating runner names, else from this process and the clock, so no
    // two sessions share a prefix a server could carry its cache across.
    let nonced = match regimen_file
        .as_deref()
        .map(|path| {
            own_server::read_regimen(path)
                .map_err(|why| format!("{path} cannot be read: {why}"))
                .and_then(|text| {
                    diet::formats::regimen::parse(&text)
                        .map_err(|why| format!("{path} is not a regimen: {why:?}"))
                })
                .and_then(|read| diet::drive::regimen::head_nonce(Some(&read)))
        })
        .transpose()
    {
        Ok(on) => on.unwrap_or(false),
        Err(why) => return fail(EXIT_INPUT, &why),
    };
    let head_nonce = nonced.then(|| {
        diet::drive::regimen::nonce_of(&run.as_ref().map_or_else(
            || format!("{}-{:?}", std::process::id(), std::time::SystemTime::now()),
            diet::formats::log::run_text,
        ))
    });
    let system = match &head_nonce {
        Some(nonce) => format!("{}{system}", diet::drive::regimen::nonce_line(nonce)),
        None => system,
    };
    let (regime, mut read_at_start) = match regimen_file
        .as_deref()
        .map(|path| {
            let asked = (approval.as_deref(), worktree.is_some());
            registered_regime(path, max_output_tokens, context_window, asked)
        })
        .transpose()
    {
        Ok(read) => read.unzip(),
        Err(why) => return fail(EXIT_INPUT, &why),
    };
    let regime = regime.map(|regime| own_server::naming(regime, registry(), &model));
    // The session this one goes on with, read before anything starts, its
    // working memory under this one's regime.
    let going_on = match resume
        .as_deref()
        .map(|log| diet::drive::resume::read(std::path::Path::new(log), regime.as_ref()))
        .transpose()
    {
        Ok(read) => read,
        Err(why) => return fail(EXIT_INPUT, &why),
    };
    // The window that its operator named for that one is named for this one
    // too, until they name another. Where they named none, the conversation
    // may still be as long as the one it had.
    let earlier_window = going_on
        .as_ref()
        .map(|from| from.window)
        .unwrap_or_default();
    if let Some(read) = read_at_start.as_mut()
        && read.context_window.is_none()
    {
        read.context_window = earlier_window
            .named
            .map(|tokens| (tokens, own_server::RESUMED));
    }
    // The pictures of what it gives back, for the next ask to name.
    let uploads = going_on
        .iter()
        .flat_map(|earlier| &earlier.returned)
        .flat_map(|returned| &returned.files)
        .filter_map(|(file, bytes)| {
            Some(diet::drive::attach::Upload {
                file: file.clone(),
                bytes: std::sync::Arc::new(bytes.clone()?),
            })
        })
        .collect();
    // The flag, else the regimen's, else the default (#569).
    let (max_output_tokens, _) = read_at_start.as_ref().map_or_else(
        || diet::drive::regimen::output_cap(max_output_tokens, None),
        |read| read.output_cap,
    );
    // The regimen's `[sampler]`, pinned on every request (#486): derived from
    // the regime's own `sampler_card`, so the record's claim and the wire's
    // pins are one value. Without a regimen, nothing is pinned, as before.
    // `pins = "none"` (#555) is a hosted API's word alone: a server we run
    // would sample at defaults nobody recorded.
    // The operator's own server is one nobody records a setting of, which
    // its start says.
    let unregistered = regime.as_ref().is_some_and(on_own_server);
    if effort.is_some() && !unregistered {
        return fail(
            EXIT_USAGE,
            "--effort asks a server that nobody registered. On a registered substrate, the \
             regimen's `[reasoning]` table names the level.",
        );
    }
    if let Some(regime) = regime.as_ref().filter(|regime| {
        diet::drive::regimen::pins_nothing(&regime.substrates[0].sampler_card)
            && !unregistered
            && !diet::drive::registry::identity(registry(), &regime.substrates[0].id)
                .is_ok_and(|identity| identity.server_kind.as_deref() == Some("api"))
    }) {
        let path = regimen_file.as_deref().unwrap_or_default();
        return fail(
            EXIT_USAGE,
            &format!(
                "{path}: `pins = \"none\"` sends no sampler setting, and `{}`'s entry is not \
                 `server_kind = \"api\"`: on a server we run the engine's defaults would \
                 sample, and they would go unrecorded, so its regimen pins each setting",
                regime.substrates[0].id
            ),
        );
    }
    let sampler = match regime
        .as_ref()
        .map(|regime| diet::drive::regimen::sampler_pins(&regime.substrates[0].sampler_card))
        .transpose()
    {
        Ok(pins) => pins.unwrap_or_default(),
        Err(why) => {
            let path = regimen_file.as_deref().unwrap_or_default();
            return fail(EXIT_USAGE, &format!("{path}: {why}"));
        }
    };
    // The instruction files the worktree and its parents carry (#559), as
    // the harnesses we compare against put them in the system prompt: on
    // unless the regimen says `instruction_files = "off"`, and only where
    // commands run, since that is the worktree the model works in.
    let instructions = match (worktree.as_deref(), regimen_file.as_deref()) {
        (Some(tree), Some(path)) => {
            let on = own_server::read_regimen(path)
                .ok()
                .and_then(|text| regimen::parse(&text).ok())
                .is_none_or(|read| diet::drive::instructions::enabled(&read));
            if on {
                let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
                diet::drive::instructions::discover(std::path::Path::new(tree), home.as_deref())
            } else {
                Vec::new()
            }
        }
        _ => Vec::new(),
    };
    // The fork ask set's priming (#598): what an interview is, in the
    // system prompt from the session's start and never changed after.
    let priming = regimen_file
        .as_deref()
        .and_then(|path| own_server::read_regimen(path).ok())
        .and_then(|text| regimen::parse(&text).ok())
        .and_then(|read| session::priming(&read));
    let system = session::primed(&system, priming);
    let system = diet::drive::instructions::into_system(&system, &instructions);
    let instruction_files: Vec<_> = instructions
        .iter()
        .filter(|file| !file.content.trim().is_empty())
        .map(|file| diet::formats::log::InstructionFile {
            path: file.path.clone(),
            sha256: file.sha256.clone(),
        })
        .collect();
    // The regimen's, else the default (#569); no regimen, the default.
    let stream_idle = match read_at_start.as_ref() {
        Some(read) => read.stream_idle,
        None => match diet::drive::regimen::stream_idle(None) {
            Ok(idle) => idle,
            Err(why) => return fail(EXIT_INPUT, &why),
        },
    };
    let mut shape = trunk(model, system, max_output_tokens, sampler, stream_idle);
    // The regime's reasoning state, on every request, the forks' included
    // (R1): a clone of the trunk carries it.
    // A budget no template variable carries is recorded and announced as
    // unsent, never refused for being missing (duty of care).
    // The substrate's model convention, as the registry declares it, goes
    // with them: `preserve_thinking`, sent rather than left to a server's
    // default, and the template's default level named when none is sent.
    let mut unsent_budget = None;
    let mut effort_default = None;
    // A hosted API's entry (#555): its requests carry no template kwargs --
    // a local template's -- and its thinking is the transport's.
    let hosted = regime.as_ref().and_then(|regime| {
        diet::drive::registry::identity(registry(), &regime.substrates[0].id)
            .ok()
            .filter(|identity| identity.server_kind.as_deref() == Some("api"))
    });
    if let Some(regime) = regime.as_ref().filter(|_| hosted.is_none()) {
        let identity = diet::drive::registry::identity(registry(), &regime.substrates[0].id).ok();
        match diet::drive::regimen::template_kwargs_declared(
            &regime.substrates[0],
            identity.as_ref(),
        ) {
            Ok(mut wire) => {
                // "off" is the record's word for a thinking state that was
                // not requested. The operator's own server is told nothing
                // of it, so its own default applies.
                if unregistered && regime.substrates[0].reasoning == Reasoning::Off {
                    wire.kwargs.remove("enable_thinking");
                }
                shape.template_kwargs = wire.kwargs;
                unsent_budget = wire.unsent_budget;
                effort_default = wire.reasoning_effort_default;
            }
            Err(why) => {
                let path = regimen_file.as_deref().unwrap_or_default();
                return fail(EXIT_USAGE, &format!("{path}: {why}"));
            }
        }
    }
    // The level alone: whether the model thinks is not said by it (#1182). The
    // flag's, else the regimen's, else the last of the session that this one
    // goes on with.
    let effort = match (effort, &going_on) {
        (Some(level), _) => Some((level, "flag")),
        (None, Some(earlier)) if unregistered && shape.effort().is_none() => earlier
            .effort
            .clone()
            .map(|level| (level, own_server::RESUMED)),
        _ => None,
    };
    if let Some((level, _)) = &effort {
        shape.at_effort(Some(level));
    }
    if record_file.is_some() && regime.is_none() {
        return fail(EXIT_USAGE, RECORD_NEEDS_A_REGIMEN);
    }
    // What the capture gap forks under (#374), when the regimen warrants
    // forks: its rules, and a working object under its regime.
    let mut interview = match serving_interview(regimen_file.as_deref(), regime.as_ref()) {
        Ok(interview) => interview,
        Err(why) => return fail(EXIT_INPUT, &why),
    };
    // What the model's calls run under, opened now: a confinement that
    // cannot open refuses before any request is made or anything binds
    // (#298 point 8).
    let tools = match serving_tools(
        regimen_file.as_deref(),
        (worktree.as_deref(), approval.as_deref()),
        (&sandbox_unix_sockets, &sandbox_secrets, &operator_secrets),
        (
            [
                ("--key-file", key_file.as_deref()),
                ("--header-file", header_file.as_deref()),
                ("--mcp", mcp_file.as_deref()),
            ],
            auth_file.as_deref(),
            auth_stdin,
        ),
    ) {
        Ok(tools) => tools,
        Err((code, why)) => return fail(code, &why),
    };
    // The MCP servers that the operator named (#1184), read before anything
    // starts.
    let named = mcp_file.map(|file| mcp_servers_in(&file, &mcp_without));
    let mcp_servers = match named.transpose() {
        Ok(Some(_)) if tools.is_none() => return fail(EXIT_USAGE, MCP_NEEDS_A_WORKTREE),
        Ok(servers) => servers.unwrap_or_default(),
        Err(why) => return fail(EXIT_INPUT, &why),
    };
    let runs_commands = tools.is_some();
    // What an ask's named PNGs are checked against and copied to (#372):
    // the policy the commands run under, or the regimen's when it runs
    // none, and the recording's directory.
    let attaching = match attaching(
        regimen_file.as_deref(),
        tools.as_ref(),
        [
            key_file.as_deref(),
            header_file.as_deref(),
            auth_file.as_deref(),
        ],
        log_file.as_deref().or(record_file.as_deref()),
    ) {
        Ok(attaching) => attaching,
        Err(why) => return fail(EXIT_INPUT, &why),
    };
    // Where a capped tool output is kept whole (#554): the recording's
    // directory, absolute, since the pointer is read from the worktree.
    let mut tools = tools;
    if let Some(tools) = tools.as_mut() {
        tools.recording = attaching
            .recording
            .as_ref()
            .map(|dir| std::fs::canonicalize(dir).unwrap_or_else(|_| dir.clone()));
        // Serve writes the recording unconfined (#735): never where the
        // model's own commands can write, or a symlink they plant there
        // steers serve's write outside the sandbox.
        if let Some(writable) = tools
            .recording
            .as_deref()
            .and_then(|recording| writable_holding(tools, recording))
        {
            return fail(
                EXIT_INPUT,
                &format!(
                    "the recording's directory {} lies in {writable}, where the model's commands \
                     write: name --log (or --record) outside it",
                    tools
                        .recording
                        .as_deref()
                        .unwrap_or(std::path::Path::new(""))
                        .display()
                ),
            );
        }
        // The recordings of the sessions it goes on from, where their
        // conversation points the model to a long output's whole.
        if !matches!(tools.confinement, isolation::Confinement::Unconfined) {
            let earlier = going_on.iter().flat_map(|from| &from.beside.recordings);
            let there = earlier.filter(|dir| std::path::Path::new(dir).is_dir());
            tools.policy.readable.extend(there.cloned());
        }
    }
    // What a scenario shows its model in place of where it ran: only on a
    // canned substrate, whose every reply was written in advance, so no
    // real run ever has a path rewritten.
    let shown = match shown_roots_for(&shown_roots, regime.as_ref()) {
        Ok(shown) => shown,
        Err(why) => return fail(EXIT_USAGE, &why),
    };
    if let Some(tools) = tools.as_mut() {
        tools.shown_roots = shown.clone();
    }
    let credential = match (auth_file.as_deref(), auth_stdin) {
        (Some(_), true) => {
            return fail(
                EXIT_USAGE,
                "--auth-file and --auth-stdin each name the credential: give one",
            );
        }
        (Some(path), false) => credential_from(path).map(|credential| (Some(credential), None)),
        (None, true) => credential_from_stdin().map(|(given, held)| (Some(given), held)),
        (None, false) => Ok((None, None)),
    };
    let (credential, held) = match credential {
        Ok(read) => read,
        Err(why) => return fail(EXIT_INPUT, &why),
    };
    let listen = match listen_on(listen, credential.is_some()) {
        Ok(listen) => listen,
        Err(refused) => return refused,
    };
    // A base URL on a hosted Messages API reaches its messages path (#731).
    let endpoint = match hosted
        .as_ref()
        .and_then(|identity| identity.dialect.as_deref())
    {
        Some(dialect) => completed(written, Some(dialect)),
        None => endpoint,
    };
    let trunk_endpoint = endpoint.clone();
    let mut transport = HttpStream::new(endpoint);
    if unregistered {
        transport = match to_own_server(transport) {
            Ok(own) => own,
            Err(why) => return fail(EXIT_INPUT, &why),
        }
        .beginning_at(shape.effort());
    }
    // How a 429 or 529 is tried again (#555), as the start row names it: by
    // what the regimen declares, on any server but a hosted API, whose
    // regimen declares more and is read below.
    let mut retries = None;
    if hosted.is_none() {
        match regimen_file.as_deref().map(own_server::retries).transpose() {
            Ok(declared) => retries = declared.flatten(),
            Err(why) => return fail(EXIT_INPUT, &why),
        }
        if let Some(policy) = retries {
            transport = transport.with_retries(policy);
        }
    }
    for (flag, file) in [
        ("--key-file", key_file.as_deref()),
        ("--header-file", header_file.as_deref()),
    ] {
        if let Some(why) =
            file.and_then(|file| secret_in_declared_path(regimen_file.as_deref(), (flag, file)))
        {
            return fail(EXIT_INPUT, &why);
        }
    }
    transport = match credentialed(transport, (key_file.as_deref(), header_file.as_deref())) {
        Ok(transport) => transport,
        Err(why) => return fail(EXIT_INPUT, &why),
    };
    // A hosted API (#555): its key, from the file or the harnesses' own
    // variable, and its wire, checked against its entry before anything
    // binds; what the entry leaves unchecked is named in the start row.
    // `Some` on a hosted API, its unchecked keys `None` when there are none.
    let mut api_unchecked = None;
    let mut max_api_requests = None;
    if let Some((identity, regime)) = hosted.as_ref().zip(regime.as_ref()) {
        let key = if key_file.is_some() {
            diet::drive::hosted::Key::Given
        } else {
            diet::drive::hosted::Key::Environment(
                std::env::var(diet::drive::hosted::ANTHROPIC_API_KEY).ok(),
                tools.as_ref().is_some_and(|tools| {
                    tools
                        .policy
                        .environment
                        .iter()
                        .any(|name| name == diet::drive::hosted::ANTHROPIC_API_KEY)
                }),
            )
        };
        // The cache-lifetime lever (#556) and the request limits (#555),
        // from the regimen as written.
        let read = regimen_file
            .as_deref()
            .map(|path| {
                std::fs::read_to_string(path)
                    .map_err(|why| format!("{path} cannot be read: {why}"))
                    .and_then(|text| {
                        regimen::parse(&text).map_err(|why| format!("{path}: {why:?}"))
                    })
                    .and_then(|read| {
                        Ok((
                            diet::drive::hosted::cache_ttl(&read)?,
                            diet::drive::hosted::request_limits(&read)
                                .map_err(|why| format!("{path}: {why}"))?,
                        ))
                    })
            })
            .transpose();
        let (ttl, limits) = match read {
            Ok(Some(read)) => read,
            Ok(None) => return fail(EXIT_INPUT, "a hosted API is served under a regimen file"),
            Err(why) => return fail(EXIT_INPUT, &why),
        };
        match diet::drive::hosted::transport(
            transport,
            (identity, &regime.substrates[0]),
            (key, ttl),
            &shape,
        ) {
            Ok((hosted, unchecked)) => {
                let policy = diet::client::stream::RetryPolicy {
                    retries: limits.api_retries,
                    max_wait_seconds: limits.api_retry_after_max_seconds,
                };
                // Every lane's requests, and every retry, are one count.
                transport = hosted
                    .with_budget(std::sync::Arc::new(
                        diet::client::stream::RequestBudget::new(limits.max_api_requests),
                    ))
                    .with_retries(policy);
                max_api_requests = Some(limits.max_api_requests);
                retries = Some(policy);
                api_unchecked = Some(
                    (!unchecked.is_empty())
                        .then(|| unchecked.iter().map(|key| (*key).to_owned()).collect()),
                );
            }
            Err(why) => return fail(EXIT_INPUT, &why),
        }
    }
    // The engine check, before anything binds: the server must run the
    // engine the registry pins for the regimen's substrate (#157).
    let substrate = regime
        .as_ref()
        .map(|regime| regime.substrates[0].id.as_str());
    if let Err(why) = tls_only_for_an_api(&trunk_endpoint, substrate) {
        return fail(EXIT_INPUT, &why);
    }
    let engine = match substrate
        .map(|id| diet::drive::engine::check_served(&transport, id))
        .transpose()
    {
        Ok(build) => build,
        Err(why) => return fail(EXIT_INPUT, &why),
    };
    // The dialect the substrate's server speaks, as the registry names it
    // (#496); llama.cpp's without a regimen, or where the entry names none.
    let dialect = match substrate.map(served_dialect).transpose() {
        Ok(dialect) => dialect.unwrap_or_else(Dialect::llama_cpp),
        Err(why) => return fail(EXIT_INPUT, &why),
    };
    transport = transport.speaking(&dialect);
    // What the announcement prints and the log's `session.start` claims,
    // built once from the same values (#292): the substrate, the registry's
    // digest, and the engine the check passed.
    // The rest of what the start confirms (#509): the right model, the
    // settings, warmed -- each declared field corroborated or declared, a
    // contradiction refused before anything binds.
    let confirmed = match substrate
        .zip(engine.as_ref())
        .map(|(id, passed)| confirmations(&transport, id, passed, &shape))
        .transpose()
    {
        Ok(confirmed) => confirmed,
        Err(why) => return fail(EXIT_INPUT, &why),
    };
    // Each request's output cap is clamped to the room its prompt leaves in
    // this window (#588); the record's lever says whether it was. A window
    // the regimen declares is in force below the served one (#1008), and
    // everything the window sizes -- the automatic meditation's line, the
    // native reserve, a fork's room, the output fit -- is sized from it.
    let declared = read_at_start
        .as_ref()
        .and_then(|read| Some((read.context_window?, &read.regimen)));
    let declared_window = declared
        .map(|(window, _)| window)
        .or_else(|| context_window.map(|tokens| (tokens, "flag")));
    let served = confirmed.as_ref().and_then(|confirmed| confirmed.window);
    let (window, in_force_word) = if unregistered && declared_window.is_none() {
        // The operator's own server, and no word of theirs for the window.
        let offers = served.map(|(tokens, _)| tokens);
        let window = own_server::undeclared_after(earlier_window.last, offers);
        (Some(window), own_server::undeclared_lever(window, offers))
    } else {
        diet::drive::served::in_force(declared_window, served)
    };
    // The derived meditations read their window when the regimen was read;
    // a declared one is read again against the window in force.
    if let (Some((_, text)), Some(interview)) = (declared, interview.as_mut()) {
        let read = regimen::parse(text).map_err(|why| format!("{why:?}"));
        match read.and_then(|read| {
            diet::meditation::policy::Served::from_regimen(&read, window.map(|(tokens, _)| tokens))
                .map_err(|why| why.to_string())
        }) {
            Ok(meditations) => interview.meditations = meditations,
            Err(why) => return fail(EXIT_INPUT, &why),
        }
    }
    shape.limits.context_window = window.map(|(tokens, _)| tokens);
    if let Some(levers) = read_at_start.as_mut().map(|read| &mut read.levers) {
        levers
            .entry("step_and_output_limits".to_owned())
            .and_modify(|word| match window {
                Some((tokens, from)) => {
                    let _ = write!(word, ":clamped:{tokens}:{from}");
                }
                None => word.push_str(":unclamped"),
            });
        if let Some(word) = in_force_word {
            levers.insert(diet::drive::served::CONTEXT_WINDOW.to_owned(), word);
        }
        if let Some(((level, by), word)) = effort.as_ref().zip(levers.get_mut("reasoning_state")) {
            let state = word.split(":effort:").next().unwrap_or_default();
            *word = format!("{state}:effort:{level}:{by}");
        }
        // How many of the operator's paths its commands are denied (#1014),
        // never the paths: `unset`, `waived`, or the count.
        if runs_commands {
            levers.insert(
                SANDBOX_SECRETS_LEVER.to_owned(),
                match &operator_secrets {
                    diet::drive::probe::Deny::Unset => "unset".to_owned(),
                    diet::drive::probe::Deny::Waived => "waived".to_owned(),
                    diet::drive::probe::Deny::Paths(paths) => paths.len().to_string(),
                },
            );
        }
    }
    let registry_sha256 = diet::drive::registry::registry_sha256();
    let claim = substrate.zip(engine.as_ref()).map(|(id, passed)| {
        let fields = confirmed
            .as_ref()
            .map(|confirmed| confirmed.fields.clone())
            .unwrap_or_default();
        passed.claim_with(id, &registry_sha256, fields)
    });
    let log_path = log_file;
    let (log_file, record) = match outputs(log_path.as_deref(), record_file.as_deref()) {
        Ok(opened) => opened,
        Err(why) => return fail(EXIT_OUTPUT, &why),
    };
    let listener = match listener(listen, port) {
        Ok(listener) => listener,
        Err(refused) => return refused,
    };
    // A rehearsal's declarations are a rung's, its claim the canned hosted
    // substrate's (#926): on any other, a rung's declarations would ride a
    // claim they are not checked against.
    if rehearse_as.is_some() && substrate != Some(diet::drive::scenario::REHEARSED_ON) {
        return fail(
            EXIT_USAGE,
            &format!(
                "--rehearse-as is a rehearsal's: its regimen's substrate is `{}`, not `{}`",
                substrate.unwrap_or("none"),
                diet::drive::scenario::REHEARSED_ON
            ),
        );
    }
    // A substrate whose served configuration takes no images (#815): an
    // ask carrying one is refused rather than dropped by the engine. Nobody
    // declared whether the operator's own server does, so it is asked: one
    // that refuses an image is sent words in its place.
    let blind = substrate
        .filter(|_| !unregistered)
        .filter(|id| {
            diet::drive::registry::identity(registry(), id)
                .is_ok_and(|identity| !diet::drive::served::takes_images(&identity))
        })
        .map(str::to_owned);
    // The models of a server that nobody registered are asked for with what
    // the session's own requests carry (#1182).
    let own = unregistered
        .then(|| own_server::Own::new(transport.clone(), declared_window, earlier_window.last));
    let project = tools.as_ref().map(|tools| tools.worktree.as_path());
    let servers = match started_mcp_servers(&mcp_servers, project, None) {
        Ok(servers) => servers,
        Err(why) => return fail(EXIT_HALT, &why),
    };
    let their_tools = servers.logged();
    let session = served_session(
        transport,
        (shape, dialect, blind),
        (
            tools,
            run,
            rehearse_as,
            head_nonce,
            (carry, going_on.zip(resume.clone())),
            phase_tool_description,
            answer_tools,
            servers,
        ),
        (
            claim,
            interview,
            (
                unsent_budget.map(|budget_tokens| diet::formats::log::Unsent { budget_tokens }),
                effort_default.clone(),
                instruction_files,
                // #573: the start row's levers, from the same reading.
                read_at_start.as_ref().map(|read| read.levers.clone()),
                // #757: the build serving it, as the build script read it.
                diet::build::build(),
                (api_unchecked.is_some() || unregistered || retries.is_some()).then(|| {
                    diet::drive::session::HostedStart {
                        unchecked: api_unchecked.flatten(),
                        max_api_requests,
                        retries,
                        estimate_pad: window
                            .filter(|_| unregistered)
                            .map(|(tokens, _)| own_server::estimate_pad(tokens)),
                        window_by: window.map(|(_, by)| by),
                        pins_nothing: regime.as_ref().is_some_and(|regime| {
                            diet::drive::regimen::pins_nothing(&regime.substrates[0].sampler_card)
                        }),
                    }
                }),
            ),
        ),
    );
    let session = match session {
        Ok(session) => session,
        Err(why) => return fail(EXIT_INPUT, &why),
    };
    // The session's stop (#1151), before any request.
    if let Some(calls) = stop_after {
        session.stop_after(calls);
    }
    // What a `serve` that was killed could not remove.
    std::thread::spawn(|| diet::isolation::remove_left_behind(&std::env::temp_dir()));
    // Every session keeps its refills' carries beside its log (#948), and the
    // files that a turn is about to change (#1180).
    if let Some(dir) = &attaching.recording {
        session.keep_recording_in(dir.clone());
        session.keep_copies();
        if let Some(bytes) = &variant_bytes {
            let _ = diet::drive::attach::kept_whole(dir, bytes, "application/json");
        }
    }
    let opened = session.opened();
    let watching = std::sync::Arc::clone(&session);
    // Where the projection reads an attached file back from (#372): the
    // directory its copy was kept in.
    let recording = attaching.recording.clone();
    let page = ui.is_some();
    let config = Config {
        attaching,
        allowed_origins,
        credential,
        ui,
        own_server: own,
        slash: diet::drive::slash::persons(),
        uploads,
        ..Config::default()
    };
    let running = match started(
        session,
        listener,
        config,
        log_path.as_deref().zip(log_file),
        record.zip(regime.clone()),
    ) {
        Ok(started) => Running {
            recording,
            read_at_start,
            ..started
        },
        Err(code) => return code,
    };
    // The turn a carried refill cut (#1151), resumed once its log is being
    // written and before the first line announces the session, so a driver
    // that waits for it to settle never sees it idle first.
    let _ = watching.resume();
    let announced = announcement(
        (&running.server.addr().to_string(), page),
        opened,
        substrate.map(|id| (id, registry_sha256.as_str())),
        engine
            .as_ref()
            .zip(confirmed.as_ref().map(|confirmed| confirmed.warmed)),
        log_path.as_deref().zip(running.log_held),
        record_file.as_deref().zip(running.record_held),
        (unsent_budget, window.filter(|_| unregistered), &their_tools),
    );
    let told = std::io::Write::write_all(
        &mut std::io::stdout().lock(),
        format!("{announced}\n").as_bytes(),
    );
    // Nobody can reach the session once the one who started it is gone (#1252). They
    // may have gone before it was there.
    if told.is_err() {
        watching.end_anyway();
    } else if let Some(held) = held {
        let session = std::sync::Arc::clone(&watching);
        once_ended(held, move || session.end_anyway());
    }
    ended(&watching, running)
}

/// Serve until the session ends, then let the writers finish, close the
/// listener, give open streams a moment to deliver `ended`, and exit 0 --
/// so `ended` is the log's last line and a recipe need not interrupt (#291).
fn ended(session: &Session<HttpStream>, running: Running) -> ExitCode {
    let mut next = 0;
    while session.settlement() != diet::drive::session::Settlement::Ended {
        next += session
            .wait_from(next, std::time::Duration::from_secs(60))
            .len() as u64;
    }
    // The log was written as each line was appended; the record is written
    // here, once, after `ended` and before the server stops -- in order, on
    // this thread, so nothing races the exit (#315's second review).
    let mut record_refused = false;
    if let Some((regime, (path, file))) = running.record {
        match written_record(
            session,
            (&regime, running.read_at_start.as_ref()),
            (&path, file),
            running.recording.as_deref(),
        ) {
            Ok((report, refused)) => {
                let _ = std::io::Write::write_all(
                    &mut std::io::stdout().lock(),
                    format!("{report}\n").as_bytes(),
                );
                // Refused, the rows were kept and the line says where; the
                // exit still says the record was not written (#645).
                record_refused = refused;
            }
            Err(why) => {
                return fail(
                    EXIT_OUTPUT,
                    &format!("the record could not be written: {why}"),
                );
            }
        }
    }
    // The receipt (#298 point 9), beside the record, or the log: what the
    // session's commands ran under and what was approved.
    if let Some(receipt) = session.receipt()
        && let Some(path) = &running.receipt
    {
        match written_receipt(&receipt, path) {
            Ok(report) => {
                let _ = std::io::Write::write_all(
                    &mut std::io::stdout().lock(),
                    format!("{report}\n").as_bytes(),
                );
            }
            Err(why) => {
                return fail(
                    EXIT_OUTPUT,
                    &format!("the receipt could not be written: {why}"),
                );
            }
        }
    }
    session.end_commands();
    // Before the listener closes, which says that all of the session is over.
    session.until_mcp_servers_end();
    running.server.finish(std::time::Duration::from_secs(5));
    if record_refused {
        return ExitCode::from(EXIT_OUTPUT);
    }
    ExitCode::SUCCESS
}

/// Write `receipt` to `path`, and the line `serve` reports for it.
fn written_receipt(receipt: &Value, path: &str) -> Result<String, String> {
    let mut text = String::new();
    json::render(receipt, &mut text);
    text.push('\n');
    std::fs::write(path, &text).map_err(|why| format!("{path}: {why}"))?;
    let mut out = String::new();
    json::render(
        &Value::Object(BTreeMap::from([
            ("receipt".to_owned(), Value::String(path.to_owned())),
            (
                "receipt_sha256".to_owned(),
                Value::String(diet::digest::sha256_hex(text.as_bytes())),
            ),
        ])),
        &mut out,
    );
    Ok(out)
}

/// The file at `path`, opened for writing (created if absent) but NOT yet
/// emptied, and whether it holds anything. It is emptied only once the
/// server's address is bound, so a start refused there leaves an operator's
/// file as it was.
fn created(path: &str) -> Result<(std::fs::File, bool), String> {
    let truncated = std::fs::metadata(path).is_ok_and(|held| held.len() > 0);
    std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map(|file| (file, truncated))
        .map_err(|why| format!("{path} cannot be written: {why}"))
}

/// The session's log, written to `file` as each line is appended (`--log`,
/// #157), by the appending thread itself: a line is in the file before its
/// append returns, so a kill tears at most the line being written (#230,
/// ruled: no signal handler). Unbuffered, one write per line. A write that
/// fails stops the process: a log that quietly stopped would be a shorter
/// log claiming to be the session's. The session's commands are ended first,
/// as at its end: nobody would stop them any more, or limit what they print.
fn keep_log(
    session: &Session<HttpStream>,
    render: diet::drive::serve::Render,
    file: std::fs::File,
) {
    let end = session.ending();
    diet::drive::serve::write_through(session, render, file, move |why| {
        end();
        diet::isolation::remove_own();
        let _ = fail(EXIT_OUTPUT, &format!("the log could not be written: {why}"));
        std::process::exit(i32::from(EXIT_OUTPUT));
    });
}

/// Why `--record` without `--regimen` is a usage refusal.
const RECORD_NEEDS_A_REGIMEN: &str =
    "--record needs --regimen: a record's `start` names the regime it ran under";

/// Why `--mcp` in a session that offers no tools is a usage refusal.
const MCP_NEEDS_A_WORKTREE: &str =
    "--mcp adds to a session's own tools, and this session has none: name a --worktree";

/// The files `--log` and `--record` name, opened before anything binds and
/// emptied only later, each with whether it held anything; the record's with
/// its path.
#[allow(clippy::type_complexity)]
fn outputs(
    log: Option<&str>,
    record: Option<&str>,
) -> Result<
    (
        Option<(std::fs::File, bool)>,
        Option<((String, std::fs::File), bool)>,
    ),
    String,
> {
    let log = log.map(created).transpose()?;
    let record = match record {
        Some(path) => {
            let (file, held) = created(path)?;
            Some(((path.to_owned(), file), held))
        }
        None => None,
    };
    Ok((log, record))
}

/// What a served session is told at its start besides its shape: its tools,
/// its run, the rung it rehearses as, its head's nonce, its carry (#948),
/// or the session it goes on with and the path of its log, its phase tool's
/// description, its answer tools (#971) and its MCP servers (#1184).
type ServedStart = (
    Option<Tools>,
    Option<diet::formats::log::Run>,
    Option<String>,
    Option<String>,
    (
        Option<session::Carry>,
        Option<(diet::drive::resume::Resume, String)>,
    ),
    Option<(String, String)>,
    Vec<(diet::drive::answer::AnswerTool, String)>,
    diet::drive::mcp_servers::Servers,
);

/// `serve`'s session, declaring what serves it in the log's `session.start`
/// (#292): its transport speaks llama-server's dialect, and nobody declared
/// how many streams the server serves.
fn served_session(
    transport: HttpStream,
    (mut shape, dialect, blind): (RequestShape, Dialect, Option<String>),
    (
        tools,
        run,
        rehearse_as,
        head_nonce,
        mut begins,
        phase_tool_description,
        answer_tools,
        servers,
    ): ServedStart,
    declared: session::Declared,
) -> Result<std::sync::Arc<Session<HttpStream>>, String> {
    let forks = transport.for_forks();
    // A session that runs commands declares its surface's tools (#557):
    // `bash` alone, or `bash` and the standard set.
    if let Some(tools) = tools.as_ref() {
        shape.tools = tools
            .surface
            .tools_timed(tools.background, tools.timeout_ms);
    }
    // Self-capture's tools after them (#609), from the first request and
    // never changed; with self-capture off the tools are as they were.
    session::declare_self_capture(&mut shape, declared.1.as_ref());
    // A supplied description for the phase tool (v27, #948), only where the
    // regimen's phases declare it.
    if let Some((text, _)) = &phase_tool_description {
        let tool = shape
            .tools
            .iter_mut()
            .find(|tool| tool.name == session::PHASE_TOOL)
            .ok_or("--phase-tool-description: the regimen declares no phases, so no phase tool")?;
        tool.description = Some(text.clone());
    }
    // The answer tools (v30, #971) after every other, in order, never over
    // one -- another answer tool among them.
    for (tool, _) in &answer_tools {
        diet::drive::answer::declare(&mut shape, tool)
            .map_err(|why| format!("--answer-tool: {why}"))?;
    }
    // The tools of the MCP servers (#1184) after all of these, where the
    // window has room for them.
    let room = session::room_for_tools(&shape, declared.1.as_ref());
    let sizes = shape.limits.context_window.zip(room);
    if let Some(why) = sizes.and_then(|(window, room)| servers.crowding(window, room)) {
        return Err(why);
    }
    shape.tools.extend(servers.definitions());
    let session = Session::open_declaring(
        transport,
        shape,
        Some(Serving {
            concurrency: Concurrency::Undeclared,
            dialect,
        }),
        tools,
        declared,
    );
    // A hosted fork's own lifetimes (#556), when they differ.
    let session = match forks {
        Some(forks) => session.forking_through(forks),
        None => session,
    };
    let session = match blind {
        Some(substrate) => session.without_vision(&substrate),
        None => session,
    };
    let session = match run {
        Some(run) => session.in_run(run),
        None => session,
    };
    let session = match rehearse_as {
        Some(rung) => session.rehearsing_as(&rung),
        None => session,
    };
    let session = match head_nonce {
        Some(nonce) => session.with_head_nonce(&nonce),
        None => session,
    };
    let session = match &phase_tool_description {
        Some((_, sha256)) => session.with_phase_tool_description(sha256),
        None => session,
    };
    let session = answer_tools
        .into_iter()
        .fold(session, |session, (tool, sha256)| {
            session.with_answer_tool(tool, &sha256)
        });
    let before = begins.1.as_mut().map(|(other, _)| {
        other.sized_beside(servers.tokens());
        other.mcp_servers.clone()
    });
    let session = match begins {
        (Some(carry), _) => session
            .with_carry(carry)
            .map_err(|why| format!("--carry: {why}"))?,
        (None, Some((other, log))) => session
            .going_on_from(other)
            .map_err(|why| format!("This session cannot go on from where {log} stops: {why}."))?,
        (None, None) => session,
    };
    let session = session.with_mcp_servers(servers, before.as_deref());
    Ok(std::sync::Arc::new(session))
}

/// Whether a session can go on with the one whose log is `resume` beside the
/// other flags of its start: not with a `--carry`, which starts from another
/// place, and not where it would write over that log, which is only read.
///
/// # Errors
///
/// The exit code, and why not.
fn resumes_alone(
    resume: &str,
    carries: bool,
    written: [(&str, Option<&str>); 2],
) -> Result<(), (u8, String)> {
    if carries {
        return Err((
            EXIT_USAGE,
            "--resume goes on from where a log stops and --carry from a rebuild in it: give one"
                .to_owned(),
        ));
    }
    let same = |path: &str| {
        let resolved = |path: &str| std::fs::canonicalize(path).ok();
        resolved(path).is_some_and(|path| Some(path) == resolved(resume))
    };
    for (flag, path) in written {
        if path.is_some_and(same) {
            return Err((
                EXIT_INPUT,
                format!(
                    "{flag} names {resume}, the log that --resume reads, and a start empties the \
                     file it writes: name another file"
                ),
            ));
        }
    }
    Ok(())
}

/// An `https` endpoint is a hosted API's (#555): served for a substrate the
/// registry declares `server_kind = "api"`, and refused for any other, or
/// for none. A server we run is reached in the clear on a network we own;
/// one we reach over TLS is one we do not, and its entry has to say so. The
/// operator's own server is reached either way, since its entry says that
/// nothing about it is known.
///
/// # Errors
///
/// An `https` endpoint with no substrate, or one whose entry is not `api`.
fn tls_only_for_an_api(endpoint: &Endpoint, substrate: Option<&str>) -> Result<(), String> {
    if !endpoint.tls {
        return Ok(());
    }
    let api = substrate
        .map(|id| {
            let identity = diet::drive::registry::identity(registry(), id)?;
            diet::drive::served::ServerKind::of(id, &identity)
                .map(|kind| kind != diet::drive::served::ServerKind::Local)
        })
        .transpose()?;
    match (substrate, api) {
        (Some(_), Some(true)) => Ok(()),
        (Some(id), _) => Err(format!(
            "an https endpoint is a hosted API's, and `{id}`'s entry is not \
             `server_kind = \"api\"`: a server we run is reached at its http address"
        )),
        (None, _) => Err(
            "an https endpoint is a hosted API's, and without a regimen there is no \
             registry entry to say this one is"
                .to_owned(),
        ),
    }
}

/// The dialect the registry names for substrate `id` (#496): llama.cpp's
/// where its entry names none.
///
/// # Errors
///
/// When the entry cannot be read, or names a dialect this client does not
/// speak.
fn served_dialect(id: &str) -> Result<Dialect, String> {
    let identity = diet::drive::registry::identity(registry(), id)?;
    match identity.dialect.as_deref() {
        None => Ok(Dialect::llama_cpp()),
        Some(name) => Dialect::named(name).ok_or_else(|| {
            format!(
                "the registry names `{name}` as `{id}`'s dialect, which this client does not \
                 speak: `llama.cpp`, `tabbyapi`, `vllm`, `sglang`, `openai-compatible` or \
                 `anthropic-messages`"
            )
        }),
    }
}

/// Whether the capture route a regimen declares can work (#610, #730): a
/// tools route needs forks, self-capture and a tools ask set; a tools ask
/// set needs the tools route.
fn capture_route(
    path: &str,
    (no_forks, self_capture): (bool, bool),
    asks: &diet::dogma::asks::AskSet,
    capture: diet::dogma::asks::Modality,
) -> Result<(), String> {
    if capture == diet::dogma::asks::Modality::Tools {
        let refused = if no_forks {
            Some("no `interview_warrant`, so no fork ever answers".to_owned())
        } else if !self_capture {
            Some("self-capture off, so no fork is offered the capture tools".to_owned())
        } else if asks.modality != capture {
            Some(format!(
                "the ask set `{}`, whose asks have a fork answer in fields",
                asks.name
            ))
        } else {
            None
        };
        if let Some(why) = refused {
            return Err(format!(
                "{path} declares `{}` = \"tools\" with {why}",
                session::CAPTURE_MODALITY
            ));
        }
    } else if asks.modality == diet::dogma::asks::Modality::Tools {
        // The dual (#730): a set whose asks have a fork call the record
        // tools, on the fields route, where every such call is discarded.
        return Err(format!(
            "{path} declares the ask set `{}`, whose asks have a fork answer through the \
             record tools, without `{}` = \"tools\": on the fields route every fork's \
             call would be discarded",
            asks.name,
            session::CAPTURE_MODALITY
        ));
    }
    Ok(())
}

/// What `serve`'s capture gap forks under (#374): the rules the regimen at
/// `regimen` lists under `interview_warrant`, a working object under
/// `regime`, and the cadence and budget its derived meditations fire on, the
/// budget taken of the substrate's registered `serving_context`. `None` when
/// it lists no rule and nothing else of it keeps working memory -- a
/// meditation's interview among what does -- or there is no regimen: then no
/// fork and no derived meditation ever fires, and a regimen that declares a
/// meditation trigger anyway is refused.
#[allow(clippy::too_many_lines)]
fn serving_interview(
    regimen: Option<&str>,
    regime: Option<&Regime>,
) -> Result<Option<Interview>, String> {
    let (Some(path), Some(regime)) = (regimen, regime) else {
        return Ok(None);
    };
    let text =
        own_server::read_regimen(path).map_err(|why| format!("{path} cannot be read: {why}"))?;
    let read = regimen::parse(&text).map_err(|why| format!("{path} is not a regimen: {why:?}"))?;
    let rules = session::interview_warrant(&read).map_err(|why| format!("{path}: {why}"))?;
    // #784: the mechanical lane fills working memory too, forks or none.
    let mechanical = session::mechanical_capture(&read);
    let window = diet::drive::registry::serving_context(registry(), &regime.substrates[0].id);
    let meditations = diet::meditation::policy::Served::from_regimen(&read, window)
        .map_err(|why| format!("{path}: {why}"))?;
    let delivery = session::fork_delivery(&read).map_err(|why| format!("{path}: {why}"))?;
    // #782: when a step's forks run, and how many at once beside the trunk.
    let (timing, fork_slots) =
        session::timing_and_slots(&read, (registry(), &regime.substrates[0].id))
            .map_err(|why| format!("{path}: {why}"))?;
    // #797: whether the trunk's server shares a cut fork's prefix pages.
    let prefix_pages = session::PrefixPages::of(
        diet::drive::registry::served_prefix_shared(registry(), &regime.substrates[0].id)
            .map_err(|why| format!("{path}: {why}"))?,
    );
    // The chunk the trunk's server allocates its pool in, when its entry
    // declares one: each job is counted in whole chunks and two more.
    let pool_chunk = diet::drive::registry::identity(registry(), &regime.substrates[0].id)
        .ok()
        .and_then(|identity| identity.served.get("chunk_size")?.parse::<u64>().ok())
        .filter(|chunk| *chunk > 0);
    // The requests it batches at once, which an audit's chunks overlap no
    // further than.
    let served_batch = served_batch(&regime.substrates[0].id);
    // #783: the warrants that look at what a step produced.
    let step = session::step_warrants(&rules);
    // #1021: the warrants evaluated and never fired, and theirs among the
    // step's.
    let shadow = session::interview_shadow(&read).map_err(|why| format!("{path}: {why}"))?;
    let shadow_step = session::step_warrants(&shadow);
    // #1031: whether each is offered to the operator as a suggestion.
    let shadow_offer =
        session::interview_shadow_offer(&read).map_err(|why| format!("{path}: {why}"))?;
    // #788: whether the operator may move the phase alone.
    let operator_unilateral =
        session::operator_unilateral(&read).map_err(|why| format!("{path}: {why}"))?;
    // The phase graph, by the scripted drive's own reader (#563).
    let phases =
        diet::meditation::policy::phase_graph(&read).map_err(|why| format!("{path}: {why}"))?;
    // A native summary (#936) is written from the trunk, not working memory:
    // its meditations need nothing to fill it.
    let native = meditations.carry == diet::formats::log::MeditationCarry::NativeSummary;
    // A meditation's interview fills working memory itself, at each
    // meditation: its meditations need nothing else to.
    let interviewed = meditations.interview;
    if rules.is_empty() && !mechanical && !native && !interviewed && !phases.is_empty() {
        return Err(format!(
            "{path} declares phases and no `interview_warrant`: nothing fills working \
             memory, so no meditation could ever move between them"
        ));
    }
    if rules.is_empty()
        && !mechanical
        && !native
        && !interviewed
        && meditations.declares_a_trigger()
    {
        return Err(format!(
            "{path} declares a meditation trigger and no `interview_warrant`: nothing fills \
             working memory, so no meditation could ever fire"
        ));
    }
    // Self-capture (#609) keeps working memory too, forks or none.
    let self_capture = session::self_capture(&read);
    // #610: a fork answers through the capture tools only where it is asked
    // to, in a set written for them, and where self-capture declares them.
    let capture = session::capture_modality(&read).map_err(|why| format!("{path}: {why}"))?;
    let asks = session::fork_asks(&read);
    // #150's gate: a tools-route audit marks nothing (its pinned words
    // carry no markers), so under `refuse` every meditation with a change would
    // hold.
    if meditations.reconcile_gate == diet::meditation::policy::ReconcileGate::Refuse
        && capture == diet::dogma::asks::Modality::Tools
    {
        return Err(format!(
            "{path} declares `{} = \"refuse\"` with `{}` = \"tools\": the tools-route \
             audit addresses no operator change, so every meditation with one would hold",
            diet::meditation::policy::RECONCILE_GATE,
            session::CAPTURE_MODALITY
        ));
    }
    capture_route(
        path,
        (rules.is_empty(), self_capture.is_some()),
        asks,
        capture,
    )?;
    // The refutation interview (#878): off unless declared, refused at start
    // when malformed.
    let refutation =
        session::refutation_interview(&read).map_err(|why| format!("{path}: {why}"))?;
    let object = diet::object::WorkingObject::open(regime.clone());
    Ok((!rules.is_empty()
        // #1021: a shadow is scored against the operator's forks and keeps,
        // which need a working object.
        || !shadow.is_empty()
        || self_capture.is_some()
        || mechanical
        || refutation.is_some()
        || native
        || interviewed
        // #932: a session that never meditates keeps its policy, so a
        // declared meditation is skipped rather than refused.
        || meditations.meditating == diet::meditation::policy::Meditating::Never)
        .then(|| Interview {
            rules,
            object,
            meditations,
            delivery,
            phases,
            // #566: how archived items are recalled; off unless declared.
            recall: diet::drive::archive::Recall::of(&read),
            // Undeclared is the whole trunk.
            view: read
                .get(session::FORK_VIEW)
                .is_some()
                .then(|| session::fork_view(&read)),
            self_capture,
            // #609: c1 unless the regimen names another set.
            capture_contract: session::self_capture_contract(&read),
            asks,
            capture,
            // #564: when a fork fires, and on what; one per gap unless declared.
            cadence: session::interview_cadence(&read),
            // #611: off unless declared.
            skip_self_recorded: session::interview_skip_self_recorded(&read),
            mechanical_capture: mechanical,
            // #406: a fork's tail is 8,192, or the output cap if less (#826).
            fork_tail: None,
            timing,
            fork_slots,
            // #822: the forks cut during the turn that may wait for a slot.
            fork_backlog: session::FORK_BACKLOG_DEFAULT,
            prefix_pages,
            pool_chunk,
            served_batch,
            step,
            shadow,
            shadow_step,
            shadow_offer,
            operator_unilateral,
            refutation,
        }))
}

/// What a run adds to its regimen's confinement: `--sandbox-unix-socket`,
/// `--sandbox-secret` and the operator's deny list (#942, #1014).
type RunConfinement<'a> = (&'a [String], &'a [String], &'a diet::drive::probe::Deny);

/// The start line's lever counting the operator's denied paths (#1014).
const SANDBOX_SECRETS_LEVER: &str = "sandbox_secrets";

/// The operator's deny list as the environment gives it (#1014): `Err`
/// naming why when it is not UTF-8 or does not parse (`probe::deny_of`).
fn operator_deny(
    value: Result<String, std::env::VarError>,
) -> Result<diet::drive::probe::Deny, String> {
    let secrets = diet::drive::probe::SECRETS;
    let value = match value {
        Ok(value) => Some(value),
        Err(std::env::VarError::NotPresent) => None,
        Err(std::env::VarError::NotUnicode(_)) => {
            return Err(format!("{secrets} cannot be read: it is not UTF-8"));
        }
    };
    diet::drive::probe::deny_of(value.as_deref())
        .map_err(|why| format!("{why}; serve does not start with the deny list half applied"))
}

/// A flag that names a file of secrets, and the file, when it is given.
type SecretFile<'a> = (&'a str, Option<&'a str>);

/// What `serve` runs the model's calls under, when the regimen at
/// `regimen` runs commands: it, or the `approval` of `--approval`, says whether
/// the operator is asked first, or there is a `worktree` for them to run in
/// ([`asking`]). Everything is checked and opened before any request is made:
/// `isolation = "vm"` is refused; a session that runs commands needs
/// `--worktree`, and unconfined it needs `[limits] max_steps`; the drive's key
/// file joins the policy's secrets (`declared::add_credential`, #299); and the
/// confinement is opened. The operator answers prompts.
#[allow(clippy::too_many_lines)]
fn serving_tools(
    regimen: Option<&str>,
    (worktree, approval): (Option<&str>, Option<&str>),
    (sockets, secrets, operator): RunConfinement<'_>,
    (secret_files, auth_file, auth_stdin): ([SecretFile<'_>; 3], Option<&str>, bool),
) -> Result<Option<Tools>, (u8, String)> {
    // What is for the model's commands (#942): none run, none is used.
    let no_commands = |path: &str| {
        if sockets.is_empty() && secrets.is_empty() && approval.is_none() {
            return Ok(None);
        }
        Err((
            EXIT_USAGE,
            format!(
                "--approval, --sandbox-unix-socket and --sandbox-secret are for the model's \
                 commands, and {path} runs none"
            ),
        ))
    };
    let Some(path) = regimen else {
        return no_commands("no --regimen");
    };
    let text = own_server::read_regimen(path)
        .map_err(|why| (EXIT_INPUT, format!("{path} cannot be read: {why}")))?;
    let read = asking(&text, (approval, worktree.is_some()))
        .map_err(|why| (EXIT_INPUT, format!("{path} is not a regimen: {why:?}")))?;
    let mut policy = IsolationPolicy::from_regimen(&read)
        .map_err(|why| (EXIT_INPUT, format!("{path}: its isolation policy: {why}")))?;
    if policy.isolation == isolation::Isolation::Vm {
        return Err((
            EXIT_HALT,
            format!(
                "{path} declares `isolation = \"vm\"`, which serve does not run: refusing to \
                 start rather than running under something weaker than the record would say"
            ),
        ));
    }
    let Some(declared) =
        tool_loop::declared(&read).map_err(|why| (EXIT_INPUT, format!("{path}: {why}")))?
    else {
        return no_commands(path);
    };
    let Some(worktree) = worktree.map(std::path::PathBuf::from) else {
        return Err((
            EXIT_USAGE,
            format!(
                "{path} runs commands (`{}` is given), and serve needs --worktree DIR, absolute, \
                 for them to run in",
                tool_loop::APPROVAL
            ),
        ));
    };
    if !worktree.is_dir() {
        return Err((
            EXIT_INPUT,
            format!(
                "--worktree {} is not a directory that exists",
                worktree.display()
            ),
        ));
    }
    if policy.isolation == isolation::Isolation::None && declared.max_steps.is_none() {
        return Err((
            EXIT_INPUT,
            format!(
                "{path} runs commands unconfined (`isolation = \"none\"`) with no `{}` (or \
                 `[{}] {}`): nothing would bound the loop",
                tool_loop::MAX_STEPS,
                tool_loop::LIMITS,
                tool_loop::MAX_STEPS
            ),
        ));
    }
    // A confined command reaches `serve` on loopback whenever its network
    // does, and could answer its own prompts: so the session demands a
    // credential on every route, and the credential is a secret no command
    // reads (#298 review round 1, finding 1).
    // One read from standard input is a credential no file holds, so none
    // joins the secrets (#1047).
    let auth_file = match (auth_file, auth_stdin) {
        (Some(file), _) => Some(file),
        (None, true) => None,
        (None, false) => {
            return Err((
                EXIT_USAGE,
                format!(
                    "{path} runs commands, and serve needs --auth-file FILE or --auth-stdin \
                     for them: a command can reach this server, and without a credential it \
                     could answer its own prompts"
                ),
            ));
        }
    };
    if let Some(auth_file) = auth_file {
        isolation::declared::add_credential(&mut policy, std::path::Path::new(auth_file)).map_err(
            |path| {
                (
                    EXIT_INPUT,
                    format!(
                        "--auth-file {auth_file} lies in `{}`, which the regimen declares \
                         readable or writable: a command could read the credential and answer \
                         its own prompts",
                        path.display()
                    ),
                )
            },
        )?;
    }
    for (flag, file) in secret_files {
        let Some(file) = file else { continue };
        isolation::declared::add_credential(&mut policy, std::path::Path::new(file))
            .map_err(|path| (EXIT_INPUT, declared_open((flag, file), &path)))?;
    }
    // The run's own sockets (#942), beside the regimen's: a per-run fact,
    // as the worktree is, so the regimen's bytes stay the arm's.
    for socket in sockets {
        let socket = isolation::policy::unix_socket(socket.clone())
            .map_err(|why| (EXIT_USAGE, format!("--sandbox-unix-socket: {why}")))?;
        if !policy.unix_sockets.contains(&socket) {
            policy.unix_sockets.push(socket);
        }
    }
    for secret in secrets {
        isolation::policy::add_run_secret(&mut policy, secret.clone())
            .map_err(|why| (EXIT_USAGE, format!("--sandbox-secret: {why}")))?;
    }
    // The operator's deny list (#1014), beside them: a session that runs
    // commands is denied it whether or not a runner passed it on.
    if let diet::drive::probe::Deny::Paths(paths) = operator {
        for path in paths {
            isolation::policy::add_run_secret(&mut policy, path.clone()).map_err(|why| {
                (
                    EXIT_USAGE,
                    format!("{}: {why}", diet::drive::probe::SECRETS),
                )
            })?;
        }
    }
    // Every command would be refused in a worktree that holds a secret
    // (`check_worktree`), so the session does not start in one.
    if policy.isolation == isolation::Isolation::Sandbox
        && let Some(secret) = isolation::declared::secret_under_tree(&policy, &worktree)
    {
        return Err((
            EXIT_INPUT,
            format!(
                "{} holds a secret and lies in the project folder {}. No command runs \
                 in a folder that holds one, so move it out, for example to \
                 ~/.config/discipline, and start again",
                secret.display(),
                worktree.display()
            ),
        ));
    }
    // A TMPDIR of the session's own, writable: the drive's is not.
    if policy.isolation == isolation::Isolation::Sandbox {
        policy.session_tmpdir().map_err(|why| {
            (
                EXIT_HALT,
                format!("the session's own TMPDIR could not be made: {why}"),
            )
        })?;
    }
    let confinement = isolation::open(&policy).map_err(|why| (EXIT_HALT, why.to_string()))?;
    if cfg!(target_os = "macos")
        && let Some(state) = tool_loop::state_home()
    {
        isolation::xcode::answers_for(&policy, &worktree, &state.join("discipline"));
    }
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    // The call hooks the regimen turns on, over this worktree.
    let call_hooks = diet::drive::call_hook::hooks(&read, &worktree)
        .map_err(|why| (EXIT_INPUT, format!("{path}: {why}")))?;
    Ok(Some(Tools {
        confinement,
        // What the writable directories hold as the session opens (#830).
        baseline: tool_loop::reference_baseline(&policy),
        policy,
        cwd: tool_loop::cwd_label(&worktree, home.as_deref()),
        worktree,
        max_steps: declared.max_steps,
        asks: declared.asks.then_some(tool_loop::Decider::Operator),
        text_fallback: declared.text_fallback,
        output_cap: declared.output_cap,
        // Set once the recording's directory is known (`serve`).
        recording: None,
        // The read tool the surface offers, which a capped output's notice
        // names (#554, #557).
        read_tool: declared.surface.read_tool(),
        surface: declared.surface,
        // #614: on unless the regimen turns it off.
        background: declared.background,
        // #613: the regimen's default timeout, 120000 ms unless it says.
        timeout_ms: declared.timeout_ms,
        // Set once the substrate is known to be canned (`--shown-root`).
        shown_roots: diet::drive::shown::ShownRoots::none(),
        call_hooks,
    }))
}

/// What `serve` checks an ask's named PNGs against, and copies them to
/// (#372): the policy, worktree and confinement the model's commands run
/// under, when the regimen runs commands -- the confinement then reads each
/// file, so the kernel judges the open; otherwise the regimen's own policy,
/// read directly (no command runs to swap a path), with the
/// drive's key, header and auth files among its secrets, and no worktree; with no
/// regimen, no read scope, so nothing attaches. The copies go beside
/// `recorded_at`, the log (or, with none, the record).
fn attaching(
    regimen: Option<&str>,
    tools: Option<&Tools>,
    credentials: [Option<&str>; 3],
    recorded_at: Option<&str>,
) -> Result<Attaching, String> {
    let recording = recorded_at.map(|path| {
        std::path::Path::new(path)
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .map_or_else(
                || std::path::PathBuf::from("."),
                std::path::Path::to_path_buf,
            )
    });
    if let Some(tools) = tools {
        return Ok(Attaching {
            policy: Some(tools.policy.clone()),
            worktree: Some(tools.worktree.clone()),
            confinement: Some(tools.confinement.clone()),
            recording,
        });
    }
    let Some(path) = regimen else {
        return Ok(Attaching {
            recording,
            ..Attaching::default()
        });
    };
    let text =
        own_server::read_regimen(path).map_err(|why| format!("{path} cannot be read: {why}"))?;
    let read = regimen::parse(&text).map_err(|why| format!("{path} is not a regimen: {why:?}"))?;
    let mut policy = IsolationPolicy::from_regimen(&read)
        .map_err(|why| format!("{path}: its isolation policy: {why}"))?;
    for file in credentials.into_iter().flatten() {
        let file = std::path::Path::new(file);
        // A regimen that runs no commands may declare the file's directory
        // readable; it is still never attached.
        if isolation::declared::add_credential(&mut policy, file).is_err() {
            policy.secrets.push(
                isolation::policy::canonical_prefix(file)
                    .to_string_lossy()
                    .into_owned(),
            );
        }
    }
    Ok(Attaching {
        policy: Some(policy),
        worktree: None,
        confinement: None,
        recording,
    })
}

/// The writers, then the server. The writers start once the address is
/// bound and before the server does: no command can append a line before
/// the log's sink is in place (#264's review). Any refusal before this --
/// the engine check, the bind -- leaves an existing log, record and sidecar
/// as they were; the bind's refusal, coming after the outputs are opened,
/// creates an absent one empty. A failure from here on
/// names what it had already emptied (#264, ruled (i)): the writers empty
/// the record, then its sidecar, then the log, and the server starts last.
/// One render for the stream and the log, so they are one text.
#[allow(clippy::type_complexity)]
fn started(
    session: std::sync::Arc<Session<HttpStream>>,
    listener: std::net::TcpListener,
    config: Config,
    log: Option<(&str, (std::fs::File, bool))>,
    record: Option<(
        ((String, std::fs::File), bool),
        diet::formats::record::Regime,
    )>,
) -> Result<Running, ExitCode> {
    let render = diet::drive::session::render;
    let receipt = record
        .as_ref()
        .map(|(((path, _), _), _)| path.clone())
        .or_else(|| log.as_ref().map(|(path, _)| (*path).to_owned()))
        .map(|path| format!("{path}.receipt.json"));
    let (log_held, record_kept, mut emptied) =
        started_writers(&session, render, log, record).map_err(|why| fail(EXIT_OUTPUT, &why))?;
    // An earlier session's receipt beside these files would read as this
    // one's, as an earlier record would (#264's review).
    if let Some(path) = receipt
        .as_deref()
        .filter(|path| std::path::Path::new(path).exists())
    {
        std::fs::remove_file(path).map_err(|why| {
            fail(
                EXIT_OUTPUT,
                &emptied.named(format!("{path} cannot be removed: {why}")),
            )
        })?;
        emptied.push(format!("the previous receipt at {path}"));
    }
    let server = Server::start(listener, session, config, render).map_err(|why| {
        fail(
            EXIT_HALT,
            &emptied.named(format!("the server did not start: {why}")),
        )
    })?;
    let (record_held, record) = record_kept.unzip();
    Ok(Running {
        server,
        log_held,
        record_held,
        record,
        receipt,
        recording: None,
        read_at_start: None,
    })
}

/// The log and the record, started once the address is bound and before
/// the server starts. Both are emptied now: the log is written from the
/// session's first line on, and the record waits for the session to end --
/// with an earlier run's record and sidecar gone, so a session that never
/// ends leaves nothing that reads as its own (#264's review). Whether naming
/// each emptied something.
#[allow(clippy::type_complexity)]
fn started_writers(
    session: &std::sync::Arc<Session<HttpStream>>,
    render: diet::drive::serve::Render,
    log: Option<(&str, (std::fs::File, bool))>,
    record: Option<(
        ((String, std::fs::File), bool),
        diet::formats::record::Regime,
    )>,
) -> Result<
    (
        Option<bool>,
        Option<(
            bool,
            (diet::formats::record::Regime, (String, std::fs::File)),
        )>,
        diet::drive::serve::Emptied,
    ),
    String,
> {
    let mut emptied = diet::drive::serve::Emptied::default();
    let record_kept = record
        .map(|(((path, file), held), regime)| {
            let sidecar = format!("{path}.unspellable.json");
            let stale = std::path::Path::new(&sidecar).exists();
            file.set_len(0)
                .map_err(|why| format!("the record cannot be emptied: {why}"))?;
            if held {
                emptied.push(format!("the previous record at {path}"));
            }
            if stale {
                std::fs::remove_file(&sidecar)
                    .map_err(|why| emptied.named(format!("{sidecar} cannot be removed: {why}")))?;
                emptied.push(format!("the previous sidecar at {sidecar}"));
            }
            let product = format!("{path}.product.txt");
            let stale_product = std::path::Path::new(&product).exists();
            if stale_product {
                std::fs::remove_file(&product)
                    .map_err(|why| emptied.named(format!("{product} cannot be removed: {why}")))?;
                emptied.push(format!("the previous product at {product}"));
            }
            // An earlier session's refused projection (#658), as its sidecar
            // and product are (#731): never beside this session's record.
            let refused = format!("{path}.refused.jsonl");
            let stale_refused = std::path::Path::new(&refused).exists();
            if stale_refused {
                std::fs::remove_file(&refused)
                    .map_err(|why| emptied.named(format!("{refused} cannot be removed: {why}")))?;
                emptied.push(format!("the previous refused projection at {refused}"));
            }
            Ok::<_, String>((
                held || stale || stale_product || stale_refused,
                (regime, (path, file)),
            ))
        })
        .transpose()?;
    let log_held = log
        .map(|(path, (file, truncated))| {
            file.set_len(0)
                .map_err(|why| emptied.named(format!("the log cannot be emptied: {why}")))?;
            if truncated {
                emptied.push(format!("the previous log at {path}"));
            }
            keep_log(session, render, file);
            Ok::<_, String>(truncated)
        })
        .transpose()?;
    Ok((log_held, record_kept, emptied))
}

/// The server, running, and what the caller announces and waits on.
struct Running {
    server: Server,
    /// Whether naming the log emptied a file that held something.
    log_held: Option<bool>,
    /// Whether naming the record emptied anything.
    record_held: Option<bool>,
    /// The record's regime and file, emptied, written once the session has
    /// ended.
    record: Option<(diet::formats::record::Regime, (String, std::fs::File))>,
    /// Where the receipt goes: beside the record, else beside the log.
    receipt: Option<String>,
    /// The recording's directory, which an attached file's copy was kept in
    /// and the projection reads it back from (#372).
    recording: Option<std::path::PathBuf>,
    /// What the record's `start` says of the regimen serve read at start.
    read_at_start: Option<ReadAtStart>,
}

/// What the record's `start` says of the regimen, read once at start: the
/// sha256 of its bytes, and each lever's state it puts the session at.
struct ReadAtStart {
    regimen_sha256: String,
    levers: BTreeMap<String, String>,
    /// The output cap the session runs at, and where it came from.
    output_cap: (u32, &'static str),
    /// How long a streamed call may go silent (#569); `None` for unbounded.
    stream_idle: Option<std::time::Duration>,
    /// The context window declared (#1008), whether by the `flag`, by the
    /// `regimen`, or for the session that this one goes on with (`resumed`).
    context_window: Option<(u64, &'static str)>,
    /// The regimen's text, from which the derived meditations are read again
    /// against the window in force.
    regimen: String,
}

/// Project the ended session, check the record reads back, and write it and
/// its sidecar: the line `serve` reports once the session has ended.
fn written_record(
    session: &Session<HttpStream>,
    (regime, read_at_start): (&diet::formats::record::Regime, Option<&ReadAtStart>),
    (path, mut file): (&str, std::fs::File),
    recording: Option<&std::path::Path>,
) -> Result<(String, bool), String> {
    use diet::drive::projection;
    use diet::formats::record;
    let engine = diet::drive::registry::identity(registry(), &regime.substrates[0].id)
        .ok()
        .and_then(|identity| projection::cited(&identity));
    let lines: Vec<_> = session
        .events_from(0)
        .iter()
        .map(diet::drive::session::line_of)
        .collect();
    // Its operator may have named an effort, and changed the model since the
    // start (#1182).
    let regime = &own_server::as_asked(regime.clone(), registry(), &lines);
    let mut projected = projection::project_in(&lines, regime, engine, recording)?;
    // The levers come from the log's `session.start` (#573), so the record
    // and the log say the same.
    if let (Some(record::Event::Start { regimen_sha256, .. }), Some(read)) =
        (projected.events.first_mut(), read_at_start)
    {
        *regimen_sha256 = Some(read.regimen_sha256.clone());
    }
    // The summary: the turns and prefill the rows carry, and the product --
    // the working memory at the session's end, kept beside the record as
    // FILE.product.txt so `sha256sum` recomputes the digest the row claims.
    let product = session.product();
    // A total only when every turn's count was spelled (#645).
    let (turns, prefill) = projected
        .events
        .iter()
        .fold((0u32, Some(0u64)), |(n, total), event| match event {
            record::Event::Turn { prefill_tokens, .. } => (
                n + 1,
                total
                    .zip(*prefill_tokens)
                    .map(|(total, count)| total + count.get()),
            ),
            _ => (n, total),
        });
    projected.events.push(record::Event::Summary {
        summary: record::Summary::Drive {
            turns,
            prefill_tokens_total: prefill
                .map(record::Count::new)
                .transpose()
                .map_err(|why| format!("prefill_tokens_total: {why:?}"))?,
        },
        product_sha256: diet::digest::sha256_hex(product.as_bytes()),
    });
    let product_path = format!("{path}.product.txt");
    std::fs::write(&product_path, &product).map_err(|why| format!("{product_path}: {why}"))?;
    // Read back through the repairs the table allows; refused, the rows are
    // kept beside the record and the line says so (#645).
    let (kept, sidecar_path, sidecar) = projection::kept(&mut projected, path, &mut file)?;
    let refused = matches!(kept, projection::Kept::Refused { .. });
    let mut report = kept_report(path, kept, (sidecar_path, &sidecar), &projected);
    report.extend([
        ("product".to_owned(), Value::String(product_path)),
        (
            "product_sha256".to_owned(),
            Value::String(diet::digest::sha256_hex(product.as_bytes())),
        ),
    ]);
    let mut out = String::new();
    json::render(&Value::Object(report), &mut out);
    Ok((out, refused))
}

/// What `serve` reports of a record once [`projection::kept`] has kept it:
/// where it went and its digest -- or, refused, where its rows went and why
/// -- and its sidecar, with the sidecar's own fields.
fn kept_report(
    path: &str,
    kept: diet::drive::projection::Kept,
    (sidecar_path, sidecar): (String, &str),
    projected: &diet::drive::projection::Projection,
) -> BTreeMap<String, Value> {
    use diet::drive::projection;
    let mut report = match kept {
        projection::Kept::Record(text) => BTreeMap::from([
            ("record".to_owned(), Value::String(path.to_owned())),
            (
                "record_sha256".to_owned(),
                Value::String(diet::digest::sha256_hex(text.as_bytes())),
            ),
        ]),
        projection::Kept::Refused {
            path: kept_at,
            rows,
            refusal,
        } => BTreeMap::from([
            ("record".to_owned(), Value::String(path.to_owned())),
            ("record_refused".to_owned(), Value::String(refusal)),
            ("refused".to_owned(), Value::String(kept_at)),
            (
                "refused_sha256".to_owned(),
                Value::String(diet::digest::sha256_hex(rows.as_bytes())),
            ),
        ]),
    };
    report.extend([
        ("sidecar".to_owned(), Value::String(sidecar_path)),
        (
            "sidecar_sha256".to_owned(),
            Value::String(diet::digest::sha256_hex(sidecar.as_bytes())),
        ),
    ]);
    if let Value::Object(fields) = projection::sidecar_value(projected) {
        report.extend(fields);
    }
    report
}

/// A serve call's total: none, by the vote (#569). A day, not unbounded, only
/// because a deadline is an instant and an instant has to be finite; `idle`
/// is what ends a call that has stopped.
const NO_TOTAL: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);

/// The session's trunk: the system message and the sampler pins, and
/// nothing else fixed yet. Every request -- each turn's, each tool step's,
/// the interview fork's -- is this template's clone, so each carries `sampler`.
///
/// Each call is bounded by `idle`, the longest silence it sits through, and
/// not by its total (#569): Pi and `OpenCode` 2 bound a stream so, and a
/// fixed 180 s total cut a turn whose reasoning was still arriving (meditation
/// smoke run 3). [`NO_TOTAL`] stands in for the total the vote has none of.
fn trunk(
    model: String,
    system: String,
    max_output_tokens: u32,
    sampler: SamplerCard,
    idle: Option<std::time::Duration>,
) -> RequestShape {
    RequestShape {
        model,
        cache_prefix: None,
        messages: vec![Message::new(Role::System, system)],
        sampler,
        limits: Limits {
            attempt: std::time::Duration::from_secs(60),
            call: NO_TOTAL,
            max_output_tokens,
            retries: 0,
            context_window: None,
            idle,
        },
        grammar: None,
        template_kwargs: BTreeMap::new(),
        tools: Vec::new(),
    }
}

/// The path a hosted Messages API's base URL is completed to (#731).
const MESSAGES: &str = "/v1/messages";

/// `endpoint` completed for the server's `dialect` (#731): a base URL (no
/// path, or `/v1`) on an `anthropic-messages` entry to [`MESSAGES`], any
/// other as [`Endpoint::for_chat`] does; a written path as it is.
fn completed(mut endpoint: Endpoint, dialect: Option<&str>) -> Endpoint {
    if dialect == Some("anthropic-messages")
        && matches!(endpoint.path.as_str(), "/" | "/v1" | "/v1/")
    {
        MESSAGES.clone_into(&mut endpoint.path);
        return endpoint;
    }
    endpoint.for_chat()
}

/// The address `serve` may listen on: `listen`, refused when it is a
/// wildcard, or off loopback with no credential (fail-closed, I7). A usage
/// refusal, so it is made before anything touches the network.
fn listen_on(listen: IpAddr, credentialed: bool) -> Result<IpAddr, ExitCode> {
    // `::ffff:0.0.0.0` is the IPv4 wildcard, and `::ffff:127.0.0.1` loopback:
    // judged as IPv6, the first would pass the wildcard check.
    let listen = listen.to_canonical();
    if listen.is_unspecified() {
        return Err(fail(
            EXIT_USAGE,
            &format!(
                "--listen {listen} is a wildcard, and no Host could be checked against it: \
                 name one interface's address"
            ),
        ));
    }
    if !listen.is_loopback() && !credentialed {
        return Err(fail(
            EXIT_USAGE,
            &format!(
                "--listen {listen} is off loopback and needs --auth-file: without it, \
                 anyone who can reach {listen} drives the session"
            ),
        ));
    }
    Ok(listen)
}

/// The listener `serve` binds on `listen`, already admitted by [`listen_on`].
fn listener(listen: IpAddr, port: u16) -> Result<std::net::TcpListener, ExitCode> {
    std::net::TcpListener::bind((listen, port)).map_err(|why| {
        fail(
            EXIT_HALT,
            &format!("cannot listen on {listen}:{port}: {why}"),
        )
    })
}

/// The first line `serve` prints: where it listens and when it opened, as
/// JSON.
/// Who warmed the server before `serve` announced itself (#509).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Warmed {
    /// `serve`'s own probe request.
    ByServe,
    /// The engine, as its entry declares (`served_warmup = "true"`).
    ByEngine,
    /// Nothing: a canned server, or an API or the operator's own, which
    /// nothing warms.
    NotApplicable,
}

impl Warmed {
    fn tag(self) -> &'static str {
        match self {
            Self::ByServe => "serve",
            Self::ByEngine => "the engine (declared)",
            Self::NotApplicable => "n/a",
        }
    }
}

/// What the start confirmed of a server.
struct Confirmed {
    /// Each served field, corroborated or declared.
    fields: Vec<diet::formats::log::ServedField>,
    /// How it was warmed.
    warmed: Warmed,
    /// Its context window, and where that was read (#588).
    window: Option<(u64, &'static str)>,
}

/// What the start confirms of substrate `id`'s server beyond its engine
/// (#509): each declared `served_*` field and the chat template's digest,
/// against the engine's report on itself; then, unless the engine warms
/// itself, one probe request, which also corroborates a declared draft.
/// A canned server confirms none of it: its acts are the whole of it.
///
/// # Errors
///
/// An unreachable server, a contradiction, or a refused probe.
fn confirmations(
    transport: &HttpStream,
    id: &str,
    passed: &diet::drive::engine::Passed,
    shape: &RequestShape,
) -> Result<Confirmed, String> {
    use diet::drive::served::{self, Engine, ServerKind};
    let identity = diet::drive::registry::identity(registry(), id)?;
    if matches!(
        identity.weights,
        diet::formats::record::Weights::Canned { .. }
    ) {
        // A canned substrate's window is the one its registry entry
        // declares, as an API substrate's is (#798): none, mostly.
        let window = diet::drive::registry::serving_context(registry(), id)
            .map(|tokens| (tokens, "declared"));
        return Ok(Confirmed {
            fields: Vec::new(),
            warmed: Warmed::NotApplicable,
            window,
        });
    }
    // The operator's own server is asked for its models, and nothing else:
    // the list names the window, and a server that is not there refuses the
    // start rather than the first ask.
    let kind = ServerKind::of(id, &identity)?;
    if kind == ServerKind::Own {
        return Ok(Confirmed {
            fields: Vec::new(),
            warmed: Warmed::NotApplicable,
            window: own_server::reported_window(transport, &shape.model)?
                .map(|tokens| (tokens, "reported")),
        });
    }
    // The window each request's output cap is clamped to (#588).
    let serving_context = diet::drive::registry::serving_context(registry(), id);
    if kind == ServerKind::Api {
        let mut fields = served::corroborated(id, &identity, None)?;
        fields.extend(served::draft_corroborated(id, &identity, None)?);
        let window = served::window(&identity, None, serving_context);
        return Ok(Confirmed {
            fields,
            warmed: Warmed::NotApplicable,
            window,
        });
    }
    let engine = Engine::of(&identity);
    let report = match (&passed.props, engine) {
        (Some(props), Engine::LlamaCpp) => serde_json::from_str(props).ok(),
        _ => served::report_of(
            engine.report_path(),
            transport.get(
                engine.report_path(),
                std::time::Instant::now() + diet::drive::engine::PROPS_DEADLINE,
            ),
        )?,
    };
    let mut fields = served::corroborated(id, &identity, report.as_ref())?;
    let window = served::window(&identity, report.as_ref(), serving_context);
    let warms = served::warms_itself(&identity);
    let timings = if warms && !identity.served.contains_key("draft") {
        None
    } else {
        served::probe(transport, shape)?
    };
    fields.extend(served::draft_corroborated(id, &identity, timings.as_ref())?);
    Ok(Confirmed {
        fields,
        warmed: if warms {
            Warmed::ByEngine
        } else {
            Warmed::ByServe
        },
        window,
    })
}

fn announcement(
    (listening, page): (&str, bool),
    opened: u64,
    substrate: Option<(&str, &str)>,
    engine: Option<(&diet::drive::engine::Passed, Warmed)>,
    log: Option<(&str, bool)>,
    record: Option<(&str, bool)>,
    (unsent_budget, assumed_of, servers): (
        Option<u64>,
        Option<(u64, &'static str)>,
        &[diet::formats::log::McpServer],
    ),
) -> String {
    let mut fields = BTreeMap::from([
        ("listening".to_owned(), Value::String(listening.to_owned())),
        (
            "opened".to_owned(),
            Value::Integer(i64::try_from(opened).unwrap_or(i64::MAX)),
        ),
    ]);
    // Where the served page drives the session (#716).
    if page {
        fields.insert(
            "page".to_owned(),
            Value::String(format!("http://{listening}/?drive")),
        );
    }
    if let Some((substrate, registry_sha256)) = substrate {
        fields.insert("substrate".to_owned(), Value::String(substrate.to_owned()));
        // Which registry answered (#204): its text's digest, for a reader
        // who has this line and not the binary.
        fields.insert(
            "registry_sha256".to_owned(),
            Value::String(registry_sha256.to_owned()),
        );
    }
    // The `build_info` the engine check passed, as the server reported it,
    // and how: on both paths, so a reader never infers the path from a
    // missing field.
    if let Some((engine, warmed)) = engine {
        fields.insert(
            "engine_build".to_owned(),
            Value::String(engine.build_info.clone()),
        );
        fields.insert(
            "engine_identity".to_owned(),
            Value::String(engine.identity.tag().to_owned()),
        );
        // Who warmed the server before this line (#509).
        fields.insert("warmed".to_owned(), Value::String(warmed.tag().to_owned()));
    }
    // The operator's own server: that nothing about it is declared, and the
    // window the session runs in, with who said so -- the operator (`flag` or
    // `regimen`), the server (`reported`), this program where the server offers
    // more (`default`), or nobody (`assumed`).
    if let Some((tokens, from)) = assumed_of {
        fields.extend([
            (
                "server_facts".to_owned(),
                Value::String("undeclared".to_owned()),
            ),
            (
                "context_window".to_owned(),
                Value::Integer(i64::try_from(tokens).unwrap_or(i64::MAX)),
            ),
            (
                "context_window_from".to_owned(),
                Value::String(from.to_owned()),
            ),
        ]);
    }
    // The MCP servers (#1184), each with what its tools add to every request,
    // to read beside the window.
    if !servers.is_empty() {
        let servers = servers.iter().map(announced).collect();
        fields.insert("mcp_servers".to_owned(), Value::Array(servers));
    }
    // A budget the regime declares and no request carries (R1): said, so
    // the operator knows the cap is not in force.
    if let Some(budget) = unsent_budget {
        fields.insert(
            "budget_tokens_unsent".to_owned(),
            Value::Integer(i64::try_from(budget).unwrap_or(i64::MAX)),
        );
    }
    // Where the log is written, and whether naming it emptied a file that
    // held something (ruled on #230).
    if let Some((path, truncated)) = log {
        fields.insert("log".to_owned(), Value::String(path.to_owned()));
        fields.insert("log_truncated".to_owned(), Value::Boolean(truncated));
    }
    // And the record's: whether naming it emptied a record or removed a
    // sidecar an earlier run left.
    if let Some((path, truncated)) = record {
        fields.insert("record".to_owned(), Value::String(path.to_owned()));
        fields.insert("record_truncated".to_owned(), Value::Boolean(truncated));
    }
    let mut out = String::new();
    json::render(&Value::Object(fields), &mut out);
    out
}

/// An MCP server as the first line of `serve` names it: how many tools it has
/// and about how many tokens they add to every request, or why it did not start.
fn announced(server: &diet::formats::log::McpServer) -> Value {
    let count = |count: u64| Value::Integer(i64::try_from(count).unwrap_or(i64::MAX));
    let mut fields = BTreeMap::from([("name".to_owned(), Value::String(server.name.clone()))]);
    match &server.offers {
        Ok(tools) => fields.extend([
            ("tools".to_owned(), count(tools.names.len() as u64)),
            ("tools_tokens".to_owned(), count(tools.tokens)),
        ]),
        Err(why) => fields.extend([("failed".to_owned(), Value::String(why.clone()))]),
    }
    Value::Object(fields)
}

/// The regimen `text`, with the `approval` that its session has: the `flag`
/// (`--approval`), else its own, else `"none"` where the session has a
/// `worktree` for commands to run in.
fn asking(
    text: &str,
    (flag, worktree): (Option<&str>, bool),
) -> Result<regimen::Regimen, regimen::ParseError> {
    let read = regimen::parse(text)?;
    let unsaid = worktree && read.get(tool_loop::APPROVAL).is_none();
    let Some(word) = flag.or(unsaid.then_some("none")) else {
        return Ok(read);
    };
    let word = regimen::Value::String(word.to_owned());
    Ok(read.with(tool_loop::APPROVAL, Some(word)))
}

/// The regime the regimen at `path` declares, its substrate resolved from the
/// registry this program was built with (#157 Q2), and what the record's
/// `start` says of it: the sha256 of the bytes it was read from, the output
/// cap (`flag`, `--max-output-tokens`, beating the regimen's), the context
/// window declared (`window`, `--context-window`, beating the regimen's),
/// and the levers it sets, `asked` as [`asking`] takes it.
fn registered_regime(
    path: &str,
    flag: Option<u32>,
    window: Option<u64>,
    asked: (Option<&str>, bool),
) -> Result<(diet::formats::record::Regime, ReadAtStart), String> {
    let text =
        own_server::read_regimen(path).map_err(|why| format!("{path} cannot be read: {why}"))?;
    let regimen =
        asking(&text, asked).map_err(|why| format!("{path} is not a regimen: {why:?}"))?;
    let stream_idle = diet::drive::regimen::stream_idle(Some(&regimen))
        .map_err(|why| format!("{path}: {why}"))?;
    let context_window = diet::drive::served::declared_window(&regimen)
        .map_err(|why| format!("{path}: {why}"))?
        .map(|tokens| (tokens, "regimen"));
    let context_window = window.map(|tokens| (tokens, "flag")).or(context_window);
    diet::drive::regimen::regime_registered(&regimen, registry())
        .map(|regime| {
            let output_cap = diet::drive::regimen::output_cap(flag, Some(&regimen));
            let levers =
                diet::drive::regimen::start_levers(&regimen, output_cap, &regime.substrates[0].id);
            (
                regime,
                ReadAtStart {
                    regimen_sha256: diet::digest::sha256_hex(text.as_bytes()),
                    levers,
                    output_cap,
                    stream_idle,
                    context_window,
                    regimen: text,
                },
            )
        })
        .map_err(|why| format!("{path}: {why}"))
}

/// The path the model's commands may write that holds `recording` (#735):
/// the worktree, or a `sandbox_writable` directory, each as it resolves.
fn writable_holding(
    tools: &diet::drive::tool_loop::Tools,
    recording: &std::path::Path,
) -> Option<String> {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let resolved = |path: &str| {
        let path = match (path.strip_prefix("~/"), home.as_ref()) {
            (Some(rest), Some(home)) => home.join(rest),
            _ => std::path::PathBuf::from(path),
        };
        std::fs::canonicalize(&path).unwrap_or(path)
    };
    std::iter::once(tools.worktree.to_string_lossy().into_owned())
        .chain(tools.policy.writable.iter().cloned())
        .find(|path| recording.starts_with(resolved(path)))
}

/// The surface's built bundle to serve (#716): `named`, which must hold an
/// `index.html`; else, unnamed, a `ui` directory beside this binary that
/// holds one; else none.
///
/// # Errors
///
/// A named directory with no `index.html`.
fn page_bundle(named: Option<&str>) -> Result<Option<std::path::PathBuf>, String> {
    let holds_a_page = |dir: &std::path::Path| dir.join("index.html").is_file();
    match named {
        Some(dir) => {
            let dir = std::path::PathBuf::from(dir);
            if holds_a_page(&dir) {
                Ok(Some(dir))
            } else {
                Err(format!(
                    "--ui {} holds no index.html: name the surface's built bundle",
                    dir.display()
                ))
            }
        }
        None => Ok(std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join("ui")))
            .filter(|dir| holds_a_page(dir))),
    }
}

/// The endpoint's key, from a FILE: an argument is readable by anyone who
/// can list the machine's processes. One trailing line break is the file's,
/// not the key's; an empty key, or one holding a control character (a line
/// break among them), is refused rather than sent.
fn bearer_from(path: &str) -> Result<Bearer, String> {
    let written =
        std::fs::read_to_string(path).map_err(|why| format!("{path} cannot be read: {why}"))?;
    let key = written
        .strip_suffix("\r\n")
        .or_else(|| written.strip_suffix('\n'))
        .unwrap_or(&written);
    Bearer::new(key)
        .ok_or_else(|| format!("{path} holds no usable key: empty, or holding a control character"))
}

/// `transport` as the operator's own server is reached: with only what it
/// takes, on the system's authorities too, and through the proxy that the
/// environment names for an `https` address.
fn to_own_server(transport: HttpStream) -> Result<HttpStream, String> {
    let proxy =
        diet::client::proxy::Proxy::of(transport.endpoint(), |name| std::env::var(name).ok())?;
    Ok(transport.compatible().with_proxy(proxy))
}

/// The MCP servers that a FILE names (#1184), as secret as the key: a refusal
/// names the file and a server, never what else the file holds.
fn mcp_servers_in(
    path: &str,
    without: &[String],
) -> Result<Vec<diet::drive::mcp_servers::Named>, String> {
    let written =
        std::fs::read_to_string(path).map_err(|why| format!("{path} cannot be read: {why}"))?;
    let named = diet::drive::mcp_servers::named(&written).map_err(|unread| unread.why);
    named
        .and_then(|named| diet::drive::mcp_servers::without(named, without))
        .map_err(|why| format!("The MCP servers in {path} cannot be started. {why}"))
}

/// The servers that `named` names, started for the project folder `project`.
/// Each is started under this program, which ends it when it is let go of
/// ([`diet::drive::mcp_link::guard`]). `stop` is a try's, and no session's.
fn started_mcp_servers(
    named: &[diet::drive::mcp_servers::Named],
    project: Option<&std::path::Path>,
    stop: Option<diet::drive::mcp_servers::Stop<'_>>,
) -> Result<diet::drive::mcp_servers::Servers, String> {
    if named.is_empty() {
        return Ok(diet::drive::mcp_servers::Servers::default());
    }
    let exe = std::env::current_exe()
        .map_err(|why| format!("cannot find this program to start an MCP server: {why}"))?;
    let guard = || {
        let mut guard = std::process::Command::new(&exe);
        guard.arg(MCP_GUARD);
        guard
    };
    let empty = isolation::policy::own_tmpdir(diet::drive::mcp_servers::DIR_NAMED)
        .map_err(|why| format!("no folder could be made for the MCP servers: {why}"))?;
    let folders = (project.unwrap_or(&empty), empty.as_path());
    Ok(match stop {
        None => diet::drive::mcp_servers::Servers::start(named, &guard, folders),
        Some(stop) => diet::drive::mcp_servers::Servers::tried(named, &guard, folders, stop),
    })
}

/// The headers every request to the endpoint carries, from a FILE, as
/// secret as the key: a refusal names the file and the line, never what the
/// line holds.
fn headers_from(path: &str) -> Result<Headers, String> {
    let written =
        std::fs::read_to_string(path).map_err(|why| format!("{path} cannot be read: {why}"))?;
    Headers::read(&written).map_err(|why| format!("{path}: {why}"))
}

/// `transport` with the operator's key and headers, each from its file when
/// one is named.
fn credentialed(
    mut transport: HttpStream,
    (key_file, header_file): (Option<&str>, Option<&str>),
) -> Result<HttpStream, String> {
    if let Some(key_file) = key_file {
        transport = transport.with_bearer(bearer_from(key_file)?);
    }
    if let Some(header_file) = header_file {
        let headers = headers_from(header_file)?;
        if key_file.is_some() && headers.authorize() {
            return Err(format!(
                "{header_file} holds an `Authorization` header, and a key was given too \
                 (--key-file, or Settings… in the app), which is sent as one: give the endpoint \
                 one of the two"
            ));
        }
        transport = transport.with_headers(headers);
    }
    Ok(transport)
}

/// The drive server's own credential, from a FILE, as `--key-file` reads the
/// endpoint's: `user:password` on one line, one trailing line break the
/// file's. A line with no `:`, or with a control character, is refused.
fn credential_from(path: &str) -> Result<Credential, String> {
    let written =
        std::fs::read_to_string(path).map_err(|why| format!("{path} cannot be read: {why}"))?;
    credential_of(&written).ok_or_else(|| {
        format!("{path} holds no usable credential: user:password, with no control character")
    })
}

/// The credential on standard input's first line (#1047), read once at
/// start by [`credential_from`]'s rule; what follows it is never read, and
/// no command serve runs inherits the stream. After a NUL in place of the line's
/// end, the one who gives it holds the input open for as long as they want the
/// session, as the desktop app does: that input is given back too, for
/// [`once_ended`].
fn credential_from_stdin() -> Result<(Credential, Option<std::io::Stdin>), String> {
    let input = std::io::stdin();
    let (line, held) = text_in(input.lock(), &[b'\n', 0])
        .map_err(|why| format!("--auth-stdin: standard input cannot be read: {why}"))?;
    let credential = credential_of(&line).ok_or_else(|| {
        "--auth-stdin read no usable credential: user:password on one line, with no control \
         character"
            .to_owned()
    })?;
    Ok((credential, held.then_some(input)))
}

/// A credential's text as an auth file or `--auth-stdin` holds it: one
/// trailing line break is the file's, the rest is `user:password`.
fn credential_of(written: &str) -> Option<Credential> {
    let pair = written
        .strip_suffix("\r\n")
        .or_else(|| written.strip_suffix('\n'))
        .unwrap_or(written);
    Credential::basic(pair)
}

/// An origin as a browser sends it: a scheme, `://`, a host and port, and
/// no path -- not even a trailing slash. Anything else could never equal an
/// `Origin` header, and would be accepted and do nothing.
fn is_an_origin(value: &str) -> bool {
    value
        .split_once("://")
        .is_some_and(|(_, authority)| !authority.is_empty() && !authority.contains('/'))
}

/// Why the file that `flag` names may not be read: it lies in a path the
/// regimen declares readable or writable, which a command can read (#299,
/// ruling 5983673467, H(1)).
///
/// It joins the session's secret set (#299 review of 0706745, O), and a
/// regimen whose isolation does not read is refused rather than skipped.
fn secret_in_declared_path(regimen: Option<&str>, (flag, file): (&str, &str)) -> Option<String> {
    let regimen = regimen?;
    let Some(mut policy) = isolation_policy_of(regimen) else {
        return Some(format!(
            "{regimen}'s isolation lines do not read as a policy, so where {flag} may \
             lie cannot be checked; refusing to start"
        ));
    };
    let path =
        isolation::declared::add_credential(&mut policy, std::path::Path::new(file)).err()?;
    Some(declared_open((flag, file), &path))
}

/// The refusal of a secret's file that lies in a path the regimen declares.
fn declared_open((flag, file): (&str, &str), declared: &std::path::Path) -> String {
    format!(
        "{flag} {file} lies in `{}`, which the regimen declares readable or writable: a command \
         could read the key",
        declared.display()
    )
}

/// Re-execute this program under only the regimen's environment
/// (`PATH`, `HOME`, `LANG`, `TERM`, `TMPDIR` and its `env_passthrough`) and
/// the operator's deny list (#1014), marked so it does not do it twice. Returns only if the exec failed.
fn scrubbed(args: &[String]) -> ExitCode {
    use std::os::unix::process::CommandExt as _;
    let args: Vec<std::ffi::OsString> = args.iter().map(std::ffi::OsString::from).collect();
    let after = |flag: &str| {
        args.iter()
            .position(|arg| arg == flag)
            .and_then(|at| args.get(at + 1))
    };
    let regimen = if args.first().is_some_and(|first| first == MCP_TOOLS) {
        // A server has the environment here that a person's session gives it.
        Some(own_server::BUILT_IN.into())
    } else if args
        .first()
        .is_some_and(|first| first == SERVE || first == CHECK)
    {
        // As `serve_args` picks it: the built-in one for a worktree alone.
        after("--regimen")
            .map(|path| path.to_string_lossy())
            .or_else(|| after("--worktree").map(|_| own_server::BUILT_IN.into()))
    } else {
        args.first().map(|path| path.to_string_lossy())
    };
    let mut names = regimen
        .and_then(|path| isolation_policy_of(&path))
        .unwrap_or_else(IsolationPolicy::merged_usr)
        .environment;
    // The operator's deny list (#1014) crosses to the drive, which applies
    // it; a command is given only its policy's variables, never this one.
    // So does how a server of the operator's own is reached: where the
    // system's certificate authorities are, and the proxy, refused where it
    // holds a password (`client::proxy`). And so does where the operator keeps
    // their configuration, and OpenCode's (`drive::slash`).
    for name in [
        diet::drive::probe::SECRETS,
        "SSL_CERT_FILE",
        "SSL_CERT_DIR",
        "XDG_CONFIG_HOME",
        diet::drive::slash::FOLDER,
    ]
    .into_iter()
    .chain(diet::client::proxy::VARIABLES)
    {
        if !names.iter().any(|named| named == name) {
            names.push(name.to_owned());
        }
    }
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(why) => {
            return fail(
                EXIT_HALT,
                &format!("cannot find this program to re-execute: {why}"),
            );
        }
    };
    // Whatever proxy a name is for, a command may be given it, and none is
    // given a password.
    let vars = std::env::vars_os().map(|(name, value)| {
        let proxy = name
            .to_ascii_lowercase()
            .to_string_lossy()
            .ends_with("_proxy");
        match value.to_str().filter(|_| proxy) {
            Some(address) => (name, diet::client::proxy::redacted(address).into()),
            None => (name, value),
        }
    });
    let why = isolation::scrubbed_drive(&exe, &args, &names, vars).exec();
    fail(
        EXIT_HALT,
        &format!("could not re-execute with a scrubbed environment: {why}"),
    )
}

/// The isolation policy the regimen at `path` declares, if it reads as one.
fn isolation_policy_of(path: &str) -> Option<IsolationPolicy> {
    let text = own_server::read_regimen(path).ok()?;
    IsolationPolicy::from_regimen(&regimen::parse(&text).ok()?).ok()
}

fn usage() -> String {
    let mut out =
        String::from("usage: diet-drive <regimen> <worktree> <output.jsonl> [endpoint]\n");
    // The interactive server, which the first form's usage once hid (#290).
    out.push_str("       diet-drive serve --endpoint URL --model NAME --head FILE ...\n");
    out.push_str("       (one interactive session over HTTP; `diet-drive serve --help`)\n");
    out.push_str("       diet-drive serve --profile NAME [--config FILE] [serve's flags]\n");
    out.push_str("       (a profile from the per-user config; `diet-drive serve --help`)\n");
    out.push_str("       diet-drive serve --endpoint URL --model NAME --worktree DIR ...\n");
    out.push_str("       (the same on any model server, with nothing else to write)\n");
    out.push_str("       diet-drive models --endpoint URL [--key-file FILE]\n");
    out.push_str("       (the models a server lists; `diet-drive models --help`)\n");
    out.push_str("       diet-drive sessions FOLDER...\n");
    out.push_str("       (the sessions whose logs a folder keeps; `diet-drive sessions --help`)\n");
    out.push_str("       diet-drive check --profile NAME [--config FILE]\n");
    out.push_str("       (the first-run check; `diet-drive check --help`)\n");
    out.push_str("       diet-drive mcp [--url http://HOST:PORT] [--auth-file FILE]\n");
    out.push_str("       (MCP over stdio, driving a running serve; `diet-drive mcp --help`)\n");
    out.push_str("       diet-drive mcp-tools --mcp FILE [--worktree DIR]\n");
    out.push_str("       (the tools that MCP servers offer; `diet-drive mcp-tools --help`)\n");
    out.push_str("       diet-drive scenario FILE --out DIR [--endpoint URL --model NAME\n");
    out.push_str(
        "           [--key-file FILE]] [--regimen FILE] [--worktree DIR] [--no-assemble] [--dry-run]\n",
    );
    out.push_str("       (a scenario, #760: on the canned scenario substrate, or re-fired on\n");
    out.push_str("       an endpoint; diet/scenarios/README.md)\n");
    out.push_str(
        "       diet-drive pair FILE --a R1 --b R2 --repeat N --out DIR [--endpoint URL\n",
    );
    out.push_str("           --model NAME [--key-file FILE]] [--no-assemble] [--stop-file PATH]\n");
    out.push_str("           [--void-cap K] [--contrast L1,L2,...] [--dry-run]\n");
    out.push_str("       (a scenario under two regimens one lever apart, N times each, ABBA;\n");
    out.push_str("       #912, diet/scenarios/README.md)\n");
    out.push_str(
        "       diet-drive arms FILE --arms ARMS.toml --repeat N --out DIR [--endpoint URL\n",
    );
    out.push_str("           --model NAME [--key-file FILE]] [--no-assemble] [--stop-file PATH]\n");
    out.push_str(
        "           [--void-cap K] [--dry-run] [--from-carry LOG [--carry-at SEQ] [--stop-after N]\n",
    );
    out.push_str("           [--carry-worktree DIR]\n");
    out.push_str(
        "           [--carry-trunk FILE] [--only-task TASK]] [--phase-tool-description FILE]\n",
    );
    out.push_str("       (a scenario under k regimens, each one lever from the baseline, N\n");
    out.push_str("       times each, in a Williams order; #932, diet/scenarios/README.md)\n");
    out.push_str("       diet-drive levers [--in REGIMEN.toml ...]\n");
    out.push_str("       (every lever a regimen may bind; with --in, which of those regimens\n");
    out.push_str("       bind each one)\n");
    out.push_str("       diet-drive table DIR [--seed S]\n");
    out.push_str("       (a batch's receipts per arm and each arm's deltas against the\n");
    out.push_str("       baseline, as DIR/table.md\n");
    out.push_str("       and DIR/table.json; #914, diet/scenarios/README.md)\n");
    out.push_str("       diet-drive replay [--answers] [--port N]\n");
    out.push_str("       (substrate `canned-replay-tools` on loopback: captured llama.cpp\n");
    out.push_str("       replies, a `bash` call and then its answer, for a regimen rehearsed\n");
    out.push_str("       with no model; --answers serves `canned-replay`, one captured answer\n");
    let _ = writeln!(
        out,
        "       for every request; port {REPLAY_PORT} unless told; runs until stopped)\n"
    );
    out.push_str("Runs the pinned three-turn script through <regimen> in <worktree>\n");
    out.push_str("and writes the record to <output.jsonl>. With no endpoint the canned\n");
    out.push_str("server answers on loopback -- no model, no network out.\n\n");
    out.push_str("<worktree> is REQUIRED and is not defaulted to the current directory.\n");
    out.push_str("The script's commands write into it, and defaulting meant the\n");
    out.push_str("documented invocation dropped files into whatever checkout the\n");
    out.push_str("operator happened to be standing in.\n\n");
    out.push_str("The regimen must carry `arm`, `dogma_version`, `substrate` and:\n");
    for key in SUBSTRATE_KEYS {
        let _ = writeln!(out, "  {key}");
    }
    out.push_str("\nA JSON result goes to stdout. Exit 0 when the drive ran and its\n");
    out.push_str("record parses, 1 when the input is not usable, 2 on a usage error or\n");
    out.push_str("a drive that could not run, 3 when the record could not be filed.\n");
    out.push_str("--help prints this to stdout and exits 0.\n");
    out
}

/// `diet-drive scenario FILE --out DIR [--endpoint URL --model NAME
/// [--key-file FILE]] [--regimen FILE] [--worktree DIR] [--no-assemble] [--dry-run]`
/// (#760): a scenario run on the canned substrate, or re-fired on a named
/// endpoint under the scenario's live regimen; one JSON line on stdout says
/// how it went, and it exits 0 when every step went as written, every
/// expectation was met and every request had its reply, else 1.
#[allow(clippy::too_many_lines)]
fn scenario(args: &[String]) -> ExitCode {
    use diet::drive::scenario::{Repeats, RunOptions, VOID_CAP, repeat, run};
    let usage = || {
        fail(
            EXIT_USAGE,
            "usage: diet-drive scenario FILE --out DIR [--endpoint URL --model NAME \
             [--key-file FILE]] [--regimen FILE] [--worktree DIR] [--no-assemble] [--dry-run] \
             [--repeat N [--stop-file PATH] [--void-cap K]] [--from-carry LOG [--carry-at SEQ] \
             [--stop-after N] [--carried-root DIR] [--carry-worktree DIR] \
             [--carry-trunk FILE] [--only-task TASK]] [--phase-tool-description FILE]",
        )
    };
    let Some((file, rest)) = args.split_first() else {
        return usage();
    };
    let mut options = RunOptions {
        file: file.into(),
        assemble: true,
        ..RunOptions::default()
    };
    let mut out = None;
    let (mut count, mut stop_file, mut void_cap) = (None, None, None);
    let mut flags = rest.iter();
    while let Some(flag) = flags.next() {
        if flag == "--no-assemble" {
            options.assemble = false;
            continue;
        }
        if flag == "--dry-run" {
            options.dry_run = true;
            continue;
        }
        let Some(value) = flags.next() else {
            return usage();
        };
        match flag.as_str() {
            "--out" => out = Some(value.into()),
            "--endpoint" => options.endpoint = Some(value.clone()),
            "--model" => options.model = Some(value.clone()),
            "--key-file" => options.key_file = Some(value.clone()),
            "--regimen" => options.regimen = Some(value.into()),
            "--worktree" => options.worktree = Some(value.into()),
            flag if CARRY_FLAGS.contains(&flag) => {
                if !carry_flag(&mut options, flag, value) {
                    return usage();
                }
            }
            "--repeat" => match value.parse::<u64>() {
                Ok(n) if n > 0 => count = Some(n),
                _ => return usage(),
            },
            "--stop-file" => stop_file = Some(value.into()),
            "--void-cap" => match value.parse::<u64>() {
                Ok(k) => void_cap = Some(k),
                Err(_) => return usage(),
            },
            _ => return usage(),
        }
    }
    let Some(out) = out else {
        return usage();
    };
    options.out = out;
    if count.is_none() && (stop_file.is_some() || void_cap.is_some()) {
        return fail(EXIT_USAGE, "--stop-file and --void-cap are --repeat's");
    }
    if count.is_some() && options.worktree.is_some() {
        return fail(
            EXIT_USAGE,
            "--repeat gives each repeat a fresh worktree: it takes no --worktree",
        );
    }
    if options.dry_run && options.endpoint.is_some() {
        return fail(
            EXIT_USAGE,
            "--dry-run rehearses on the canned hosted substrate: it takes no --endpoint",
        );
    }
    if options.endpoint.is_some() != options.model.is_some() {
        return fail(EXIT_USAGE, "--endpoint and --model go together");
    }
    let drive = match std::env::current_exe() {
        Ok(drive) => drive,
        Err(why) => return fail(EXIT_HALT, &format!("this binary cannot be found: {why}")),
    };
    let (said, passed) = match count {
        Some(count) => repeat(
            &drive,
            &options,
            &Repeats {
                count,
                stop_file,
                void_cap: void_cap.unwrap_or(VOID_CAP),
            },
            &mut |line| {
                println!("{line}");
            },
        ),
        None => run(&drive, &options),
    };
    println!("{said}");
    if passed {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(EXIT_INPUT)
    }
}

/// What `pair` and `arms` were told: the run's options, the batch's
/// repeats, and the flags only one of them takes, by name.
type BatchFlags = (
    diet::drive::scenario::RunOptions,
    diet::drive::scenario::Repeats,
    BTreeMap<String, String>,
);

/// The carry's flags `scenario` and `arms` take (#948, #1151).
const CARRY_FLAGS: [&str; 8] = [
    "--from-carry",
    "--carry-at",
    "--stop-after",
    "--carried-root",
    "--carry-worktree",
    "--carry-trunk",
    "--phase-tool-description",
    "--only-task",
];

/// One of [`CARRY_FLAGS`] on `options`: `--from-carry LOG`, a run from a
/// recorded refill, carried from that log's last meditation and taking up
/// the script after it; `--carry-at SEQ`, carried from the meditation at
/// SEQ instead, of any log, the script run from its first step (#1151);
/// `--stop-after N`, the carried session's stop; `--carried-root DIR`, the
/// recorded drive's worktree root, rerooted into the run's own as a fresh
/// session's is (#948, #1151's review); `--carry-worktree DIR`, its
/// worktree for a log written before v26; `--carry-trunk FILE`, a delivery
/// variant of its trunk; `--phase-tool-description FILE`, the phase tool's
/// description; `--only-task TASK`, a first-move probe of one task from the
/// refill. Whether the value reads.
fn carry_flag(options: &mut diet::drive::scenario::RunOptions, flag: &str, value: &str) -> bool {
    match flag {
        "--from-carry" => {
            options.carry = Some(value.into());
            options.carried = true;
        }
        "--carry-at" => match value.parse() {
            Ok(seq) => options.carry_at = Some(seq),
            Err(_) => return false,
        },
        "--stop-after" => match value.parse() {
            Ok(calls) if calls > 0 => options.stop_after = Some(calls),
            _ => return false,
        },
        "--carried-root" => {
            let given = std::path::PathBuf::from(value);
            if !given.is_absolute() {
                return false;
            }
            let resolved = std::fs::canonicalize(&given).unwrap_or_else(|_| given.clone());
            options.carried_root = Some((given, resolved));
        }
        "--carry-worktree" => options.carry_worktree = Some(value.into()),
        "--carry-trunk" => options.carry_trunk = Some(value.into()),
        "--only-task" => options.only_task = Some(value.to_owned()),
        _ => options.phase_tool_description = Some(value.into()),
    }
    true
}

/// `pair`'s and `arms`' flags (#912, #932): FILE, then `--repeat N --out DIR`,
/// the endpoint's, `--no-assemble`, `--stop-file`, `--void-cap`, and any of
/// `own` kept by name for the caller. `None` when they do not read.
fn batch_flags(args: &[String], own: &[&str]) -> Option<BatchFlags> {
    use diet::drive::scenario::{Repeats, RunOptions, VOID_CAP};
    let (file, rest) = args.split_first()?;
    let mut options = RunOptions {
        file: file.into(),
        assemble: true,
        ..RunOptions::default()
    };
    let (mut out, mut count, mut stop_file, mut void_cap) = (None, None, None, VOID_CAP);
    let mut kept = BTreeMap::new();
    let mut flags = rest.iter();
    while let Some(flag) = flags.next() {
        if flag == "--no-assemble" {
            options.assemble = false;
            continue;
        }
        // Each run rehearsed on the canned substrate its rung speaks (#942).
        if flag == "--dry-run" {
            options.dry_run = true;
            continue;
        }
        let value = flags.next()?;
        match flag.as_str() {
            "--out" => out = Some(value.into()),
            "--endpoint" => options.endpoint = Some(value.clone()),
            "--model" => options.model = Some(value.clone()),
            "--key-file" => options.key_file = Some(value.clone()),
            "--repeat" => count = Some(value.parse::<u64>().ok().filter(|n| *n > 0)?),
            "--stop-file" => stop_file = Some(value.into()),
            "--void-cap" => void_cap = value.parse::<u64>().ok()?,
            flag if CARRY_FLAGS.contains(&flag) => {
                if !carry_flag(&mut options, flag, value) {
                    return None;
                }
            }
            flag if own.contains(&flag) => {
                kept.insert(flag.to_owned(), value.clone());
            }
            _ => return None,
        }
    }
    options.out = out?;
    let repeats = Repeats {
        count: count?,
        stop_file,
        void_cap,
    };
    Some((options, repeats, kept))
}

/// A batch's line printed, and its exit: 0 when it ran to its end.
fn batch_ran(
    options: &diet::drive::scenario::RunOptions,
    run: impl FnOnce(&std::path::Path) -> (serde_json::Value, bool),
) -> ExitCode {
    if options.endpoint.is_some() != options.model.is_some() {
        return fail(EXIT_USAGE, "--endpoint and --model go together");
    }
    if options.dry_run && options.endpoint.is_some() {
        return fail(
            EXIT_USAGE,
            "--dry-run rehearses on a canned substrate: it takes no --endpoint",
        );
    }
    let drive = match std::env::current_exe() {
        Ok(drive) => drive,
        Err(why) => return fail(EXIT_HALT, &format!("this binary cannot be found: {why}")),
    };
    let (said, passed) = run(&drive);
    println!("{said}");
    if passed {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(EXIT_INPUT)
    }
}

/// `diet-drive pair FILE --a R1 --b R2 --repeat N --out DIR`: the scenario
/// under two regimens one lever apart, N times each, interleaved ABBA ABBA
/// (#912). One line per run, then the batch's.
fn pair(args: &[String]) -> ExitCode {
    let usage = || {
        fail(
            EXIT_USAGE,
            "usage: diet-drive pair FILE --a R1 --b R2 --repeat N --out DIR [--endpoint URL \
             --model NAME [--key-file FILE]] [--no-assemble] [--stop-file PATH] [--void-cap K] \
             [--contrast L1,L2,...] [--dry-run]",
        )
    };
    let Some((options, repeats, kept)) = batch_flags(args, &["--a", "--b", "--contrast"]) else {
        return usage();
    };
    let (Some(a), Some(b)) = (kept.get("--a"), kept.get("--b")) else {
        return usage();
    };
    let contrast: Option<Vec<String>> = kept
        .get("--contrast")
        .map(|value| value.split(',').map(str::to_owned).collect());
    if contrast
        .as_ref()
        .is_some_and(|members| members.iter().any(String::is_empty))
    {
        return usage();
    }
    let (a, b) = (std::path::PathBuf::from(a), std::path::PathBuf::from(b));
    batch_ran(&options, |drive| {
        diet::drive::pair::pair(
            drive,
            &options,
            (&a, &b, contrast.as_deref()),
            &repeats,
            &mut |line| {
                println!("{line}");
            },
        )
    })
}

/// `diet-drive arms FILE --arms ARMS.toml --repeat N --out DIR`: the
/// scenario under each of a manifest's regimens, N times each, in a
/// Williams order (#932). One line per run, then the batch's.
fn arms(args: &[String]) -> ExitCode {
    let usage = || {
        fail(
            EXIT_USAGE,
            "usage: diet-drive arms FILE --arms ARMS.toml --repeat N --out DIR [--endpoint URL \
             --model NAME [--key-file FILE]] [--no-assemble] [--stop-file PATH] [--void-cap K] [--dry-run] \
             [--from-carry LOG [--carry-at SEQ] [--stop-after N] [--carried-root DIR] [--carry-worktree DIR] \
             [--carry-trunk FILE] [--only-task TASK]] \
             [--phase-tool-description FILE]",
        )
    };
    let Some((options, repeats, kept)) = batch_flags(args, &["--arms"]) else {
        return usage();
    };
    let Some(manifest) = kept.get("--arms") else {
        return usage();
    };
    let (arms, baseline, purpose) =
        match diet::drive::pair::manifest(std::path::Path::new(manifest)) {
            Ok(read) => read,
            Err(why) => return fail(EXIT_INPUT, &why),
        };
    batch_ran(&options, |drive| {
        diet::drive::pair::arms(
            drive,
            &options,
            (&arms, &baseline, purpose.as_deref()),
            &repeats,
            &mut |line| {
                println!("{line}");
            },
        )
    })
}

/// `diet-drive table DIR [--seed S]`: a batch's table (#914, #932), written
/// beside its runs as `table.md` and `table.json`. One line on stdout names
/// them and the seed.
fn table(args: &[String]) -> ExitCode {
    use diet::drive::table::{SEED, table};
    let (dir, seed) = match args {
        [dir] => (dir, SEED),
        [dir, flag, seed] if flag == "--seed" => match seed.parse() {
            Ok(seed) => (dir, seed),
            Err(_) => return fail(EXIT_USAGE, &format!("`{seed}` is not a seed")),
        },
        _ => return fail(EXIT_USAGE, "usage: diet-drive table DIR [--seed S]"),
    };
    let dir = std::path::Path::new(dir);
    let (json, markdown) = match table(dir, seed) {
        Ok(written) => written,
        Err(why) => return fail(EXIT_INPUT, &why),
    };
    let (json_path, markdown_path) = (dir.join("table.json"), dir.join("table.md"));
    let mut pretty = serde_json::to_string_pretty(&json).unwrap_or_default();
    pretty.push('\n');
    for (path, text) in [(&json_path, pretty), (&markdown_path, markdown)] {
        if let Err(why) = std::fs::write(path, text) {
            return fail(
                EXIT_OUTPUT,
                &format!("{} cannot be written: {why}", path.display()),
            );
        }
    }
    println!(
        "{}",
        serde_json::json!({
            "table": markdown_path.display().to_string(),
            "json": json_path.display().to_string(),
            "seed": seed,
            "arms": json["arms"],
        })
    );
    ExitCode::SUCCESS
}

/// `diet-drive replay [--answers] [--port N]`: the stream-replay
/// substrates' server (#411). By default `canned-replay-tools`: a request
/// ending in a tool result is answered with [`canned::REPLAYED_ANSWER`], any
/// other with [`canned::REPLAYED_CALL`]. With `--answers`, `canned-replay`:
/// every request answered with [`canned::REPLAYED`]. Byte for byte, and
/// `/props` with the substrate's literal, so `serve` under a regimen naming
/// it passes its engine check against this and against nothing else. One
/// JSON line on stdout says where it listens; it runs until stopped.
fn replay(args: &[String]) -> ExitCode {
    let answers = args.first().is_some_and(|first| first == "--answers");
    let rest = if answers { &args[1..] } else { args };
    let port = match rest {
        [] => REPLAY_PORT,
        [flag, port] if flag == "--port" => match port.parse() {
            Ok(port) => port,
            Err(_) => return fail(EXIT_USAGE, &format!("`{port}` is not a port")),
        },
        _ => {
            eprint!("{}", usage());
            return ExitCode::from(EXIT_USAGE);
        }
    };
    let (substrate, build_info, started) = if answers {
        let build_info = canned::replay_build_info();
        let started = Stub::replaying(canned::REPLAYED.to_vec(), &build_info, port);
        ("canned-replay", build_info, started)
    } else {
        let build_info = canned::replay_tools_build_info();
        let started = Stub::replaying_tool_turns(
            canned::REPLAYED_CALL.to_vec(),
            canned::REPLAYED_ANSWER.to_vec(),
            &build_info,
            port,
        );
        ("canned-replay-tools", build_info, started)
    };
    let stub = match started {
        Ok(stub) => stub,
        Err(why) => {
            return fail(
                EXIT_HALT,
                &format!("127.0.0.1:{port} could not be listened on: {why}"),
            );
        }
    };
    println!(
        "{{\"build_info\":\"{build_info}\",\"listening\":\"{}\",\"ok\":true,\"substrate\":\"{substrate}\"}}",
        stub.url()
    );
    let _ = std::io::Write::flush(&mut std::io::stdout());
    loop {
        std::thread::park();
    }
}

fn record_usage() -> String {
    String::from(
        "usage: diet-drive record --log FILE --regimen FILE --out FILE [--recording DIR]\n\
         Project a session's record from its log, offline (#879): the\n\
         record serve writes after `ended`, at --out, with its sidecar\n\
         (FILE.unspellable.json) and, when the regimen runs commands, its receipt\n\
         (FILE.receipt.json). --regimen is the one the session ran under; the\n\
         registry is this build's, and a log whose `registry_sha256` differs is\n\
         refused. --recording is where the session's attached files were kept,\n\
         the log's directory unless given. What only the running session held is\n\
         not written: the line on stdout, the sidecar and the receipt name it\n\
         under `unfilled`, each with why: the
         summary's product digest (the working memory at the end), and the\n\
         receipt's `reference_modified` (and `tmpdir` under a sandbox).\n\
         Exit 0 when written, 1 when an input is unusable, 2 on a\n\
         usage error, 3 when the record could not be written. A log that\n\
         stopped before its `ended` (a crash, or a signal sent straight to\n\
         serve; #230) is projected through its last complete line, and the\n\
         record's last row is an `end` naming it `interrupted` and what the\n\
         session was doing (`during`); the line on stdout says `end` too.\n",
    )
}

/// `diet-drive record` (#879): a log's record, sidecar and receipt,
/// projected offline as `serve` would have written them after `ended`, but
/// for what only the running session held, which is named. A log that
/// stopped before its `ended` (#230) ends its record with an `end` row
/// marking it interrupted.
fn record_from_log(args: &[String]) -> ExitCode {
    use diet::drive::projection;
    let Some((log_path, regimen_path, out_path, recording)) = record_flags(args) else {
        eprint!("{}", record_usage());
        return ExitCode::from(EXIT_USAGE);
    };
    let lines = match read_log(&log_path) {
        Ok(lines) => lines,
        Err(why) => return fail(EXIT_INPUT, &why),
    };
    let (regime, read) = match registered_regime(&regimen_path, None, None, (None, false)) {
        Ok(two) => two,
        Err(why) => return fail(EXIT_INPUT, &why),
    };
    let regime = own_server::as_asked(regime, registry(), &lines);
    let recording = recording.map_or_else(
        || {
            std::path::Path::new(&log_path)
                .parent()
                .filter(|dir| !dir.as_os_str().is_empty())
                .map_or_else(
                    || std::path::PathBuf::from("."),
                    std::path::Path::to_path_buf,
                )
        },
        std::path::PathBuf::from,
    );
    let engine = diet::drive::registry::identity(registry(), &regime.substrates[0].id)
        .ok()
        .and_then(|identity| projection::cited(&identity));
    let mut projected = match projection::project_in(&lines, &regime, engine, Some(&recording)) {
        Ok(projected) => projected,
        Err(why) => return fail(EXIT_INPUT, &format!("{log_path}: {why}")),
    };
    if let Some(diet::formats::record::Event::Start { regimen_sha256, .. }) =
        projected.events.first_mut()
    {
        *regimen_sha256 = Some(read.regimen_sha256.clone());
    }
    let interrupted = end_interrupted(&lines, &mut projected);
    // No summary row: what it digests is not in the log.
    projected.unfilled.insert(
        "summary.product_sha256".to_owned(),
        "the product is the working memory at the session's end, dumped with each entry's \
         provenance; a fork's patch lines do not carry each patch's index in its answer, so \
         the dump cannot be rebuilt, and a digest that is nearly right would be fabricated"
            .to_owned(),
    );
    let receipt = match offline_receipt(&regimen_path, &lines) {
        Ok(receipt) => receipt,
        Err(why) => return fail(EXIT_INPUT, &why),
    };
    if let Some((_, missing)) = &receipt {
        projected.unfilled.extend(
            missing
                .iter()
                .map(|(key, why)| (format!("receipt.{key}"), (*why).to_owned())),
        );
    }
    let mut file = match std::fs::File::create(&out_path) {
        Ok(file) => file,
        Err(why) => return fail(EXIT_OUTPUT, &format!("{out_path}: {why}")),
    };
    let (kept, sidecar_path, sidecar) = match projection::kept(&mut projected, &out_path, &mut file)
    {
        Ok(three) => three,
        Err(why) => return fail(EXIT_OUTPUT, &why),
    };
    let refused = matches!(kept, projection::Kept::Refused { .. });
    // The sidecar's fields, `unfilled` with them, are the report's too.
    let mut report = kept_report(&out_path, kept, (sidecar_path, &sidecar), &projected);
    if let Some((mut receipt, _)) = receipt {
        if let (Value::Object(fields), Value::Object(sidecar_fields)) =
            (&mut receipt, projection::sidecar_value(&projected))
            && let Some(gaps) = sidecar_fields.get("unfilled")
        {
            fields.insert("unfilled".to_owned(), gaps.clone());
        }
        match written_receipt(&receipt, &format!("{out_path}.receipt.json")) {
            Ok(written) => {
                if let Ok(mut objects) = json::objects(&written)
                    && let Some(fields) = objects.pop()
                {
                    report.extend(fields);
                }
            }
            Err(why) => return fail(EXIT_OUTPUT, &why),
        }
    }
    if let Some(state) = interrupted {
        report.insert("end".to_owned(), Value::String(state.tag().to_owned()));
    }
    let mut out = String::new();
    json::render(&Value::Object(report), &mut out);
    println!("{out}");
    if refused {
        return ExitCode::from(EXIT_OUTPUT);
    }
    ExitCode::SUCCESS
}

/// A log that stopped before its `ended` (#230): a crash, or a signal sent
/// straight to serve. Its record is what the log held, its last row the
/// `end` that says so, with what the session was doing; the state, or
/// `None` for a log that ended.
fn end_interrupted(
    lines: &[diet::formats::log::Line],
    projected: &mut diet::drive::projection::Projection,
) -> Option<diet::formats::record::EndState> {
    use diet::formats::record::{EndState, Event};
    let during = interrupted_during(lines)?;
    projected.events.push(Event::End {
        state: EndState::Interrupted,
        during,
    });
    Some(EndState::Interrupted)
}

/// What the session was doing when its log stopped, when that was before its
/// `ended` (#230): the state its last settlement moved it to, `awaiting`
/// before any. `None` for a log whose last settlement is `ended`.
fn interrupted_during(lines: &[diet::formats::log::Line]) -> Option<diet::formats::log::State> {
    use diet::formats::log;
    let last = lines
        .iter()
        .rev()
        .find_map(|line| match line.event {
            log::Event::Settlement { to, .. } => Some(to),
            _ => None,
        })
        .unwrap_or(log::State::Awaiting);
    (last != log::State::Ended).then_some(last)
}

/// `record`'s flags: the log, the regimen, the record's path, and the
/// recording's directory when given; `None` on a usage error.
fn script_usage() -> String {
    String::from(
        "usage: diet-drive script --log FILE --regimen FILE --out DIR [--name NAME]\n\
         \x20                        [--canned SCENARIO] [--recording DIR]\n\
         Derive an operator script from a run's log (#908): a scenario holding\n\
         every move the operator made -- asks and their files, scoping marks,\n\
         meditations, flags, edits, phase moves and rulings, tangents, the end --\n\
         at DIR/NAME.jsonl (NAME `script` unless given), with the head beside it\n\
         (head.md), the regimen (regimen.toml: --regimen, the one the run ran\n\
         under) and each attached file (files/). `diet-drive scenario` plays it;\n\
         the script fixes the inputs, not what comes back. --canned takes\n\
         another scenario's `reply` lines and its worktree `seed`\n\
         (copied under seed/), for a replay on the canned substrate.\n\
         --recording is where the run's attached files were kept, the log's\n\
         directory unless given. A move the format cannot express is refused,\n\
         naming its line. Exit 0 when written, 1 when an input is unusable or a\n\
         move is refused, 2 on a usage error, 3 when an output cannot be written.\n",
    )
}

/// `diet-drive record` (#879) and `diet-drive script` (#908), which read a
/// log and write beside it, and `diet-drive sessions`, which reads the logs
/// of a folder; `None` for any other subcommand.
fn offline(args: &[String]) -> Option<ExitCode> {
    match args.first().map(String::as_str) {
        Some(RECORD) if asks_for_help(&args[1..]) => {
            print!("{}", record_usage());
            Some(ExitCode::SUCCESS)
        }
        Some(RECORD) => Some(record_from_log(&args[1..])),
        Some(SCRIPT) => Some(operator_script(&args[1..])),
        Some(SESSIONS) => Some(sessions(&args[1..])),
        _ => None,
    }
}

fn sessions_usage() -> String {
    String::from(
        "usage: diet-drive sessions FOLDER...\n\
         The sessions whose logs are in each FOLDER, and in each folder directly in it,\n\
         newest first: one JSON line for each file that ends in `.log` and begins with a\n\
         session. Each line has every key, null where the log does not say:\n\
         \x20 log       the path of the log\n\
         \x20 opened    when the session began, in milliseconds since the Unix epoch\n\
         \x20 from      the `opened` of the session that it goes on from\n\
         \x20 worktree  the folder that its commands ran in\n\
         \x20 model     the model it asked for: the last one that it was changed to, when the\n\
         \x20           log's end shows the change, and else the one that it began with\n\
         \x20 ask       the first words of its first message, on one line\n\
         \x20 turns     how many turns its conversation has had, with those of the\n\
         \x20           sessions that it goes on from\n\
         \x20 resumes   whether another session can go on from it\n\
         \x20 why_not   why none can, as a sentence\n\
         Only the two ends of a log are read, so a long one takes no more time than a\n\
         short one. When a FOLDER cannot be read it exits 1 and prints\n\
         {\"ok\": false, \"error\": WHY}.\n\
         Then it deletes the copies of a project's files (undo-copies-*.git) that a\n\
         session left there which was killed. No session needs them.\n",
    )
}

/// `diet-drive sessions`: one line for each session that the folders named
/// keep a log of, whose shape the desktop shell reads.
fn sessions(args: &[String]) -> ExitCode {
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        print!("{}", sessions_usage());
        return ExitCode::SUCCESS;
    }
    if args.is_empty() || args.iter().any(|arg| arg.starts_with('-')) {
        eprint!("{}", sessions_usage());
        return ExitCode::from(EXIT_USAGE);
    }
    let folders: Vec<std::path::PathBuf> = args.iter().map(std::path::PathBuf::from).collect();
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    match diet::drive::sessions::kept_in(&folders, home.as_deref()) {
        Ok(kept) => {
            for session in kept {
                println!("{}", session.line());
            }
            diet::drive::sessions::sweep(&folders);
            ExitCode::SUCCESS
        }
        Err(why) => fail(EXIT_INPUT, &why),
    }
}

/// `diet-drive script`'s flags, each once: `None` on one it does not take
/// or one with no value.
fn script_flags(args: &[String]) -> Option<std::collections::BTreeMap<&'static str, String>> {
    const FLAGS: [&str; 6] = [
        "--log",
        "--regimen",
        "--out",
        "--name",
        "--canned",
        "--recording",
    ];
    let mut flags = std::collections::BTreeMap::new();
    let mut rest = args.iter();
    while let Some(flag) = rest.next() {
        let key = FLAGS.into_iter().find(|key| key == flag)?;
        flags.insert(key, rest.next()?.clone());
    }
    Some(flags)
}

/// `diet-drive script` (#908): a run's log read back into an operator
/// script ([`diet::drive::operator_script`]), written beside its head, its
/// regimen and its files. It starts no serve and reads no profile.
fn operator_script(args: &[String]) -> ExitCode {
    use diet::drive::operator_script as script;
    if asks_for_help(args) {
        print!("{}", script_usage());
        return ExitCode::SUCCESS;
    }
    let flags = script_flags(args).unwrap_or_default();
    let (Some(log_path), Some(regimen_path), Some(out)) = (
        flags.get("--log"),
        flags.get("--regimen"),
        flags.get("--out"),
    ) else {
        eprint!("{}", script_usage());
        return ExitCode::from(EXIT_USAGE);
    };
    let read = |path: &str| {
        std::fs::read_to_string(path).map_err(|why| format!("{path} cannot be read: {why}"))
    };
    let (log, regimen_text) = match (read(log_path), read(regimen_path)) {
        (Ok(log), Ok(regimen)) => (log, regimen),
        (Err(why), _) | (_, Err(why)) => return fail(EXIT_INPUT, &why),
    };
    let regimen = match diet::formats::regimen::parse(&regimen_text) {
        Ok(regimen) => regimen,
        Err(why) => return fail(EXIT_INPUT, &format!("{regimen_path}: {why:?}")),
    };
    let derived = match script::derive(&log, diet::drive::session::priming(&regimen)) {
        Ok(derived) => derived,
        Err(why) => return fail(EXIT_INPUT, &format!("{log_path}: {why}")),
    };
    let canned_dir = flags
        .get("--canned")
        .and_then(|path| std::path::Path::new(path).parent())
        .map_or_else(
            || std::path::PathBuf::from("."),
            std::path::Path::to_path_buf,
        );
    let canned = match flags.get("--canned") {
        None => script::Canned::default(),
        Some(path) => match read(path).and_then(|text| {
            let folder = std::path::absolute(canned_dir.join(".")).unwrap_or_default();
            script::canned_of(&text, &folder).map_err(|why| format!("{path}: {why}"))
        }) {
            Ok(canned) => canned,
            Err(why) => return fail(EXIT_INPUT, &why),
        },
    };
    let recording = flags.get("--recording").map_or_else(
        || {
            std::path::Path::new(log_path).parent().map_or_else(
                || std::path::PathBuf::from("."),
                std::path::Path::to_path_buf,
            )
        },
        std::path::PathBuf::from,
    );
    let name = flags.get("--name").map_or("script", String::as_str);
    let dir = std::path::Path::new(out);
    let written = (|| -> std::io::Result<()> {
        std::fs::create_dir_all(dir.join("files"))?;
        std::fs::write(dir.join("head.md"), &derived.head)?;
        std::fs::write(dir.join("regimen.toml"), &regimen_text)?;
        for (place, recorded) in &derived.files {
            std::fs::copy(
                recording.join(recorded),
                dir.join("files").join(script::file_name(place)),
            )?;
        }
        for (place, source) in &canned.seed {
            let to = dir.join("seed").join(place);
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(canned_dir.join(source), to)?;
        }
        std::fs::write(
            dir.join(format!("{name}.jsonl")),
            script::scenario_text(name, &derived, &canned),
        )
    })();
    if let Err(why) = written {
        return fail(EXIT_OUTPUT, &format!("{out}: {why}"));
    }
    println!(
        "{}",
        serde_json::json!({
            "script": dir.join(format!("{name}.jsonl")),
            "steps": derived.steps.len(),
            "fixed_asks": derived.fixed_asks,
            "files": derived.files.len(),
            "instruction_files": derived.instruction_files,
        })
    );
    ExitCode::SUCCESS
}

fn record_flags(args: &[String]) -> Option<(String, String, String, Option<String>)> {
    let (mut log, mut regimen, mut out, mut recording) = (None, None, None, None);
    let mut rest = args.iter();
    while let Some(flag) = rest.next() {
        let slot = match flag.as_str() {
            "--log" => &mut log,
            "--regimen" => &mut regimen,
            "--out" => &mut out,
            "--recording" => &mut recording,
            _ => return None,
        };
        *slot = Some(rest.next()?.clone());
    }
    Some((log?, regimen?, out?, recording))
}

/// The log at `path`, read through its last complete line (a torn final
/// line set aside), ended or not (#230: [`interrupted_during`] says which),
/// under this build's registry: a log written under another would be
/// projected against entries it never ran under.
fn read_log(path: &str) -> Result<Vec<diet::formats::log::Line>, String> {
    use diet::formats::log;
    let bytes = std::fs::read(path).map_err(|why| format!("{path} cannot be read: {why}"))?;
    let lines = log::decode(&bytes)
        .map_err(|why| why.to_string())
        .and_then(|text| log::parse(text).map_err(|why| format!("{why:?}")))
        .map_err(|why| format!("{path} is not a log: {why}"))?;
    let registry = diet::drive::registry::registry_sha256();
    if let Some(log::Event::SessionStart {
        claim:
            Some(log::SubstrateClaim {
                registry_sha256: logged,
                ..
            }),
        ..
    }) = lines.first().map(|line| &line.event)
        && *logged != registry
    {
        return Err(format!(
            "{path} was written under registry {logged}, and this build's is {registry}: \
             project it with the build that ran it"
        ));
    }
    Ok(lines)
}

/// The receipt's keys left out, each with why.
type Unfilled = Vec<(&'static str, &'static str)>;

/// The receipt `serve` writes for a session that runs commands, from its
/// regimen and the log `lines` -- and the keys only the running session
/// held, left out: `reference_modified` (its baseline was taken at start),
/// and, under a sandbox, `tmpdir` (made at start). `None` for a session that
/// runs none, as the start's `approval` lever says.
fn offline_receipt(
    regimen_path: &str,
    lines: &[diet::formats::log::Line],
) -> Result<Option<(Value, Unfilled)>, String> {
    use diet::formats::log;
    let text = std::fs::read_to_string(regimen_path)
        .map_err(|why| format!("{regimen_path} cannot be read: {why}"))?;
    let read =
        regimen::parse(&text).map_err(|why| format!("{regimen_path} is not a regimen: {why:?}"))?;
    let runs = lines.iter().any(|line| match &line.event {
        log::Event::SessionStart { levers, .. } => levers
            .as_ref()
            .and_then(|levers| levers.get(tool_loop::APPROVAL))
            .is_some_and(|word| word != diet::drive::regimen::UNDECLARED),
        _ => false,
    });
    if !runs {
        return Ok(None);
    }
    let policy = IsolationPolicy::from_regimen(&read)
        .map_err(|why| format!("{regimen_path}: its isolation policy: {why}"))?;
    // Each decision once: a yes to everything stands on the line of each call
    // after it, with its `decided_at`.
    let mut decided = std::collections::BTreeSet::new();
    let mut counts = tool_loop::Counts::default();
    for line in lines {
        let log::Event::ToolCall {
            approval, reason, ..
        } = &line.event
        else {
            continue;
        };
        if *reason == Some(log::ToolRefusal::Declined) {
            counts.declined += 1;
        }
        let Some(log::Approval {
            scope,
            decided_at: Some(at),
            ..
        }) = approval
        else {
            continue;
        };
        if !decided.insert((scope.tag(), *at)) {
            continue;
        }
        match scope {
            log::ApprovalScope::Once => counts.once += 1,
            // The second is one for the whole project, in a log up to v60.
            log::ApprovalScope::Session | log::ApprovalScope::Workspace => counts.session += 1,
            log::ApprovalScope::Preseeded | log::ApprovalScope::Off => {}
        }
    }
    let mut receipt = tool_loop::receipt(counts, &policy, &BTreeMap::new());
    let mut missing = vec![(
        "reference_modified",
        "it compares the writable directories with a baseline taken at the session's start, \
         which the log does not hold",
    )];
    if policy.isolation == isolation::Isolation::Sandbox {
        missing.push((
            "tmpdir",
            "the session's own TMPDIR was made at its start and is not logged",
        ));
    }
    if let Value::Object(fields) = &mut receipt {
        for (key, _) in &missing {
            fields.remove(*key);
        }
    }
    Ok(Some((receipt, missing)))
}

fn mcp_usage() -> String {
    String::from(
        "usage: diet-drive mcp [--url http://HOST:PORT] [--auth-file FILE] [--config FILE]\n\
         An MCP server on standard input and output (JSON-RPC 2.0, one message a\n\
         line) whose tools drive one `diet-drive serve`: the one at --url -- its\n\
         `listening` -- with the credential in --auth-file (`user:password`), or\n\
         one its `start` tool launches from a profile in the per-user config\n\
         (--config, else $XDG_CONFIG_HOME/discipline/drive.toml). Each tool\n\
         returns serve's status and body; `stop` ends the session and the serve\n\
         it started.\n",
    )
}

/// `diet-drive mcp` (#758): the MCP server over a running serve.
fn mcp(args: &[String]) -> ExitCode {
    let mut url = None;
    let mut auth_file = None;
    let mut config = None;
    let mut rest = args.iter();
    while let Some(flag) = rest.next() {
        let value = rest.next();
        match (flag.as_str(), value) {
            ("--url", Some(value)) => url = Some(value.clone()),
            ("--auth-file", Some(value)) => auth_file = Some(value.clone()),
            ("--config", Some(value)) => config = Some(std::path::PathBuf::from(value)),
            _ => {
                eprint!("{}", mcp_usage());
                return ExitCode::from(EXIT_USAGE);
            }
        }
    }
    let credential = match auth_file
        .as_deref()
        .map(diet::drive::mcp::credential_in)
        .transpose()
    {
        Ok(credential) => credential,
        Err(why) => {
            eprintln!("diet-drive mcp: {why}");
            return ExitCode::from(EXIT_INPUT);
        }
    };
    let serve = match url
        .as_deref()
        .map(|url| diet::drive::mcp::Serve::new(url, credential.as_deref()))
        .transpose()
    {
        Ok(serve) => serve,
        Err(why) => {
            eprintln!("diet-drive mcp: {why}");
            return ExitCode::from(EXIT_USAGE);
        }
    };
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(why) => {
            eprintln!("diet-drive mcp: cannot find this program to start serve: {why}");
            return ExitCode::from(EXIT_HALT);
        }
    };
    let config =
        config.or_else(|| diet::drive::profile::default_path(|name| std::env::var_os(name)));
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let mut driver = diet::drive::mcp::Driver::new(serve, exe, config, home);
    match diet::drive::mcp::run(
        &mut driver,
        std::io::stdin().lock(),
        std::io::stdout().lock(),
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("diet-drive mcp: {why}");
            ExitCode::from(EXIT_OUTPUT)
        }
    }
}

fn models_usage() -> String {
    String::from(
        "usage: diet-drive models --endpoint URL [--key-file FILE] [--header-file FILE]\n\
         The models that the OpenAI-compatible server at URL lists, as one JSON line:\n\
         {\"ok\": true, \"models\": [{\"id\": \"my-model\", \"context\": 262144,\n\
         \"session\": 131072}]}, `context` its context window in tokens, or null where\n\
         the server gives none, and `session` the one that a session takes when no\n\
         --context-window names another. URL is the server's base URL\n\
         (http://localhost:8000/v1). --key-file names a file\n\
         holding its key, and --header-file one of `Name: value` lines to send, as for\n\
         `diet-drive serve`. When there is no list it exits 1 and prints\n\
         {\"ok\": false, \"error\": WHY, \"kind\": KIND}, KIND being unreachable,\n\
         refused (the key) or not-a-model-server.\n",
    )
}

/// `diet-drive models`: what the server at `--endpoint` lists, as one JSON
/// line whose shape the desktop shell reads.
fn models(args: &[String]) -> ExitCode {
    if asks_for_help(args) {
        print!("{}", models_usage());
        return ExitCode::SUCCESS;
    }
    let mut endpoint = None;
    let mut key_file = None;
    let mut header_file = None;
    let mut rest = args.iter();
    while let Some(flag) = rest.next() {
        match (flag.as_str(), rest.next()) {
            ("--endpoint", Some(value)) => endpoint = Some(value.clone()),
            ("--key-file", Some(value)) => key_file = Some(value.clone()),
            ("--header-file", Some(value)) => header_file = Some(value.clone()),
            _ => {
                eprint!("{}", models_usage());
                return ExitCode::from(EXIT_USAGE);
            }
        }
    }
    let Some(endpoint) = endpoint else {
        eprint!("{}", models_usage());
        return ExitCode::from(EXIT_USAGE);
    };
    let (line, code) = own_server::listing(models_at(
        &endpoint,
        (key_file.as_deref(), header_file.as_deref()),
    ));
    println!("{line}");
    ExitCode::from(code)
}

/// The models at `endpoint`, asked with the key and the headers in `files`.
fn models_at(
    endpoint: &str,
    files: (Option<&str>, Option<&str>),
) -> Result<Vec<own_server::Model>, (own_server::NoList, String)> {
    let endpoint = Endpoint::parse(endpoint).map_err(|why| {
        (
            own_server::NoList::Unreachable,
            if why == EndpointError::Credentials {
                format!("The address cannot be used: {why}.")
            } else {
                format!(
                    "{} is not an address that a server can have ({why}), so give one such as \
                     http://localhost:8000/v1.",
                    printable(endpoint)
                )
            },
        )
    })?;
    // A proxy, a key or a header that cannot be used: nothing was sent, so no
    // server refused it.
    let transport = to_own_server(HttpStream::new(endpoint))
        .and_then(|transport| credentialed(transport, files))
        .map_err(|why| (own_server::NoList::Unreachable, format!("{why}.")))?;
    own_server::models(&transport)
}

fn mcp_tools_usage() -> String {
    String::from(
        "usage: diet-drive mcp-tools --mcp FILE [--worktree DIR] [--context-window N]\n\
         The tools of the MCP servers that FILE names, as one JSON line. It starts each\n\
         server as `diet-drive serve --mcp FILE` does, lists its tools and ends it:\n\
         {\"ok\": true, \"servers\": [{\"name\": \"notes\", \"program\": \"notes-mcp\",\n\
         \"program_version\": \"1.2.3\", \"tools\": [\"mcp__notes__find\"],\n\
         \"tools_tokens\": 412, \"tools_sha256\": ...}]}, `tools_tokens` being about how many\n\
         tokens the tools add to every request. A server that did not start has `failed`\n\
         in their place, which says why, and `said`, the last lines that it wrote to its\n\
         standard error. `unfilled` lists where the block of a server still has a\n\
         placeholder, such as ${TOKEN}: `env.NAME`, `args`, `command` or `cwd`.\n\
         It waits ten minutes at most, since a server may have to be downloaded first,\n\
         or may ask you to sign in in your browser. `late` names those that had not\n\
         answered when the waiting ended. FILE may be an input that stays open, with a\n\
         NUL after the block. The waiting then ends when that input does.\n\
         A `cwd` in FILE counts from DIR, the project folder. With N, the\n\
         context window of the model in tokens, the line has `room`: about how many tokens\n\
         of tools it has room for beside the rest of a request. When the tools take more,\n\
         `crowded` says so, and `serve` starts no session with them. When FILE\n\
         names no servers it exits 1 and prints {\"ok\": false, \"error\": WHY}, with `at`\n\
         when it is no JSON: how many UTF-16 units of it stand before the place where it\n\
         breaks.\n",
    )
}

/// `diet-drive mcp-tools`: what the MCP servers of a block offer (#1184), as
/// one JSON line, which the desktop shell's setup page shows.
fn mcp_tools(args: &[String]) -> ExitCode {
    let (mut file, mut worktree, mut window) = (None, None, None);
    for flag in args.chunks(2) {
        let known = match flag {
            [name, value] if name == "--mcp" => file.replace(value).is_none(),
            [name, value] if name == "--worktree" => {
                worktree.replace(std::path::Path::new(value)).is_none()
            }
            [name, value] if name == "--context-window" => {
                window = value.parse::<u64>().ok().filter(|tokens| *tokens > 0);
                window.is_some()
            }
            _ => false,
        };
        if !known {
            eprint!("{}", mcp_tools_usage());
            return ExitCode::from(EXIT_USAGE);
        }
    }
    let Some(file) = file else {
        eprint!("{}", mcp_tools_usage());
        return ExitCode::from(EXIT_USAGE);
    };
    let read = match block_in(file) {
        Ok((text, input)) => diet::drive::mcp_servers::named(&text).map(|named| (named, input)),
        Err(why) => Err(format!("{file} cannot be read: {why}.").into()),
    };
    let (named, input) = match read {
        Ok(read) => read,
        Err(diet::drive::mcp_servers::Unread { why, at }) => {
            let mut line = BTreeMap::from([
                ("ok".to_owned(), Value::Boolean(false)),
                ("error".to_owned(), Value::String(why)),
            ]);
            let at = at.and_then(|at| i64::try_from(at).ok());
            line.extend(at.map(|at| ("at".to_owned(), Value::Integer(at))));
            return printed(line, EXIT_INPUT);
        }
    };
    let sizes = window.map(|window| Ok((window, room_in_a_session(window, worktree)?)));
    let started = started_mcp_servers(&named, worktree, Some(&no_longer_waited_for(input)));
    let (servers, sizes) = match (started, sizes.transpose()) {
        (Ok(servers), Ok(sizes)) => (servers, sizes),
        (Err(why), _) | (_, Err(why)) => return fail(EXIT_HALT, &why),
    };
    servers.end();
    servers.until_ended();
    let listed = servers.logged();
    let listed = listed
        .iter()
        .zip(&named)
        .map(|(server, named)| {
            let mut listed = diet::formats::log::mcp_server_value(server);
            let unfilled: Vec<Value> = named.unfilled().into_iter().map(Value::String).collect();
            if let Value::Object(listed) = &mut listed
                && !unfilled.is_empty()
            {
                listed.insert("unfilled".to_owned(), Value::Array(unfilled));
            }
            listed
        })
        .collect();
    let mut line = BTreeMap::from([
        ("ok".to_owned(), Value::Boolean(true)),
        ("servers".to_owned(), Value::Array(listed)),
    ]);
    let late = servers.late().map(|name| Value::String(name.to_owned()));
    let late: Vec<Value> = late.collect();
    if !late.is_empty() {
        line.insert("late".to_owned(), Value::Array(late));
    }
    if let Some((window, room)) = sizes {
        let tokens = i64::try_from(room).unwrap_or(i64::MAX);
        line.insert("room".to_owned(), Value::Integer(tokens));
        let crowded = servers.crowding(window, room);
        line.extend(crowded.map(|why| ("crowded".to_owned(), Value::String(why))));
    }
    printed(line, 0)
}

/// What a block of MCP servers is read from.
type Input = std::io::BufReader<std::fs::File>;

/// The block in `file`. After a NUL, the one who gives it holds the input open for
/// as long as they wait for the answer, as the desktop app does: that input is given
/// back too, for [`no_longer_waited_for`].
fn block_in(file: &str) -> std::io::Result<(String, Option<Input>)> {
    let mut input = Input::new(std::fs::File::open(file)?);
    let (text, held) = text_in(&mut input, &[0])?;
    Ok((text, held.then_some(input)))
}

/// What `input` holds up to the first byte that is one of `ends`, and whether that
/// is a NUL. The one who gives the text then holds the input open for as long as they
/// want what they asked for ([`once_ended`]).
fn text_in(input: impl std::io::BufRead, ends: &[u8]) -> std::io::Result<(String, bool)> {
    let mut text = Vec::new();
    for byte in input.bytes() {
        let byte = byte?;
        text.push(byte);
        if ends.contains(&byte) {
            break;
        }
    }
    let held = text.pop_if(|last| *last == 0).is_some();
    let text = String::from_utf8(text).map_err(std::io::Error::other)?;
    Ok((text, held))
}

/// Do `then` once `input`, which was held open, has ended. It also ends with the
/// program that held it, however that ends.
fn once_ended(
    mut input: impl std::io::Read + Send + 'static,
    then: impl FnOnce() + Send + 'static,
) {
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut input, &mut std::io::sink());
        then();
    });
}

/// Whether the person who tries the servers has stopped waiting: the `input` that
/// was held open for them has ended.
fn no_longer_waited_for(input: Option<Input>) -> impl Fn() -> bool + Sync {
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    let stopped = std::sync::Arc::new(AtomicBool::new(false));
    if let Some(input) = input {
        let stopped = std::sync::Arc::clone(&stopped);
        once_ended(input, move || stopped.store(true, Relaxed));
    }
    move || stopped.load(Relaxed)
}

/// About how many tokens of tools a session has room for
/// ([`session::room_for_tools`]) that `serve` starts for the project folder
/// `worktree`, with the built-in regimen and a context window of `window` tokens.
fn room_in_a_session(window: u64, worktree: Option<&std::path::Path>) -> Result<u64, String> {
    let built_in = own_server::BUILT_IN;
    let (regime, read) = registered_regime(built_in, None, Some(window), (None, false))?;
    let interview = serving_interview(Some(built_in), Some(&regime))?;
    let regimen = regimen::parse(&read.regimen).map_err(|why| format!("{built_in}: {why:?}"))?;
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let instructions = worktree.map_or_else(Vec::new, |tree| {
        diet::drive::instructions::discover(tree, home.as_deref())
    });
    let system = session::primed(own_server::HEAD, session::priming(&regimen));
    let system = diet::drive::instructions::into_system(&system, &instructions);
    let mut shape = trunk(
        String::new(),
        system,
        read.output_cap.0,
        SamplerCard::empty(),
        None,
    );
    shape.limits.context_window = Some(window);
    let timeout = tool_loop::bash_timeout_ms(&regimen);
    shape.tools = tool_loop::ToolSurface::Standard.tools_timed(true, timeout);
    Ok(session::room_for_tools(&shape, interview.as_ref()).unwrap_or_default())
}

fn check_usage() -> String {
    String::from(
        "usage: diet-drive check --profile NAME [--config FILE]\n\
         \x20      diet-drive check --endpoint URL --model NAME --head FILE [serve's flags]\n\
         \x20      diet-drive check --endpoint URL --model NAME --worktree DIR [serve's flags]\n\
         The first-run check (#717), on one screen: whether the endpoint answers,\n\
         whether it lists the model, whether the regimen's engine check passes,\n\
         and whether the sandbox is available on this host. Exit 0 when none\n\
         failed, 1 otherwise. It starts nothing and binds nothing.\n",
    )
}

/// `diet-drive check` (#717): the first-run check, its four results one a
/// line -- `ok`, `failed` or `skipped`, and why.
fn check(args: &[String]) -> ExitCode {
    let Some(ServeArgs {
        endpoint,
        model,
        key_file,
        header_file,
        regimen_file,
        max_output_tokens,
        ..
    }) = serve_args(args)
    else {
        eprint!("{}", check_usage());
        return ExitCode::from(EXIT_USAGE);
    };
    let mut failed = false;
    let mut said = |what: &str, result: Result<String, String>| {
        let (word, why) = match result {
            Ok(why) if why.starts_with("skipped") => ("skipped", why),
            Ok(why) => ("ok", why),
            Err(why) => {
                failed = true;
                ("failed", why)
            }
        };
        println!("{what:<9}{word:<9}{why}");
    };
    let at = printable(&endpoint);
    let transport = match Endpoint::parse(&endpoint) {
        Ok(parsed) => {
            let transport = HttpStream::new(parsed.for_chat());
            // As serve reaches it: over TLS, on the system's authorities too.
            let own = regimen_file.as_deref().is_some_and(|path| {
                registered_regime(path, None, None, (None, false))
                    .is_ok_and(|(regime, _)| on_own_server(&regime))
            });
            if own {
                to_own_server(transport)
            } else {
                Ok(transport)
            }
            .and_then(|transport| {
                credentialed(transport, (key_file.as_deref(), header_file.as_deref()))
            })
        }
        Err(why) => Err(format!("{at} is not an endpoint: {why}")),
    };
    // The endpoint, and the models it lists beside its chat requests.
    let list = transport.as_ref().map_or_else(
        |_| String::new(),
        |transport| transport.endpoint().models_path(),
    );
    let asked = printable(&list);
    let listed = transport
        .as_ref()
        .map_err(Clone::clone)
        .and_then(|transport| {
            transport
                .get(
                    &list,
                    std::time::Instant::now() + std::time::Duration::from_secs(10),
                )
                .map_err(|why| format!("{at} did not answer GET {asked}: {why}"))
        });
    said(
        "endpoint",
        match (&listed, &transport) {
            // It answered, and will answer no request sent with this key.
            (Ok(reply), Ok(transport)) if matches!(reply.status, 401 | 403) => Err(
                diet::client::compatible::refused_key(reply.status, transport.is_keyed()),
            ),
            (Ok(reply), _) => Ok(format!("{at} answered GET {asked} {}", reply.status)),
            (Err(why), _) => Err(why.clone()),
        },
    );
    said("model", model_listed(&listed, &model));
    // The regimen's engine check, as serve runs it before it binds.
    said(
        "engine",
        match regimen_file.as_deref() {
            None => Ok("skipped: no regimen names a substrate to check".to_owned()),
            Some(path) => registered_regime(path, max_output_tokens, None, (None, false)).and_then(
                |(regime, _)| {
                    let id = regime.substrates[0].id.clone();
                    let transport = transport.as_ref().map_err(Clone::clone)?;
                    diet::drive::engine::check_served(transport, &id)
                        .map(|passed| format!("`{id}`: {}", passed.identity.tag()))
                },
            ),
        },
    );
    said("sandbox", sandbox_available(regimen_file.as_deref()));
    if failed {
        ExitCode::from(EXIT_INPUT)
    } else {
        ExitCode::SUCCESS
    }
}

/// Whether `listed` -- the endpoint's `GET /v1/models` -- lists `model`
/// (#717).
fn model_listed(
    listed: &Result<diet::client::transport::HttpReply, String>,
    model: &str,
) -> Result<String, String> {
    match listed {
        Err(_) => Err("nothing to list it: the endpoint did not answer".to_owned()),
        Ok(reply) if reply.status != 200 => Err(format!(
            "the model list answered {}, listing nothing",
            reply.status
        )),
        Ok(reply) => {
            let ids: Vec<String> = serde_json::from_str::<serde_json::Value>(&reply.body)
                .ok()
                .and_then(|body| body.get("data").and_then(|data| data.as_array()).cloned())
                .unwrap_or_default()
                .iter()
                .filter_map(|entry| entry.get("id").and_then(|id| id.as_str()))
                .map(str::to_owned)
                .collect();
            if ids.iter().any(|id| id == model) {
                Ok(format!("`{model}` is listed"))
            } else {
                Err(format!(
                    "`{model}` is not among the {} it lists: {}",
                    ids.len(),
                    ids.join(", ")
                ))
            }
        }
    }
}

/// Whether the sandbox opens on this host (#717): the regimen's policy
/// when it confines, else the default one, opened as serve opens it --
/// Seatbelt's profile run once.
fn sandbox_available(regimen_file: Option<&str>) -> Result<String, String> {
    let policy = regimen_file
        .and_then(isolation_policy_of)
        .filter(|policy| policy.isolation == isolation::Isolation::Sandbox)
        .unwrap_or_else(IsolationPolicy::merged_usr);
    isolation::open(&policy)
        .map(|_| {
            let mechanism = match isolation::Platform::here() {
                isolation::Platform::MacOs => "Seatbelt",
                isolation::Platform::Linux => "bubblewrap",
                isolation::Platform::Other => "none",
            };
            format!("available on this host: {mechanism}")
        })
        .map_err(|why| why.to_string())
}

/// `args` with a profile as the flags it stands for (#717), for `serve`
/// and `check`, before the re-exec: the config is found under this
/// environment, and the re-exec reads the regimen the profile names.
fn with_profile_flags(args: &mut Vec<String>) -> Result<(), ExitCode> {
    if !matches!(args.first().map(String::as_str), Some(SERVE | CHECK)) || asks_for_help(&args[1..])
    {
        return Ok(());
    }
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let config = diet::drive::profile::default_path(|name| std::env::var_os(name));
    match diet::drive::profile::with_profile(&args[1..], config, home.as_deref()) {
        Ok(rest) => {
            args.splice(1.., rest).for_each(drop);
            Ok(())
        }
        Err(why) => Err(fail(EXIT_INPUT, &format!("--profile: {why}"))),
    }
}

/// `diet-drive levers`: every lever a regimen may bind, from the doc comment
/// beside each key (`diet::levers`). With `--in FILE...`, which of those
/// regimens bind each lever, which levers none of them binds, and which of
/// their keys no module declares. Exits 1 when a key is declared by no
/// module.
fn levers(args: &[String]) -> ExitCode {
    let Some((flag, files)) = args.split_first() else {
        print!("{}", diet::levers::listing());
        return ExitCode::SUCCESS;
    };
    if flag != "--in" || files.is_empty() {
        eprintln!("usage: diet-drive levers [--in REGIMEN.toml ...]");
        return ExitCode::from(EXIT_USAGE);
    }
    let mut read = Vec::new();
    for file in files {
        let text = match std::fs::read_to_string(file) {
            Ok(text) => text,
            Err(why) => return fail(EXIT_INPUT, &format!("{file}: {why}")),
        };
        match diet::formats::regimen::parse(&text) {
            Ok(regimen) => read.push((file.as_str(), regimen)),
            Err(why) => return fail(EXIT_INPUT, &format!("{file}: {why}")),
        }
    }
    let sorted = diet::levers::bound(read.iter().map(|(name, regimen)| (*name, regimen)));
    print!("{}", sorted.report());
    if sorted.undeclared.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(EXIT_INPUT)
    }
}

/// `serve`, `replay`, `check` or `mcp-tools`, run, when `args` names one.
fn subcommand(args: &[String]) -> Option<ExitCode> {
    if args.first().map(String::as_str) == Some(SERVE) {
        if asks_for_help(&args[1..]) {
            print!("{}", serve_usage());
            return Some(ExitCode::SUCCESS);
        }
        return Some(serve(&args[1..]));
    }
    if args.first().map(String::as_str) == Some(REPLAY) {
        return Some(replay(&args[1..]));
    }
    if args.first().map(String::as_str) == Some(CHECK) {
        if asks_for_help(&args[1..]) {
            print!("{}", check_usage());
            return Some(ExitCode::SUCCESS);
        }
        return Some(check(&args[1..]));
    }
    if args.first().map(String::as_str) == Some(MCP_TOOLS) {
        if asks_for_help(&args[1..]) {
            print!("{}", mcp_tools_usage());
            return Some(ExitCode::SUCCESS);
        }
        return Some(mcp_tools(&args[1..]));
    }
    None
}

/// The requests substrate `id`'s server batches at once: its registry
/// entry's `served_max_batch_size`, when declared.
fn served_batch(id: &str) -> Option<usize> {
    diet::drive::regimen::served_batch(id)
}

#[allow(clippy::too_many_lines)]
fn main() -> ExitCode {
    // FIRST, before any thread: a sandboxed command can read this process's
    // environment and argv (`KERN_PROCARGS2`), so the drive re-executes
    // itself holding only what a command is given anyway (#299, ruling
    // 5983673467, H(1)). The endpoint's key is never in either; serve reads
    // it from `--key-file` after this.
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    // The MCP server runs no command, so it is not re-executed: it keeps
    // the environment a profile is found in, and the serve it starts
    // re-executes itself (#717).
    if args.first().map(String::as_str) == Some(MCP) {
        if asks_for_help(&args[1..]) {
            print!("{}", mcp_usage());
            return ExitCode::SUCCESS;
        }
        return mcp(&args[1..]);
    }
    // Nor is what a server of a session runs under (#1184): its environment is
    // the one that the server is given.
    // Nor does the scenario runner: the serve it starts re-executes itself,
    // and the assembler it hands to runs with the environment it was given.
    match args.first().map(String::as_str) {
        Some(MCP_GUARD) => return ExitCode::from(diet::drive::mcp_link::guard(&args[1..])),
        Some(SCENARIO) => return scenario(&args[1..]),
        Some(LEVERS) => return levers(&args[1..]),
        Some(MODELS) => return models(&args[1..]),
        Some(PAIR) => return pair(&args[1..]),
        Some(ARMS) => return arms(&args[1..]),
        Some(TABLE) => return table(&args[1..]),
        _ => {}
    }
    // Nor do the offline readers of a log: the record's projection and the
    // operator script.
    if let Some(code) = offline(&args) {
        return code;
    }
    if let Err(refused) = with_profile_flags(&mut args) {
        return refused;
    }
    if std::env::var_os(isolation::SCRUBBED).is_none() {
        return scrubbed(&args);
    }
    if let Some(done) = subcommand(&args).inspect(|_| isolation::remove_own()) {
        return done;
    }
    if args
        .first()
        .is_some_and(|first| first == "--help" || first == "-h")
    {
        print!("{}", usage());
        return ExitCode::SUCCESS;
    }
    let (Some(regimen_path), Some(worktree), Some(out_path)) =
        (args.first(), args.get(1), args.get(2))
    else {
        eprint!("{}", usage());
        return ExitCode::from(EXIT_USAGE);
    };
    if args.len() > 4 {
        eprint!("{}", usage());
        return ExitCode::from(EXIT_USAGE);
    }

    let (regime, isolation_policy, meditation_policy) =
        match declared(regimen_path, args.get(3).is_some()) {
            Ok(three) => three,
            Err((code, why)) => return fail(code, &why),
        };
    let confinement = match isolation::open(&isolation_policy) {
        Ok(confinement) => confinement,
        Err(why) => return fail(EXIT_HALT, &why.to_string()),
    };
    // Absolute, because `Confinement::run` refuses a relative working tree --
    // it is resolved once by the harness and again inside a sandbox -- and
    // because the record should not depend on where the operator stood.
    let worktree = match std::path::absolute(worktree) {
        Ok(path) if path.is_dir() => path,
        Ok(path) => {
            return fail(
                EXIT_INPUT,
                &format!("{} is not a directory that exists", path.display()),
            );
        }
        Err(why) => return fail(EXIT_INPUT, &format!("{worktree} is not a path: {why}")),
    };

    // The output path is claimed BEFORE anything runs. Validated last, a
    // drive against an unwritable path made six inference calls, ran both
    // commands into the working tree, and then exited -- reporting a code
    // whose documented meaning is "could not start" for a session that ran to
    // completion, which a census keyed on it would miscount.
    if let Err(why) = std::fs::write(out_path, "") {
        return fail(
            EXIT_OUTPUT,
            &format!("{out_path} cannot be written, and nothing has run: {why}"),
        );
    }

    let script = canned::script(regime);
    // `held` is not an unused binding: dropping the stub stops its serving
    // thread, and a canned server that stopped mid-drive would reach the
    // client as a substrate that hung up. It lives as long as the run does.
    let (held, endpoint) = match answering(args.get(3)) {
        Ok(pair) => pair,
        Err((code, why)) => return fail(code, &why),
    };
    let client = Client::new(
        Http::new(endpoint),
        Serving {
            // Declared, and declared as one: this program makes one call at a
            // time, and a throughput number taken from it carries that.
            concurrency: Concurrency::Declared(1),
            dialect: Dialect::llama_cpp(),
        },
    );

    let driven = run(
        &script,
        &Gym {
            client: &client,
            shape: shape(&script.regime),
            confinement: &confinement,
            isolation: &isolation_policy,
            worktree: &worktree,
            meditation: meditation_policy,
        },
    );

    let written = match driven {
        Err(halt) => fail(EXIT_HALT, &halt.to_string()),
        Ok(drive) => written(&drive, out_path),
    };
    drop(held);
    written
}

/// Everything the regimen at `path` declares that a drive needs.
fn declared(
    path: &str,
    endpoint_given: bool,
) -> Result<(Regime, IsolationPolicy, MeditationPolicy), (u8, String)> {
    let text = std::fs::read_to_string(path)
        .map_err(|why| (EXIT_INPUT, format!("{path} could not be read: {why}")))?;
    let regimen = regimen::parse(&text)
        .map_err(|why| (EXIT_INPUT, format!("{path} is not a regimen: {why:?}")))?;
    let regime = regime_of(&regimen, endpoint_given)
        .and_then(diet::drive::regimen::dogma_in_force)
        .map_err(|why| (EXIT_INPUT, why))?;
    // `regime_of` refused above already if an endpoint was given, so a regime
    // that reaches here is always about to run against this program's own
    // canned server. That server renders no chat template -- no effort level
    // to instruct it with and no think block for a budget to cap -- so a
    // reasoning control declared against it is a control nothing applies,
    // and driving it anyway does not fail cleanly: the kwarg-delivery
    // negative control makes an extra call the canned script never budgeted
    // for, consumes the first turn's answer, and the drive halts on turn
    // three blaming the wrong lane. Refused here, named for what it is,
    // rather than reached as that misattributed halt.
    if regime
        .substrates
        .iter()
        .any(|substrate| substrate.reasoning_control.is_some())
    {
        return Err((
            EXIT_INPUT,
            "the regimen declares `[reasoning]`, and this program only ever runs its own \
             canned server, which renders no chat template and has no think block for a \
             budget to cap -- a reasoning control here is a control nothing applies. \
             Supported once a real endpoint's substrate identity is resolvable; until then, \
             an endpoint given is refused above for the same missing-identity reason, and a \
             canned run declaring one is refused here"
                .to_owned(),
        ));
    }
    let isolation_policy = IsolationPolicy::from_regimen(&regimen)
        .map_err(|why| (EXIT_INPUT, format!("its isolation policy: {why}")))?;
    let meditation_policy = MeditationPolicy::from_regimen(&regimen)
        .map_err(|why| (EXIT_INPUT, format!("its meditation policy: {why:?}")))?;
    Ok((regime, isolation_policy, meditation_policy))
}

/// The server this run calls, and the stub serving it when that is this
/// program.
///
/// The stub comes back so the caller can hold it: dropped, it stops the
/// serving thread, and a canned server that stopped mid-drive would look like
/// a substrate that hung up.
fn answering(given: Option<&String>) -> Result<(Option<Stub>, Endpoint), (u8, String)> {
    let (served, url) = if let Some(endpoint) = given {
        (None, endpoint.clone())
    } else {
        let stub = Stub::serving_with_props(canned::acts(), &canned::build_info())
            .map_err(|why| (EXIT_HALT, format!("the canned server did not bind: {why}")))?;
        let url = stub.url();
        (Some(stub), url)
    };
    let endpoint = Endpoint::parse(&url).map_err(|why| {
        (
            EXIT_INPUT,
            format!("`{}` is not an endpoint: {why:?}", printable(&url)),
        )
    })?;
    Ok((served, endpoint))
}

/// Write the record and the product, and report where they went.
fn written(drive: &diet::drive::Drive, out_path: &str) -> ExitCode {
    if let Err(why) = std::fs::write(out_path, &drive.rendered) {
        return fail(
            EXIT_OUTPUT,
            &format!("{out_path} could not be written: {why}"),
        );
    }
    // Beside it, because the summary's `product_sha256` is a digest OF
    // something and a digest of a file nobody wrote is a digest nobody can
    // check. `sha256sum` on this file is the whole audit.
    let product_path = format!("{out_path}.product");
    if let Err(why) = std::fs::write(&product_path, &drive.product) {
        return fail(
            EXIT_OUTPUT,
            &format!("{product_path} could not be written: {why}"),
        );
    }
    let count = |many: usize| Value::Integer(i64::try_from(many).unwrap_or(-1));
    let mut out = String::new();
    json::render(
        &Value::Object(
            [
                ("ok".to_owned(), Value::Boolean(true)),
                ("record".to_owned(), Value::String(out_path.to_owned())),
                ("product".to_owned(), Value::String(product_path)),
                ("events".to_owned(), count(drive.record.events.len())),
                ("meditations".to_owned(), count(drive.meditations.len())),
                ("unspellable".to_owned(), count(drive.unspellable.len())),
                (
                    "uncaptured".to_owned(),
                    Value::Array(drive.uncaptured.iter().map(census).collect()),
                ),
                // Every audit, because none of them was folded: the verdict
                // grammar is not built. Reported as a count rather than
                // silently absent, so a reader of this line knows a meditation's
                // ask was put and its answer not read.
                ("audits_unread".to_owned(), count(drive.audits.len())),
                // The cache census (#79). BESIDE the record, not in it: the
                // `expected` register needs an inter-call gap and record v0
                // carries no clock. The half that is in the record --
                // `head_sha256` per request, and the `prefix.changed` rows --
                // is what makes `mutation` re-derivable from the file alone.
                ("cache".to_owned(), cache(&drive.cache)),
            ]
            .into_iter()
            .collect(),
        ),
        &mut out,
    );
    println!("{out}");
    ExitCode::SUCCESS
}

/// The cache census, in the record's value space.
///
/// **EVERY REGISTER IS RENDERED WHETHER OR NOT IT FIRED.** A census that
/// omitted its empty registers would report a run with three unexplained
/// misses and a run with none in shapes a reader has to compare by absence --
/// and "unexplained" is exactly the register whose disappearance nobody
/// notices. `ttl_undeclared` is named for the same reason: a substrate with no
/// declared lifetime cannot produce an `expected` miss, so a reader seeing
/// everything in `unexplained` deserves to know why.
fn cache(census: &diet::client::cache::Census) -> Value {
    let count = |many: u64| Value::Integer(i64::try_from(many).unwrap_or(-1));
    Value::Object(BTreeMap::from([
        ("hits".to_owned(), count(census.hits)),
        (
            "misses".to_owned(),
            Value::Object(BTreeMap::from([
                ("expected".to_owned(), count(census.expected)),
                ("mutation".to_owned(), count(census.mutation)),
                ("unexplained".to_owned(), count(census.unexplained)),
                ("cold_start".to_owned(), count(census.cold_start)),
            ])),
        ),
        (
            "ttl_undeclared".to_owned(),
            Value::Array(
                census
                    .ttl_undeclared
                    .iter()
                    .map(|id| Value::String(id.clone()))
                    .collect(),
            ),
        ),
        ("unmeasured".to_owned(), count(census.unmeasured)),
    ]))
}

/// One fork's census, in the record's value space.
fn census(one: &diet::drive::Uncaptured) -> Value {
    let count = |many: usize| Value::Integer(i64::try_from(many).unwrap_or(-1));
    Value::Object(BTreeMap::from([
        ("turn".to_owned(), Value::Integer(i64::from(one.turn))),
        ("fork".to_owned(), Value::String(one.fork.clone())),
        ("regions".to_owned(), count(one.regions)),
        ("captured".to_owned(), count(one.captured)),
        // THE OUTCOME, not a `truncated` flag. #94 design point 5 adds a
        // third state -- a fork whose budget was spent inside the think
        // block -- and a boolean would have reported it as `false`, which
        // reads as "the answer is whole" about a fork that produced none.
        (
            "outcome".to_owned(),
            Value::String(one.outcome.tag().to_owned()),
        ),
        // BOTH counts -- ruling 6. Record v0 has one field and it means
        // `touched`; a reader of this line gets the question the record
        // cannot yet ask, which is whether the fork produced anything NEW.
        (
            "entries_touched".to_owned(),
            Value::Integer(i64::from(one.entries_touched)),
        ),
        (
            "entries_created".to_owned(),
            Value::Integer(i64::from(one.entries_created)),
        ),
        (
            "passed_over".to_owned(),
            Value::Array(
                one.passed_over
                    .iter()
                    .map(|tag| Value::String(tag.clone()))
                    .collect(),
            ),
        ),
    ]))
}

/// Write `why` as a structured result and return `code`.
///
/// Structured on the failure path too, because a caller that has to parse an
/// error message is a caller that has re-implemented the format.
fn fail(code: u8, why: &str) -> ExitCode {
    let line = [
        ("ok".to_owned(), Value::Boolean(false)),
        ("error".to_owned(), Value::String(why.to_owned())),
    ];
    printed(line.into_iter().collect(), code)
}

/// Print `line` as one line of JSON, and return `code`.
fn printed(line: BTreeMap<String, Value>, code: u8) -> ExitCode {
    let mut out = String::new();
    json::render(&Value::Object(line), &mut out);
    // Never a panicking print: a reader that closed stdout must not stop the
    // caller from exiting with its code (the log's writer above all).
    let _ = std::io::Write::write_all(&mut std::io::stdout().lock(), format!("{out}\n").as_bytes());
    ExitCode::from(code)
}

/// The request every call is a variation of.
fn shape(regime: &Regime) -> RequestShape {
    RequestShape {
        // Per #68 item 3 the substrate's identity is typed and there is no
        // prose model name to send; this program drives the canned server,
        // which answers whatever it is asked. `regime_of` names the wire model
        // in its refusal for the day a real endpoint is drivable again.
        model: regime.substrates[0].id.clone(),
        cache_prefix: None,
        messages: vec![Message::new(Role::User, "replaced per call")],
        // Nothing pinned. A drive that pinned a sampler setting the regimen
        // declares would be pinning it twice -- once in the regime it records
        // and once on the wire -- and the two could disagree. Pinning from
        // the regimen is a decision the client already has the machinery for
        // and this program does not make on its own.
        sampler: SamplerCard::empty(),
        limits: Limits {
            attempt: std::time::Duration::from_secs(60),
            call: std::time::Duration::from_secs(180),
            max_output_tokens: 512,
            retries: 1,
            context_window: None,
            idle: None,
        },
        grammar: None,
        template_kwargs: std::collections::BTreeMap::new(),
        // NO TOOL SURFACE. The pinned script runs commands under the
        // confinement rather than exposing tools to the model, so a drive
        // here declares none -- which is why #79's tool-reordering
        // attribution is proved at the unit and not end to end. Disclosed
        // rather than left looking like an omission.
        tools: Vec::new(),
    }
}
