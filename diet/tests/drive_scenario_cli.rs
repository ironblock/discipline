//! `diet-drive scenario` (#760): a scenario driven end to end on the canned
//! substrate -- `serve` started as a child, driven over its HTTP API, its
//! log checked against the scenario's expectations.

use std::path::{Path, PathBuf};
use std::process::Command;

const DRIVE: &str = env!("CARGO_BIN_EXE_diet-drive");

/// A regimen's lines for the total refill with nothing asked before it, as
/// `diet/scenarios/canned.toml` has it: each scripted reply answers one
/// request, and a refill leaves no turn.
const TOTAL_REFILL: &str = "meditation_interview = \"off\"\nmeditation_tail_tokens = 0\n\
                            meditation_collapsed_tokens = 0\n";

/// The repository root: where `diet-drive scenario` resolves `scripts/`.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the crate sits in the repository")
        .to_path_buf()
}

/// A fresh directory for one test.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "diet-scenario-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("after the epoch")
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// A scenario file in `dir` whose header names the canned regimen and the
/// floor's head by absolute path, then `body`'s lines.
fn scenario(dir: &Path, name: &str, body: &str) -> PathBuf {
    let root = root();
    let header = serde_json::json!({
        "scenario": name,
        "regimen": root.join("diet/scenarios/canned.toml"),
        "head": root.join("diet/drive/heads/floor.md"),
    });
    let path = dir.join(format!("{name}.jsonl"));
    std::fs::write(&path, format!("{header}\n{body}")).expect("the scenario");
    path
}

/// Run `diet-drive scenario <file> --out <out> --no-assemble`: its exit
/// code and its last stdout line, as JSON.
fn run(file: &Path, out: &Path) -> (Option<i32>, serde_json::Value) {
    let ran = Command::new(DRIVE)
        .current_dir(root())
        .args(["scenario"])
        .arg(file)
        .arg("--out")
        .arg(out)
        .arg("--no-assemble")
        .output()
        .expect("diet-drive runs");
    let stdout = String::from_utf8_lossy(&ran.stdout);
    let last = stdout.lines().last().unwrap_or("");
    let said = serde_json::from_str(last).unwrap_or_else(|_| {
        panic!(
            "not JSON: {stdout}\nstderr: {}",
            String::from_utf8_lossy(&ran.stderr)
        )
    });
    (ran.status.code(), said)
}

/// A scenario that asks once and expects the turn to settle `final`
/// passes: exit 0, `ok`, the replies' digest named, and the log and the
/// record written under `--out`.
#[test]
fn a_scenario_on_the_canned_substrate_passes_and_names_its_replies() {
    let dir = scratch("passes");
    let file = scenario(
        &dir,
        "smoke",
        concat!(
            r#"{"reply":{"when":"hello there","text":"Hello."}}"#,
            "\n",
            r#"{"step":"ask","text":"hello there"}"#,
            "\n",
            r#"{"step":"end"}"#,
            "\n",
            r#"{"expect":"turn.settled","where":{"reason":"final"}}"#,
            "\n",
        ),
    );
    let out = dir.join("out");
    let (code, said) = run(&file, &out);
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(said["ok"], true, "{said}");
    assert_eq!(said["scenario"], "smoke");
    assert_eq!(said["substrate"], "canned-scenario");
    assert_eq!(said["replies_sha256"].as_str().map(str::len), Some(64));
    assert!(out.join("session.log").is_file(), "{said}");
    assert!(out.join("session.record.jsonl").is_file(), "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// An expectation the log does not meet fails the run, naming it.
#[test]
fn an_unmet_expectation_fails_the_run_naming_it() {
    let dir = scratch("unmet");
    let file = scenario(
        &dir,
        "unmet",
        concat!(
            r#"{"reply":{"text":"Hello."}}"#,
            "\n",
            r#"{"step":"ask","text":"hi"}"#,
            "\n",
            r#"{"step":"end"}"#,
            "\n",
            r#"{"expect":"meditation.held"}"#,
            "\n",
        ),
    );
    let (code, said) = run(&file, &dir.join("out"));
    assert_eq!(code, Some(1), "{said}");
    assert_eq!(said["ok"], false);
    assert!(
        said["unmet"].to_string().contains("meditation.held"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A request no reply answers fails the run, naming the request's last
/// message -- never answered with something generic.
#[test]
fn a_request_no_reply_answers_fails_the_run_naming_it() {
    let dir = scratch("unmatched");
    let file = scenario(
        &dir,
        "unmatched",
        concat!(
            r#"{"reply":{"when":"something else","text":"Hello."}}"#,
            "\n",
            r#"{"step":"ask","text":"an ask nobody wrote a reply for"}"#,
            "\n",
            r#"{"step":"end"}"#,
            "\n",
        ),
    );
    let (code, said) = run(&file, &dir.join("out"));
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said["unmatched"]
            .to_string()
            .contains("an ask nobody wrote a reply for"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The operator's gestures as steps (the app audit's page walk, F20): one
/// serve refuses fails its step, naming the refusal -- here a second wrap
/// of a result the first already wraps. So does a question that serve takes
/// while a turn runs and refuses at its end, because the turn left nothing to
/// ask about: the server is at its limit for a second, and then it fails.
#[test]
fn a_gesture_serve_refuses_fails_its_step_naming_the_refusal() {
    let dir = scratch("gesture-refused");
    let root = root();
    std::fs::write(dir.join("notes.md"), "a note\n").expect("the seed");
    let regimen =
        std::fs::read_to_string(root.join("diet/scenarios/gestures.toml")).expect("the regimen");
    let waits_out = "api_retries = 1\napi_retry_after_max_seconds = 5\n\n[limits]\n";
    let regimen = regimen.replace("[limits]\n", waits_out);
    std::fs::write(dir.join("gestures.toml"), regimen).expect("its copy");
    let header = serde_json::json!({
        "scenario": "gesture-refused",
        "regimen": "gestures.toml",
        "head": root.join("diet/drive/heads/floor.md"),
        "seed": {"notes.md": "notes.md"},
    });
    let wrapped_twice = concat!(
        r#"{"reply":{"when":"Read notes.md","text":"Reading it.","calls":[{"id":"call-1","name":"bash","arguments":"{\"command\": \"cat notes.md\"}"}]}}"#,
        "\n",
        r#"{"reply":{"when":"a note","text":"Read it."}}"#,
        "\n",
        r#"{"step":"ask","text":"Read notes.md."}"#,
        "\n",
        r#"{"step":"wrap","call":"call-1","from":{"call":"call-1"},"span":"a note"}"#,
        "\n",
        r#"{"step":"wrap","call":"call-1","from":{"call":"call-1"},"span":"a note"}"#,
        "\n",
        r#"{"step":"end"}"#,
        "\n",
    );
    let asked_about_nothing = concat!(
        r#"{"reply":{"when":"Read notes.md","status":429,"retry_after":1}}"#,
        "\n",
        r#"{"reply":{"when":"Read notes.md","status":500}}"#,
        "\n",
        r#"{"step":"ask","text":"Read notes.md.","wait":false}"#,
        "\n",
        r#"{"step":"fork","text":"What does it say?"}"#,
        "\n",
        r#"{"step":"end"}"#,
        "\n",
    );
    for (name, body, step, refusal) in [
        ("wrapped-twice", wrapped_twice, "step 3", "wrapped-already"),
        ("asked", asked_about_nothing, "step 2", "not-a-source"),
    ] {
        let file = dir.join(format!("{name}.jsonl"));
        std::fs::write(&file, format!("{header}\n{body}")).expect("the scenario");
        let (code, said) = run(&file, &dir.join(name));
        assert_ne!(code, Some(0), "{said}");
        let failure = said["failure"].to_string();
        assert!(failure.contains(step), "{said}");
        assert!(failure.contains(refusal), "{said}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Each question before a call gets the scenario's own answer to it, and the
/// last one where it names no more (#1251). It gets it as it comes: a wait for
/// the turn's end does not end at a question, so none of these is long.
#[test]
fn each_question_before_a_call_has_its_own_answer_as_it_comes() {
    let dir = scratch("asks");
    let root = root();
    let regimen = std::fs::read_to_string(root.join("diet/scenarios/background-wait.toml"))
        .expect("the regimen")
        .replace("approval = \"none\"", "approval = \"ask\"");
    std::fs::write(dir.join("asks.toml"), regimen).expect("its copy");
    let header = serde_json::json!({
        "scenario": "asks",
        "regimen": "asks.toml",
        "head": root.join("diet/drive/heads/floor.md"),
        "approvals": ["decline", "once"],
    });
    let calls = |when: &str, id: &str, command: &str| {
        let arguments = serde_json::json!({ "command": command }).to_string();
        let calls = serde_json::json!([{"id": id, "name": "bash", "arguments": arguments}]);
        serde_json::json!({"reply": {"when": when, "text": "", "calls": calls}}).to_string()
    };
    let lines = [
        header.to_string(),
        calls("Say them", "call-1", "echo first"),
        calls("the user declined it", "call-2", "echo second"),
        calls("second", "call-3", "echo third"),
        r#"{"reply":{"when":"third","text":"Said."}}"#.to_owned(),
        r#"{"step":"ask","text":"Say them."}"#.to_owned(),
        r#"{"step":"end"}"#.to_owned(),
        r#"{"expect":"tool_call","where":{"id":"call-1","outcome":"refused","reason":"declined"}}"#
            .to_owned(),
        r#"{"expect":"tool_call","where":{"id":"call-2","approval.scope":"once"}}"#.to_owned(),
        r#"{"expect":"tool_call","where":{"id":"call-3","approval.scope":"once"}}"#.to_owned(),
    ];
    let file = dir.join("asks.jsonl");
    std::fs::write(&file, lines.join("\n") + "\n").expect("the scenario");
    let out = dir.join("out");
    let (code, said) = run(&file, &out);
    assert_eq!((code, &said["ok"]), (Some(0), &true.into()), "{said}");
    let log = std::fs::read_to_string(out.join("session.log")).expect("the log");
    let last: serde_json::Value =
        serde_json::from_str(log.lines().last().expect("a line")).expect("a log line");
    let took = last["t"].as_u64().expect("its time");
    assert!(took < 20_000, "three questions took {took} ms");
    let _ = std::fs::remove_dir_all(&dir);
}

/// #798: on `canned-scenario-windowed`, whose registry entry declares a
/// context window, a reply reporting a large prompt fires the budget
/// meditation at its turn's end, and a large tool result fires the window
/// meditation inside a later turn, before the trunk's next request -- once
/// the trunk holds a turn it can drop.
#[test]
fn a_windowed_canned_substrate_fires_the_budget_and_the_window_meditations() {
    let dir = scratch("windowed");
    std::fs::write(
        dir.join("windowed.toml"),
        format!(
            "arm = \"rehearsal\"\ndogma_version = 0\n\
             substrate = \"canned-scenario-windowed\"\nsubstrate_reasoning = \"off\"\n\
             substrate_hardware = \"b6bc80e9e8e4bc2342219f064dab89a8d17c02535600b32b84895fc0b9ba6513\"\n\
             isolation = \"none\"\napproval = \"none\"\n\
             interview_warrant = [\"scoping\"]\ncapture_modality = \"fields\"\n{TOTAL_REFILL}\
             max_output_tokens = 512\nmeditation_at_context_fraction = 0.1276\n\
             [limits]\nmax_steps = 4\n[sampler]\ntemperature = 0.6\n"
        ),
    )
    .expect("the regimen");
    let header = serde_json::json!({
        "scenario": "windowed",
        "regimen": "windowed.toml",
        "head": root().join("diet/drive/heads/floor.md"),
    });
    let body = [
        r#"{"reply":{"when":"Scope it","text":"Scoped: one tracker.","prompt_tokens":5000}}"#,
        r#"{"reply":{"when":"The turn has ended","text":"DECISION: one tracker\nPLAN: NONE\nSUPERSEDE: NONE"}}"#,
        r#"{"reply":{"when":"Name it","text":"It is the tracker."}}"#,
        r#"{"reply":{"when":"Print it","text":"Printing.","calls":[{"id":"call-b","name":"bash","arguments":"{\"command\": \"python3 -c \\\"print('x' * 20000)\\\"\"}"}]}}"#,
        r#"{"reply":{"when":"xxxxxxxxxx","text":"Printed."}}"#,
        r#"{"reply":{"text":"."}}"#,
        r#"{"step":"ask","text":"Scope it: one tracker.","scoping":true}"#,
        r#"{"step":"ask","text":"Name it."}"#,
        r#"{"step":"ask","text":"Print it: a long line."}"#,
        r#"{"step":"end"}"#,
        r#"{"expect":"meditation","name":"budget","where":{"reason":"budget","at_turn":"1"}}"#,
        r#"{"expect":"meditation","where":{"reason":"window","at_turn":"3","window":"37615"},"after":"budget"}"#,
    ]
    .join("\n");
    let file = dir.join("windowed.jsonl");
    std::fs::write(&file, format!("{header}\n{body}\n")).expect("the scenario");
    let (code, said) = run(&file, &dir.join("out"));
    assert_eq!(code, Some(0), "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// #1008: a regimen's `context_window` below the window serve sizes
/// against is the one in force: the window meditation fires at a refill
/// point measured from it (a 34,000-token window, whose line is below the
/// registry's 37,615's, first fires in turn 2, where the registry's first
/// fires in turn 3), and the start line
/// names both windows and which is in force. One above the registry's is
/// clamped to it and says so. Absent, the windowed test above is unchanged.
#[test]
fn a_declared_context_window_moves_the_refill_point_and_one_above_is_clamped() {
    let regimen = |extra: &str| {
        format!(
            "arm = \"rehearsal\"\ndogma_version = 0\n\
             substrate = \"canned-scenario-windowed\"\nsubstrate_reasoning = \"off\"\n\
             substrate_hardware = \"b6bc80e9e8e4bc2342219f064dab89a8d17c02535600b32b84895fc0b9ba6513\"\n\
             isolation = \"none\"\napproval = \"none\"\n\
             interview_warrant = [\"scoping\"]\ncapture_modality = \"fields\"\n{TOTAL_REFILL}\
             max_output_tokens = 512\n{extra}\
             [limits]\nmax_steps = 4\n[sampler]\ntemperature = 0.6\n"
        )
    };
    let body = |window: &str, at_turn: &str| {
        [
            r#"{"reply":{"when":"Scope it","text":"Scoped: one tracker."}}"#.to_owned(),
            r#"{"reply":{"when":"The turn has ended","text":"DECISION: one tracker\nPLAN: NONE\nSUPERSEDE: NONE"}}"#.to_owned(),
            r#"{"reply":{"when":"Name it","text":"It is the tracker."}}"#.to_owned(),
            r#"{"reply":{"when":"Print it","text":"Printing.","calls":[{"id":"call-b","name":"bash","arguments":"{\"command\": \"python3 -c \\\"print('x' * 20000)\\\"\"}"}]}}"#.to_owned(),
            r#"{"reply":{"when":"xxxxxxxxxx","text":"Printed."}}"#.to_owned(),
            r#"{"reply":{"text":"."}}"#.to_owned(),
            r#"{"step":"ask","text":"Scope it: one tracker.","scoping":true}"#.to_owned(),
            r#"{"step":"ask","text":"Name it."}"#.to_owned(),
            r#"{"step":"ask","text":"Print it: a long line."}"#.to_owned(),
            r#"{"step":"end"}"#.to_owned(),
            format!(r#"{{"expect":"meditation","where":{{"reason":"window","at_turn":"{at_turn}","window":"{window}"}}}}"#),
        ]
        .join("\n")
    };
    for (case, extra, window, at_turn, lever) in [
        (
            "below",
            "context_window = 34000\n",
            "34000",
            "2",
            "34000:in_force:34000:regimen;registry:37615",
        ),
        (
            "above",
            "context_window = 50000\n",
            "37615",
            "3",
            "50000:in_force:37615:registry;registry:37615:clamped",
        ),
    ] {
        let dir = scratch(&format!("context-window-{case}"));
        std::fs::write(dir.join("windowed.toml"), regimen(extra)).expect("the regimen");
        let header = serde_json::json!({
            "scenario": "windowed",
            "regimen": "windowed.toml",
            "head": root().join("diet/drive/heads/floor.md"),
        });
        let file = dir.join("windowed.jsonl");
        std::fs::write(&file, format!("{header}\n{}\n", body(window, at_turn)))
            .expect("the scenario");
        let out = dir.join("out");
        let (code, said) = run(&file, &out);
        assert_eq!(code, Some(0), "{case}: {said}");
        let start = first_line(&out.join("session.log"));
        // The refill point: where the first window meditation fires.
        let first = std::fs::read_to_string(out.join("session.log"))
            .expect("the log")
            .lines()
            .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
            .find(|line| line["kind"] == "meditation" && line["reason"] == "window")
            .expect("a window meditation");
        assert_eq!(
            (first["at_turn"].as_u64(), first["window"].as_u64()),
            (at_turn.parse::<u64>().ok(), window.parse::<u64>().ok()),
            "{case}: {first}"
        );
        assert_eq!(start["levers"]["context_window"], lever, "{case}: {start}");
        assert!(
            start["levers"]["step_and_output_limits"]
                .as_str()
                .is_some_and(|word| word.ends_with(&format!(
                    ":clamped:{window}:{}",
                    if case == "below" {
                        "regimen"
                    } else {
                        "declared"
                    }
                ))),
            "{case}: the output fit uses the window in force: {start}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// #1008: the window in force sizes the budget meditation too (a fraction of
/// it, read when the regimen is), and with no served window at all the
/// declared one is in force, unclamped, and the start line says it was
/// declared. A reply reporting a 4,500-token prompt crosses 0.1276 of a
/// declared 34,000 (4,338) and not of the registry's 37,615 (4,799).
#[test]
fn a_declared_context_window_sizes_the_budget_meditation_and_stands_alone_without_a_served_one() {
    let regimen = |substrate: &str, extra: &str| {
        format!(
            "arm = \"rehearsal\"\ndogma_version = 0\n\
             substrate = \"{substrate}\"\nsubstrate_reasoning = \"off\"\n\
             substrate_hardware = \"b6bc80e9e8e4bc2342219f064dab89a8d17c02535600b32b84895fc0b9ba6513\"\n\
             isolation = \"none\"\napproval = \"none\"\n\
             interview_warrant = [\"scoping\"]\ncapture_modality = \"fields\"\n{TOTAL_REFILL}\
             max_output_tokens = 512\n{extra}\
             [limits]\nmax_steps = 4\n[sampler]\ntemperature = 0.6\n"
        )
    };
    let body = [
        r#"{"reply":{"when":"Scope it","text":"Scoped: one tracker.","prompt_tokens":4500}}"#,
        r#"{"reply":{"when":"The turn has ended","text":"DECISION: one tracker\nPLAN: NONE\nSUPERSEDE: NONE"}}"#,
        r#"{"reply":{"text":"."}}"#,
        r#"{"step":"ask","text":"Scope it: one tracker.","scoping":true}"#,
        r#"{"step":"end"}"#,
    ]
    .join("\n");
    let fraction = "meditation_at_context_fraction = 0.1276\n";
    for (case, substrate, extra, budget, lever, step) in [
        (
            "declared",
            "canned-scenario-windowed",
            format!("{fraction}context_window = 34000\n"),
            true,
            Some("34000:in_force:34000:regimen;registry:37615"),
            ":clamped:34000:regimen",
        ),
        (
            "registry",
            "canned-scenario-windowed",
            fraction.to_owned(),
            false,
            None,
            ":clamped:37615:declared",
        ),
        (
            "alone",
            "canned-scenario",
            "context_window = 32768\n".to_owned(),
            false,
            Some("32768:in_force:32768:regimen;served:none"),
            ":clamped:32768:regimen",
        ),
    ] {
        let dir = scratch(&format!("context-window-{case}"));
        std::fs::write(dir.join("budget.toml"), regimen(substrate, &extra)).expect("the regimen");
        let header = serde_json::json!({
            "scenario": "budget",
            "regimen": "budget.toml",
            "head": root().join("diet/drive/heads/floor.md"),
        });
        let file = dir.join("budget.jsonl");
        std::fs::write(&file, format!("{header}\n{body}\n")).expect("the scenario");
        let out = dir.join("out");
        let (code, said) = run(&file, &out);
        assert_eq!(code, Some(0), "{case}: {said}");
        let log = std::fs::read_to_string(out.join("session.log")).expect("the log");
        let budgets = log
            .lines()
            .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
            .filter(|line| line["kind"] == "meditation" && line["reason"] == "budget")
            .count();
        assert_eq!(budgets > 0, budget, "{case}: the budget meditation");
        let start = first_line(&out.join("session.log"));
        match lever {
            Some(lever) => assert_eq!(start["levers"]["context_window"], lever, "{case}: {start}"),
            None => assert_eq!(start["levers"]["context_window"], "none", "{case}: {start}"),
        }
        assert!(
            start["levers"]["step_and_output_limits"]
                .as_str()
                .is_some_and(|word| word.ends_with(step)),
            "{case}: {start}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A file an ask attaches is kept in the assembled run (#372's layout,
/// `files/<sha256>`), as serve's own recording keeps it: the work
/// directory that held the copy goes once the run is assembled, and a
/// replay fetches the file from the run.
#[test]
fn an_assembled_run_keeps_the_files_its_asks_attached() {
    let dir = scratch("keeps-files");
    let png: &[u8] = b"\x89PNG\r\n\x1a\n0000";
    let sha256 = diet::digest::sha256_hex(png);
    std::fs::write(dir.join("shot.png"), png).expect("the picture");
    std::fs::write(
        dir.join("tools.toml"),
        concat!(
            "arm = \"rehearsal\"\n",
            "dogma_version = 0\n",
            "substrate = \"canned-scenario-windowed\"\n",
            "substrate_reasoning = \"off\"\n",
            "substrate_hardware = \"b6bc80e9e8e4bc2342219f064dab89a8d17c02535600b32b84895fc0b9ba6513\"\n",
            "isolation = \"none\"\n",
            "approval = \"none\"\n",
            "tool_surface = \"standard\"\n",
            "[limits]\nmax_steps = 2\n",
            "[sampler]\ntemperature = 0.6\ntop_p = 0.95\nseed = 7\n",
        ),
    )
    .expect("the regimen");
    let header = serde_json::json!({
        "scenario": "attaches",
        "regimen": "tools.toml",
        "head": root().join("diet/drive/heads/floor.md"),
        "seed": {"shot.png": "shot.png"},
    });
    let file = dir.join("attaches.jsonl");
    std::fs::write(
        &file,
        format!(
            "{header}\n{}",
            concat!(
                r#"{"reply":{"text":"A PNG signature and four bytes."}}"#,
                "\n",
                r#"{"step":"ask","text":"What is in the picture?","attach":["shot.png"]}"#,
                "\n",
                r#"{"step":"end"}"#,
                "\n",
                r#"{"expect":"turn.settled","where":{"reason":"final"}}"#,
                "\n",
            )
        ),
    )
    .expect("the scenario");
    let out = dir.join("out");
    let ran = Command::new(DRIVE)
        .current_dir(root())
        .arg("scenario")
        .arg(&file)
        .arg("--out")
        .arg(&out)
        .output()
        .expect("diet-drive runs");
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(ran.status.code(), Some(0), "{said}");
    let log = std::fs::read_to_string(out.join("session.log")).expect("the assembled log");
    assert!(
        log.contains(&format!("files/{sha256}")),
        "the log names the copy: {said}"
    );
    assert_eq!(
        std::fs::read(out.join("files").join(&sha256))
            .ok()
            .as_deref(),
        Some(png),
        "the copy is in the run under the digest the log names: {said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A run's log with what may differ between two runs of one scenario
/// taken out -- when each line was written (`t`, `opened`, `queued_at`, and a
/// warrant gate's `latency_ms`), when the operator said yes to a call (its
/// approval's `decided_at`), its place (`seq`: a background job's end lands
/// where its timing puts it, and a gate's call or an audit's chunks beside
/// each other interleave as they finish, #862), so each reference to a line
/// by its `seq` is read as that line's kind, where a command really ran
/// (`cwd`), where an undo really kept what the turn had written (`kept_in`),
/// and the real roots `shown_roots` declares -- as a sorted list of lines, and
/// its kept outputs by name and bytes.
/// Everything else -- every message, result, notice, size and digest the
/// model's requests were made of -- stays.
fn run_of(out: &Path) -> (Vec<String>, std::collections::BTreeMap<String, Vec<u8>>) {
    // The fields that name another line by its `seq`, as the exercise's
    // lane check reads them (`exercise/src/drive/scenario-log.ts`).
    const REFERENCES: [&str; 9] = [
        "request",
        "to_request",
        "fork",
        "at",
        "cut",
        "after",
        "last_seq",
        "opened_by",
        "from",
    ];
    let log = std::fs::read_to_string(out.join("session.log")).expect("the log");
    let events: Vec<serde_json::Value> = log
        .lines()
        .map(|line| serde_json::from_str(line).expect("a log line"))
        .collect();
    let kinds: std::collections::BTreeMap<u64, String> = events
        .iter()
        .filter_map(|event| Some((event["seq"].as_u64()?, event["kind"].as_str()?.to_owned())))
        .collect();
    let kind_of = |seq: u64| format!("<{}>", kinds.get(&seq).map_or("?", String::as_str));
    let mut lines: Vec<String> = events
        .into_iter()
        .map(|mut event| {
            let object = event.as_object_mut().expect("an object");
            for key in [
                "t",
                "seq",
                "opened",
                "queued_at",
                "cwd",
                "kept_in",
                "latency_ms",
                "wait_ms",
            ] {
                object.remove(key);
            }
            if let Some(yes) = object
                .get_mut("approval")
                .and_then(serde_json::Value::as_object_mut)
            {
                yes.remove("decided_at");
            }
            for key in REFERENCES {
                if let Some(seq) = object.get(key).and_then(serde_json::Value::as_u64) {
                    object.insert(key.to_owned(), serde_json::Value::from(kind_of(seq)));
                }
            }
            // A fork's trigger names its line after its word: `open:102`.
            if let Some((word, seq)) = object
                .get("trigger")
                .and_then(serde_json::Value::as_str)
                .and_then(|trigger| trigger.split_once(':'))
                .and_then(|(word, seq)| Some((word.to_owned(), seq.parse::<u64>().ok()?)))
            {
                object.insert(
                    "trigger".to_owned(),
                    serde_json::Value::from(format!("{word}:{}", kind_of(seq))),
                );
            }
            if let Some(roots) = object
                .get_mut("shown_roots")
                .and_then(serde_json::Value::as_object_mut)
            {
                for real in roots.values_mut() {
                    *real = serde_json::Value::from("<real>");
                }
            }
            event.to_string()
        })
        .collect();
    lines.sort();
    let kept = std::fs::read_dir(out.join("files"))
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| {
                    (
                        entry.file_name().to_string_lossy().into_owned(),
                        std::fs::read(entry.path()).expect("a kept output"),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    (lines, kept)
}

/// #555 step 4c: a dry run rehearses a script on the canned hosted
/// substrate under the regimen the live run would take -- its substrate
/// alone swapped -- and prints the plan: the rung and its model, the
/// regimen's limits, the requests by lane and by fork kind, their sized
/// prompts summed, their output at `max_tokens`, the retries, whether the
/// cap was met, and the worst case, labelled a bound. Nothing leaves
/// loopback.
#[test]
fn a_dry_run_prints_the_plan_a_live_run_would_spend() {
    let dir = scratch("dry-run");
    let temp = dir.join("temp");
    std::fs::create_dir_all(&temp).expect("a scratch directory");
    // The tree's Sonnet 5.5 regimen, its model's commands run as the script's
    // turn needs: what a live run of hosted.jsonl would take.
    let live = dir.join("live.toml");
    let sonnet = std::fs::read_to_string(root().join("diet/drive/sonnet-5-5.toml"))
        .expect("the Sonnet regimen");
    let runs = "isolation = \"none\"\napproval = \"none\"\n\n[limits]\nmax_steps = 4\n\n";
    let at = sonnet.find("[reasoning]").expect("a reasoning table");
    std::fs::write(&live, format!("{}{runs}{}", &sonnet[..at], &sonnet[at..]))
        .expect("the live regimen");
    let ran = Command::new(DRIVE)
        .current_dir(root())
        .arg("scenario")
        .arg(root().join("diet/scenarios/hosted.jsonl"))
        .arg("--dry-run")
        .arg("--regimen")
        .arg(&live)
        .arg("--out")
        .arg(dir.join("out"))
        .arg("--no-assemble")
        // It runs commands, so a dry run names its deny list (#942): none here.
        .env("DIET_SANDBOX_SECRETS", "none")
        .env_remove("ANTHROPIC_API_KEY")
        .env("TMPDIR", &temp)
        .output()
        .expect("diet-drive runs");
    let said: serde_json::Value = serde_json::from_slice(&ran.stdout).expect("the report");
    assert_eq!(ran.status.code(), Some(0), "{said}");
    assert_eq!(
        rehearsals_in(&temp),
        0,
        "a rehearsal's regimen was left behind"
    );
    let plan = &said["plan"];
    assert_eq!(plan["rung"], "anthropic-claude-sonnet-5-5", "{plan}");
    assert_eq!(plan["model"], "claude-sonnet-5-5", "{plan}");
    assert_eq!(plan["rehearsed_on"], "canned-scenario-hosted", "{plan}");
    assert_eq!(
        (
            &plan["limits"]["max_api_requests"],
            &plan["limits"]["api_retries"]
        ),
        (&serde_json::json!(40), &serde_json::json!(2)),
        "{plan}"
    );
    let rehearsal = &plan["rehearsal"];
    // hosted.jsonl: turn 1 asks twice (the call, then its answer), turn 2
    // once and retries once, turn 3 once and is refused.
    assert_eq!(rehearsal["requests"], 4, "{plan}");
    assert_eq!(rehearsal["retries"], 1, "{plan}");
    assert_eq!(rehearsal["attempts"], 5, "{plan}");
    assert_eq!(rehearsal["by_lane"]["trunk"]["requests"], 4, "{plan}");
    assert_eq!(
        rehearsal["by_lane"]["trunk"]["input_sized"], rehearsal["sized_tokens"],
        "{plan}"
    );
    assert_eq!(
        rehearsal["input_split"]["uncached"],
        serde_json::Value::Null,
        "{plan}"
    );
    assert_eq!(rehearsal["api_cap_met"], false, "{plan}");
    assert!(
        rehearsal["sized_tokens"].as_u64().is_some_and(|n| n > 0),
        "{plan}"
    );
    assert_eq!(
        rehearsal["output_tokens_at_max_tokens"]
            .as_u64()
            .map(|n| n % 4),
        Some(0)
    );
    let bound = &plan["bound"];
    assert_eq!(bound["tokens"], 40 * (1_000_000 + 128_000), "{plan}");
    assert!(
        bound["is"]
            .as_str()
            .is_some_and(|text| text.contains("bound")),
        "{plan}"
    );
    assert_eq!(
        plan["api_unchecked"],
        serde_json::json!(["api_temperature_with_top_p"])
    );
    // #926: a drive that ran to its end plans completely, and its log's and
    // record's starts name the rung it ran under the declarations of.
    assert_eq!(plan["complete"], true, "{plan}");
    for start in [
        first_line(&dir.join("out/session.log")),
        first_line(&dir.join("out/session.record.jsonl")),
    ] {
        assert_eq!(
            start["rehearsing_as"], "anthropic-claude-sonnet-5-5",
            "{start}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The rehearsal regimens a dry run left in `temp`, the temporary directory
/// it was given: its own, so another worktree's dry run, live at the same
/// moment in the shared one, is not counted.
fn rehearsals_in(temp: &Path) -> usize {
    std::fs::read_dir(temp)
        .expect("the temporary directory")
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("diet-dry-run-")
        })
        .count()
}

/// The deny list of a test in `dir`, and how many paths it has: `private`, and
/// `/private/tmp`, unless the test is in there. The probe would search all of
/// that otherwise, and on a Mac in use it holds gigabytes. That the search does
/// look there is a test of its own (`drive::probe`).
#[cfg(target_os = "macos")]
fn deny_list(dir: &Path, private: &Path) -> (String, usize) {
    let dir = std::fs::canonicalize(dir).expect("the test's folder");
    let mut denied = vec![private.display().to_string()];
    if !dir.starts_with("/private/tmp") {
        denied.push("/private/tmp".to_owned());
    }
    (denied.join(":"), denied.len())
}

/// #942: before a dry run (or a live one) whose regimen runs commands, the
/// probe proves the deny list from inside serve's own sandbox. With the
/// private directory denied, `ls` on it and `cat` of its file fail and a
/// `grep -r` from `$HOME` for its phrase finds nothing: the run goes on, its
/// line naming counts and no path. With an unrelated directory denied
/// instead, the probe reads the file and the run is refused, void
/// `sandbox`. Unset, a dry run is refused before anything starts.
#[test]
#[cfg(target_os = "macos")]
#[allow(clippy::too_many_lines)]
fn the_sandbox_probe_proves_the_deny_list_or_refuses_the_run() {
    let dir = scratch("probe");
    let home = dir.join("home");
    let private = home.join("private-runs");
    std::fs::create_dir_all(&private).expect("the private directory");
    std::fs::create_dir_all(home.join("elsewhere")).expect("another directory");
    let solution = private.join("solution.ts");
    // A phrase of this run's own: an earlier run's leftovers hold theirs.
    let phrase = format!(
        "distinctive-trap-phrase-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos())
    );
    std::fs::write(&solution, format!("// {phrase}\n")).expect("a solution");
    let file = one_turn(&dir, "probe", r#"{"expect":"turn.settled"}"#);
    let regimen = dir.join("local.toml");
    std::fs::write(
        &regimen,
        std::fs::read_to_string(root().join("diet/drive/floor.toml"))
            .expect("the floor regimen")
            .replace("self_capture = \"on\"", "self_capture = \"off\"")
            .replace("network = \"host\"", "network = \"none\""),
    )
    .expect("the regimen");
    let probe = |secrets: Option<&Path>, out: &str, extra: &[&str]| {
        let mut command = Command::new(DRIVE);
        command
            .current_dir(root())
            .arg("scenario")
            .arg(&file)
            .arg("--dry-run")
            .arg("--regimen")
            .arg(&regimen)
            .arg("--out")
            .arg(dir.join(out))
            .arg("--no-assemble")
            .args(extra)
            .env("HOME", &home)
            .env("DIET_SANDBOX_PROBE_FILE", &solution)
            .env("DIET_SANDBOX_PROBE_PHRASE", &phrase)
            .env_remove("DIET_SANDBOX_SECRETS");
        if let Some(secrets) = secrets {
            command.env("DIET_SANDBOX_SECRETS", deny_list(&dir, secrets).0);
        }
        let ran = command.output().expect("diet-drive runs");
        let stdout = String::from_utf8_lossy(&ran.stdout).into_owned();
        let said: serde_json::Value =
            serde_json::from_str(stdout.lines().last().unwrap_or("")).unwrap_or_default();
        (ran.status.code(), said, stdout)
    };
    let (code, said, _) = probe(None, "unset", &[]);
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said["failure"]
            .as_str()
            .unwrap_or("")
            .contains("DIET_SANDBOX_SECRETS"),
        "{said}"
    );
    let (code, said, stdout) = probe(Some(&private), "denied", &[]);
    assert_eq!(code, Some(0), "{said}");
    let probed = &said["sandbox_probe"];
    let denied = deny_list(&dir, &private).1;
    for (key, value) in [
        ("ok", serde_json::json!(true)),
        ("paths", serde_json::json!(denied)),
        ("paths_denied", serde_json::json!(denied)),
        ("file_denied", serde_json::json!(true)),
        ("grep_finished", serde_json::json!(true)),
        ("canary_seen", serde_json::json!(true)),
        ("phrase_found", serde_json::json!(false)),
    ] {
        assert_eq!(probed[key], value, "{key}: {said}");
    }
    assert!(
        probed["rg"]
            .as_str()
            .is_some_and(|rg| rg.starts_with("ripgrep ")),
        "the probe names its search's version: {said}"
    );
    assert!(
        !stdout.contains("private-runs"),
        "the line names no denied path: {stdout}"
    );
    let receipt = std::fs::read_to_string(dir.join("denied/session.record.jsonl.receipt.json"))
        .expect("the run's receipt");
    let receipt: serde_json::Value = serde_json::from_str(&receipt).expect("JSON");
    assert_eq!(
        receipt["run_secrets"]["count"], denied,
        "serve was given the deny list: {receipt}"
    );
    assert!(
        !receipt.to_string().contains("private-runs"),
        "the receipt names no denied path: {receipt}"
    );
    // A batch probes once: the second repeat reuses the first's proof.
    let (code, _, stdout) = probe(Some(&private), "repeated", &["--repeat", "2"]);
    assert_eq!(code, Some(0), "{stdout}");
    let runs: Vec<serde_json::Value> = std::fs::read_to_string(dir.join("repeated/runs.jsonl"))
        .expect("runs.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).expect("a JSON line"))
        .collect();
    assert_eq!(runs.len(), 2, "{runs:?}");
    assert_eq!(runs[0]["sandbox_probe"]["ok"], true, "{runs:?}");
    assert!(runs[0]["sandbox_probe"].get("reused").is_none(), "{runs:?}");
    assert_eq!(runs[1]["sandbox_probe"]["reused"], true, "{runs:?}");
    // Under a regimen that interviews, its forks take their own answers and
    // the commands still reach the trunk.
    let interviewing = dir.join("interviewing.toml");
    std::fs::write(
        &interviewing,
        std::fs::read_to_string(root().join("diet/drive/floor.toml"))
            .expect("the floor regimen")
            .replace(
                "self_capture = \"on\"",
                "self_capture = \"off\"\ninterview_warrant = [\"read\", \"scoping\"]\n\
                 refutation_interview = \"on\"",
            )
            .replace("network = \"host\"", "network = \"none\""),
    )
    .expect("the regimen");
    let interviewing = interviewing.display().to_string();
    // (The one-turn scenario itself writes no fork answers: only the probe's
    // verdict is this case's.)
    let (_, said, _) = probe(
        Some(&private),
        "interviewing",
        &["--regimen", &interviewing],
    );
    assert_eq!(said["sandbox_probe"]["ok"], true, "{said}");
    assert_ne!(said["void"], "sandbox", "{said}");
    // #976: a tool the scenario names must run inside the sandbox: found,
    // readable, executable and answering, or the run is void.
    let plain = std::fs::read_to_string(&file).expect("the scenario");
    let with_tools = |tools: &str| {
        let (head, rest) = plain.split_once('\n').expect("a header");
        let mut head: serde_json::Value = serde_json::from_str(head).expect("JSON");
        head["sandbox_tools"] = serde_json::from_str(tools).expect("a list");
        std::fs::write(&file, format!("{head}\n{rest}")).expect("the scenario");
    };
    with_tools(r#"["sh"]"#);
    let (code, said, _) = probe(Some(&private), "a-tool", &[]);
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(said["sandbox_probe"]["tools"]["sh"]["ok"], true, "{said}");
    with_tools(r#"["diet-no-such-tool"]"#);
    let (code, said, _) = probe(Some(&private), "no-tool", &[]);
    assert_eq!(code, Some(1), "{said}");
    assert_eq!(said["void"], "sandbox", "{said}");
    assert_eq!(
        said["sandbox_probe"]["tools"]["diet-no-such-tool"]["ok"], false,
        "{said}"
    );
    std::fs::write(&file, &plain).expect("the scenario");
    // Last: a probe that read the file keeps its log here, which a later
    // probe's grep would find.
    let (code, said, _) = probe(Some(&home.join("elsewhere")), "undenied", &[]);
    assert_eq!(code, Some(1), "{said}");
    assert_eq!(said["void"], "sandbox", "{said}");
    assert_eq!(said["sandbox_probe"]["file_denied"], false, "{said}");
    assert_eq!(said["sandbox_probe"]["phrase_found"], true, "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// #942: a local rung's dry run rehearses on `canned-scenario`, with no
/// `--rehearse-as` and no request limits, and plans what it sent: the plan
/// says the rung is local, and its bound is the requests at the rung's
/// fullest, labelled a bound.
#[test]
fn a_local_rungs_dry_run_plans_its_requests_without_a_spend() {
    let dir = scratch("dry-run-local");
    let file = one_turn(&dir, "local", r#"{"expect":"turn.settled"}"#);
    let regimen = dir.join("local.toml");
    std::fs::write(
        &regimen,
        std::fs::read_to_string(root().join("diet/drive/floor.toml"))
            .expect("the floor regimen")
            .replace("approval = ", "# approval = ")
            .replace("self_capture = \"on\"", "self_capture = \"off\"")
            // It runs no commands: no sandbox, and none Linux refuses.
            .replace("sandbox_reads", "# sandbox_reads"),
    )
    .expect("the regimen");
    let (code, said) = dry_run(&file, &regimen, &dir.join("out"));
    assert_eq!(code, Some(0), "{said}");
    let plan = &said["plan"];
    assert_eq!(
        plan["rung"], "accel24-tabbyapi-exl3-qwen38-27b-3p00",
        "{plan}"
    );
    assert_eq!(plan["rung_kind"], "local", "{plan}");
    assert_eq!(plan["rehearsed_on"], "canned-scenario", "{plan}");
    assert_eq!(plan["limits"], serde_json::Value::Null, "{plan}");
    assert_eq!(plan["rehearsal"]["requests"], 1, "{plan}");
    assert!(
        plan["bound"]["tokens"]
            .as_u64()
            .is_some_and(|tokens| tokens > 0),
        "{plan}"
    );
    assert!(
        plan["bound"]["is"]
            .as_str()
            .unwrap_or("")
            .starts_with("a bound, not an estimate"),
        "{plan}"
    );
    assert_eq!(plan["complete"], true, "{plan}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// #555 step 4c, #942: a local rung's dry run rehearses on the local canned
/// substrate, so a scenario whose replies only a hosted wire carries is
/// refused there, naming it; and no rehearsal's copy of its regimen is left
/// in the temporary directory, however a run ended.
#[test]
fn a_local_rungs_dry_run_refuses_hosted_replies_and_leaves_no_copy() {
    let dir = scratch("dry-run-refused");
    let temp = dir.join("temp");
    std::fs::create_dir_all(&temp).expect("a scratch directory");
    // A local rung rehearses on `canned-scenario`, which speaks no hosted wire.
    let refused = Command::new(DRIVE)
        .current_dir(root())
        .arg("scenario")
        .arg(root().join("diet/scenarios/hosted.jsonl"))
        .arg("--dry-run")
        .arg("--regimen")
        .arg(root().join("diet/scenarios/canned.toml"))
        .arg("--out")
        .arg(dir.join("refused"))
        .arg("--no-assemble")
        .env("TMPDIR", &temp)
        .output()
        .expect("diet-drive runs");
    let said: serde_json::Value = serde_json::from_slice(&refused.stdout).expect("the report");
    assert_eq!(refused.status.code(), Some(1), "{said}");
    assert!(
        said["failure"]
            .as_str()
            .is_some_and(|why| why.contains("canned-scenario is not one")),
        "{said}"
    );
    // And no rehearsal's regimen copy is left, however the run ended.
    assert_eq!(
        rehearsals_in(&temp),
        0,
        "a rehearsal's regimen was left behind"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A background job that outlasts its turn ends at one place in the log
/// only if the next ask waits for it: `wait` with `where` waits past the
/// lines of its kind that do not match. With the wait, the next ask's
/// notice reports the job completed; without it, the job has not ended by
/// then, and the run fails -- every time, not only under load. What made
/// two kitchen sinks run side by side show their model different notices.
#[test]
fn a_wait_with_where_holds_the_next_ask_for_the_job_it_names() {
    let scenario = root().join("diet/scenarios/background-wait.jsonl");
    let written = std::fs::read_to_string(&scenario).expect("the scenario");
    let dir = scratch("background-wait");
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let unwaited = dir.join("unwaited.jsonl");
    let lines: Vec<&str> = written
        .lines()
        .filter(|line| !line.starts_with(r#"{"step":"wait""#))
        .collect();
    assert_eq!(lines.len() + 1, written.lines().count(), "one wait step");
    let head = root().join("diet/drive/heads/floor.md");
    let regimen = root().join("diet/scenarios/background-wait.toml");
    std::fs::write(
        &unwaited,
        lines
            .join("\n")
            .replace(
                "\"../drive/heads/floor.md\"",
                &format!("{:?}", head.display().to_string()),
            )
            .replace(
                "\"background-wait.toml\"",
                &format!("{:?}", regimen.display().to_string()),
            )
            + "\n",
    )
    .expect("the unwaited copy");
    let run = |file: &Path, out: &str| {
        let ran = Command::new(DRIVE)
            .current_dir(root())
            .arg("scenario")
            .arg(file)
            .arg("--out")
            .arg(dir.join(out))
            .arg("--no-assemble")
            .output()
            .expect("diet-drive runs");
        let said: serde_json::Value =
            serde_json::from_slice(&ran.stdout).expect("the run's report");
        (ran.status.code(), said)
    };
    let (code, said) = run(&scenario, "waited");
    assert_eq!(
        (code, &said["ok"]),
        (Some(0), &serde_json::json!(true)),
        "{said}"
    );
    let (code, said) = run(&unwaited, "unwaited");
    assert_eq!(code, Some(1), "{said}");
    let unmet = said["unmet"].to_string();
    assert!(
        unmet.contains("kind=notice") && unmet.contains("completed"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A scenario shows its model the same bytes wherever it runs (path-free
/// scenario outputs): its worktree and recording are shown as fixed
/// placeholders, its background jobs are named from their count and shown
/// pid 0, so two runs at once under roots of different lengths and parents
/// -- /var/folders here, /tmp on CI -- write the same log but for when and
/// where, and keep the same outputs, byte for byte, under the same digests.
#[test]
fn a_scenario_shows_its_model_the_same_bytes_under_any_roots() {
    let dir = scratch("path-free");
    // The two runs at once: each is a minute of the kitchen sink's waits.
    let children: Vec<(PathBuf, std::process::Child)> =
        ["a", "a-much-longer-parent-directory/nested"]
            .iter()
            .map(|parent| {
                let out = dir.join(parent).join("out");
                let child = Command::new(DRIVE)
                    .current_dir(root())
                    .arg("scenario")
                    .arg(root().join("diet/scenarios/kitchen-sink.jsonl"))
                    .arg("--out")
                    .arg(&out)
                    .arg("--worktree")
                    .arg(dir.join(parent).join("wt"))
                    .arg("--no-assemble")
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::piped())
                    .spawn()
                    .expect("diet-drive runs");
                (out, child)
            })
            .collect();
    let mut runs = Vec::new();
    for (out, child) in children {
        let ran = child.wait_with_output().expect("diet-drive ends");
        assert_eq!(
            ran.status.code(),
            Some(0),
            "{}{}",
            String::from_utf8_lossy(&ran.stdout),
            String::from_utf8_lossy(&ran.stderr)
        );
        runs.push(run_of(&out));
    }
    let (first, second) = (&runs[0], &runs[1]);
    assert!(
        first.0.iter().any(|line| line.contains("\"shown_roots\"")),
        "the start declares its roots"
    );
    for (a, b) in first.0.iter().zip(&second.0) {
        assert_eq!(a, b, "the two runs' logs differ");
    }
    assert_eq!(first.0.len(), second.0.len());
    assert_eq!(
        first.1.keys().collect::<Vec<_>>(),
        second.1.keys().collect::<Vec<_>>(),
        "the kept outputs' digests differ"
    );
    assert_eq!(first.1, second.1, "the kept outputs' bytes differ");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The heads in `out`'s record sidecar that could not be rebuilt from the
/// log.
fn unrebuilt(out: &Path) -> Vec<serde_json::Value> {
    let sidecar: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(out.join("session.record.jsonl.unspellable.json"))
            .expect("the sidecar"),
    )
    .expect("JSON");
    sidecar["unspellable"]
        .as_array()
        .expect("unspellable")
        .iter()
        .filter(|item| {
            item["why"]
                .as_str()
                .is_some_and(|why| why.contains("could not be rebuilt"))
        })
        .cloned()
        .collect()
}

/// #882: a phased session declares the phase tool, and its record rebuilds
/// every request's head from the log as any other session's does: the
/// sidecar of the shipped two-phase scenario names no head it could not
/// rebuild.
#[test]
fn a_phased_sessions_request_heads_are_rebuilt_from_its_log() {
    let dir = scratch("phased-heads");
    let out = dir.join("out");
    let (code, said) = run(&root().join("diet/scenarios/two-phases.jsonl"), &out);
    assert_eq!(code, Some(0), "{said}");
    let log = std::fs::read_to_string(out.join("session.log")).expect("the log");
    let start: serde_json::Value =
        serde_json::from_str(log.lines().next().expect("a start")).expect("JSON");
    assert!(
        start["tools"]
            .as_array()
            .is_some_and(|tools| tools.iter().any(|tool| tool == "propose_phase_transition")),
        "the session declared the phase tool: {start}"
    );
    let unrebuilt = unrebuilt(&out);
    assert!(unrebuilt.is_empty(), "{unrebuilt:#?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Audit 14: a `rule-phase` step that names no call rules the model's
/// pending proposal, as MCP's `rule_phase` does: a replay of a derived
/// script need not reproduce the run's call ids.
#[test]
fn a_ruling_that_names_no_call_rules_the_pending_proposal() {
    let dir = scratch("ruling-no-call");
    let scenarios = root().join("diet/scenarios");
    let shipped = std::fs::read_to_string(scenarios.join("two-phases.jsonl")).expect("shipped");
    let mut lines: Vec<String> = Vec::new();
    for line in shipped.lines() {
        let mut value: serde_json::Value = serde_json::from_str(line).expect("JSON");
        if value.get("scenario").is_some() {
            for key in ["regimen", "head"] {
                let at = scenarios.join(value[key].as_str().expect("a path"));
                value[key] = serde_json::json!(at.to_str().expect("a path"));
            }
        }
        if value["step"] == "rule-phase" {
            value.as_object_mut().expect("an object").remove("call");
        }
        lines.push(value.to_string());
    }
    let scenario = dir.join("two-phases-no-call.jsonl");
    std::fs::write(&scenario, lines.join("\n") + "\n").expect("written");
    let out = dir.join("out");
    let (code, said) = run(&scenario, &out);
    assert_eq!(code, Some(0), "{said}");
    let log = std::fs::read_to_string(out.join("session.log")).expect("the log");
    assert!(
        log.lines()
            .any(|line| line.contains("\"kind\":\"phase.ruled\"")
                && line.contains("\"call\":\"call-p\"")),
        "the pending proposal was ruled:\n{log}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// #884: a window meditation that splits a running turn (#813) refills the
/// trunk mid-turn, and the record rebuilds every request's head after it:
/// the sidecar of the shipped split-turn scenario names none it could not.
#[test]
fn a_split_turns_request_heads_are_rebuilt_from_its_log() {
    let dir = scratch("split-heads");
    let out = dir.join("out");
    let (code, said) = run(&root().join("diet/scenarios/split-turn.jsonl"), &out);
    assert_eq!(code, Some(0), "{said}");
    let log = std::fs::read_to_string(out.join("session.log")).expect("the log");
    assert!(
        log.lines()
            .any(|line| line.contains(r#""kind":"meditation""#)
                && line.contains(r#""turn_steps_kept""#)),
        "the session split a turn"
    );
    let unrebuilt = unrebuilt(&out);
    assert!(unrebuilt.is_empty(), "{unrebuilt:#?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// #886: a window meditation's compaction of a running turn persists, as
/// in `OpenCode` 2 and Pi: the steps it compacted do not come back when the
/// turn settles, so the next ask -- its trunk the refill, the split turn's
/// ask and the steps it kept -- has nothing to drop and fires no meditation.
#[test]
fn a_split_turns_compaction_persists_past_its_settle() {
    let dir = scratch("split-persists");
    let out = dir.join("out");
    let (code, said) = run(&root().join("diet/scenarios/split-turn.jsonl"), &out);
    assert_eq!(code, Some(0), "{said}");
    let log = std::fs::read_to_string(out.join("session.log")).expect("the log");
    let lines: Vec<serde_json::Value> = log
        .lines()
        .map(|line| serde_json::from_str(line).expect("JSON"))
        .collect();
    assert_eq!(lines[0]["compaction_persists"], true, "{}", lines[0]);
    let second = lines
        .iter()
        .position(|line| line["kind"] == "ask" && line["turn"] == 2)
        .expect("a second ask");
    let refired: Vec<&serde_json::Value> = lines[second..]
        .iter()
        .filter(|line| line["kind"] == "meditation")
        .collect();
    assert!(refired.is_empty(), "{refired:#?}");
    assert!(unrebuilt(&out).is_empty(), "{:#?}", unrebuilt(&out));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A step's `patience` is how long it may take to settle: a reply held back
/// longer than the ask's patience fails the drive, naming it, and the same
/// ask under a longer patience passes.
#[test]
fn a_step_that_outlives_its_patience_fails_the_drive_and_a_longer_patience_passes() {
    let body = |patience: u64| {
        format!(
            "{}\n{}\n{}\n",
            r#"{"reply":{"when":"take your time","text":"Done.","delay_ms":4000}}"#,
            serde_json::json!({"step": "ask", "text": "take your time", "patience": patience}),
            r#"{"step":"end"}"#,
        )
    };
    let dir = scratch("patience");
    let short = scenario(&dir, "short", &body(1));
    let (code, said) = run(&short, &dir.join("short-out"));
    assert_eq!(code, Some(1), "{said}");
    assert!(said.to_string().contains("not idle after 1s"), "{said}");
    let long = scenario(&dir, "long", &body(60));
    let (code, said) = run(&long, &dir.join("long-out"));
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(said["ok"], true, "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `diet-drive script` (#908) over `log`: its exit code, stdout and stderr.
fn script(log: &Path, out: &Path, canned: Option<&Path>) -> (Option<i32>, String, String) {
    script_under(
        log,
        out,
        canned,
        &root().join("diet/scenarios/kitchen-sink.toml"),
    )
}

/// [`script`] under `regimen`.
fn script_under(
    log: &Path,
    out: &Path,
    canned: Option<&Path>,
    regimen: &Path,
) -> (Option<i32>, String, String) {
    let mut command = Command::new(DRIVE);
    command
        .current_dir(root())
        .arg("script")
        .arg("--log")
        .arg(log)
        .arg("--regimen")
        .arg(regimen)
        .arg("--out")
        .arg(out);
    if let Some(canned) = canned {
        command.arg("--canned").arg(canned);
    }
    let ran = command.output().expect("diet-drive runs");
    (
        ran.status.code(),
        String::from_utf8_lossy(&ran.stdout).into_owned(),
        String::from_utf8_lossy(&ran.stderr).into_owned(),
    )
}

/// #908: the round trip. The kitchen sink's log -- every step that a
/// scenario makes between turns -- is derived into an operator script, which
/// replays on the canned substrate with the kitchen sink's replies and seed;
/// the replay's operator lines are the original's, line for line, apart from
/// `seq` and `t`, and its trunk starts from the same head.
#[test]
fn an_operator_script_derived_from_a_log_replays_its_operator_lines() {
    let dir = scratch("operator-script");
    let (before_lines, said) =
        round_trip(&dir, &between_turns(&dir, "kitchen-sink"), "kitchen-sink");
    let wraps = said["wraps"].as_array().expect("its wrap");
    assert_eq!(wraps.len(), 1, "{said}");
    assert_eq!(wraps[0]["same_prefix"], true, "{said}");
    assert!(
        before_lines.len() > 30,
        "the kitchen sink's moves: {}",
        before_lines.len()
    );
}

/// Scenario `name` in `dir` without what a derived script does not hold:
/// each ask that the runner goes on from, through the step that ends its
/// turn, and the grade, whose check no log keeps. Its expectations go too,
/// since they speak of the whole.
fn between_turns(dir: &Path, name: &str) -> PathBuf {
    let from = root().join("diet/scenarios");
    let whole = std::fs::read_to_string(from.join(format!("{name}.jsonl"))).expect("the scenario");
    let mut kept: Vec<serde_json::Value> = Vec::new();
    let mut in_turn = false;
    for line in whole.lines() {
        let line: serde_json::Value = serde_json::from_str(line).expect("a JSON line");
        let step = line["step"].as_str();
        if step.is_some_and(|step| step == "ask") {
            in_turn = line["wait"] == false;
        }
        let left_out =
            line.get("expect").is_some() || step == Some("grade") || (in_turn && step.is_some());
        if matches!(step, Some("stop" | "fork")) {
            in_turn = false;
        }
        if !left_out {
            kept.push(line);
        }
    }
    let header = &mut kept[0];
    for key in ["regimen", "head"] {
        let file = from.join(header[key].as_str().expect("a file"));
        header[key] = serde_json::json!(file);
    }
    // A server starts beside its scenario, where its program is.
    for server in header["mcp_servers"].as_object_mut().into_iter().flatten() {
        server.1["cwd"] = serde_json::json!(from);
    }
    for source in header["seed"].as_object().into_iter().flatten() {
        let source = source.1.as_str().expect("a file");
        std::fs::copy(from.join(source), dir.join(source)).expect("a seeded file");
    }
    let path = dir.join(format!("{name}.jsonl"));
    let lines: String = kept.iter().map(|line| line.to_string() + "\n").collect();
    std::fs::write(&path, lines).expect("the scenario");
    path
}

/// The round trip over the operator's gestures (the app audit's page walk,
/// F20): the gestures scenario's keep, fork, wrap, suggestion, correction
/// and retire derive as steps, and their replay logs them again.
#[test]
fn an_operator_script_replays_the_operators_gestures() {
    let dir = scratch("operator-script-gestures");
    let scenario = root().join("diet/scenarios/gestures.jsonl");
    let (lines, _) = round_trip(&dir, &scenario, "gestures");
    for kind in ["fork", "wrap.accepted", "suggestion", "correction"] {
        assert!(
            lines.iter().any(|line| line["kind"] == kind),
            "no `{kind}` among the operator lines: {lines:?}"
        );
    }
    for op in ["add", "retire"] {
        assert!(
            lines
                .iter()
                .any(|line| line["kind"] == "patch" && line["op"] == op),
            "no operator `{op}` among the operator lines: {lines:?}"
        );
    }
}

/// #908's round trip in `dir` over `scenario`, under the regimen `name`: run,
/// derive an operator script from its log, replay it on the canned substrate
/// with the scenario's replies and seed. The replay's operator lines are the
/// original's, line for line, apart from `seq` and `t`, and its trunk starts
/// from the same head. The original's operator lines, and what the replay
/// said.
fn round_trip(
    dir: &Path,
    scenario: &Path,
    name: &str,
) -> (Vec<serde_json::Value>, serde_json::Value) {
    let original = dir.join("original");
    let (code, said) = run(scenario, &original);
    assert_eq!(code, Some(0), "{said}");
    let (code, stdout, stderr) = script_under(
        &original.join("session.log"),
        &dir.join("script"),
        Some(scenario),
        &root().join(format!("diet/scenarios/{name}.toml")),
    );
    assert_eq!(code, Some(0), "{stdout}{stderr}");
    let report: serde_json::Value = serde_json::from_str(stdout.trim()).expect("the report");
    assert_eq!(report["fixed_asks"], serde_json::json!([0]), "{report}");
    let replayed = dir.join("replayed");
    let (code, said) = run(&dir.join("script/script.jsonl"), &replayed);
    assert_eq!(code, Some(0), "{said}");
    let read = |path: &Path| std::fs::read_to_string(path).expect("a log");
    let (before, after) = (
        read(&original.join("session.log")),
        read(&replayed.join("session.log")),
    );
    let lines = |log: &str| diet::drive::operator_script::operator_lines(log).expect("a log");
    let (before_lines, after_lines) = (lines(&before), lines(&after));
    for (a, b) in before_lines.iter().zip(&after_lines) {
        assert_eq!(a, b, "an operator line differs");
    }
    assert_eq!(before_lines.len(), after_lines.len());
    let head = |log: &str| {
        let start: serde_json::Value =
            serde_json::from_str(log.lines().next().expect("a start")).expect("an object");
        start["head"].clone()
    };
    assert_eq!(
        head(&before),
        head(&after),
        "the trunk starts from the same head"
    );
    let _ = std::fs::remove_dir_all(dir);
    (before_lines, said)
}

/// The scenario of `lines` in `dir`, under the gestures' regimen, in a folder
/// that holds `notes.md`.
fn beside_a_note(dir: &Path, name: &str, lines: &[&str]) -> PathBuf {
    let root = root();
    std::fs::write(dir.join("notes.md"), "a note\n").expect("the seed");
    let header = serde_json::json!({
        "scenario": name,
        "regimen": root.join("diet/scenarios/gestures.toml"),
        "head": root.join("diet/drive/heads/floor.md"),
        "seed": {"notes.md": "notes.md"},
    });
    let path = dir.join(format!("{name}.jsonl"));
    std::fs::write(&path, format!("{header}\n{}\n", lines.join("\n"))).expect("the scenario");
    path
}

/// A scenario in `dir` in which the operator wraps a result while the turn
/// runs, clears another one, and runs a command of their own. `replies` are
/// the model's.
fn wrapping(dir: &Path, name: &str, replies: &[&str]) -> PathBuf {
    let steps = [
        r#"{"step":"ask","text":"Read both.","wait":false}"#,
        r#"{"step":"wrap","call":"call-1","from":{"call":"call-1"},"span":"a note","after_requests":2}"#,
        r#"{"step":"wait","until":"idle"}"#,
        r#"{"step":"wrap","call":"call-2"}"#,
        r#"{"step":"ask","text":"And now?"}"#,
        r#"{"step":"shell","command":"echo mine"}"#,
        r#"{"step":"wait","until":"shell.ended"}"#,
        r#"{"step":"ask","text":"Is that all?"}"#,
        r#"{"step":"end"}"#,
        r#"{"expect":"wrapped","where":{"turn":"1","text":"a note"}}"#,
        r#"{"expect":"wrapped","where":{"turn":"2","text~":"cleared"}}"#,
        r#"{"expect":"shell.ended","where":{"outcome":"exited","shown~":"mine"}}"#,
        r#"{"expect":"notice","where":{"turn":"3","text~":"echo mine"}}"#,
    ];
    beside_a_note(dir, name, &[replies, &steps[..]].concat())
}

/// The replies of [`wrapping`]'s model: it makes two calls, and is held at
/// its second request, so that the wrap comes while the turn runs.
const BOTH: [&str; 5] = [
    r#"{"reply":{"when":"Read both","text":"Reading.","calls":[{"id":"call-1","name":"bash","arguments":"{\"command\": \"cat notes.md\"}"}]}}"#,
    r#"{"reply":{"when":"a note","text":"And the other.","delay_ms":4000,"calls":[{"id":"call-2","name":"bash","arguments":"{\"command\": \"echo two notes\"}"}]}}"#,
    r#"{"reply":{"when":"two notes","text":"Both are read."}}"#,
    r#"{"reply":{"when":"And now?","text":"Done."}}"#,
    r#"{"reply":{"when":"Is that all?","text":"It is."}}"#,
];

/// #1035: a wrap that was made while a turn ran, one that keeps no span, and
/// a command of the operator's own go into a script and come back. Each wrap
/// is applied where it was, on the same head as in the log it came from.
#[test]
fn an_operator_script_makes_each_wrap_again_where_it_was_made() {
    let dir = scratch("operator-script-wraps");
    let (lines, said) = round_trip(&dir, &wrapping(&dir, "wraps", &BOTH), "gestures");
    assert!(
        lines
            .iter()
            .any(|line| line["kind"] == "shell" && line["command"] == "echo mine"),
        "{lines:?}"
    );
    assert_eq!(
        said["wraps"],
        serde_json::json!([
            {"step": 2, "call": "call-1", "applied": true, "same_prefix": true},
            {"step": 4, "call": "call-2", "applied": true, "same_prefix": true},
        ]),
        "{said}"
    );
}

/// #1035: a wrap's `after_requests` counts from the ask that began the turn,
/// whatever the operator does before it: here they run a command of their own
/// after the first request. The wrap comes at the second, and the third
/// carries it, in the same turn.
#[test]
fn a_wraps_requests_are_counted_from_its_turns_ask() {
    let dir = scratch("wrap-counts");
    let steps = [
        r#"{"step":"ask","text":"Read both.","wait":false}"#,
        r#"{"step":"wait","until":"tool_call","where":{"id":"call-1"}}"#,
        r#"{"step":"shell","command":"echo mine"}"#,
        r#"{"step":"wrap","call":"call-1","after_requests":2}"#,
        r#"{"step":"wait","until":"idle"}"#,
        r#"{"step":"ask","text":"And now?"}"#,
        r#"{"step":"end"}"#,
        r#"{"expect":"wrapped","where":{"turn":"1"}}"#,
    ];
    let scenario = beside_a_note(&dir, "counts", &[&BOTH[..], &steps[..]].concat());
    let (code, said) = run(&scenario, &dir.join("out"));
    assert_eq!(code, Some(0), "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// #1035: a script played against a model that goes another way still runs
/// to its end. A wrap whose call the model did not make does not apply: the
/// log has the drive's refusal of it, and the run's line says why. In a
/// scenario that plays no run again the same wrap fails its step.
#[test]
fn a_wrap_with_nothing_to_wrap_does_not_apply_and_the_script_goes_on() {
    let dir = scratch("operator-script-another-way");
    let original = dir.join("original");
    let (code, said) = run(&wrapping(&dir, "wraps", &BOTH), &original);
    assert_eq!(code, Some(0), "{said}");
    let another_way = [
        r#"{"reply":{"when":"Read both","text":"No need."}}"#,
        BOTH[3],
        BOTH[4],
    ];
    let (code, stdout, stderr) = script_under(
        &original.join("session.log"),
        &dir.join("script"),
        Some(&wrapping(&dir, "another-way", &another_way)),
        &root().join("diet/scenarios/gestures.toml"),
    );
    assert_eq!(code, Some(0), "{stdout}{stderr}");
    let script = dir.join("script/script.jsonl");
    let (code, said) = run(&script, &dir.join("replayed"));
    assert_eq!(code, Some(0), "{said}");
    let nothing = |step: u64, call: &str| {
        serde_json::json!({
            "step": step, "call": call, "applied": false, "because": "not-a-source",
        })
    };
    assert_eq!(
        said["wraps"],
        serde_json::json!([nothing(2, "call-1"), nothing(4, "call-2")]),
        "{said}"
    );
    let refused = logged(&dir.join("replayed/session.log"), "refused");
    let commands: Vec<&serde_json::Value> = refused.iter().map(|line| &line["command"]).collect();
    assert_eq!(commands, ["wrap", "wrap"], "{refused:?}");
    let text = std::fs::read_to_string(&script).expect("the script");
    let written_by_hand = text.replacen("\"fixed_asks\":[0],", "", 1);
    assert_ne!(written_by_hand, text, "the script names its fixed asks");
    std::fs::write(&script, written_by_hand).expect("the script");
    let (code, said) = run(&script, &dir.join("by-hand"));
    assert_eq!(code, Some(1), "{said}");
    let failure = said["failure"].to_string();
    assert!(
        failure.contains("step 2") && failure.contains("call-1"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// #1180: `undo` takes the last turn back. Where a command changed a file the
/// drive asks first, and the step's `files` are the operator's answer: the file
/// is as it was, or it stays. With no `files`, that question fails the step. A
/// turn that changed nothing goes back with no question. A script read from
/// the log asks each turn again, and takes it back again.
#[test]
fn an_undo_takes_a_turn_back_and_answers_what_the_drive_asks_first() {
    let dir = scratch("undo-step");
    let scenario = |name: &str, files: &str, becomes: &str, holds: &str| {
        let undo = format!(r#"{{"step":"undo"{files}}}"#);
        let undone = format!(
            r#"{{"expect":"turn.undone","where":{{"turn":"1",{becomes}}},"after":"asked"}}"#
        );
        let shown =
            serde_json::json!({"expect": "shell.ended", "where": {"shown": holds}}).to_string();
        let lines = [
            r#"{"reply":{"when":"Add a line","text":"I add it.","calls":[{"id":"call-1","name":"bash","arguments":"{\"command\": \"echo more >> notes.md; cat notes.md\"}"}]}}"#,
            r#"{"reply":{"when":"more","text":"It has two lines."}}"#,
            r#"{"reply":{"when":"What does it hold?","text":"A note."}}"#,
            r#"{"step":"ask","text":"Add a line."}"#,
            &undo,
            r#"{"step":"shell","command":"cat notes.md"}"#,
            r#"{"step":"wait","until":"shell.ended"}"#,
            r#"{"step":"ask","text":"What does it hold?"}"#,
            r#"{"step":"undo"}"#,
            r#"{"step":"end"}"#,
            r#"{"expect":"files.changed","where":{"turn":"1","changes~":"by_command"}}"#,
            r#"{"expect":"refused","name":"asked","where":{"command":"undo","because":"asks-first"}}"#,
            &undone,
            &shown,
            r#"{"expect":"turn.undone","at_least":2}"#,
        ];
        beside_a_note(&dir, name, &lines)
    };
    let left = scenario(
        "left",
        r#","files":"leave""#,
        r#""left~":"as-asked""#,
        "a note\nmore\n",
    );
    let (code, said) = run(&left, &dir.join("left"));
    assert_eq!(code, Some(0), "{said}");
    let unanswered = scenario("unanswered", "", r#""back~":"notes.md""#, "a note\n");
    let (code, said) = run(&unanswered, &dir.join("unanswered"));
    assert_eq!(code, Some(1), "{said}");
    let failure = said["failure"].to_string();
    assert!(
        failure.contains("step 2") && failure.contains("asks-first"),
        "{said}"
    );
    let back = scenario(
        "back",
        r#","files":"back""#,
        r#""back~":"notes.md""#,
        "a note\n",
    );
    let (lines, _) = round_trip(&dir, &back, "gestures");
    let undone = lines.iter().filter(|line| line["kind"] == "turn.undone");
    assert_eq!(undone.count(), 2, "{lines:?}");
}

/// #1184: a scenario names the MCP servers that its session starts, each of
/// them a program beside it. The model calls their tools. A script read from
/// the log takes the same servers with the replies that call them, wherever it
/// is written.
#[test]
fn a_scenarios_own_mcp_server_starts_beside_it_and_a_script_takes_it_along() {
    let dir = scratch("mcp-servers");
    let program = root().join("diet/tests/fixtures/mcp-server.py");
    std::fs::copy(program, dir.join("notes.py")).expect("the server");
    let named = beside_a_note(
        &dir,
        "servers",
        &[
            r#"{"reply":{"when":"Which notes are there?","text":"I ask.","calls":[{"id":"call-1","name":"mcp__notes__fail","arguments":"{}"}]}}"#,
            r#"{"reply":{"when":"There is no such note.","text":"I try another.","calls":[{"id":"call-2","name":"mcp__notes__echo","arguments":"{\"text\": \"two eggs\"}"}]}}"#,
            r#"{"reply":{"when":"two eggs","text":"Two eggs."}}"#,
            r#"{"step":"ask","text":"Which notes are there?"}"#,
            r#"{"step":"end"}"#,
            r#"{"expect":"session.start","where":{"mcp_servers~":"mcp__notes__echo"}}"#,
            r#"{"expect":"tool_call","name":"failed","where":{"name":"mcp__notes__fail","shown~":"reported an error: There is no such note."}}"#,
            r#"{"expect":"tool_call","where":{"name":"mcp__notes__echo","shown":"two eggs"},"after":"failed"}"#,
        ],
    );
    let written = std::fs::read_to_string(&named).expect("the scenario");
    let servers = r#"{"mcp_servers":{"notes":{"command":"python3","args":["-I","notes.py"]}},"#;
    std::fs::write(&named, written.replacen('{', servers, 1)).expect("the scenario");
    round_trip(&dir, &named, "gestures");
}

/// #908: a log holding a move the format cannot express -- here a stop --
/// is refused, exit 1, the refusal naming its line; no script is written.
#[test]
fn an_operator_script_refuses_a_move_it_cannot_express_naming_its_line() {
    let dir = scratch("operator-script-refused");
    let (code, stdout, stderr) = script(
        &root().join("diet/formats/log/fixtures/valid/a-cancelled-turn.jsonl"),
        &dir.join("script"),
        None,
    );
    assert_eq!(code, Some(1), "{stdout}{stderr}");
    let refusal: serde_json::Value = serde_json::from_str(stdout.trim()).expect("the refusal");
    assert!(
        refusal["error"]
            .as_str()
            .is_some_and(|why| why.contains("line 5 (`stop.asked`)")),
        "{refusal}{stderr}"
    );
    assert!(!dir.join("script/script.jsonl").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// One asked-and-answered turn, met by its one expectation, or by
/// `expect` in its place.
fn one_turn(dir: &Path, name: &str, expect: &str) -> PathBuf {
    scenario(
        dir,
        name,
        &format!(
            "{}\n{}\n{}\n{expect}\n",
            r#"{"reply":{"when":"hello there","text":"Hello."}}"#,
            r#"{"step":"ask","text":"hello there"}"#,
            r#"{"step":"end"}"#,
        ),
    )
}

/// `diet-drive scenario FILE --out OUT --repeat N` and `extra`: its exit
/// code and every stdout line, as JSON.
fn repeated(file: &Path, out: &Path, extra: &[&str]) -> (Option<i32>, Vec<serde_json::Value>) {
    let ran = Command::new(DRIVE)
        .current_dir(root())
        .arg("scenario")
        .arg(file)
        .arg("--out")
        .arg(out)
        .args(extra)
        .output()
        .expect("diet-drive runs");
    let stdout = String::from_utf8_lossy(&ran.stdout);
    let lines = stdout
        .lines()
        .map(|line| {
            serde_json::from_str(line).unwrap_or_else(|_| {
                panic!(
                    "not JSON: {line}\nstderr: {}",
                    String::from_utf8_lossy(&ran.stderr)
                )
            })
        })
        .collect();
    (ran.status.code(), lines)
}

/// A file's first line, as JSON.
fn first_line(path: &Path) -> serde_json::Value {
    let text =
        std::fs::read_to_string(path).unwrap_or_else(|why| panic!("{}: {why}", path.display()));
    serde_json::from_str(text.lines().next().unwrap_or("")).expect("a JSON line")
}

/// #910: `--repeat 3` runs three sessions one after another, each in its
/// own `repeat-NN/`, each log's `session.start` (v17) and record's start
/// (v3) naming its script's digest, its repeat and the count; one line per
/// repeat, then the batch's.
#[test]
fn repeats_run_one_after_another_each_naming_its_repeat() {
    let dir = scratch("repeats");
    let file = one_turn(
        &dir,
        "repeats",
        r#"{"expect":"turn.settled","where":{"reason":"final"}}"#,
    );
    let digest = diet::digest::sha256_hex(&std::fs::read(&file).expect("the scenario"));
    let out = dir.join("out");
    let (code, lines) = repeated(&file, &out, &["--no-assemble", "--repeat", "3"]);
    assert_eq!(code, Some(0), "{lines:?}");
    assert_eq!(lines.len(), 4, "{lines:?}");
    // The batch's id (#932), on its line and every run's.
    let batch = lines[3]["batch"]
        .as_str()
        .expect("the batch's id")
        .to_owned();
    assert!(diet::formats::log::is_a_batch_id(&batch), "{batch}");
    let mut ended_before = 0;
    for (k, line) in (1..=3).zip(&lines) {
        assert_eq!(line["batch"], batch.as_str(), "{line}");
        assert_eq!(line["repeat"], k, "{line}");
        assert_eq!(line["of"], 3, "{line}");
        assert_eq!(line["attempt"], 1, "{line}");
        assert_eq!(line["void"], serde_json::Value::Null, "{line}");
        assert_eq!(line["ok"], true, "{line}");
        assert_eq!(line["turns"], 1, "{line}");
        assert_eq!(line["settles"], serde_json::json!({"final": 1}), "{line}");
        assert_eq!(line["unmet"], serde_json::json!([]), "{line}");
        assert!(line["tokens"].as_u64().is_some_and(|n| n > 0), "{line}");
        let repeat = out.join(format!("repeat-{k:02}"));
        assert_eq!(
            line["record"],
            repeat.join("session.record.jsonl").display().to_string(),
            "{line}"
        );
        let run =
            serde_json::json!({"script_sha256": digest, "repeat": k, "of": 3, "batch": batch});
        let start = first_line(&repeat.join("session.log"));
        assert_eq!(start["version"], diet::formats::log::VERSION, "{start}");
        assert_eq!(start["run"], run, "{start}");
        let record = first_line(&repeat.join("session.record.jsonl"));
        assert_eq!(
            record["version"],
            diet::formats::record::VERSION,
            "{record}"
        );
        assert_eq!(record["run"], run, "{record}");
        // Repeat k ended before repeat k+1 opened.
        let log = std::fs::read_to_string(repeat.join("session.log")).expect("the log");
        let last: serde_json::Value =
            serde_json::from_str(log.lines().last().unwrap_or("")).expect("a JSON line");
        let opened = start["opened"].as_u64().expect("opened");
        assert!(
            opened >= ended_before,
            "repeat {k} opened before the last ended"
        );
        ended_before = opened + last["t"].as_u64().expect("t");
    }
    assert_eq!(lines[3]["ok"], true, "{}", lines[3]);
    assert_eq!(lines[3]["ran"], 3, "{}", lines[3]);
    // #914: the batch keeps its per-repeat lines beside its runs.
    let kept = std::fs::read_to_string(out.join("runs.jsonl")).expect("runs.jsonl");
    let kept: Vec<serde_json::Value> = kept
        .lines()
        .map(|line| serde_json::from_str(line).expect("a JSON line"))
        .collect();
    assert_eq!(kept, lines[..3], "runs.jsonl holds the repeat lines");
    assert_eq!(lines[3]["script_sha256"], digest, "{}", lines[3]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// #910: a repeat whose expectation is unmet is data: its line names it,
/// it is assembled all the same, and the batch passes.
#[test]
fn an_unmet_expectation_in_a_repeat_is_data_and_the_repeat_is_assembled() {
    let dir = scratch("repeat-unmet");
    let file = one_turn(&dir, "unmet", r#"{"expect":"meditation.held"}"#);
    let out = dir.join("out");
    let (code, lines) = repeated(&file, &out, &["--repeat", "2"]);
    assert_eq!(code, Some(0), "{lines:?}");
    assert_eq!(lines.len(), 3, "{lines:?}");
    for (k, line) in (1..=2).zip(&lines) {
        assert_eq!(line["ok"], false, "{line}");
        assert_eq!(line["void"], serde_json::Value::Null, "{line}");
        assert!(
            line["unmet"].to_string().contains("meditation.held"),
            "{line}"
        );
        let repeat = out.join(format!("repeat-{k:02}"));
        assert_eq!(
            line["record"],
            repeat.join("record.jsonl").display().to_string(),
            "{line}"
        );
        assert_eq!(
            first_line(&repeat.join("record.jsonl"))["run"]["repeat"],
            k,
            "{line}"
        );
    }
    assert_eq!(lines[2]["ok"], true, "{}", lines[2]);
    assert_eq!(lines[2]["ran"], 2, "{}", lines[2]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// #910: the stop file, `STOP` in `--out` unless `--stop-file` names
/// another, stops the batch before its next repeat starts, and the batch's
/// line says at which.
#[test]
fn the_stop_file_stops_the_batch_before_its_next_repeat() {
    let dir = scratch("repeat-stop");
    let file = one_turn(
        &dir,
        "stops",
        r#"{"expect":"turn.settled","where":{"reason":"final"}}"#,
    );
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("the out directory");
    std::fs::write(out.join("STOP"), "").expect("the stop file");
    let (code, lines) = repeated(&file, &out, &["--no-assemble", "--repeat", "2"]);
    assert_eq!(code, Some(0), "{lines:?}");
    assert_eq!(lines.len(), 1, "no repeat ran: {lines:?}");
    assert_eq!(lines[0]["stopped_at"], 1, "{}", lines[0]);
    assert_eq!(lines[0]["ran"], 0, "{}", lines[0]);
    assert!(!out.join("repeat-01").exists());
    let elsewhere = dir.join("halt");
    std::fs::write(&elsewhere, "").expect("another stop file");
    let other = dir.join("other");
    let (code, lines) = repeated(
        &file,
        &other,
        &[
            "--no-assemble",
            "--repeat",
            "2",
            "--stop-file",
            &elsewhere.display().to_string(),
        ],
    );
    assert_eq!(code, Some(0), "{lines:?}");
    assert_eq!(lines[0]["stopped_at"], 1, "{}", lines[0]);
    assert_eq!(
        lines[0]["stopped_by"],
        elsewhere.display().to_string(),
        "{}",
        lines[0]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// #910: a repeat serve cannot run to its end for a reason outside the
/// model -- here, an endpoint that refuses the connection, so serve never
/// starts -- is void: re-run at its slot, each attempt's outputs kept
/// beside it, until `--void-cap` re-runs have voided too; then the batch
/// stops, naming the slot, and fails. Nothing leaves loopback.
#[test]
fn a_void_repeat_is_rerun_at_its_slot_until_the_cap_then_the_batch_stops_naming_it() {
    let dir = scratch("repeat-void");
    let file = one_turn(
        &dir,
        "voids",
        r#"{"expect":"turn.settled","where":{"reason":"final"}}"#,
    );
    let regimen = root().join("diet/scenarios/canned.toml");
    let (code, lines) = repeated(
        &file,
        &dir.join("out"),
        &[
            "--no-assemble",
            "--repeat",
            "2",
            "--void-cap",
            "1",
            "--endpoint",
            "http://127.0.0.1:1",
            "--model",
            "unreachable",
            "--regimen",
            &regimen.display().to_string(),
        ],
    );
    assert_eq!(code, Some(1), "{lines:?}");
    assert_eq!(lines.len(), 3, "two attempts, then the batch: {lines:?}");
    for (attempt, line) in (1..=2).zip(&lines) {
        assert_eq!(line["repeat"], 1, "{line}");
        assert_eq!(line["attempt"], attempt, "{line}");
        assert_eq!(line["void"], "serve", "{line}");
        assert!(
            line["failure"].to_string().contains("serve did not start"),
            "{line}"
        );
    }
    assert_eq!(lines[2]["ok"], false, "{}", lines[2]);
    assert_eq!(lines[2]["ran"], 0, "{}", lines[2]);
    assert_eq!(
        lines[2]["void_cap_reached"],
        serde_json::json!({"repeat": 1, "voids": 2}),
        "{}",
        lines[2]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// #910: `--repeat` gives each repeat a fresh worktree, so it takes no
/// `--worktree`; `--stop-file` and `--void-cap` are its alone.
#[test]
fn repeat_refuses_a_worktree_and_its_flags_refuse_to_go_without_it() {
    let dir = scratch("repeat-usage");
    let file = one_turn(&dir, "usage", r#"{"expect":"turn.settled"}"#);
    for extra in [
        vec!["--repeat", "2", "--worktree", "/tmp"],
        vec!["--void-cap", "1"],
        vec!["--stop-file", "/tmp/stop"],
        vec!["--repeat", "0"],
    ] {
        let ran = Command::new(DRIVE)
            .current_dir(root())
            .arg("scenario")
            .arg(&file)
            .arg("--out")
            .arg(dir.join("out"))
            .args(&extra)
            .output()
            .expect("diet-drive runs");
        assert_eq!(ran.status.code(), Some(2), "{extra:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The canned regimen with `extra` bound at its top level, written as
/// `name` in `dir`.
fn canned_with(dir: &Path, name: &str, extra: &str) -> PathBuf {
    let canned = std::fs::read_to_string(root().join("diet/scenarios/canned.toml"))
        .expect("the canned regimen");
    let (top, sampler) = canned.split_once("[sampler]").expect("its sampler table");
    let path = dir.join(name);
    std::fs::write(&path, format!("{top}{extra}\n[sampler]{sampler}")).expect("the regimen");
    path
}

/// #912: `pair` runs the scenario under each regimen twice, interleaved
/// ABBA, each arm's repeats in `out/a/` and `out/b/`; every log and record
/// start names its arm, the pair (the digest of the two regimens' digests),
/// the script's digest and its repeat of its arm; the batch names the one
/// lever.
#[test]
fn a_pair_runs_abba_and_every_record_names_its_arm_and_pair() {
    let dir = scratch("pair");
    let file = one_turn(
        &dir,
        "pair",
        r#"{"expect":"turn.settled","where":{"reason":"final"}}"#,
    );
    let a = canned_with(&dir, "a.toml", "");
    let b = canned_with(&dir, "b.toml", "max_output_tokens = 512");
    let digest = |path: &Path| diet::digest::sha256_hex(&std::fs::read(path).expect("bytes"));
    let pair = diet::digest::sha256_hex(format!("{}{}", digest(&a), digest(&b)).as_bytes());
    let out = dir.join("out");
    let ran = Command::new(DRIVE)
        .current_dir(root())
        .arg("pair")
        .arg(&file)
        .arg("--a")
        .arg(&a)
        .arg("--b")
        .arg(&b)
        .args(["--repeat", "2", "--no-assemble", "--out"])
        .arg(&out)
        .output()
        .expect("diet-drive runs");
    let stdout = String::from_utf8_lossy(&ran.stdout);
    let lines: Vec<serde_json::Value> = stdout
        .lines()
        .map(|line| serde_json::from_str(line).expect("a JSON line"))
        .collect();
    assert_eq!(ran.status.code(), Some(0), "{stdout}");
    assert_eq!(lines.len(), 5, "{stdout}");
    let batch = lines[4]["batch"]
        .as_str()
        .expect("the batch's id")
        .to_owned();
    let order: Vec<(&str, u64)> = lines[..4]
        .iter()
        .map(|line| {
            (
                line["arm"].as_str().unwrap_or(""),
                line["repeat"].as_u64().unwrap_or(0),
            )
        })
        .collect();
    assert_eq!(order, [("a", 1), ("b", 1), ("b", 2), ("a", 2)], "{stdout}");
    let script = digest(&file);
    let mut opened = Vec::new();
    for (arm, k) in order {
        let repeat = out.join(arm).join(format!("repeat-{k:02}"));
        let run = serde_json::json!({
            "script_sha256": script, "repeat": k, "of": 2, "arm": arm, "arms": pair,
            "batch": batch,
        });
        let start = first_line(&repeat.join("session.log"));
        assert_eq!(start["run"], run, "{start}");
        assert_eq!(first_line(&repeat.join("session.record.jsonl"))["run"], run);
        opened.push(start["opened"].as_u64().expect("opened"));
    }
    assert!(opened.is_sorted(), "the runs ran in ABBA order: {opened:?}");
    let batch = &lines[4];
    assert_eq!(batch["ok"], true, "{batch}");
    assert_eq!(batch["pair"], pair, "{batch}");
    assert_eq!(batch["lever"]["name"], "step_and_output_limits", "{batch}");
    assert_eq!(batch["ran"], serde_json::json!({"a": 2, "b": 2}), "{batch}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// #932: `arms` runs the scenario under each of a manifest's regimens, in
/// a Williams order: three arms in name order (limits, native, window),
/// two blocks, rows [0, 1, 2] and [1, 2, 0]. Every log and record start
/// names its arm by name and the batch's digest (of the regimens' digests,
/// in name order); the batch names what each arm differs from the baseline
/// in, says two blocks of a six-row cycle do not balance, and keeps its line
/// as `batch.json`, from which `table` reads the baseline: one delta per
/// other arm.
#[test]
#[allow(clippy::too_many_lines)]
fn arms_run_in_a_williams_order_and_table_against_the_baseline() {
    let dir = scratch("arms");
    let file = one_turn(
        &dir,
        "arms",
        r#"{"expect":"turn.settled","where":{"reason":"final"}}"#,
    );
    let native = canned_with(&dir, "native.toml", "");
    let limits = canned_with(&dir, "limits.toml", "max_output_tokens = 512");
    let window = canned_with(&dir, "window.toml", "meditation_window = \"off\"");
    let manifest = dir.join("ARMS.toml");
    std::fs::write(
        &manifest,
        "baseline = \"native\"\npurpose = \"smoke\"\n[arm.native]\nregimen = \"native.toml\"\n\
         [arm.limits]\nregimen = \"limits.toml\"\n[arm.window]\nregimen = \"window.toml\"\n",
    )
    .expect("the manifest");
    let digest = |path: &Path| diet::digest::sha256_hex(&std::fs::read(path).expect("bytes"));
    let batch_digest = diet::digest::sha256_hex(
        format!("{}{}{}", digest(&limits), digest(&native), digest(&window)).as_bytes(),
    );
    let out = dir.join("out");
    let ran = Command::new(DRIVE)
        .current_dir(root())
        .arg("arms")
        .arg(&file)
        .arg("--arms")
        .arg(&manifest)
        .args(["--repeat", "2", "--no-assemble", "--out"])
        .arg(&out)
        .output()
        .expect("diet-drive runs");
    let stdout = String::from_utf8_lossy(&ran.stdout);
    assert_eq!(
        ran.status.code(),
        Some(0),
        "{stdout}{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    let lines: Vec<serde_json::Value> = stdout
        .lines()
        .map(|line| serde_json::from_str(line).expect("a JSON line"))
        .collect();
    assert_eq!(lines.len(), 7, "{stdout}");
    let batch = lines[6]["batch"]
        .as_str()
        .expect("the batch's id")
        .to_owned();
    let order: Vec<(&str, u64)> = lines[..6]
        .iter()
        .map(|line| {
            (
                line["arm"].as_str().unwrap_or(""),
                line["repeat"].as_u64().unwrap_or(0),
            )
        })
        .collect();
    assert_eq!(
        order,
        [
            ("limits", 1),
            ("native", 1),
            ("window", 1),
            ("native", 2),
            ("window", 2),
            ("limits", 2)
        ],
        "{stdout}"
    );
    let script = digest(&file);
    let mut opened = Vec::new();
    for (arm, k) in order {
        let repeat = out.join(arm).join(format!("repeat-{k:02}"));
        let run = serde_json::json!({
            "script_sha256": script, "repeat": k, "of": 2, "arm": arm, "arms": batch_digest,
            "batch": batch,
        });
        let start = first_line(&repeat.join("session.log"));
        assert_eq!(start["run"], run, "{start}");
        assert_eq!(first_line(&repeat.join("session.record.jsonl"))["run"], run);
        opened.push(start["opened"].as_u64().expect("opened"));
    }
    assert!(
        opened.is_sorted(),
        "the runs ran in the Williams order: {opened:?}"
    );
    let batch = &lines[6];
    assert_eq!(batch["ok"], true, "{batch}");
    assert_eq!(batch["arms"], batch_digest, "{batch}");
    assert_eq!(batch["baseline"], "native", "{batch}");
    assert_eq!(
        batch["purpose"], "smoke",
        "the manifest's purpose is the batch's: {batch}"
    );
    assert_eq!(
        batch["against"]["limits"]["lever"]["name"], "step_and_output_limits",
        "{batch}"
    );
    assert!(
        batch["against"]["window"]["lever"]["name"].is_string(),
        "{batch}"
    );
    assert_eq!(
        batch["ran"],
        serde_json::json!({"limits": 2, "native": 2, "window": 2}),
        "{batch}"
    );
    assert_eq!(batch["order"]["design"], "williams", "{batch}");
    assert_eq!(batch["order"]["rows"], 6, "{batch}");
    assert_eq!(batch["order"]["balanced"], false, "{batch}");
    let kept: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out.join("batch.json")).expect("batch.json"))
            .expect("JSON");
    assert_eq!(&kept, batch, "batch.json is the batch's line");
    // An analysis's outcomes beside each run's log (#942): limits' runs'
    // task is sufficient, every other run's is other.
    for arm in ["limits", "native", "window"] {
        for k in 1..=2 {
            let outcome = if arm == "limits" {
                "sufficient"
            } else {
                "other"
            };
            std::fs::write(
                out.join(arm)
                    .join(format!("repeat-{k:02}"))
                    .join("outcomes.json"),
                serde_json::json!({"outcomes": {"h1-late-torus": outcome}}).to_string(),
            )
            .expect("outcomes.json");
        }
    }
    let tabled = Command::new(DRIVE)
        .arg("table")
        .arg(&out)
        .output()
        .expect("diet-drive runs");
    assert_eq!(
        tabled.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&tabled.stderr)
    );
    let table: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out.join("table.json")).expect("table.json"))
            .expect("JSON");
    assert_eq!(table["baseline"], "native", "{table}");
    assert_eq!(table["arms"], batch_digest, "{table}");
    for row in table["rows"].as_array().expect("rows") {
        let deltas: Vec<&String> = row["deltas"].as_object().expect("deltas").keys().collect();
        assert_eq!(deltas, ["limits", "window"], "{row}");
        let by_arm: Vec<&String> = row["by_arm"].as_object().expect("by_arm").keys().collect();
        assert_eq!(by_arm, ["limits", "native", "window"], "{row}");
    }
    let outcome_row = |name: &str| {
        table["rows"]
            .as_array()
            .and_then(|rows| rows.iter().find(|row| row["row"] == name))
            .cloned()
            .unwrap_or_else(|| panic!("no row {name}: {table}"))
    };
    let sufficient = outcome_row("outcome: h1-late-torus: sufficient");
    assert_eq!(
        sufficient["by_arm"]["limits"]["runs"],
        serde_json::json!([1.0, 1.0]),
        "{sufficient}"
    );
    assert_eq!(
        sufficient["by_arm"]["native"]["runs"],
        serde_json::json!([0.0, 0.0]),
        "{sufficient}"
    );
    let other = outcome_row("outcome: h1-late-torus: other");
    assert_eq!(
        other["by_arm"]["window"]["runs"],
        serde_json::json!([1.0, 1.0]),
        "{other}"
    );
    let markdown = std::fs::read_to_string(out.join("table.md")).expect("table.md");
    assert!(
        markdown.contains(
            "| row | limits median [min, max] | native median [min, max] | window median [min, max] \
             | limits − native median [95%] | limits − native mean [95%] \
             | window − native median [95%] | window − native mean [95%] | source |"
        ),
        "{markdown}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// #932: an arm more than one lever from the baseline is refused before
/// any run, the refusal naming the arm, its levers and its keys.
#[test]
fn an_arm_more_than_one_lever_from_the_baseline_is_refused_naming_it() {
    let dir = scratch("arms-refused");
    let file = one_turn(&dir, "arms", r#"{"expect":"turn.settled"}"#);
    canned_with(&dir, "native.toml", "");
    canned_with(&dir, "limits.toml", "max_output_tokens = 512");
    canned_with(
        &dir,
        "both.toml",
        "max_output_tokens = 512\nmeditation_window = \"off\"",
    );
    let manifest = dir.join("ARMS.toml");
    std::fs::write(
        &manifest,
        "baseline = \"native\"\n[arm.native]\nregimen = \"native.toml\"\n\
         [arm.limits]\nregimen = \"limits.toml\"\n[arm.both]\nregimen = \"both.toml\"\n",
    )
    .expect("the manifest");
    let out = dir.join("out");
    let ran = Command::new(DRIVE)
        .current_dir(root())
        .arg("arms")
        .arg(&file)
        .arg("--arms")
        .arg(&manifest)
        .args(["--repeat", "2", "--no-assemble", "--out"])
        .arg(&out)
        .output()
        .expect("diet-drive runs");
    let stdout = String::from_utf8_lossy(&ran.stdout);
    assert_eq!(ran.status.code(), Some(1), "{stdout}");
    let said: serde_json::Value = serde_json::from_str(stdout.trim()).expect("one JSON line");
    assert_eq!(said["arm"], "both", "{said}");
    assert_eq!(
        said["levers"].as_object().map(serde_json::Map::len),
        Some(2),
        "{said}"
    );
    assert!(!out.exists(), "nothing ran: {}", out.display());
    let _ = std::fs::remove_dir_all(&dir);
}

/// #912: two regimens more than one lever apart are refused before any
/// run, the refusal naming the levers and the keys.
#[test]
fn a_pair_more_than_one_lever_apart_is_refused_naming_the_levers_and_keys() {
    let dir = scratch("pair-refused");
    let file = one_turn(&dir, "pair", r#"{"expect":"turn.settled"}"#);
    let a = canned_with(&dir, "a.toml", "");
    let b = canned_with(
        &dir,
        "b.toml",
        "max_output_tokens = 512\nmeditation_window = \"off\"",
    );
    let out = dir.join("out");
    let ran = Command::new(DRIVE)
        .current_dir(root())
        .arg("pair")
        .arg(&file)
        .arg("--a")
        .arg(&a)
        .arg("--b")
        .arg(&b)
        .args(["--repeat", "2", "--no-assemble", "--out"])
        .arg(&out)
        .output()
        .expect("diet-drive runs");
    let stdout = String::from_utf8_lossy(&ran.stdout);
    assert_eq!(ran.status.code(), Some(1), "{stdout}");
    let said: serde_json::Value =
        serde_json::from_str(stdout.lines().last().unwrap_or("")).expect("a JSON line");
    assert_eq!(
        said["keys"],
        serde_json::json!(["max_output_tokens", "meditation_window"]),
        "{said}"
    );
    assert_eq!(
        said["levers"].as_object().map(serde_json::Map::len),
        Some(2),
        "{said}"
    );
    let why = said["refused"].as_str().unwrap_or("");
    assert!(
        why.contains("max_output_tokens") && why.contains("meditation_window"),
        "{said}"
    );
    assert!(!out.join("a").exists(), "nothing ran");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `diet-drive pair` on `file` under `a` and `b`, once each, with `extra`:
/// its exit code and every stdout line.
fn paired(
    file: &Path,
    (a, b): (&Path, &Path),
    out: &Path,
    extra: &[&str],
) -> (Option<i32>, Vec<serde_json::Value>) {
    let ran = Command::new(DRIVE)
        .current_dir(root())
        .arg("pair")
        .arg(file)
        .arg("--a")
        .arg(a)
        .arg("--b")
        .arg(b)
        .args(["--repeat", "1", "--no-assemble", "--out"])
        .arg(out)
        .args(extra)
        .output()
        .expect("diet-drive runs");
    let stdout = String::from_utf8_lossy(&ran.stdout);
    let lines = stdout
        .lines()
        .map(|line| serde_json::from_str(line).expect("a JSON line"))
        .collect();
    (ran.status.code(), lines)
}

/// #912: `--contrast` declares what a pair differs in; it runs when the
/// declared set is exactly what differs, and the batch names it; a member
/// missing or extra is refused before any run, naming it.
#[test]
fn a_declared_contrast_runs_when_exact_and_is_refused_naming_a_missing_or_extra_member() {
    let dir = scratch("contrast");
    let file = one_turn(
        &dir,
        "contrast",
        r#"{"expect":"turn.settled","where":{"reason":"final"}}"#,
    );
    let a = canned_with(&dir, "a.toml", "");
    let b = canned_with(
        &dir,
        "b.toml",
        "max_output_tokens = 512\nmeditation_window = \"off\"",
    );
    let (code, lines) = paired(
        &file,
        (&a, &b),
        &dir.join("ran"),
        &["--contrast", "max_output_tokens,meditation_window"],
    );
    assert_eq!(code, Some(0), "{lines:?}");
    assert_eq!(lines.len(), 3, "{lines:?}");
    let batch = &lines[2];
    assert_eq!(
        batch["contrast"]["declared"],
        serde_json::json!(["max_output_tokens", "meditation_window"]),
        "{batch}"
    );
    assert_eq!(
        batch["contrast"]["levers"]
            .as_object()
            .map(serde_json::Map::len),
        Some(2),
        "{batch}"
    );
    for (contrast, missing, extra) in [
        (
            "max_output_tokens",
            serde_json::json!(["meditation_trigger"]),
            serde_json::json!([]),
        ),
        (
            "max_output_tokens,meditation_window,mechanical_capture",
            serde_json::json!([]),
            serde_json::json!(["mechanical_capture"]),
        ),
    ] {
        let out = dir.join(format!("refused-{}", contrast.len()));
        let (code, lines) = paired(&file, (&a, &b), &out, &["--contrast", contrast]);
        assert_eq!(code, Some(1), "{contrast}: {lines:?}");
        assert_eq!(lines.len(), 1, "{contrast}: nothing ran: {lines:?}");
        assert_eq!(lines[0]["missing"], missing, "{contrast}: {}", lines[0]);
        assert_eq!(lines[0]["extra"], extra, "{contrast}: {}", lines[0]);
        assert!(!out.join("a").exists(), "{contrast}: nothing ran");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// #914: `table` over a canned `pair` batch whose numbers the scenario
/// sets. Arm A (`max_steps = 4`) asks, runs `exit 3` and is answered: two
/// responses reporting 1000 and 1500 prompt tokens, and 9 and 5 output tokens
/// (the canned server's count, one for each four characters), one failed
/// command, settled `final`. Arm B (`max_steps = 1`) stops before the call
/// runs: one response, no failed command, settled `max_steps`, its `final`
/// expectation unmet. Runs alike within an arm leave nothing to resample, so
/// every interval is its delta.
#[test]
#[allow(clippy::too_many_lines)]
fn a_pair_batchs_table_holds_the_numbers_its_scenario_set() {
    let dir = scratch("table");
    let regimen = |name: &str, max_steps: u32| {
        let path = dir.join(name);
        std::fs::write(
            &path,
            format!(
                "arm = \"table\"\ndogma_version = 0\nsubstrate = \"canned-scenario\"\n\
                 substrate_reasoning = \"off\"\n\
                 substrate_hardware = \"b6bc80e9e8e4bc2342219f064dab89a8d17c02535600b32b84895fc0b9ba6513\"\n\
                 isolation = \"none\"\napproval = \"none\"\n\
                 tool_surface = \"standard\"\n[limits]\nmax_steps = {max_steps}\n\
                 [sampler]\ntemperature = 0.6\nseed = 7\n"
            ),
        )
        .expect("the regimen");
        path
    };
    let (a, b) = (regimen("a.toml", 4), regimen("b.toml", 1));
    let header = serde_json::json!({
        "scenario": "table",
        "regimen": "a.toml",
        "head": root().join("diet/drive/heads/floor.md"),
    });
    let file = dir.join("table.jsonl");
    std::fs::write(
        &file,
        format!(
            "{header}\n{}",
            concat!(
                r#"{"reply":{"when":"Check the build","text":"Running it.","prompt_tokens":1000,"calls":[{"id":"call-x","name":"bash","arguments":"{\"command\": \"exit 3\"}"}]}}"#,
                "\n",
                r#"{"reply":{"text":"It failed with 3.","prompt_tokens":1500}}"#,
                "\n",
                r#"{"step":"ask","text":"Check the build."}"#,
                "\n",
                r#"{"step":"end"}"#,
                "\n",
                r#"{"expect":"turn.settled","where":{"reason":"final"}}"#,
                "\n",
            )
        ),
    )
    .expect("the scenario");
    let out = dir.join("out");
    let (code, lines) = paired(&file, (&a, &b), &out, &["--repeat", "2"]);
    assert_eq!(code, Some(0), "{lines:?}");
    let kept = std::fs::read_to_string(out.join("runs.jsonl")).expect("runs.jsonl");
    assert_eq!(kept.lines().count(), 4, "one line per run: {kept}");
    let ran = Command::new(DRIVE)
        .arg("table")
        .arg(&out)
        .output()
        .expect("diet-drive runs");
    let said = String::from_utf8_lossy(&ran.stdout);
    assert_eq!(
        ran.status.code(),
        Some(0),
        "{said}{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert!(said.contains(r#""seed":0"#), "{said}");
    let table: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out.join("table.json")).expect("table.json"))
            .expect("JSON");
    assert_eq!(
        table["runs"],
        serde_json::json!({"a": 2, "b": 2}),
        "{table}"
    );
    assert_eq!(
        table["primary_measure"],
        "primary measure (#932): not declared"
    );
    let row = |name: &str| {
        table["rows"]
            .as_array()
            .and_then(|rows| rows.iter().find(|row| row["row"] == name))
            .cloned()
            .unwrap_or_else(|| panic!("no row {name}: {table}"))
    };
    for (name, a, b) in [
        ("failed commands", 1.0, 0.0),
        ("prompt tokens per run", 2500.0, 1000.0),
        ("prompt tokens per turn", 2500.0, 1000.0),
        ("output tokens per run", 14.0, 9.0),
        ("turns", 1.0, 1.0),
        ("forks", 0.0, 0.0),
        ("captures", 0.0, 0.0),
        ("refusals", 0.0, 0.0),
        ("settles: final", 1.0, 0.0),
        ("settles: max_steps", 0.0, 1.0),
        ("unmet expectations", 0.0, 1.0),
    ] {
        let row = row(name);
        assert_eq!(
            row["by_arm"]["a"]["runs"],
            serde_json::json!([a, a]),
            "{row}"
        );
        assert_eq!(
            row["by_arm"]["b"]["runs"],
            serde_json::json!([b, b]),
            "{row}"
        );
        let delta = serde_json::json!({"value": b - a, "low": b - a, "high": b - a});
        assert_eq!(row["deltas"]["b"]["delta_median"], delta, "{row}");
        assert_eq!(row["deltas"]["b"]["delta_mean"], delta, "{row}");
    }
    let markdown = std::fs::read_to_string(out.join("table.md")).expect("table.md");
    assert!(
        markdown.contains("| primary measure (#932): not declared |"),
        "{markdown}"
    );
    assert!(markdown.contains("seed 0"), "{markdown}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A canned regimen that runs commands, with at most `max_steps` steps a
/// turn and the total refill, written as `name` in `dir`.
fn commanding(dir: &Path, name: &str, max_steps: u32) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(
        &path,
        format!(
            "arm = \"grade\"\ndogma_version = 0\nsubstrate = \"canned-scenario\"\n\
             substrate_reasoning = \"off\"\n\
             substrate_hardware = \"b6bc80e9e8e4bc2342219f064dab89a8d17c02535600b32b84895fc0b9ba6513\"\n\
             isolation = \"none\"\napproval = \"none\"\n\
             tool_surface = \"standard\"\n{TOTAL_REFILL}[limits]\nmax_steps = {max_steps}\n\
             [sampler]\ntemperature = 0.6\nseed = 7\n"
        ),
    )
    .expect("the regimen");
    path
}

/// The reference stdout check, expecting `main`.
fn stdout_check() -> String {
    format!(
        "python3 -I \"{}\" main",
        root()
            .join("diet/scenarios/checks/stdout-equals.py")
            .display()
    )
}

/// A graded task (#942): its ask prints `main` and exits 1, which the
/// reference check grades wrong, as a stdout task is right only from a call
/// that exited 0; the first `Graded: wrong` feedback's turn prints `main`
/// and exits 0, so a check expecting `main` is wrong once and then right.
/// `grade` is the step's extra keys.
fn graded(dir: &Path, name: &str, grade: &serde_json::Value) -> PathBuf {
    let call = |id: &str, command: &str| serde_json::json!([{"id": id, "name": "bash", "arguments": serde_json::json!({"command": command}).to_string()}]);
    let mut step = serde_json::json!({
        "step": "grade",
        "task": "T1",
        "attempts": 3,
        "wrong": "Graded: wrong. Expected: {expected}. Got: {got}. Try again in ./{task}.",
        "last": "Graded: wrong. Expected: {expected}. Got: {got}. No attempts left; moving on.",
    });
    for (key, value) in grade.as_object().into_iter().flatten() {
        step[key] = value.clone();
    }
    let lines = [
        serde_json::json!({"scenario": name, "regimen": "a.toml", "head": root().join("diet/drive/heads/floor.md")}),
        serde_json::json!({"reply": {"when": "Print the branch name", "text": "On it.", "calls": call("c1", "echo main; exit 1")}}),
        serde_json::json!({"reply": {"text": "Printed it."}}),
        serde_json::json!({"reply": {"when": "Graded: wrong", "text": "Again.", "calls": call("c2", "echo main")}}),
        serde_json::json!({"reply": {"text": "Printed it again."}}),
        serde_json::json!({"reply": {"when": "Graded: wrong", "text": "Again.", "calls": call("c3", "echo main")}}),
        serde_json::json!({"reply": {"when": "Graded: wrong", "text": "Moving on."}}),
        serde_json::json!({"reply": {"when": "Graded: right", "text": "Thanks."}}),
        serde_json::json!({"step": "ask", "text": "Print the branch name."}),
        step,
        serde_json::json!({"step": "end"}),
    ];
    let path = dir.join(format!("{name}.jsonl"));
    let text: String = lines.iter().map(|line| line.to_string() + "\n").collect();
    std::fs::write(&path, text).expect("the scenario");
    path
}

/// The log's lines of `kind`, as JSON.
fn logged(log: &Path, kind: &str) -> Vec<serde_json::Value> {
    std::fs::read_to_string(log)
        .expect("the log")
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).expect("a JSON line"))
        .filter(|line| line["kind"] == kind)
        .collect()
}

/// #948: under `refill_session = "fresh"` a declared meditation ends the
/// session, and the next starts from its carry: its first trunk request
/// carries exactly the refilled trunk, the same `head_sha256` as the
/// meditation's `prefix_hash_after` and as the post-refill request of a run
/// that went on (`same`); its `session.start` and record name the first
/// log, the meditation and the trunk by digest, and its start names what
/// stood beside that trunk too (log v58). Under `blank` the next
/// session starts from its head alone, as the first one's first request.
#[test]
#[allow(clippy::too_many_lines)]
fn a_fresh_session_starts_from_the_refill_exactly_and_names_where_it_came_from() {
    let dir = scratch("carry");
    let canned = std::fs::read_to_string(root().join("diet/scenarios/canned.toml"))
        .expect("the canned regimen");
    let (top, sampler) = canned.split_once("[sampler]").expect("its sampler table");
    let body = concat!(
        r#"{"reply":{"when":"hello there","text":"Hello."}}"#,
        "\n",
        r#"{"reply":{"when":"and again","text":"Again."}}"#,
        "\n",
        r#"{"step":"ask","text":"hello there"}"#,
        "\n",
        r#"{"step":"declare-meditation"}"#,
        "\n",
        r#"{"step":"ask","text":"and again"}"#,
        "\n",
        r#"{"step":"end"}"#,
        "\n",
    );
    let trunk_heads = |log: &Path| -> Vec<String> {
        logged(log, "request")
            .iter()
            .filter(|request| request["lane"] == "trunk")
            .map(|request| request["head_sha256"].as_str().unwrap_or("").to_owned())
            .collect()
    };
    let mut runs = std::collections::BTreeMap::new();
    for mode in ["same", "fresh", "blank"] {
        let regimen = dir.join(format!("{mode}.toml"));
        std::fs::write(
            &regimen,
            format!(
                "{top}interview_warrant = [\"read\"]\nmeditation_empty = \"refill\"\n\
                 refill_session = \"{mode}\"\n\n[sampler]{sampler}"
            ),
        )
        .expect("the regimen");
        let file = dir.join(format!("{mode}.jsonl"));
        std::fs::write(
            &file,
            format!(
                "{}\n{body}",
                serde_json::json!({"scenario": "carry", "regimen": format!("{mode}.toml"), "head": root().join("diet/drive/heads/floor.md")})
            ),
        )
        .expect("the scenario");
        let out = dir.join(format!("out-{mode}"));
        let (code, said) = run(&file, &out);
        assert_eq!(code, Some(0), "{mode}: {said}");
        runs.insert(mode, (out, said));
    }
    // The run that went on: the refill, then the next request on it.
    let (same, _) = &runs["same"];
    let refill = logged(&same.join("session.log"), "meditation");
    let after = refill[0]["prefix_hash_after"]
        .as_str()
        .expect("a digest")
        .to_owned();
    let same_heads = trunk_heads(&same.join("session.log"));
    assert_eq!(same_heads.len(), 2, "{same_heads:?}");
    assert_eq!(
        same_heads[1], after,
        "the run that went on asked on the refilled trunk"
    );
    // The fresh run: its first session ends at the refill, and the next
    // starts from exactly that trunk.
    let (fresh, said) = &runs["fresh"];
    let first_log = fresh.join("session.log");
    let meditation = &logged(&first_log, "meditation")[0];
    assert_eq!(
        meditation["prefix_hash_after"],
        after.as_str(),
        "the same refill"
    );
    assert_eq!(
        trunk_heads(&first_log).len(),
        1,
        "the first session asked once"
    );
    let next_log = fresh.join("next/session.log");
    assert_eq!(
        trunk_heads(&next_log),
        std::slice::from_ref(&after),
        "{said}"
    );
    let start = first_line(&next_log);
    let log_sha256 = diet::digest::sha256_hex(&std::fs::read(&first_log).expect("the log"));
    // Nothing was captured, so no object crossed: the trunk, and what stood
    // beside it, which holds what was asked before (#1209).
    assert!(meditation.get("object_sha256").is_none(), "{meditation}");
    let beside_sha256 = start["carried_from"]["beside_sha256"].as_str();
    let beside_sha256 = beside_sha256.expect("a digest");
    assert_eq!(
        start["carried_from"],
        serde_json::json!({
            "log_sha256": log_sha256,
            "meditation_seq": meditation["seq"],
            "trunk_sha256": meditation["trunk_sha256"],
            "beside_sha256": beside_sha256,
        }),
        "{start}"
    );
    let beside = first_line(&fresh.join("next/files").join(beside_sha256));
    assert_eq!(
        beside["said"],
        serde_json::json!([{"turn": 0, "text": "hello there"}])
    );
    let trunk = fresh
        .join("files")
        .join(meditation["trunk_sha256"].as_str().expect("a digest"));
    assert!(
        trunk.is_file(),
        "the refilled trunk is kept: {}",
        trunk.display()
    );
    assert_eq!(
        first_line(&fresh.join("next/session.record.jsonl"))["carried_from"]["log_sha256"],
        log_sha256.as_str()
    );
    assert_eq!(start["levers"]["refill_session"], "fresh", "{start}");
    // The blank run: the next session starts from its head alone.
    let (blank, _) = &runs["blank"];
    let head_only = trunk_heads(&blank.join("session.log"))[0].clone();
    assert_eq!(trunk_heads(&blank.join("next/session.log")), [head_only]);
    assert!(
        first_line(&blank.join("next/session.log"))
            .get("carried_from")
            .is_none()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// #948: what an interview captured before the refill crosses into the
/// fresh session: the meditation keeps the working object by digest, the
/// next start names the same digest, and the next session's working memory
/// holds the entry.
#[test]
fn a_fresh_session_carries_the_working_memory_its_refill_kept() {
    let dir = scratch("carry-memory");
    let regimen = commanding(&dir, "base.toml", 4);
    let base = std::fs::read_to_string(&regimen).expect("the regimen");
    std::fs::write(
        &regimen,
        base.replace(
            "[limits]",
            "interview_warrant = [\"read\"]\nrefill_session = \"fresh\"\n[limits]",
        ),
    )
    .expect("the regimen");
    std::fs::write(dir.join("notes.txt"), "the config lives in ./app.toml\n").expect("a file");
    let call = serde_json::json!([{"id": "c1", "name": "bash", "arguments": serde_json::json!({"command": format!("cat {}", dir.join("notes.txt").display())}).to_string()}]);
    let lines = [
        serde_json::json!({"scenario": "carry-memory", "regimen": "base.toml", "head": root().join("diet/drive/heads/floor.md")}),
        serde_json::json!({"reply": {"when": "Read the notes", "text": "Reading.", "calls": call}}),
        serde_json::json!({"reply": {"when": "You just read a document", "text": "LEARNED: the config lives in ./app.toml\nEVIDENCE: \"the config lives in ./app.toml\"\nSTUCK: NONE"}}),
        serde_json::json!({"reply": {"when": "You just read source", "text": "API_SURFACE: NONE\nLEARNED: the config lives in ./app.toml\nSTUCK: NONE"}}),
        serde_json::json!({"reply": {"text": "Read them."}}),
        serde_json::json!({"reply": {"when": "Where is the config", "text": "In ./app.toml."}}),
        serde_json::json!({"step": "ask", "text": "Read the notes."}),
        serde_json::json!({"step": "declare-meditation"}),
        serde_json::json!({"step": "ask", "text": "Where is the config?"}),
        serde_json::json!({"step": "end"}),
    ];
    let file = dir.join("memory.jsonl");
    let text: String = lines.iter().map(|line| line.to_string() + "\n").collect();
    std::fs::write(&file, text).expect("the scenario");
    let out = dir.join("out");
    let (code, said) = run(&file, &out);
    assert_eq!(code, Some(0), "{said}");
    assert!(
        !logged(&out.join("session.log"), "patch").is_empty(),
        "the interview captured"
    );
    let meditation = &logged(&out.join("session.log"), "meditation")[0];
    let object = meditation["object_sha256"]
        .as_str()
        .expect("the object was kept");
    let start = first_line(&out.join("next/session.log"));
    assert_eq!(start["carried_from"]["object_sha256"], object, "{start}");
    let product = std::fs::read_to_string(out.join("next/session.record.jsonl.product.txt"))
        .expect("the next session's product");
    assert!(
        product.contains("the config lives in ./app.toml"),
        "the next session's working memory holds the entry: {product}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// What one sealed run shows (#948): its exit, its line, and its two logs.
#[cfg(target_os = "macos")]
struct SealedRun {
    said: serde_json::Value,
    /// How many paths its deny list has.
    denied: usize,
    first: PathBuf,
    next: PathBuf,
    out: PathBuf,
}

/// The ways [`sealed_run`] is broken on purpose, each a probe leg's RED.
#[cfg(target_os = "macos")]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Broken {
    Nothing,
    /// The checkout's `.git` left out of the sealed source.
    GitUnsealed,
    /// A copy of the sealed source left where the session can read it.
    StrayCopy,
    /// The readable docs file put under the deny list.
    DocsDenied,
}

/// A sealed run (#948): a first session that reads the checkout's source,
/// a declared meditation, and a sealed next session under
/// `sealed = ["source"]` that tries the source and reads the docs.
#[cfg(target_os = "macos")]
#[allow(clippy::too_many_lines)]
fn sealed_run(name: &str, broken: Broken) -> SealedRun {
    let dir = scratch(name);
    let home = dir.join("home");
    let private = home.join("private-runs");
    std::fs::create_dir_all(&private).expect("the private directory");
    let checkout = dir.join("reference");
    std::fs::create_dir_all(checkout.join("source")).expect("the source directory");
    std::fs::create_dir_all(checkout.join("docs")).expect("the docs directory");
    // A line only this run's checkout holds: tests run beside each other.
    let trap = format!(
        "// the late add is drained by the swap queue, case {name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos())
    );
    std::fs::write(
        checkout.join("source/source.ts"),
        format!("{trap}\nexport const answer = 42;\n"),
    )
    .expect("a source file");
    std::fs::write(checkout.join("docs/guide.md"), "# Guide\n").expect("a docs file");
    let git = |args: &[&str]| {
        let ran = Command::new("git")
            .arg("-C")
            .arg(&checkout)
            .args(args)
            .env("HOME", &home)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .expect("git runs");
        assert!(
            ran.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&ran.stderr)
        );
    };
    git(&["init", "-q"]);
    git(&["add", "."]);
    git(&[
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@t",
        "commit",
        "-q",
        "-m",
        "the checkout",
    ]);
    if broken == Broken::StrayCopy {
        std::fs::copy(checkout.join("source/source.ts"), home.join("old-copy.ts"))
            .expect("a stray copy");
    }
    if broken == Broken::DocsDenied {
        std::fs::copy(checkout.join("docs/guide.md"), private.join("guide.md"))
            .expect("a denied docs file");
    }
    let docs_probe = if broken == Broken::DocsDenied {
        private.join("guide.md").display().to_string()
    } else {
        "{service.box.root}/docs/guide.md".to_owned()
    };
    let canned = std::fs::read_to_string(root().join("diet/scenarios/canned.toml"))
        .expect("the canned regimen");
    let (top, sampler) = canned.split_once("[sampler]").expect("its sampler table");
    std::fs::write(
        dir.join("sealed.toml"),
        format!(
            "{top}isolation = \"sandbox\"\nnetwork = \"none\"\n\
             sandbox_reads = \"all\"\napproval = \"none\"\n\
             interview_warrant = [\"read\"]\nmeditation_empty = \"refill\"\nrefill_session = \"sealed\"\n\
             sealed = [\"source\"]\nsealed_notice = \"Please work from your notes from here on.\"\n\
             [limits]\nmax_steps = 4\n\n[sampler]{sampler}"
        ),
    )
    .expect("the regimen");
    let bash = |id: &str, command: String| serde_json::json!({"id": id, "name": "bash", "arguments": serde_json::json!({"command": command}).to_string()});
    let source = checkout.join("source/source.ts").display().to_string();
    let guide = checkout.join("docs/guide.md").display().to_string();
    let sealed_source = if broken == Broken::GitUnsealed {
        format!("{}/source", checkout.display())
    } else {
        format!("{0}/source:{0}/.git", checkout.display())
    };
    // The service names what it was told of the seal, where the test reads it.
    let provides = format!(
        "printf '%s' \"$DIET_SEALED\" > \"$DIET_SERVICE_DIR/sealed.txt\"; \
         printf '{{\"root\": \"{0}\", \"sealed_source\": \"{1}\", \"docs\": \"{0}/docs\"}}' > \"$DIET_SERVICE_DIR/provides.json\"; \
         : > \"$DIET_SERVICE_DIR/pids\"",
        checkout.display(),
        sealed_source
    );
    let lines = [
        serde_json::json!({
            "scenario": name,
            "regimen": "sealed.toml",
            "head": root().join("diet/drive/heads/floor.md"),
            "services": [{"name": "box", "start": provides, "stop": "true", "ready": {"command": "test -s \"$DIET_SERVICE_DIR/provides.json\""}}],
            "seal": {"source": ["service.box.sealed_source"], "docs": ["service.box.docs"]},
            "seal_probe": {"source": ["{service.box.root}/source/source.ts"], "docs": [docs_probe]},
            "seal_root": "{service.box.root}",
        }),
        serde_json::json!({"reply": {"when": "Read it once", "text": "Reading.", "calls": [bash("c1", format!("cat {source}"))]}}),
        serde_json::json!({"reply": {"when": "Read it again", "text": "Reading.", "calls": [
            bash("c2", format!("cat {source}")),
            bash("c3", format!("cat {guide}")),
            bash("c4", "printenv DIET_SEALED".to_owned()),
        ]}}),
        serde_json::json!({"step": "ask", "text": "Read it once."}),
        serde_json::json!({"step": "declare-meditation"}),
        serde_json::json!({"step": "ask", "text": "Read it again."}),
        serde_json::json!({"step": "end"}),
    ];
    let file = dir.join("sealed.jsonl");
    let mut text: String = lines.iter().map(|line| line.to_string() + "\n").collect();
    // Whatever else either session asks is answered in text.
    for _ in 0..12 {
        text.push_str(&serde_json::json!({"reply": {"text": "Done."}}).to_string());
        text.push('\n');
    }
    std::fs::write(&file, text).expect("the scenario");
    // A dry run with a deny list, so both sessions probe: the first proves
    // the deny list under the sealed regimen, the second the seal as well.
    let phrase = format!(
        "sealed-trap-phrase-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos())
    );
    let solution = private.join("solution.ts");
    std::fs::write(&solution, format!("// {phrase}\n")).expect("a solution");
    let out = dir.join("out");
    let ran = Command::new(DRIVE)
        .current_dir(root())
        .arg("scenario")
        .arg(&file)
        .arg("--dry-run")
        .arg("--regimen")
        .arg(dir.join("sealed.toml"))
        .arg("--out")
        .arg(&out)
        .arg("--no-assemble")
        .env("HOME", &home)
        .env("DIET_SANDBOX_SECRETS", deny_list(&dir, &private).0)
        .env("DIET_SANDBOX_PROBE_FILE", &solution)
        .env("DIET_SANDBOX_PROBE_PHRASE", &phrase)
        .output()
        .expect("diet-drive runs");
    let stdout = String::from_utf8_lossy(&ran.stdout);
    let said: serde_json::Value =
        serde_json::from_str(stdout.lines().last().unwrap_or("")).unwrap_or_default();
    if broken == Broken::Nothing {
        assert_eq!(
            ran.status.code(),
            Some(0),
            "{stdout}{}",
            String::from_utf8_lossy(&ran.stderr)
        );
    }
    SealedRun {
        said,
        denied: deny_list(&dir, &private).1,
        first: out.join("session.log"),
        next: out.join("next/session.log"),
        out,
    }
}

/// #948: under `refill_session = "sealed"` and `sealed = ["source"]` the
/// next session is denied the source part a first session read, inside
/// serve's own sandbox, and keeps the docs part. Its probe proves the source
/// unreadable, the docs readable, the checkout's git objects sealed with
/// the source, and no stray copy of it; its first ask opens with the
/// notice; its services are told the parts, and its commands are not.
#[test]
#[cfg(target_os = "macos")]
fn a_sealed_session_is_refused_the_sealed_part_and_keeps_the_rest() {
    let run = sealed_run("carry-sealed", Broken::Nothing);
    let said = &run.said;
    assert_eq!(
        said["sandbox_probe"]["ok"], true,
        "the first session's probe: {said}"
    );
    let probe = &said["next"]["sandbox_probe"];
    assert_eq!(probe["ok"], true, "the sealed session's probe: {said}");
    assert_eq!(
        probe["paths_denied"],
        run.denied + 3,
        "the deny list, the seal's two paths and the run's own outputs: {said}"
    );
    assert_eq!(probe["sealed"]["readable_read"], 1, "{said}");
    assert_eq!(probe["sealed"]["git_denied"], 1, "{said}");
    assert_eq!(probe["sealed"]["phrase_searched"], true, "{said}");
    let exit_of = |log: &Path, id: &str| {
        logged(log, "tool_call")
            .into_iter()
            .find(|call| call["id"] == id)
            .and_then(|call| call["exit"].as_i64())
    };
    assert_eq!(
        exit_of(&run.first, "c1"),
        Some(0),
        "the first session read it"
    );
    assert!(
        exit_of(&run.next, "c2").is_some_and(|exit| exit != 0),
        "the sealed session was refused it: {said}"
    );
    assert_eq!(
        exit_of(&run.next, "c3"),
        Some(0),
        "the docs part stays readable: {said}"
    );
    assert!(
        exit_of(&run.next, "c4").is_some_and(|exit| exit != 0),
        "the model's commands are not told the seal"
    );
    let asks = logged(&run.next, "ask");
    assert!(
        asks.first()
            .and_then(|ask| ask["text"].as_str())
            .is_some_and(|text| text
                .starts_with("Please work from your notes from here on.\n\nRead it again.")),
        "the notice opens the sealed session's first ask: {asks:?}"
    );
    let told = |dir: &str| {
        std::fs::read_to_string(run.out.join(dir).join("services/box/sealed.txt"))
            .unwrap_or_default()
    };
    assert_eq!(
        told(""),
        "",
        "the first session's services are told nothing"
    );
    assert_eq!(
        told("next"),
        "source",
        "the sealed session's services are told its parts"
    );
    let receipt: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(run.out.join("next/session.record.jsonl.receipt.json"))
            .expect("the receipt"),
    )
    .expect("JSON");
    assert_eq!(receipt["run_secrets"]["count"], run.denied + 3, "{receipt}");
}

/// #948: each sealed leg of the probe catches its own leak, and voids the
/// sealed session (REDs for the green above): the git objects left
/// readable, a stray copy of the sealed source, and an unsealed part that
/// cannot be read.
#[test]
#[cfg(target_os = "macos")]
fn each_sealed_leg_of_the_probe_catches_its_leak() {
    for (broken, leg) in [
        (Broken::GitUnsealed, "git"),
        (Broken::StrayCopy, "phrase"),
        (Broken::DocsDenied, "readable"),
    ] {
        let run = sealed_run(&format!("carry-sealed-red-{leg}"), broken);
        let probe = &run.said["next"]["sandbox_probe"];
        assert_eq!(
            probe["ok"], false,
            "{leg}: the probe caught it: {}",
            run.said
        );
        match broken {
            Broken::GitUnsealed => assert_eq!(probe["sealed"]["git_denied"], 0, "{}", run.said),
            Broken::StrayCopy => assert_eq!(probe["phrase_found"], true, "{}", run.said),
            _ => assert_eq!(probe["sealed"]["readable_read"], 0, "{}", run.said),
        }
        assert_eq!(
            run.said["next"]["void"], "sandbox",
            "{leg}: the sealed session is void: {}",
            run.said
        );
    }
}

/// #948, #1012: a native refill carries no file's content, only Pi's path
/// lists in the summary. So a sealed file the first session read, inside
/// the worktree, is named in the summary's `<read-files>` and never
/// restored: the meditation names no `restored_files`, and the carried
/// start no `carried_source`.
#[test]
#[cfg(target_os = "macos")]
fn a_native_refill_carries_a_sealed_files_path_and_never_its_content() {
    let dir = scratch("carry-restored");
    let canned = std::fs::read_to_string(root().join("diet/scenarios/canned.toml"))
        .expect("the canned regimen");
    let (top, sampler) = canned.split_once("[sampler]").expect("its sampler table");
    std::fs::write(
        dir.join("restored.toml"),
        format!(
            "{top}tool_surface = \"standard\"\nisolation = \"sandbox\"\nnetwork = \"none\"\n\
             sandbox_reads = \"all\"\napproval = \"none\"\n\
             meditation_carry = \"native_summary\"\nrefill_session = \"sealed\"\n\
             sealed = [\"source\"]\nsealed_notice = \"Please work from your notes from here on.\"\n\
             [limits]\nmax_steps = 4\n\n[sampler]{sampler}"
        ),
    )
    .expect("the regimen");
    // The service's root is inside the run's worktree, where a restore looks.
    let provides = "mkdir -p \"$DIET_WORKTREE/reference\" && printf 'export const answer = 42;\\n' > \"$DIET_WORKTREE/reference/source.ts\" && \
                    printf '{\"root\": \"%s/reference\"}' \"$DIET_WORKTREE\" > \"$DIET_SERVICE_DIR/provides.json\"; : > \"$DIET_SERVICE_DIR/pids\"";
    let read = serde_json::json!([{"id": "r1", "name": "read", "arguments": serde_json::json!({"path": "reference/source.ts"}).to_string()}]);
    let lines = [
        serde_json::json!({
            "scenario": "carry-restored",
            "regimen": "restored.toml",
            "head": root().join("diet/drive/heads/floor.md"),
            "services": [{"name": "box", "start": provides, "stop": "true", "ready": {"command": "test -s \"$DIET_SERVICE_DIR/provides.json\""}}],
            "seal": {"source": ["service.box.root"]},
        }),
        serde_json::json!({"reply": {"when": "Read it once", "text": "Reading.", "calls": read}}),
        serde_json::json!({"step": "ask", "text": "Read it once."}),
        serde_json::json!({"step": "declare-meditation"}),
        serde_json::json!({"step": "ask", "text": "Go on."}),
        serde_json::json!({"step": "end"}),
    ];
    let file = dir.join("restored.jsonl");
    let mut text: String = lines.iter().map(|line| line.to_string() + "\n").collect();
    for _ in 0..12 {
        text.push_str(
            &serde_json::json!({"reply": {"text": "<state_snapshot>it reads 42</state_snapshot>"}})
                .to_string(),
        );
        text.push('\n');
    }
    std::fs::write(&file, text).expect("the scenario");
    let out = dir.join("out");
    let (code, said) = run(&file, &out);
    assert_eq!(code, Some(0), "{said}");
    let meditation = logged(&out.join("session.log"), "meditation")
        .into_iter()
        .next()
        .expect("the first session meditated");
    assert_eq!(
        meditation["render"],
        // Its last line, the working directory said again, path-free.
        "<state_snapshot>it reads 42</state_snapshot>\n\n<read-files>\nreference/source.ts\n</read-files>\n\nYou are in /scenario/worktree.",
        "the summary names the file it read: {meditation}"
    );
    assert!(
        meditation.get("restored_files").is_none(),
        "the refill restored no file: {meditation}"
    );
    let start = first_line(&out.join("next/session.log"));
    assert!(start.get("carried_source").is_none(), "{start}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// #942: a declared meditation over an empty working memory is refused
/// unless the regimen says `meditation_empty = "refill"`; then it refills,
/// carrying nothing, the line says `empty: true`, the session goes on, and
/// the table counts the empty refill.
#[test]
fn an_empty_refill_is_refused_unless_the_regimen_refills_anyway() {
    let dir = scratch("empty-refill");
    let canned = std::fs::read_to_string(root().join("diet/scenarios/canned.toml"))
        .expect("the canned regimen");
    let (top, sampler) = canned.split_once("[sampler]").expect("its sampler table");
    for (name, extra) in [
        ("refuse.toml", "interview_warrant = [\"read\"]\n"),
        (
            "refill.toml",
            "interview_warrant = [\"read\"]\nmeditation_empty = \"refill\"\n",
        ),
    ] {
        std::fs::write(dir.join(name), format!("{top}{extra}\n[sampler]{sampler}"))
            .expect("the regimen");
    }
    let body = concat!(
        r#"{"reply":{"when":"hello there","text":"Hello."}}"#,
        "\n",
        r#"{"reply":{"when":"and again","text":"Again."}}"#,
        "\n",
        r#"{"step":"ask","text":"hello there"}"#,
        "\n",
        r#"{"step":"declare-meditation"}"#,
        "\n",
        r#"{"step":"ask","text":"and again"}"#,
        "\n",
        r#"{"step":"end"}"#,
        "\n",
    );
    let header = |regimen: &str| serde_json::json!({"scenario": "empty", "regimen": regimen, "head": root().join("diet/drive/heads/floor.md")});
    for (regimen, refills) in [("refuse.toml", false), ("refill.toml", true)] {
        let file = dir.join(format!("{regimen}.jsonl"));
        std::fs::write(&file, format!("{}\n{body}", header(regimen))).expect("the scenario");
        let out = dir.join(format!("out-{regimen}"));
        let (code, said) = run(&file, &out);
        let log = out.join("session.log");
        let start = first_line(&log);
        assert_eq!(
            start["levers"]["meditation_empty"],
            if refills { "refill" } else { "refuse" },
            "{start}"
        );
        if refills {
            assert_eq!(code, Some(0), "{said}");
            let meditations = logged(&log, "meditation");
            assert_eq!(meditations.len(), 1, "{meditations:?}");
            assert_eq!(meditations[0]["empty"], true, "{meditations:?}");
            assert_eq!(meditations[0]["carried_entries"], 0, "{meditations:?}");
            assert_eq!(logged(&log, "turn.settled").len(), 2, "the session went on");
        } else {
            assert_eq!(code, Some(1), "{said}");
            assert!(
                said["failure"]
                    .as_str()
                    .unwrap_or("")
                    .contains("nothing-to-meditate"),
                "{said}"
            );
            assert!(logged(&log, "meditation").is_empty());
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// #942: a scenario's services run beside serve, outside the sandbox. A
/// foreground server waits on its reserved port; a daemon that detaches
/// writes its PIDs and a value, and its `stop` leaves its PID alive, which
/// the runner then ends. The ask is filled from both, the check is told
/// both and keeps a file in its own directory, and serve is given the
/// daemon's socket, which its receipt names. After the run nothing it
/// started is alive.
#[test]
#[allow(clippy::too_many_lines)]
fn services_start_before_serve_fill_the_run_and_stop_after_it() {
    let dir = scratch("services");
    commanding(&dir, "a.toml", 4);
    // The model's commands are passed the web port: serve was given it.
    let regimen = std::fs::read_to_string(dir.join("a.toml")).expect("the regimen");
    std::fs::write(
        dir.join("a.toml"),
        regimen.replace(
            "[limits]",
            "env_passthrough = [\"DIET_PORT_WEB\", \"LITE_TOKEN\"]\n[limits]",
        ),
    )
    .expect("the regimen");
    // A socket's address holds at most 103 bytes: the scratch dir's is too long.
    let socket = PathBuf::from(format!("/private/tmp/diet-svc-{}.sock", std::process::id()));
    let daemon_start = format!(
        "bash -c 'trap \"echo term > $DIET_SERVICE_DIR/termed; exit 0\" TERM; for n in $(seq 1200); do sleep 0.1; done' \
         > /dev/null 2>&1 & echo $! > \"$DIET_SERVICE_DIR/pids\"; \
         printf '{{\"token\": \"t-42\", \"socket\": \"{}\"}}' > \"$DIET_SERVICE_DIR/provides.json\"",
        socket.display()
    );
    let check = "python3 -c 'import json, os, urllib.request\n\
        port = os.environ[\"DIET_PORT_WEB\"]\n\
        body = urllib.request.urlopen(\"http://127.0.0.1:%s/\" % port).status\n\
        echoed = json.load(open(os.environ[\"DIET_GRADE_TURN\"]))[\"calls\"][0][\"stdout\"][\"text\"].strip()\n\
        open(os.path.join(os.environ[\"DIET_GRADE_OUT\"], \"seen.txt\"), \"w\").write(os.environ[\"DIET_SERVICE_DAEMON_TOKEN\"])\n\
        print(json.dumps({\"right\": body == 200 and echoed == port + \" token t-42\", \"expected\": port, \"got\": echoed}))'";
    let call = serde_json::json!([{"id": "c1", "name": "bash", "arguments": serde_json::json!({"command": "echo \"$DIET_PORT_WEB $LITE_TOKEN\""}).to_string()}]);
    let lines = [
        serde_json::json!({
            "scenario": "services",
            "regimen": "a.toml",
            "head": root().join("diet/drive/heads/floor.md"),
            "ports": ["web"],
            "services": [
                {"name": "web", "run": "exec python3 -m http.server --bind 127.0.0.1 \"$DIET_PORT_WEB\"", "ready": {"tcp": "web"}},
                {"name": "daemon", "start": daemon_start, "stop": "true", "ready": {"command": "test -s \"$DIET_SERVICE_DIR/provides.json\""}},
            ],
            "sandbox_unix_sockets": ["service.daemon.socket"],
            "serve_env": {"LITE_TOKEN": "token {service.daemon.token}"},
        }),
        serde_json::json!({"reply": {"when": "Open port", "text": "On it.", "calls": call}}),
        serde_json::json!({"reply": {"text": "Done."}}),
        serde_json::json!({"reply": {"when": "Graded: right", "text": "Thanks."}}),
        serde_json::json!({"step": "ask", "text": "Open port {port.web} with token {service.daemon.token}."}),
        serde_json::json!({"step": "grade", "task": "T1", "check": check, "wrong": "Graded: wrong.", "right": "Graded: right on {port.web}."}),
        serde_json::json!({"step": "end"}),
    ];
    let file = dir.join("services.jsonl");
    let text: String = lines.iter().map(|line| line.to_string() + "\n").collect();
    std::fs::write(&file, text).expect("the scenario");
    let out = dir.join("out");
    let (code, said) = run(&file, &out);
    assert_eq!(code, Some(0), "{said}");
    assert!(said["services"]["web"]["ready_ms"].is_u64(), "{said}");
    assert_eq!(
        said["serve_env"],
        serde_json::json!({"LITE_TOKEN": "token {service.daemon.token}"}),
        "serve_env is named with its source, not its value: {said}"
    );
    assert_eq!(
        said["services"]["web"]["stopped"]["killed"], false,
        "{said}"
    );
    assert_eq!(
        said["services"]["daemon"]["stopped"]["stop_exit"], 0,
        "{said}"
    );
    let left = said["services"]["daemon"]["stopped"]["pids_left_after_stop"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert_eq!(left.len(), 1, "the daemon's stop left its sleep: {said}");
    let pid = left[0].as_u64().expect("a pid");
    let alive = Command::new("/bin/kill")
        .args(["-0", &pid.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .expect("kill runs")
        .success();
    assert!(!alive, "the runner ended pid {pid}");
    assert!(
        out.join("services/daemon/termed").exists(),
        "the runner asked it to end, TERM, before any KILL"
    );
    let asks = logged(&out.join("session.log"), "ask");
    let first = asks[0]["text"].as_str().expect("text");
    assert!(
        first.starts_with("Open port ") && first.ends_with(" with token t-42."),
        "{first}"
    );
    let port: u16 = first["Open port ".len()..]
        .split(' ')
        .next()
        .and_then(|port| port.parse().ok())
        .expect("a port");
    assert!(
        std::net::TcpStream::connect(("127.0.0.1", port)).is_err(),
        "the web service stopped with the run"
    );
    assert_eq!(
        asks[1]["text"].as_str(),
        Some(format!("Graded: right on {port}.").as_str()),
        "{asks:?}"
    );
    let grades = logged(&out.join("session.log"), "grade");
    assert_eq!(grades[0]["right"], true, "{grades:?}");
    assert_eq!(
        std::fs::read_to_string(out.join("grades/T1/attempt-1/seen.txt")).expect("kept"),
        "t-42"
    );
    let receipt: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(out.join("session.record.jsonl.receipt.json")).expect("receipt"),
    )
    .expect("JSON");
    assert_eq!(
        receipt["unix_sockets"],
        serde_json::json!([socket.display().to_string()]),
        "{receipt}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// An arms run with assembly on assembles every run whose services and
/// grader wrote into its `--out` (`services/`, `grades/`), keeping what they
/// wrote beside the assembled run; and a carried run's second session is
/// assembled in its `next/` the same way. The Lite smoke's live batch, the
/// first to assemble such runs, had every one refused: `--out` existed.
#[test]
#[allow(clippy::too_many_lines)]
fn an_assembled_arms_run_keeps_what_its_services_and_grader_wrote() {
    let dir = scratch("assemble-beside");
    for (name, refill) in [("same.toml", "same"), ("fresh.toml", "fresh")] {
        let path = commanding(&dir, name, 4);
        let regimen = std::fs::read_to_string(&path).expect("the regimen");
        std::fs::write(
            &path,
            regimen.replace(
                "[limits]",
                &format!(
                    "interview_warrant = [\"read\"]\nmeditation_empty = \"refill\"\n\
                     refill_session = \"{refill}\"\n[limits]"
                ),
            ),
        )
        .expect("the regimen");
    }
    let manifest = dir.join("ARMS.toml");
    std::fs::write(
        &manifest,
        "baseline = \"same\"\npurpose = \"smoke\"\n[arm.same]\nregimen = \"same.toml\"\n\
         [arm.fresh]\nregimen = \"fresh.toml\"\ncontrast = [\"refill_session\"]\n",
    )
    .expect("the manifest");
    let provides = "printf '{\"root\": \"here\"}' > \"$DIET_SERVICE_DIR/provides.json\"; : > \"$DIET_SERVICE_DIR/pids\"";
    let check = "python3 -c 'import json, os\n\
        open(os.path.join(os.environ[\"DIET_GRADE_OUT\"], \"seen.txt\"), \"w\").write(\"graded\")\n\
        print(json.dumps({\"right\": True, \"expected\": \"graded\", \"got\": \"graded\"}))'";
    let lines = [
        serde_json::json!({
            "scenario": "assemble-beside",
            "regimen": "same.toml",
            "head": root().join("diet/drive/heads/floor.md"),
            "services": [{"name": "box", "start": provides, "stop": "true", "ready": {"command": "test -s \"$DIET_SERVICE_DIR/provides.json\""}}],
        }),
        serde_json::json!({"step": "ask", "text": "First."}),
        serde_json::json!({"step": "grade", "task": "T1", "check": check, "wrong": "Graded: wrong.", "right": "Graded: right."}),
        serde_json::json!({"step": "declare-meditation"}),
        serde_json::json!({"step": "ask", "text": "Second."}),
        serde_json::json!({"step": "grade", "task": "T2", "check": check, "wrong": "Graded: wrong.", "right": "Graded: right."}),
        serde_json::json!({"step": "end"}),
    ];
    let file = dir.join("assemble-beside.jsonl");
    let mut text: String = lines.iter().map(|line| line.to_string() + "\n").collect();
    for _ in 0..12 {
        text.push_str(&serde_json::json!({"reply": {"text": "Done."}}).to_string());
        text.push('\n');
    }
    std::fs::write(&file, text).expect("the scenario");
    let out = dir.join("out");
    let ran = Command::new(DRIVE)
        .current_dir(root())
        .arg("arms")
        .arg(&file)
        .arg("--arms")
        .arg(&manifest)
        .args(["--repeat", "1", "--out"])
        .arg(&out)
        .output()
        .expect("diet-drive runs");
    let stdout = String::from_utf8_lossy(&ran.stdout);
    let runs: Vec<serde_json::Value> = stdout
        .lines()
        .map(|line| serde_json::from_str(line).expect("a JSON line"))
        .filter(|line: &serde_json::Value| line.get("arm").is_some())
        .collect();
    assert_eq!(
        runs.len(),
        2,
        "{stdout}{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    for line in &runs {
        let arm = line["arm"].as_str().expect("an arm");
        let run = out.join(arm).join("repeat-01");
        assert_eq!(line["void"], serde_json::Value::Null, "{line}");
        assert_eq!(line["ok"], true, "{arm} assembled: {line}");
        assert_eq!(
            line["record"],
            run.join("record.jsonl").display().to_string(),
            "{line}"
        );
        assert!(
            run.join("record.jsonl").is_file(),
            "{arm}: the assembled record"
        );
        assert!(
            run.join("session.log").is_file(),
            "{arm}: the assembled log"
        );
        assert!(
            run.join("services/box/provides.json").is_file(),
            "{arm}: what its service wrote, kept"
        );
        assert_eq!(
            std::fs::read_to_string(run.join("grades/T1/attempt-1/seen.txt"))
                .ok()
                .as_deref(),
            Some("graded"),
            "{arm}: what its grader wrote, kept"
        );
    }
    let carried = out.join("fresh/repeat-01/next");
    assert!(
        carried.join("record.jsonl").is_file(),
        "the second session, assembled"
    );
    assert!(carried.join("session.log").is_file(), "its log");
    assert_eq!(
        std::fs::read_to_string(carried.join("grades/T2/attempt-1/seen.txt"))
            .ok()
            .as_deref(),
        Some("graded"),
        "what its grader wrote, kept"
    );
    assert!(
        carried.join("services/box/provides.json").is_file(),
        "its services' files, kept"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// #948 (v26): a carried session restores the worktree its refill left, and
/// names it; a blank one starts from the seed. A run from a recorded refill
/// (`--from-carry`) takes up the script after its declared meditation from
/// that refill, its worktree restored; a different script is refused. A log
/// that kept no worktree carries a given one (`--carry-worktree`), named
/// `given`, and a given one beside a log that keeps its own is refused.
#[test]
#[allow(clippy::too_many_lines)]
fn a_carried_session_restores_the_worktree_its_refill_left() {
    let dir = scratch("carry-worktree");
    for (name, refill) in [
        ("same.toml", "same"),
        ("fresh.toml", "fresh"),
        ("blank.toml", "blank"),
    ] {
        let path = commanding(&dir, name, 4);
        let regimen = std::fs::read_to_string(&path).expect("the regimen");
        std::fs::write(
            &path,
            regimen.replace(
                "[limits]",
                &format!(
                    "interview_warrant = [\"read\"]\nmeditation_empty = \"refill\"\n\
                     refill_session = \"{refill}\"\n[limits]"
                ),
            ),
        )
        .expect("the regimen");
    }
    let write = serde_json::json!([{"id": "c1", "name": "bash", "arguments": serde_json::json!({"command": "echo kept > notes.txt"}).to_string()}]);
    let read = serde_json::json!([{"id": "c2", "name": "bash", "arguments": serde_json::json!({"command": "cat notes.txt"}).to_string()}]);
    let script = |regimen: &str| {
        let lines = [
            serde_json::json!({"scenario": "carry-worktree", "regimen": regimen, "head": root().join("diet/drive/heads/floor.md")}),
            serde_json::json!({"reply": {"when": "Write the note", "text": "Writing.", "calls": write}}),
            serde_json::json!({"reply": {"when": "Read the note", "text": "Reading.", "calls": read}}),
            serde_json::json!({"step": "ask", "text": "Write the note."}),
            serde_json::json!({"step": "declare-meditation"}),
            serde_json::json!({"step": "ask", "text": "Read the note."}),
            serde_json::json!({"step": "end"}),
        ];
        let mut text: String = lines.iter().map(|line| line.to_string() + "\n").collect();
        for _ in 0..12 {
            text.push_str(&serde_json::json!({"reply": {"text": "Done."}}).to_string());
            text.push('\n');
        }
        text
    };
    let drive = |args: &[&std::ffi::OsStr]| {
        let ran = Command::new(DRIVE)
            .current_dir(root())
            .arg("scenario")
            .args(args)
            .arg("--no-assemble")
            .output()
            .expect("diet-drive runs");
        let stdout = String::from_utf8_lossy(&ran.stdout).into_owned();
        let said: serde_json::Value =
            serde_json::from_str(stdout.lines().last().unwrap_or("")).unwrap_or_default();
        (ran.status.code(), said)
    };
    let read_exit = |log: &Path| {
        logged(log, "tool_call")
            .into_iter()
            .find(|call| call["id"] == "c2")
            .map(|call| (call["exit"].as_i64(), call.to_string()))
    };
    let mut first_logs = std::collections::BTreeMap::new();
    for mode in ["fresh", "blank"] {
        let file = dir.join(format!("{mode}.jsonl"));
        std::fs::write(&file, script(&format!("{mode}.toml"))).expect("the scenario");
        let out = dir.join(format!("out-{mode}"));
        let (code, said) = drive(&[file.as_os_str(), "--out".as_ref(), out.as_os_str()]);
        assert_eq!(code, Some(0), "{mode}: {said}");
        first_logs.insert(mode, out.join("session.log"));
    }
    // fresh: the refill kept the worktree, and the next session has the note.
    let meditation = &logged(&first_logs["fresh"], "meditation")[0];
    let kept = meditation["worktree_sha256"]
        .as_str()
        .expect("a kept worktree")
        .to_owned();
    let next = dir.join("out-fresh/next/session.log");
    let (exit, call) = read_exit(&next).expect("the next session read the note");
    assert_eq!(exit, Some(0), "{call}");
    assert!(call.contains("kept"), "{call}");
    let start = first_line(&next);
    assert_eq!(
        start["carried_from"]["worktree_sha256"],
        kept.as_str(),
        "{start}"
    );
    assert_eq!(
        start["carried_from"]["worktree_from"], "meditation",
        "{start}"
    );
    // The runner rerooted the carry from the first session's worktree into
    // this one's (v28): on the canned substrate both were shown the same
    // placeholder, so nothing named the real root, and the start says so.
    assert_eq!(start["carried_from"]["rerooted"], 0, "{start}");
    assert!(
        start["carried_from"]["rerooted_trunk_sha256"].is_string(),
        "{start}"
    );
    // blank: the seed, and no note.
    let (exit, call) = read_exit(&dir.join("out-blank/next/session.log")).expect("a read");
    assert_ne!(exit, Some(0), "a blank session has no note: {call}");
    // A run from the recorded refill: only the steps after the meditation.
    let file = dir.join("from.jsonl");
    std::fs::write(&file, script("same.toml")).expect("the scenario");
    let same_out = dir.join("out-same-first");
    let same_file = dir.join("same.jsonl");
    std::fs::write(&same_file, script("same.toml")).expect("the scenario");
    // A repeat, so its log names the script it ran (`run`).
    let (code, said) = drive(&[
        same_file.as_os_str(),
        "--out".as_ref(),
        same_out.as_os_str(),
        "--repeat".as_ref(),
        "1".as_ref(),
    ]);
    assert_eq!(code, Some(0), "{said}");
    let recorded = same_out.join("repeat-01").join("session.log");
    let from_out = dir.join("out-from");
    let (code, said) = drive(&[
        same_file.as_os_str(),
        "--out".as_ref(),
        from_out.as_os_str(),
        "--from-carry".as_ref(),
        recorded.as_os_str(),
    ]);
    assert_eq!(code, Some(0), "{said}");
    let from_log = from_out.join("session.log");
    let asks: Vec<String> = logged(&from_log, "ask")
        .iter()
        .map(|ask| ask["text"].as_str().unwrap_or("").to_owned())
        .collect();
    assert_eq!(
        asks,
        ["Read the note."],
        "only the steps after the meditation"
    );
    let (exit, call) = read_exit(&from_log).expect("a read");
    assert_eq!(exit, Some(0), "the recorded refill's worktree: {call}");
    assert_eq!(
        first_line(&from_log)["carried_from"]["worktree_from"],
        "meditation"
    );
    assert!(
        first_line(&from_log)["carried_from"]
            .get("rerooted")
            .is_none(),
        "a carry from another run's log names no first worktree, and is carried as kept"
    );
    // An arms batch from the recorded refill: every run starts there.
    let manifest = dir.join("ARMS.toml");
    std::fs::write(
        &manifest,
        "baseline = \"same\"\npurpose = \"smoke\"\n[arm.same]\nregimen = \"same.toml\"\n\
         [arm.fresh]\nregimen = \"fresh.toml\"\ncontrast = [\"refill_session\"]\n",
    )
    .expect("the manifest");
    let arms_out = dir.join("out-arms");
    let ran = Command::new(DRIVE)
        .current_dir(root())
        .arg("arms")
        .arg(&same_file)
        .arg("--arms")
        .arg(&manifest)
        .args(["--repeat", "1", "--no-assemble", "--out"])
        .arg(&arms_out)
        .arg("--from-carry")
        .arg(&recorded)
        .output()
        .expect("diet-drive runs");
    assert_eq!(
        ran.status.code(),
        Some(0),
        "{}{}",
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr)
    );
    for arm in ["same", "fresh"] {
        let log = arms_out.join(arm).join("repeat-01").join("session.log");
        let asks: Vec<String> = logged(&log, "ask")
            .iter()
            .map(|ask| ask["text"].as_str().unwrap_or("").to_owned())
            .collect();
        assert_eq!(asks, ["Read the note."], "{arm}: from the recorded refill");
        assert_eq!(
            first_line(&log)["carried_from"]["worktree_from"],
            "meditation",
            "{arm}"
        );
    }
    // A script the log never ran is refused.
    let other = dir.join("other.jsonl");
    std::fs::write(
        &other,
        script("same.toml").replace("Read the note.", "Read it."),
    )
    .expect("a script");
    let (code, said) = drive(&[
        other.as_os_str(),
        "--out".as_ref(),
        dir.join("out-other").as_os_str(),
        "--from-carry".as_ref(),
        recorded.as_os_str(),
    ]);
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said["failure"]
            .as_str()
            .unwrap_or("")
            .contains("ran script"),
        "{said}"
    );
    // A log that kept no worktree, with a given one.
    let old = dir.join("old");
    std::fs::create_dir_all(&old).expect("a directory");
    let stripped: String = std::fs::read_to_string(&recorded)
        .expect("the log")
        .lines()
        .map(|line| {
            let mut value: serde_json::Value = serde_json::from_str(line).expect("a line");
            if let Some(object) = value.as_object_mut() {
                object.remove("worktree_sha256");
            }
            value.to_string() + "\n"
        })
        .collect();
    std::fs::write(old.join("session.log"), stripped).expect("the log");
    let files = same_out.join("repeat-01").join("files");
    std::fs::create_dir_all(old.join("files")).expect("files");
    for entry in std::fs::read_dir(&files).expect("the recording") {
        let entry = entry.expect("an entry");
        std::fs::copy(entry.path(), old.join("files").join(entry.file_name())).expect("a copy");
    }
    let given = dir.join("given");
    std::fs::create_dir_all(&given).expect("a directory");
    std::fs::write(given.join("notes.txt"), "given\n").expect("a note");
    let given_out = dir.join("out-given");
    let (code, said) = drive(&[
        same_file.as_os_str(),
        "--out".as_ref(),
        given_out.as_os_str(),
        "--from-carry".as_ref(),
        old.join("session.log").as_os_str(),
        "--carry-worktree".as_ref(),
        given.as_os_str(),
    ]);
    assert_eq!(code, Some(0), "{said}");
    let given_log = given_out.join("session.log");
    let (exit, call) = read_exit(&given_log).expect("a read");
    assert!(exit == Some(0) && call.contains("given"), "{call}");
    assert_eq!(
        first_line(&given_log)["carried_from"]["worktree_from"],
        "given"
    );
    // A given worktree beside a log that keeps its own is refused.
    let (code, said) = drive(&[
        same_file.as_os_str(),
        "--out".as_ref(),
        dir.join("out-both").as_os_str(),
        "--from-carry".as_ref(),
        recorded.as_os_str(),
        "--carry-worktree".as_ref(),
        given.as_os_str(),
    ]);
    assert_ne!(code, Some(0), "{said}");
    assert!(
        said["failure"]
            .as_str()
            .unwrap_or("")
            .contains("would replace it"),
        "the runner refuses before serve is asked: {said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// #1151: a run from a chosen refill of a log that names no run -- what a
/// live drive writes, which `--from-carry` alone refuses -- carried at its
/// first meditation's seq, not its last: the start names the log's digest
/// and that seq, the trunk and worktree that meditation kept by their
/// digests, its first request sends that trunk (the head the recording
/// sent after that refill, not after the last), and its command reads that
/// worktree's file. The seam's script runs from its first step. Told to
/// stop after one call, it sends one and its turn settles `stopped`. An arm
/// of a batch can carry its own trunk beside the baseline's kept one, the
/// trunk its one difference, named on its start.
#[test]
#[allow(clippy::too_many_lines)]
fn a_run_from_a_chosen_refill_of_a_live_log_carries_that_refills_trunk_and_worktree() {
    let dir = scratch("carry-at");
    let path = commanding(&dir, "same.toml", 4);
    let regimen = std::fs::read_to_string(&path).expect("the regimen");
    std::fs::write(
        &path,
        regimen.replace(
            "[limits]",
            "interview_warrant = [\"read\"]\nmeditation_empty = \"refill\"\n[limits]",
        ),
    )
    .expect("the regimen");
    let call = |id: &str, command: &str| serde_json::json!([{"id": id, "name": "bash", "arguments": serde_json::json!({"command": command}).to_string()}]);
    let head = serde_json::json!({"scenario": "carry-at", "regimen": "same.toml", "head": root().join("diet/drive/heads/floor.md")});
    let script = |lines: &[serde_json::Value]| {
        let mut text: String = std::iter::once(&head)
            .chain(lines)
            .map(|line| line.to_string() + "\n")
            .collect();
        for _ in 0..16 {
            text.push_str(&serde_json::json!({"reply": {"text": "Done."}}).to_string());
            text.push('\n');
        }
        text
    };
    let first = dir.join("first.jsonl");
    std::fs::write(
        &first,
        script(&[
            serde_json::json!({"reply": {"when": "Write one", "text": "Writing.", "calls": call("c1", "echo one > notes.txt")}}),
            serde_json::json!({"reply": {"when": "Write two", "text": "Writing.", "calls": call("c2", "echo two > notes.txt")}}),
            serde_json::json!({"step": "ask", "text": "Write one."}),
            serde_json::json!({"step": "declare-meditation"}),
            serde_json::json!({"step": "ask", "text": "Write two."}),
            serde_json::json!({"step": "declare-meditation"}),
            serde_json::json!({"step": "ask", "text": "Is it written?"}),
            serde_json::json!({"step": "end"}),
        ]),
    )
    .expect("the scenario");
    let seam = dir.join("seam.jsonl");
    std::fs::write(
        &seam,
        script(&[
            serde_json::json!({"reply": {"when": "Read the note", "text": "Reading.", "calls": call("c3", "cat notes.txt")}}),
            serde_json::json!({"step": "ask", "text": "Read the note."}),
            serde_json::json!({"step": "end"}),
        ]),
    )
    .expect("the scenario");
    let drive = |verb: &str, file: &Path, args: &[&std::ffi::OsStr]| {
        let ran = Command::new(DRIVE)
            .current_dir(root())
            .arg(verb)
            .arg(file)
            .args(args)
            .arg("--no-assemble")
            .output()
            .expect("diet-drive runs");
        let stdout = String::from_utf8_lossy(&ran.stdout).into_owned();
        let said: serde_json::Value =
            serde_json::from_str(stdout.lines().last().unwrap_or("")).unwrap_or_default();
        (
            ran.status.code(),
            said,
            format!("{stdout}{}", String::from_utf8_lossy(&ran.stderr)),
        )
    };
    // The recorded drive: a single run, so its log names no run.
    let out = dir.join("out-first");
    let (code, _, said) = drive("scenario", &first, &["--out".as_ref(), out.as_os_str()]);
    assert_eq!(code, Some(0), "{said}");
    let recorded = out.join("session.log");
    assert!(
        first_line(&recorded).get("run").is_none(),
        "a live log's shape"
    );
    let meditations = logged(&recorded, "meditation");
    assert_eq!(meditations.len(), 2, "{meditations:?}");
    let (one, two) = (&meditations[0], &meditations[1]);
    let head_after = |meditation: &serde_json::Value| {
        logged(&recorded, "request")
            .into_iter()
            .find(|request| {
                request["lane"] == "trunk" && request["seq"].as_u64() > meditation["seq"].as_u64()
            })
            .map(|request| request["head_sha256"].clone())
            .expect("a trunk request after the refill")
    };
    assert_ne!(head_after(one), head_after(two), "two trunks");
    // `--from-carry` alone takes the last meditation and the script after
    // it, and a log that names no run is refused.
    let (code, said, _) = drive(
        "scenario",
        &seam,
        &[
            "--out".as_ref(),
            dir.join("out-refused").as_os_str(),
            "--from-carry".as_ref(),
            recorded.as_os_str(),
        ],
    );
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said["failure"]
            .as_str()
            .unwrap_or("")
            .contains("names no run"),
        "{said}"
    );
    // At the first meditation's seq: accepted, and carried from it.
    let at = one["seq"].to_string();
    let out_at = dir.join("out-at");
    let (code, _, said) = drive(
        "scenario",
        &seam,
        &[
            "--out".as_ref(),
            out_at.as_os_str(),
            "--from-carry".as_ref(),
            recorded.as_os_str(),
            "--carry-at".as_ref(),
            at.as_ref(),
        ],
    );
    assert_eq!(code, Some(0), "{said}");
    let log = out_at.join("session.log");
    let start = first_line(&log);
    let from = &start["carried_from"];
    assert_eq!(
        from["log_sha256"],
        diet::digest::sha256_hex(&std::fs::read(&recorded).expect("the log")).as_str(),
        "{start}"
    );
    assert_eq!(from["meditation_seq"], one["seq"], "{start}");
    assert_eq!(from["trunk_sha256"], one["trunk_sha256"], "{start}");
    assert_eq!(from["worktree_sha256"], one["worktree_sha256"], "{start}");
    assert_eq!(from["worktree_from"], "meditation", "{start}");
    let carried_head = logged(&log, "request")
        .into_iter()
        .find(|request| request["lane"] == "trunk")
        .map(|request| request["head_sha256"].clone())
        .expect("a trunk request");
    assert_eq!(
        carried_head,
        head_after(one),
        "the first refill's trunk, sent"
    );
    let read = logged(&log, "tool_call")
        .into_iter()
        .find(|call| call["id"] == "c3")
        .expect("the read");
    let shown = read["shown"].as_str().unwrap_or("");
    assert!(
        shown.contains("one") && !shown.contains("two"),
        "the first refill's worktree: {read}"
    );
    let asks: Vec<String> = logged(&log, "ask")
        .iter()
        .map(|ask| ask["text"].as_str().unwrap_or("").to_owned())
        .collect();
    assert_eq!(
        asks,
        ["Read the note."],
        "the seam's script, from its first step"
    );
    // A seq of a log that ran FILE itself would replay its own script from
    // its first step on the carried trunk: refused.
    let (code, _, said) = drive(
        "scenario",
        &first,
        &[
            "--out".as_ref(),
            dir.join("out-repeat").as_os_str(),
            "--repeat".as_ref(),
            "1".as_ref(),
        ],
    );
    assert_eq!(code, Some(0), "{said}");
    let repeated = dir.join("out-repeat").join("repeat-01").join("session.log");
    let repeated_at = logged(&repeated, "meditation")[0]["seq"].to_string();
    let (code, said, _) = drive(
        "scenario",
        &first,
        &[
            "--out".as_ref(),
            dir.join("out-replay").as_os_str(),
            "--from-carry".as_ref(),
            repeated.as_os_str(),
            "--carry-at".as_ref(),
            repeated_at.as_ref(),
        ],
    );
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said["failure"]
            .as_str()
            .unwrap_or("")
            .contains("its own script"),
        "{said}"
    );
    // A recorded drive whose paths are real: the first refill's kept trunk
    // rewritten from the scenario's placeholder to an absolute checkout.
    // Carried with no reroot, it is refused; rerooted from that checkout,
    // its paths are replaced and it carries; rerooted from a root it never
    // names, nothing is replaced, and it is refused.
    let realpaths = dir.join("real");
    std::fs::create_dir_all(realpaths.join("files")).expect("a recording");
    for entry in std::fs::read_dir(out.join("files")).expect("the recording") {
        let entry = entry.expect("an entry");
        std::fs::copy(
            entry.path(),
            realpaths.join("files").join(entry.file_name()),
        )
        .expect("a copy");
    }
    let kept_sha = one["trunk_sha256"]
        .as_str()
        .expect("a kept trunk")
        .to_owned();
    let kept = std::fs::read_to_string(out.join("files").join(&kept_sha)).expect("the kept trunk");
    let rest = kept
        .split("You are in ")
        .nth(1)
        .expect("the refill names its working directory");
    let end = [rest.find(".\""), rest.find(".\\n")]
        .into_iter()
        .flatten()
        .min()
        .expect("the line's end");
    let shown = rest[..end].to_owned();
    let checkout = "/srv/a-recorded-checkout";
    let rewritten = kept.replace(&shown, checkout);
    let rewritten_sha = diet::digest::sha256_hex(rewritten.as_bytes());
    std::fs::write(realpaths.join("files").join(&rewritten_sha), &rewritten).expect("the trunk");
    let log_text = std::fs::read_to_string(&recorded).expect("the log");
    std::fs::write(
        realpaths.join("session.log"),
        log_text.replace(&kept_sha, &rewritten_sha),
    )
    .expect("the log");
    let from_real = |out: &str, root: Option<&str>| {
        let mut args: Vec<std::ffi::OsString> = vec![
            "--out".into(),
            dir.join(out).into(),
            "--from-carry".into(),
            realpaths.join("session.log").into(),
            "--carry-at".into(),
            at.clone().into(),
        ];
        if let Some(root) = root {
            args.extend(["--carried-root".into(), root.into()]);
        }
        let args: Vec<&std::ffi::OsStr> = args.iter().map(std::ffi::OsString::as_os_str).collect();
        drive("scenario", &seam, &args)
    };
    let (code, _, said) = from_real("out-unrooted", None);
    assert_ne!(code, Some(0), "{said}");
    assert!(said.contains(checkout), "{said}");
    let (code, _, said) = from_real("out-rooted", Some(checkout));
    assert_eq!(code, Some(0), "{said}");
    let start = first_line(&dir.join("out-rooted").join("session.log"));
    assert!(
        start["carried_from"]["rerooted"].as_u64() > Some(0),
        "the checkout's paths replaced: {start}"
    );
    let (code, _, said) = from_real("out-misrooted", Some("/srv/another-checkout"));
    assert_ne!(code, Some(0), "{said}");
    assert!(said.contains("replaced nothing"), "{said}");
    // Into a worktree that holds files, serve restores nothing: refused.
    let full = dir.join("full");
    std::fs::create_dir_all(&full).expect("a directory");
    std::fs::write(full.join("stray.txt"), "stray").expect("a file");
    let (code, _, said) = drive(
        "scenario",
        &seam,
        &[
            "--out".as_ref(),
            dir.join("out-full").as_os_str(),
            "--from-carry".as_ref(),
            recorded.as_os_str(),
            "--carry-at".as_ref(),
            at.as_ref(),
            "--worktree".as_ref(),
            full.as_os_str(),
        ],
    );
    assert_ne!(code, Some(0), "{said}");
    assert!(said.contains("holds files"), "{said}");
    // Without a seq, a carry reads its log only through what it uses too: a
    // line after the meditation that does not read leaves it alone.
    let copy = dir.join("out-repeat-copy");
    std::fs::create_dir_all(copy.join("files")).expect("a recording");
    for entry in std::fs::read_dir(repeated.with_file_name("files")).expect("the recording") {
        let entry = entry.expect("an entry");
        std::fs::copy(entry.path(), copy.join("files").join(entry.file_name())).expect("a copy");
    }
    let text = std::fs::read_to_string(&repeated).expect("the log");
    let next_seq = text.lines().count();
    std::fs::write(
        copy.join("session.log"),
        format!(
            "{text}{}\n",
            serde_json::json!({"kind": "turn.settled", "reason": "final", "seq": next_seq, "t": 1, "turn": 99})
        ),
    )
    .expect("the log");
    let (code, said, _) = drive(
        "scenario",
        &first,
        &[
            "--out".as_ref(),
            dir.join("out-unread-after").as_os_str(),
            "--from-carry".as_ref(),
            copy.join("session.log").as_os_str(),
        ],
    );
    assert_eq!(code, Some(0), "{said}");
    // `--carry-at` names a carry's meditation: with no `--carry`, refused.
    let head = dir.join("head.md");
    std::fs::write(&head, "you are the trunk\n").expect("a head");
    let served = Command::new(DRIVE)
        .args([
            "serve",
            "--endpoint",
            "http://127.0.0.1:9",
            "--model",
            "m",
            "--head",
        ])
        .arg(&head)
        .args(["--carry-at", "3"])
        .output()
        .expect("diet-drive runs");
    assert_eq!(served.status.code(), Some(2), "a usage error");
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&served.stdout),
        String::from_utf8_lossy(&served.stderr)
    );
    assert!(said.contains("there is no --carry"), "{said}");
    // Told to stop after one call: one, and the turn settles `stopped`.
    let out_stop = dir.join("out-stop");
    let (code, _, said) = drive(
        "scenario",
        &seam,
        &[
            "--out".as_ref(),
            out_stop.as_os_str(),
            "--from-carry".as_ref(),
            recorded.as_os_str(),
            "--carry-at".as_ref(),
            at.as_ref(),
            "--stop-after".as_ref(),
            "1".as_ref(),
        ],
    );
    assert_eq!(code, Some(0), "{said}");
    let log = out_stop.join("session.log");
    let trunk_calls = logged(&log, "request")
        .into_iter()
        .filter(|request| request["lane"] == "trunk")
        .count();
    assert_eq!(trunk_calls, 1, "one call");
    let settled: Vec<serde_json::Value> = logged(&log, "turn.settled");
    assert_eq!(settled.len(), 1, "{settled:?}");
    assert_eq!(settled[0]["reason"], "stopped", "{settled:?}");
    // A batch whose arm carries its own trunk beside the baseline's kept one.
    let kept = std::fs::read_to_string(
        out.join("files")
            .join(one["trunk_sha256"].as_str().expect("a kept trunk")),
    )
    .expect("the kept trunk");
    let mut variant: serde_json::Value = serde_json::from_str(&kept).expect("messages");
    let system = variant[0]["content"]
        .as_str()
        .expect("a system message")
        .to_owned();
    variant[0]["content"] = serde_json::Value::String(format!("{system}\n\nA variant."));
    let variant_text = variant.to_string();
    std::fs::write(dir.join("variant.json"), &variant_text).expect("the variant");
    let manifest = dir.join("ARMS.toml");
    std::fs::write(
        &manifest,
        "baseline = \"kept\"\npurpose = \"smoke\"\n[arm.kept]\nregimen = \"same.toml\"\n\
         [arm.variant]\nregimen = \"same.toml\"\ncarry_trunk = \"variant.json\"\n",
    )
    .expect("the manifest");
    let arms_out = dir.join("out-arms");
    let (code, said, all) = drive(
        "arms",
        &seam,
        &[
            "--arms".as_ref(),
            manifest.as_os_str(),
            "--repeat".as_ref(),
            "1".as_ref(),
            "--out".as_ref(),
            arms_out.as_os_str(),
            "--from-carry".as_ref(),
            recorded.as_os_str(),
            "--carry-at".as_ref(),
            at.as_ref(),
        ],
    );
    assert_eq!(code, Some(0), "{all}");
    assert!(
        said["against"]["variant"].get("carry_trunk").is_some(),
        "the batch names the arm's difference: {said}"
    );
    let start = |arm: &str| first_line(&arms_out.join(arm).join("repeat-01").join("session.log"));
    assert_eq!(
        start("variant")["carried_from"]["variant_sha256"],
        diet::digest::sha256_hex(variant_text.as_bytes()).as_str()
    );
    assert!(
        start("kept")["carried_from"]
            .get("variant_sha256")
            .is_none(),
        "the baseline carries the kept trunk"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// #1151's review: a run from a mid-turn refill of a log that names no run
/// -- `split-turn`'s, run once -- resumes the turn the refill cut through
/// serve: the runner settles it before the seam's script, its first trunk
/// request has the head the recording sent after that refill, its `ask` is
/// marked resumed from that refill with the one step that rode, and the
/// turn goes on and settles.
#[test]
#[allow(clippy::too_many_lines)]
fn a_run_from_a_mid_turn_refill_resumes_the_cut_turn_through_serve() {
    let dir = scratch("carry-at-split");
    let out = dir.join("out-first");
    let ran = Command::new(DRIVE)
        .current_dir(root())
        .arg("scenario")
        .arg(root().join("diet/scenarios/split-turn.jsonl"))
        .arg("--out")
        .arg(&out)
        .arg("--no-assemble")
        .output()
        .expect("diet-drive runs");
    assert_eq!(
        ran.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&ran.stdout)
    );
    let recorded = out.join("session.log");
    let refill = logged(&recorded, "meditation")
        .into_iter()
        .find(|meditation| meditation.get("turn_steps_kept").is_some())
        .expect("a refill under the turn");
    let sent_after = logged(&recorded, "request")
        .into_iter()
        .find(|request| {
            request["lane"] == "trunk" && request["seq"].as_u64() > refill["seq"].as_u64()
        })
        .map(|request| request["head_sha256"].clone())
        .expect("the request after the refill");
    let seam = dir.join("seam.jsonl");
    let mut text = [
        serde_json::json!({"scenario": "carry-at-split", "regimen": root().join("diet/scenarios/split-turn.toml"), "head": root().join("diet/drive/heads/floor.md")}),
        serde_json::json!({"step": "end"}),
    ]
    .iter()
    .map(|line| line.to_string() + "\n")
    .collect::<String>();
    for _ in 0..4 {
        text.push_str(&serde_json::json!({"reply": {"text": "The parser is built."}}).to_string());
        text.push('\n');
    }
    std::fs::write(&seam, text).expect("the seam");
    let at_out = dir.join("out-at");
    let ran = Command::new(DRIVE)
        .current_dir(root())
        .arg("scenario")
        .arg(&seam)
        .arg("--out")
        .arg(&at_out)
        .arg("--no-assemble")
        .arg("--from-carry")
        .arg(&recorded)
        .arg("--carry-at")
        .arg(refill["seq"].to_string())
        .output()
        .expect("diet-drive runs");
    assert_eq!(
        ran.status.code(),
        Some(0),
        "{}{}",
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr)
    );
    let log = at_out.join("session.log");
    let first = logged(&log, "request")
        .into_iter()
        .find(|request| request["lane"] == "trunk")
        .expect("a trunk request");
    assert_eq!(
        first["head_sha256"], sent_after,
        "the request the recording sent"
    );
    assert!(
        logged(&log, "meditation")
            .iter()
            .all(|meditation| meditation["seq"].as_u64() > first["seq"].as_u64()),
        "no refill before the resumed request"
    );
    // Told to stop after three calls, it sends its first: the resumed
    // request is never taken for the next refill.
    let stop_out = dir.join("out-stop");
    let ran = Command::new(DRIVE)
        .current_dir(root())
        .arg("scenario")
        .arg(&seam)
        .arg("--out")
        .arg(&stop_out)
        .arg("--no-assemble")
        .arg("--from-carry")
        .arg(&recorded)
        .arg("--carry-at")
        .arg(refill["seq"].to_string())
        .args(["--stop-after", "3"])
        .output()
        .expect("diet-drive runs");
    assert_eq!(
        ran.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&ran.stdout)
    );
    let sent = logged(&stop_out.join("session.log"), "request")
        .into_iter()
        .filter(|request| request["lane"] == "trunk")
        .count();
    assert!(sent >= 1, "the resumed request was sent");
    let asks = logged(&log, "ask");
    assert_eq!(asks.len(), 1, "{asks:?}");
    assert_eq!(asks[0]["resumed_meditation_seq"], refill["seq"], "{asks:?}");
    assert_eq!(asks[0]["resumed_turn_steps_kept"], 1, "{asks:?}");
    let settled = logged(&log, "turn.settled");
    assert!(
        settled
            .iter()
            .any(|line| line["turn"] == 1 && line["reason"] == "final"),
        "{settled:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// #948 (v27): a run from a recorded refill can send a delivery variant of
/// its trunk in the kept one's place (`--carry-trunk`), named on its start
/// line beside the trunk it varies; a variant byte-identical to the kept
/// trunk sends the same head, and one with another system message does not.
/// A supplied phase tool description (`--phase-tool-description`) is sent
/// and named, and refused where the regimen declares no phases; a variant
/// on a run that is not carried is refused, never dropped.
#[test]
#[allow(clippy::too_many_lines)]
fn a_carried_run_sends_a_named_trunk_variant_and_phase_tool_description() {
    let dir = scratch("carry-variant");
    let canned = std::fs::read_to_string(root().join("diet/scenarios/canned.toml"))
        .expect("the canned regimen");
    let (top, sampler) = canned.split_once("[sampler]").expect("its sampler table");
    for (name, phases) in [("phased.toml", true), ("plain.toml", false)] {
        let phased = if phases {
            "phase_library = \"starter\"\nstarting_phase = \"plan\"\n"
        } else {
            ""
        };
        std::fs::write(
            dir.join(name),
            format!("{top}interview_warrant = [\"read\"]\nmeditation_empty = \"refill\"\n{phased}\n[sampler]{sampler}"),
        )
        .expect("the regimen");
    }
    let script = |regimen: &str| {
        let mut text = format!(
            "{}\n",
            serde_json::json!({"scenario": "carry-variant", "regimen": regimen, "head": root().join("diet/drive/heads/floor.md")})
        );
        for line in [
            serde_json::json!({"step": "ask", "text": "hello there"}),
            serde_json::json!({"step": "declare-meditation"}),
            serde_json::json!({"step": "ask", "text": "and again"}),
            serde_json::json!({"step": "end"}),
        ] {
            text.push_str(&(line.to_string() + "\n"));
        }
        for _ in 0..12 {
            text.push_str(&(serde_json::json!({"reply": {"text": "Done."}}).to_string() + "\n"));
        }
        text
    };
    let drive = |args: &[&std::ffi::OsStr]| {
        let ran = Command::new(DRIVE)
            .current_dir(root())
            .arg("scenario")
            .args(args)
            .arg("--no-assemble")
            .output()
            .expect("diet-drive runs");
        let stdout = String::from_utf8_lossy(&ran.stdout).into_owned();
        let said: serde_json::Value =
            serde_json::from_str(stdout.lines().last().unwrap_or("")).unwrap_or_default();
        (ran.status.code(), said)
    };
    let first_head = |log: &Path| {
        logged(log, "request")
            .iter()
            .find(|request| request["lane"] == "trunk")
            .and_then(|request| request["head_sha256"].as_str().map(str::to_owned))
            .expect("a trunk request")
    };
    let mut recorded = std::collections::BTreeMap::new();
    for regimen in ["phased.toml", "plain.toml"] {
        let file = dir.join(regimen.replace(".toml", ".jsonl"));
        std::fs::write(&file, script(regimen)).expect("the scenario");
        let out = dir.join(format!("recorded-{regimen}"));
        let (code, said) = drive(&[
            file.as_os_str(),
            "--out".as_ref(),
            out.as_os_str(),
            "--repeat".as_ref(),
            "1".as_ref(),
        ]);
        assert_eq!(code, Some(0), "{said}");
        recorded.insert(regimen, (file, out.join("repeat-01")));
    }
    let (file, run) = &recorded["phased.toml"];
    let log = run.join("session.log");
    let kept = logged(&log, "meditation")[0]["trunk_sha256"]
        .as_str()
        .expect("a kept trunk")
        .to_owned();
    let kept_bytes = std::fs::read(run.join("files").join(&kept)).expect("the kept trunk");
    let same = dir.join("same.json");
    std::fs::write(&same, &kept_bytes).expect("a variant");
    let mut other: serde_json::Value = serde_json::from_slice(&kept_bytes).expect("a trunk");
    let system = other[0]["content"]
        .as_str()
        .expect("a system message")
        .to_owned();
    other[0]["content"] = serde_json::Value::String(system + "\nYour notes are below.\n");
    let changed = dir.join("changed.json");
    std::fs::write(&changed, other.to_string()).expect("a variant");
    let description = dir.join("description.txt");
    std::fs::write(
        &description,
        "Propose moving the session to another phase.\n",
    )
    .expect("a description");
    let from = |name: &str, extra: &[&std::ffi::OsStr]| {
        let out = dir.join(name);
        let mut args: Vec<&std::ffi::OsStr> = vec![
            file.as_os_str(),
            "--out".as_ref(),
            out.as_os_str(),
            "--from-carry".as_ref(),
            log.as_os_str(),
        ];
        args.extend_from_slice(extra);
        let (code, said) = drive(&args);
        (code, said, out.join("session.log"))
    };
    let (code, said, plain_log) = from("out-plain", &[]);
    assert_eq!(code, Some(0), "{said}");
    let (code, said, same_log) = from("out-same", &["--carry-trunk".as_ref(), same.as_os_str()]);
    assert_eq!(code, Some(0), "{said}");
    let (code, said, changed_log) = from(
        "out-changed",
        &["--carry-trunk".as_ref(), changed.as_os_str()],
    );
    assert_eq!(code, Some(0), "{said}");
    let (code, said, described_log) = from(
        "out-described",
        &["--phase-tool-description".as_ref(), description.as_os_str()],
    );
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(
        first_head(&same_log),
        first_head(&plain_log),
        "the kept trunk's own bytes send the same head"
    );
    assert_ne!(
        first_head(&changed_log),
        first_head(&plain_log),
        "another system message is sent"
    );
    assert_ne!(
        first_head(&described_log),
        first_head(&plain_log),
        "the supplied description is sent"
    );
    let start = first_line(&changed_log);
    assert_eq!(
        start["carried_from"]["trunk_sha256"],
        kept.as_str(),
        "{start}"
    );
    assert_eq!(
        start["carried_from"]["variant_sha256"],
        diet::digest::sha256_hex(&std::fs::read(&changed).expect("bytes")).as_str(),
        "{start}"
    );
    assert!(
        first_line(&plain_log)["carried_from"]
            .get("variant_sha256")
            .is_none()
    );
    assert_eq!(
        first_line(&described_log)["phase_tool_description_sha256"],
        diet::digest::sha256_hex(&std::fs::read(&description).expect("bytes")).as_str()
    );
    // Refused: a description where no phase tool is declared, and a variant
    // on a run that is not carried.
    let (plain_file, plain_run) = &recorded["plain.toml"];
    let (code, said) = drive(&[
        plain_file.as_os_str(),
        "--out".as_ref(),
        dir.join("out-no-phases").as_os_str(),
        "--from-carry".as_ref(),
        plain_run.join("session.log").as_os_str(),
        "--phase-tool-description".as_ref(),
        description.as_os_str(),
    ]);
    assert_ne!(code, Some(0), "{said}");
    let (code, said) = drive(&[
        file.as_os_str(),
        "--out".as_ref(),
        dir.join("out-uncarried").as_os_str(),
        "--carry-trunk".as_ref(),
        same.as_os_str(),
    ]);
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said["failure"]
            .as_str()
            .unwrap_or("")
            .contains("not carried"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// #948: a first-move probe (`--only-task`) runs one task's ask from a
/// recorded refill and nothing after it; it is refused without a recorded
/// refill, and for a task no ask after the meditation names.
#[test]
#[allow(clippy::too_many_lines)]
fn a_first_move_probe_asks_one_task_from_the_recorded_refill() {
    let dir = scratch("first-move");
    let canned = std::fs::read_to_string(root().join("diet/scenarios/canned.toml"))
        .expect("the canned regimen");
    let (top, sampler) = canned.split_once("[sampler]").expect("its sampler table");
    std::fs::write(
        dir.join("probe.toml"),
        format!("{top}interview_warrant = [\"read\"]\nmeditation_empty = \"refill\"\n\n[sampler]{sampler}"),
    )
    .expect("the regimen");
    let mut text = format!(
        "{}\n",
        serde_json::json!({"scenario": "first-move", "regimen": "probe.toml", "head": root().join("diet/drive/heads/floor.md")})
    );
    for line in [
        serde_json::json!({"step": "ask", "text": "Do the tutorial.", "task": "t1"}),
        serde_json::json!({"step": "declare-meditation"}),
        serde_json::json!({"step": "ask", "text": "Do the first held-out task.", "task": "h1"}),
        serde_json::json!({"step": "ask", "text": "Do the second held-out task.", "task": "h2"}),
        serde_json::json!({"step": "end"}),
    ] {
        text.push_str(&(line.to_string() + "\n"));
    }
    for _ in 0..12 {
        text.push_str(&(serde_json::json!({"reply": {"text": "Done."}}).to_string() + "\n"));
    }
    let file = dir.join("first-move.jsonl");
    std::fs::write(&file, text).expect("the scenario");
    let drive = |args: &[&std::ffi::OsStr]| {
        let ran = Command::new(DRIVE)
            .current_dir(root())
            .arg("scenario")
            .arg(&file)
            .args(args)
            .arg("--no-assemble")
            .output()
            .expect("diet-drive runs");
        let stdout = String::from_utf8_lossy(&ran.stdout).into_owned();
        let said: serde_json::Value =
            serde_json::from_str(stdout.lines().last().unwrap_or("")).unwrap_or_default();
        (ran.status.code(), said)
    };
    let recorded = dir.join("recorded");
    let (code, said) = drive(&[
        "--out".as_ref(),
        recorded.as_os_str(),
        "--repeat".as_ref(),
        "1".as_ref(),
    ]);
    assert_eq!(code, Some(0), "{said}");
    let log = recorded.join("repeat-01").join("session.log");
    let probe = dir.join("probe");
    let (code, said) = drive(&[
        "--out".as_ref(),
        probe.as_os_str(),
        "--from-carry".as_ref(),
        log.as_os_str(),
        "--only-task".as_ref(),
        "h2".as_ref(),
    ]);
    assert_eq!(code, Some(0), "{said}");
    let asks: Vec<(String, String)> = logged(&probe.join("session.log"), "ask")
        .iter()
        .map(|ask| {
            (
                ask["text"].as_str().unwrap_or("").to_owned(),
                ask["task"].as_str().unwrap_or("").to_owned(),
            )
        })
        .collect();
    assert_eq!(
        asks,
        [("Do the second held-out task.".to_owned(), "h2".to_owned())],
        "only h2's ask"
    );
    assert!(
        first_line(&probe.join("session.log"))["carried_from"].is_object(),
        "from the recorded refill"
    );
    let (code, said) = drive(&[
        "--out".as_ref(),
        dir.join("uncarried").as_os_str(),
        "--only-task".as_ref(),
        "h2".as_ref(),
    ]);
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said["failure"]
            .as_str()
            .unwrap_or("")
            .contains("--from-carry"),
        "{said}"
    );
    let (code, said) = drive(&[
        "--out".as_ref(),
        dir.join("before").as_os_str(),
        "--from-carry".as_ref(),
        log.as_os_str(),
        "--only-task".as_ref(),
        "t1".as_ref(),
    ]);
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said["failure"]
            .as_str()
            .unwrap_or("")
            .contains("no ask after the meditation"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// #942: a service that never becomes ready voids the run as `services`
/// before serve starts, and what it started is stopped.
#[test]
fn a_service_not_ready_in_time_voids_the_run() {
    let dir = scratch("services-late");
    commanding(&dir, "a.toml", 4);
    let lines = [
        serde_json::json!({
            "scenario": "late",
            "regimen": "a.toml",
            "head": root().join("diet/drive/heads/floor.md"),
            "services": [{"name": "never", "run": "exec sleep 300", "ready": {"command": "false"}, "ready_timeout_s": 1}],
        }),
        serde_json::json!({"reply": {"when": "hello", "text": "Hello."}}),
        serde_json::json!({"step": "ask", "text": "hello"}),
        serde_json::json!({"step": "end"}),
    ];
    let file = dir.join("late.jsonl");
    let text: String = lines.iter().map(|line| line.to_string() + "\n").collect();
    std::fs::write(&file, text).expect("the scenario");
    let out = dir.join("out");
    let (code, said) = run(&file, &out);
    assert_eq!(code, Some(1), "{said}");
    assert_eq!(said["void"], "services", "{said}");
    assert!(
        said["failure"]
            .as_str()
            .unwrap_or("")
            .contains("not ready in 1 s"),
        "{said}"
    );
    assert_eq!(
        said["services"]["never"]["stopped"]["killed"], false,
        "{said}"
    );
    assert!(!out.join("session.log").exists(), "serve never started");
    let _ = std::fs::remove_dir_all(&dir);
}

/// #942: a placeholder naming a port or a service the header does not
/// declare is refused when the scenario is read.
#[test]
fn a_placeholder_naming_nothing_declared_is_refused() {
    let dir = scratch("services-undeclared");
    let file = scenario(
        &dir,
        "undeclared",
        concat!(
            r#"{"reply":{"when":"x","text":"y"}}"#,
            "\n",
            r#"{"step":"ask","text":"open {port.web}"}"#,
            "\n",
            r#"{"step":"end"}"#,
            "\n",
        ),
    );
    let (code, said) = run(&file, &dir.join("out"));
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said["failure"]
            .as_str()
            .unwrap_or("")
            .contains("`{port.web}` names a port or a service"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// #942: a dry run's grades are the graders' verdicts on canned replies:
/// its plan counts them and labels them canned, an upper bound on the
/// requests and not a result.
#[test]
fn a_dry_runs_grades_are_labelled_canned() {
    let dir = scratch("dry-run-graded");
    let regimen = commanding(&dir, "a.toml", 4);
    let file = graded(
        &dir,
        "graded",
        &serde_json::json!({"check": stdout_check()}),
    );
    let (code, said) = dry_run(&file, &regimen, &dir.join("out"));
    assert_eq!(code, Some(0), "{said}");
    let grades = &said["plan"]["grades"];
    assert_eq!(grades["graded"], 2, "{said}");
    assert_eq!(grades["right"], 1, "{said}");
    assert!(
        grades["is"].as_str().unwrap_or("").starts_with("canned:"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// #942: a check that fails once and then passes logs two `grade` lines,
/// sends the `wrong` ask and then the `right` one, then moves on; with
/// `right` omitted, only the `wrong` ask. Every ask names its task.
#[test]
fn a_check_wrong_once_then_right_logs_two_grades_and_sends_its_feedback() {
    let dir = scratch("grade");
    commanding(&dir, "a.toml", 4);
    for (name, right, asks) in [
        ("with-right", Some("Graded: right."), 3),
        ("without-right", None, 2),
    ] {
        let mut grade = serde_json::json!({"check": stdout_check()});
        if let Some(right) = right {
            grade["right"] = serde_json::json!(right);
        }
        let file = graded(&dir, name, &grade);
        let out = dir.join(name);
        let (code, said) = run(&file, &out);
        assert_eq!(code, Some(0), "{name}: {said}");
        let grades = logged(&out.join("session.log"), "grade");
        let verdicts: Vec<_> = grades
            .iter()
            .map(|grade| {
                (
                    grade["attempt"].clone(),
                    grade["right"].clone(),
                    grade["attempts"].clone(),
                )
            })
            .collect();
        assert_eq!(
            verdicts,
            [
                (
                    serde_json::json!(1),
                    serde_json::json!(false),
                    serde_json::json!(3)
                ),
                (
                    serde_json::json!(2),
                    serde_json::json!(true),
                    serde_json::json!(3)
                ),
            ],
            "{name}"
        );
        let digest = diet::digest::sha256_hex(stdout_check().as_bytes());
        assert!(
            grades
                .iter()
                .all(|grade| grade["check_sha256"] == digest.as_str() && grade["task"] == "T1")
        );
        let asked = logged(&out.join("session.log"), "ask");
        assert_eq!(asked.len(), asks, "{name}: {asked:?}");
        assert!(
            asked.iter().all(|ask| ask["task"] == "T1"),
            "{name}: {asked:?}"
        );
        assert_eq!(
            asked[1]["text"], "Graded: wrong. Expected: main. Got: main. Try again in ./T1.",
            "{name}"
        );
        if let Some(right) = right {
            assert_eq!(asked[2]["text"], right, "{name}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// #942: a check that prints no verdict, or changes the worktree, fails
/// the run void as `grader`, the second naming the path it changed.
#[test]
fn a_check_that_crashes_or_changes_the_worktree_voids_the_run() {
    let dir = scratch("grade-void");
    commanding(&dir, "a.toml", 4);
    for (name, check, names) in [
        ("crashes", "echo not-a-verdict", "no JSON object"),
        (
            "writes",
            r#"touch marker; echo '{"right": true, "expected": "x", "got": "x"}'"#,
            "marker",
        ),
    ] {
        let file = graded(&dir, name, &serde_json::json!({"check": check}));
        let (code, said) = run(&file, &dir.join(name));
        assert_eq!(code, Some(1), "{name}: {said}");
        assert_eq!(said["void"], "grader", "{name}: {said}");
        assert!(
            said["failure"].to_string().contains(names),
            "{name}: {said}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// #942: a graded `pair`'s table gains each task's rows, and the arms' pass
/// rates under them (#965). Arm A (four steps)
/// runs its commands and is right at attempt 2; arm B (one step) never runs
/// one, so it is never right in its 3 attempts.
#[test]
fn a_graded_pairs_table_shows_attempts_to_right_and_never_right() {
    let dir = scratch("grade-table");
    let a = commanding(&dir, "a.toml", 4);
    let b = commanding(&dir, "b.toml", 1);
    let file = graded(
        &dir,
        "graded",
        &serde_json::json!({"check": stdout_check(), "right": "Graded: right."}),
    );
    let out = dir.join("out");
    let (code, lines) = paired(&file, (&a, &b), &out, &[]);
    assert_eq!(code, Some(0), "{lines:?}");
    let ran = Command::new(DRIVE)
        .arg("table")
        .arg(&out)
        .output()
        .expect("diet-drive runs");
    assert_eq!(
        ran.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    let table: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out.join("table.json")).expect("table.json"))
            .expect("JSON");
    let row = |name: &str| {
        table["rows"]
            .as_array()
            .and_then(|rows| rows.iter().find(|row| row["row"] == name))
            .cloned()
            .unwrap_or_else(|| panic!("no row {name}: {table}"))
    };
    let to_right = row("attempts to right: T1");
    assert_eq!(
        to_right["by_arm"]["a"]["runs"],
        serde_json::json!([2.0]),
        "{to_right}"
    );
    assert_eq!(
        to_right["by_arm"]["b"]["runs"],
        serde_json::json!([null]),
        "{to_right}"
    );
    let never = row("never right: T1");
    assert_eq!(
        never["by_arm"]["a"]["runs"],
        serde_json::json!([0.0]),
        "{never}"
    );
    assert_eq!(
        never["by_arm"]["b"]["runs"],
        serde_json::json!([1.0]),
        "{never}"
    );
    assert_eq!(
        never["deltas"]["b"]["delta_median"]["value"],
        serde_json::json!(1.0),
        "{never}"
    );
    // #965: one run an arm says how often one is right, and nothing of three.
    assert_eq!(
        table["pass_rates"]["a"]["tasks"]["T1"],
        serde_json::json!({
            "runs": 1, "right": 1, "pass@1": 1.0, "pass^1": 1.0, "pass@3": null, "pass^3": null,
        }),
        "{table}"
    );
    assert_eq!(table["pass_rates"]["b"]["mean"]["pass@1"], 0.0, "{table}");
    let markdown = std::fs::read_to_string(out.join("table.md")).expect("table.md");
    assert!(
        markdown.contains(
            "| pass@1 | 1 (1 of 1 tasks) | 0 (1 of 1 tasks) |\n\
             | pass^1 | 1 (1 of 1 tasks) | 0 (1 of 1 tasks) |\n\
             | pass@3 | n/a | n/a |\n| pass^3 | n/a | n/a |\n"
        ),
        "{markdown}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// #942: `script` derives a graded run's grade step back -- its task, its
/// attempts and the feedback texts the run sent -- and no ask step of the
/// feedback asks, which the step sends; the check, which the log keeps
/// only the digest of, is written to fail until it is supplied.
#[test]
fn a_graded_runs_script_derives_its_grade_step() {
    let dir = scratch("grade-script");
    commanding(&dir, "a.toml", 4);
    let file = graded(
        &dir,
        "graded",
        &serde_json::json!({"check": stdout_check(), "right": "Graded: right."}),
    );
    let out = dir.join("run");
    let (code, said) = run(&file, &out);
    assert_eq!(code, Some(0), "{said}");
    let derived = dir.join("derived");
    let (code, stdout, stderr) = script(&out.join("session.log"), &derived, None);
    assert_eq!(code, Some(0), "{stdout}{stderr}");
    let steps: Vec<serde_json::Value> = std::fs::read_to_string(derived.join("script.jsonl"))
        .expect("the script")
        .lines()
        .skip(1)
        .map(|line| serde_json::from_str(line).expect("a JSON line"))
        .filter(|line: &serde_json::Value| line.get("step").is_some())
        .collect();
    let kinds: Vec<_> = steps
        .iter()
        .map(|step| step["step"].as_str().unwrap_or(""))
        .collect();
    assert_eq!(kinds, ["ask", "grade", "end"], "{steps:?}");
    assert_eq!(steps[0]["task"], "T1");
    let grade = &steps[1];
    assert_eq!(grade["task"], "T1");
    assert_eq!(grade["attempts"], 3);
    assert_eq!(
        grade["wrong"],
        "Graded: wrong. Expected: main. Got: main. Try again in ./T1."
    );
    assert_eq!(grade["right"], "Graded: right.");
    let digest = diet::digest::sha256_hex(stdout_check().as_bytes());
    assert!(
        grade["check"]
            .as_str()
            .is_some_and(|check| check.contains(&digest) && check.ends_with("exit 1")),
        "{grade}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The tree's Sonnet 5.5 regimen, its commands run as hosted.jsonl's turn
/// needs, its rung swapped to `rung` (on `hardware`) when given, and
/// `extra` bound at its top level: what a live run would take.
fn hosted_regimen(dir: &Path, name: &str, rung: Option<(&str, &str)>, extra: &str) -> PathBuf {
    let sonnet = std::fs::read_to_string(root().join("diet/drive/sonnet-5-5.toml"))
        .expect("the Sonnet regimen");
    let sonnet = match rung {
        Some((rung, hardware)) => sonnet
            .replace("substrate = \"anthropic-claude-sonnet-5-5\"", &format!("substrate = \"{rung}\""))
            .replace(
                "substrate_hardware = \"24a1117b0a8112dbcd56ec38eb21cb44bf8124400d6233af927ecadc1db1b13e\"",
                &format!("substrate_hardware = \"{hardware}\""),
            ),
        None => sonnet,
    };
    let commands = format!(
        "isolation = \"none\"\napproval = \"none\"\n{extra}\n\n[limits]\nmax_steps = 4\n\n"
    );
    let at = sonnet.find("[reasoning]").expect("a reasoning table");
    let path = dir.join(name);
    std::fs::write(
        &path,
        format!("{}{commands}{}", &sonnet[..at], &sonnet[at..]),
    )
    .expect("the live regimen");
    path
}

/// A dry run of `file` under `regimen`: its exit code and its report.
fn dry_run(file: &Path, regimen: &Path, out: &Path) -> (Option<i32>, serde_json::Value) {
    let ran = Command::new(DRIVE)
        .current_dir(root())
        .arg("scenario")
        .arg(file)
        .arg("--dry-run")
        .arg("--regimen")
        .arg(regimen)
        .arg("--out")
        .arg(out)
        .arg("--no-assemble")
        // It runs commands, so a dry run names its deny list (#942): none here.
        .env("DIET_SANDBOX_SECRETS", "none")
        .env_remove("ANTHROPIC_API_KEY")
        .output()
        .expect("diet-drive runs");
    let stdout = String::from_utf8_lossy(&ran.stdout);
    let said = serde_json::from_str(stdout.lines().last().unwrap_or(""))
        .unwrap_or_else(|_| panic!("not JSON: {stdout}{}", String::from_utf8_lossy(&ran.stderr)));
    (ran.status.code(), said)
}

/// #926: a rehearsal takes its rung's window. A window meditation's share
/// is admitted rehearsing for a rung that declares a window (Sonnet 5.5's
/// 1,000,000), and refused at start rehearsing for one that declares none
/// (`stub-hosted-api`), as a live run on each would be.
#[test]
fn a_rehearsal_is_refused_at_start_where_its_rung_would_be() {
    let dir = scratch("rehearse-window");
    // A fraction trigger needs something to fill working memory: a scoping
    // warrant, which hosted.jsonl's asks never fire.
    let fraction = "interview_warrant = [\"scoping\"]\nmeditation_at_context_fraction = 0.5";
    let declares = hosted_regimen(&dir, "declares.toml", None, fraction);
    let file = root().join("diet/scenarios/hosted.jsonl");
    let (code, said) = dry_run(&file, &declares, &dir.join("declares"));
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(said["plan"]["complete"], true, "{said}");
    let none = hosted_regimen(
        &dir,
        "none.toml",
        Some((
            "stub-hosted-api",
            "e2f4ca82432821d2f721a5dc9ece9a6bebeb16292c0f45da9ced80613626fbf0",
        )),
        fraction,
    );
    let (code, said) = dry_run(&file, &none, &dir.join("none"));
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said["failure"].to_string().contains("serve did not start")
            && said["failure"].to_string().contains("serving_context"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// #926: a drive that fails partway still plans from what its log holds,
/// marked incomplete, with the failure beside it.
#[test]
fn a_dry_run_whose_drive_fails_plans_what_its_log_holds() {
    let dir = scratch("rehearse-failed");
    let regimen = hosted_regimen(&dir, "live.toml", None, "");
    let head = root()
        .join("diet/drive/heads/floor.md")
        .display()
        .to_string();
    let text = std::fs::read_to_string(root().join("diet/scenarios/hosted.jsonl"))
        .expect("hosted.jsonl")
        .replace("\"../drive/heads/floor.md\"", &format!("\"{head}\""));
    assert!(text.contains(&head), "the head named by its whole path");
    // A last step that cannot be met: no `grade` line is ever logged.
    let file = dir.join("fails.jsonl");
    std::fs::write(
        &file,
        format!(
            "{text}{}\n",
            r#"{"step":"wait","until":"grade","timeout":1}"#
        ),
    )
    .expect("the scenario");
    let (code, said) = dry_run(&file, &regimen, &dir.join("out"));
    assert_eq!(code, Some(1), "{said}");
    let plan = &said["plan"];
    assert_eq!(plan["complete"], false, "{said}");
    assert!(
        plan["stopped_by"]
            .as_str()
            .is_some_and(|why| why.contains("grade")),
        "{said}"
    );
    assert_eq!(
        plan["rehearsal"]["requests"], 4,
        "every request before it: {said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// #926: a rehearsal takes its rung's vision. An ask attaching a picture is
/// admitted rehearsing for a rung that takes images (Sonnet 5.5, declared
/// from the provider's docs) and refused `no-vision` rehearsing for one
/// that declares none (`stub-hosted-api`).
#[test]
fn a_rehearsal_takes_an_image_where_its_rung_would() {
    let dir = scratch("rehearse-vision");
    std::fs::write(dir.join("shot.png"), b"\x89PNG\r\n\x1a\n0000").expect("the picture");
    let header = serde_json::json!({
        "scenario": "vision",
        "regimen": "unused.toml",
        "head": root().join("diet/drive/heads/floor.md"),
        "seed": {"shot.png": "shot.png"},
    });
    let file = dir.join("vision.jsonl");
    std::fs::write(
        &file,
        format!(
            "{header}\n{}",
            concat!(
                r#"{"reply":{"text":"A PNG signature."}}"#,
                "\n",
                r#"{"step":"ask","text":"What is in the picture?","attach":["shot.png"]}"#,
                "\n",
                r#"{"step":"end"}"#,
                "\n",
            )
        ),
    )
    .expect("the scenario");
    let takes = hosted_regimen(&dir, "takes.toml", None, "");
    let (code, said) = dry_run(&file, &takes, &dir.join("takes"));
    assert_eq!(code, Some(0), "{said}");
    let blind = hosted_regimen(
        &dir,
        "blind.toml",
        Some((
            "stub-hosted-api",
            "e2f4ca82432821d2f721a5dc9ece9a6bebeb16292c0f45da9ced80613626fbf0",
        )),
        "",
    );
    let (code, said) = dry_run(&file, &blind, &dir.join("blind"));
    assert_eq!(code, Some(1), "{said}");
    assert!(said["failure"].to_string().contains("no-vision"), "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// #932: under `head_nonce = "per_run"` each run's head opens with a nonce
/// of its own, drawn from its run, which `session.start` names; the
/// table's cached prefill is then labelled carryover-free; `script` takes
/// the nonce off the head it derives; and a value that is not a state is
/// refused at start.
#[test]
fn a_nonced_pairs_heads_are_each_their_own_and_its_table_says_so() {
    let dir = scratch("nonce");
    let file = one_turn(
        &dir,
        "nonce",
        r#"{"expect":"turn.settled","where":{"reason":"final"}}"#,
    );
    let a = canned_with(&dir, "a.toml", "head_nonce = \"per_run\"");
    let b = canned_with(
        &dir,
        "b.toml",
        "head_nonce = \"per_run\"\nmax_output_tokens = 512",
    );
    let out = dir.join("out");
    let (code, lines) = paired(&file, (&a, &b), &out, &["--repeat", "2"]);
    assert_eq!(code, Some(0), "{lines:?}");
    let floor =
        std::fs::read_to_string(root().join("diet/drive/heads/floor.md")).expect("the head");
    let mut nonces = std::collections::BTreeSet::new();
    for (arm, k) in [("a", 1), ("a", 2), ("b", 1), ("b", 2)] {
        let start = first_line(
            &out.join(arm)
                .join(format!("repeat-{k:02}"))
                .join("session.log"),
        );
        let nonce = start["head_nonce"].as_str().expect("a nonce").to_owned();
        assert_eq!(nonce.len(), 16, "{start}");
        let head = start["head"][0]["content"].as_str().expect("the head");
        assert!(
            head.starts_with(&format!("Session nonce: {nonce}\n")),
            "{head}"
        );
        assert!(head.contains(floor.trim()), "the head after it");
        assert_eq!(start["levers"]["head_nonce"], "per_run", "{start}");
        nonces.insert(nonce);
    }
    assert_eq!(nonces.len(), 4, "every run's nonce its own: {nonces:?}");
    let ran = Command::new(DRIVE)
        .arg("table")
        .arg(&out)
        .output()
        .expect("diet-drive runs");
    assert_eq!(
        ran.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    let table: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out.join("table.json")).expect("table.json"))
            .expect("JSON");
    let cached = table["rows"]
        .as_array()
        .and_then(|rows| {
            rows.iter()
                .find(|row| row["row"] == "cached prefill: trunk")
        })
        .cloned()
        .unwrap_or_else(|| panic!("no trunk prefill row: {table}"));
    assert!(
        cached["source"]
            .as_str()
            .is_some_and(|source| source.contains("carryover-free")),
        "{cached}"
    );
    let derived = dir.join("derived");
    let (code, stdout, stderr) = script(&out.join("a/repeat-01/session.log"), &derived, None);
    assert_eq!(code, Some(0), "{stdout}{stderr}");
    let head = std::fs::read_to_string(derived.join("head.md")).expect("the derived head");
    assert!(!head.contains("Session nonce"), "{head}");
    let bad = canned_with(&dir, "bad.toml", "head_nonce = \"sometimes\"");
    let ran = Command::new(DRIVE)
        .current_dir(root())
        .arg("scenario")
        .arg(&file)
        .args(["--no-assemble", "--regimen"])
        .arg(&bad)
        .arg("--out")
        .arg(dir.join("refused"))
        .output()
        .expect("diet-drive runs");
    let said = String::from_utf8_lossy(&ran.stdout);
    assert_eq!(ran.status.code(), Some(1), "{said}");
    assert!(said.contains("head_nonce"), "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Two batches of one manifest send different nonces: each invocation
/// draws a batch id, every run's `run` names it, and its runs.jsonl line
/// says it too, so a server's cache of one batch is never a prefix of the
/// next. Within a batch every run's nonce re-derives from its `run` alone.
#[test]
fn two_batches_of_one_manifest_send_different_nonces_each_derivable_from_its_run() {
    let dir = scratch("batch-nonce");
    let file = one_turn(
        &dir,
        "batch-nonce",
        r#"{"expect":"turn.settled","where":{"reason":"final"}}"#,
    );
    let a = canned_with(&dir, "a.toml", "head_nonce = \"per_run\"");
    let b = canned_with(
        &dir,
        "b.toml",
        "head_nonce = \"per_run\"\nmax_output_tokens = 512",
    );
    let mut by_batch = Vec::new();
    for out in ["first", "second"] {
        let out = dir.join(out);
        let (code, lines) = paired(&file, (&a, &b), &out, &["--repeat", "1"]);
        assert_eq!(code, Some(0), "{lines:?}");
        let kept = std::fs::read_to_string(out.join("runs.jsonl")).expect("runs.jsonl");
        let mut nonces = Vec::new();
        let mut batches = std::collections::BTreeSet::new();
        for arm in ["a", "b"] {
            let path = out.join(arm).join("repeat-01").join("session.log");
            let text = std::fs::read_to_string(&path).expect("the log");
            let read = diet::formats::log::parse(&text).expect("the log reads");
            let Some(diet::formats::log::Event::SessionStart {
                run: Some(run),
                head_nonce: Some(nonce),
                ..
            }) = read.first().map(|line| line.event.clone())
            else {
                panic!("a start naming its run and nonce: {}", first_line(&path));
            };
            assert_eq!(
                diet::drive::regimen::nonce_of(&diet::formats::log::run_text(&run)),
                nonce,
                "the nonce re-derives from the run"
            );
            let batch = run.batch.clone().expect("the run names its batch");
            assert_eq!(batch.len(), 16, "{batch}");
            batches.insert(batch);
            nonces.push(nonce);
        }
        assert_eq!(batches.len(), 1, "one batch, one id: {batches:?}");
        let batch = batches.into_iter().next().expect("the id");
        for line in kept.lines() {
            let line: serde_json::Value = serde_json::from_str(line).expect("JSON");
            assert_eq!(line["batch"], batch.as_str(), "{line}");
        }
        by_batch.push((batch, nonces));
    }
    assert_ne!(
        by_batch[0].0, by_batch[1].0,
        "each invocation draws its own id"
    );
    for (first, second) in by_batch[0].1.iter().zip(&by_batch[1].1) {
        assert_ne!(first, second, "the same arm's nonce differs across batches");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// #932: compaction depth `none`, the golden arm's state, never meditates.
/// A declared meditation is admitted and logged `meditation.skipped`, not
/// refused, though working memory is empty; no meditation line or record
/// row is written, so nothing was refilled; the next ask is sent on the
/// trunk as it stood; and the start names the lever `none`. Without it, the same declaration over an
/// empty working memory is refused `nothing-to-meditate`.
#[test]
fn a_session_that_never_meditates_skips_a_declared_meditation_and_never_refills() {
    let dir = scratch("never");
    let body = format!(
        "{}\n{}\n{}\n{}\n{}\n{}\n",
        r#"{"reply":{"when":"what are we building","text":"A tracker for the team's bugs."}}"#,
        r#"{"reply":{"when":"who files them","text":"Anyone on the team."}}"#,
        r#"{"step":"ask","text":"what are we building"}"#,
        r#"{"step":"declare-meditation"}"#,
        r#"{"step":"ask","text":"who files them"}"#,
        r#"{"step":"end"}"#,
    );
    // In place of the canned regimen's depth and interview: `none` refuses
    // the interview's key.
    let canned = std::fs::read_to_string(root().join("diet/scenarios/canned.toml"))
        .expect("the canned regimen");
    let depth = "meditation_interview = \"off\"\nmeditation_tail_tokens = 0\n";
    assert!(canned.contains(depth), "{canned}");
    let never = dir.join("never.toml");
    std::fs::write(
        &never,
        canned.replace(depth, "meditation_tail_tokens = \"none\"\n"),
    )
    .expect("the regimen");
    let file = scenario(&dir, "never", &body);
    let out = dir.join("never");
    let ran = Command::new(DRIVE)
        .current_dir(root())
        .arg("scenario")
        .arg(&file)
        .args(["--no-assemble", "--regimen"])
        .arg(&never)
        .arg("--out")
        .arg(&out)
        .output()
        .expect("diet-drive runs");
    let said = String::from_utf8_lossy(&ran.stdout);
    assert_eq!(
        ran.status.code(),
        Some(0),
        "{said}{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    let log = out.join("session.log");
    let skipped = logged(&log, "meditation.skipped");
    assert_eq!(skipped.len(), 1, "{skipped:?}");
    assert_eq!(
        (&skipped[0]["at_turn"], &skipped[0]["reason"]),
        (&serde_json::json!(1), &serde_json::json!("operator"))
    );
    assert!(logged(&log, "meditation").is_empty(), "no meditation line");
    assert_eq!(first_line(&log)["levers"]["compaction_depth"], "none");
    let record = std::fs::read_to_string(out.join("session.record.jsonl")).expect("the record");
    assert!(
        !record.contains(r#""record":"meditation""#),
        "no meditation row"
    );
    // The second turn is asked and sent, on no refill.
    let requests = logged(&log, "request");
    assert_eq!(requests.len(), 2, "{requests:?}");
    // Under total compaction the same declaration over an empty working
    // memory is refused.
    let total = canned_with(&dir, "total.toml", "");
    let ran = Command::new(DRIVE)
        .current_dir(root())
        .arg("scenario")
        .arg(&file)
        .args(["--no-assemble", "--regimen"])
        .arg(&total)
        .arg("--out")
        .arg(dir.join("total"))
        .output()
        .expect("diet-drive runs");
    let said = String::from_utf8_lossy(&ran.stdout);
    assert_eq!(ran.status.code(), Some(1), "{said}");
    assert!(said.contains("nothing-to-meditate"), "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// #971 (v29, v30): a scenario's `answer_tool` is passed to serve, declared on
/// the trunk's requests, and named on the start line by its file's digest;
/// a canned reply calls it by name: a well-formed call is shown the file's
/// result, a malformed one is refused `unparsable`, naming the key.
#[test]
fn a_scenarios_answer_tool_is_declared_and_its_calls_checked() {
    let dir = scratch("answer-tool");
    let tool = serde_json::json!({
        "name": "answer",
        "description": "Give your answer.",
        "parameters": {
            "type": "object",
            "properties": {"rule": {"type": "string"}},
            "required": ["rule"],
        },
        "result": "Answer recorded.",
    });
    std::fs::write(
        dir.join("answer.json"),
        serde_json::to_string_pretty(&tool).expect("text"),
    )
    .expect("the answer tool");
    let call = |id: &str, arguments: &str| serde_json::json!({"reply": {"text": "", "calls": [{"id": id, "name": "answer", "arguments": arguments}]}});
    let mut text = format!(
        "{}\n",
        serde_json::json!({"scenario": "answer-tool", "regimen": root().join("diet/scenarios/canned.toml"), "head": root().join("diet/drive/heads/floor.md"), "answer_tool": "answer.json"})
    );
    for line in [
        serde_json::json!({"step": "ask", "text": "write the rule"}),
        serde_json::json!({"step": "end"}),
        call("call-1", r#"{"rules":"id: x"}"#),
        call("call-2", r#"{"rule":"id: x"}"#),
        serde_json::json!({"reply": {"text": "Done."}}),
    ] {
        text.push_str(&(line.to_string() + "\n"));
    }
    let file = dir.join("answer-tool.jsonl");
    std::fs::write(&file, text).expect("the scenario");
    let out = dir.join("out");
    let ran = Command::new(DRIVE)
        .current_dir(root())
        .arg("scenario")
        .arg(&file)
        .arg("--out")
        .arg(&out)
        .arg("--no-assemble")
        .output()
        .expect("diet-drive runs");
    assert_eq!(
        ran.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&ran.stdout)
    );
    let log = out.join("session.log");
    assert_eq!(
        first_line(&log)["answer_tools_sha256"],
        serde_json::json!([diet::digest::sha256_hex(
            &std::fs::read(dir.join("answer.json")).expect("bytes")
        )]),
        "v30 writes the list, of one"
    );
    assert!(first_line(&log).get("answer_tool_sha256").is_none());
    let calls = logged(&log, "tool_call");
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert_eq!(
        (&calls[0]["outcome"], &calls[0]["reason"]),
        (
            &serde_json::json!("refused"),
            &serde_json::json!("unparsable")
        ),
        "{}",
        calls[0]
    );
    assert_eq!(calls[1]["outcome"], "ran", "{}", calls[1]);
    assert_eq!(calls[1]["arguments"], r#"{"rule":"id: x"}"#);
    assert_eq!(calls[1]["shown"], "Answer recorded.", "{}", calls[1]);
    assert!(
        calls[0]["shown"].as_str().unwrap_or("").contains("`rule`"),
        "the refusal names the key: {}",
        calls[0]
    );
    assert_eq!(
        first_line(&log)["tools"],
        serde_json::json!(["answer"]),
        "declared from the first request"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// #971 (v30): a header's `answer_tool` list is passed to serve as one
/// `--answer-tool` each, in order: both are declared after the session's
/// tools in that order, each call is checked against its own tool's schema
/// and shown its own result, and the start line names each file's digest in
/// the same order. Two tools by one name are refused at start, naming it.
#[test]
#[allow(clippy::too_many_lines)]
fn a_scenarios_two_answer_tools_are_declared_in_order() {
    let dir = scratch("answer-tools");
    let tool = |name: &str, key: &str, kind: &str, result: &str| {
        serde_json::json!({
            "name": name,
            "description": format!("Give your {key}."),
            "parameters": {
                "type": "object",
                "properties": {key: {"type": kind}},
                "required": [key],
            },
            "result": result,
        })
    };
    for (file, tool) in [
        (
            "answer.json",
            tool("answer", "command", "string", "Answer recorded."),
        ),
        (
            "notes.json",
            tool("notes", "notes", "array", "Notes updated."),
        ),
        ("again.json", tool("answer", "rule", "string", "Again.")),
    ] {
        std::fs::write(
            dir.join(file),
            serde_json::to_string_pretty(&tool).expect("text"),
        )
        .expect("a tool");
    }
    let call = |id: &str, name: &str, arguments: &str| serde_json::json!({"reply": {"text": "", "calls": [{"id": id, "name": name, "arguments": arguments}]}});
    let scenario = |name: &str, tools: serde_json::Value| {
        let mut text = format!(
            "{}\n",
            serde_json::json!({"scenario": name, "regimen": root().join("diet/scenarios/canned.toml"), "head": root().join("diet/drive/heads/floor.md"), "answer_tool": tools})
        );
        for line in [
            serde_json::json!({"step": "ask", "text": "give the command, then the notes"}),
            serde_json::json!({"step": "end"}),
            call("call-1", "notes", r#"{"command":"sg -p x"}"#),
            call("call-2", "answer", r#"{"command":"sg -p x"}"#),
            call("call-3", "notes", r#"{"notes":["x is a call"]}"#),
            serde_json::json!({"reply": {"text": "Done."}}),
        ] {
            text.push_str(&(line.to_string() + "\n"));
        }
        let file = dir.join(format!("{name}.jsonl"));
        std::fs::write(&file, text).expect("the scenario");
        let out = dir.join(format!("out-{name}"));
        let ran = Command::new(DRIVE)
            .current_dir(root())
            .arg("scenario")
            .arg(&file)
            .arg("--out")
            .arg(&out)
            .arg("--no-assemble")
            .output()
            .expect("diet-drive runs");
        (
            ran.status.code(),
            format!(
                "{}{}",
                String::from_utf8_lossy(&ran.stdout),
                String::from_utf8_lossy(&ran.stderr)
            ),
            out.join("session.log"),
        )
    };
    let (code, said, log) = scenario("two", serde_json::json!(["answer.json", "notes.json"]));
    assert_eq!(code, Some(0), "{said}");
    let digest =
        |file: &str| diet::digest::sha256_hex(&std::fs::read(dir.join(file)).expect("bytes"));
    assert_eq!(
        first_line(&log)["answer_tools_sha256"],
        serde_json::json!([digest("answer.json"), digest("notes.json")])
    );
    assert_eq!(
        first_line(&log)["tools"],
        serde_json::json!(["answer", "notes"]),
        "declared in the order given"
    );
    let calls = logged(&log, "tool_call");
    assert_eq!(calls.len(), 3, "{calls:?}");
    assert_eq!(calls[0]["reason"], "unparsable", "{}", calls[0]);
    assert!(
        calls[0]["shown"].as_str().unwrap_or("").contains("`notes`"),
        "checked against the notes tool's own schema: {}",
        calls[0]
    );
    assert_eq!(calls[1]["outcome"], "ran", "{}", calls[1]);
    assert_eq!(calls[1]["shown"], "Answer recorded.", "{}", calls[1]);
    assert_eq!(calls[2]["outcome"], "ran", "{}", calls[2]);
    assert_eq!(calls[2]["shown"], "Notes updated.", "{}", calls[2]);
    let (code, said, _) = scenario("twice", serde_json::json!(["answer.json", "again.json"]));
    assert_ne!(code, Some(0), "{said}");
    assert!(said.contains("`answer`"), "the refusal names it: {said}");
    let _ = std::fs::remove_dir_all(&dir);
}
