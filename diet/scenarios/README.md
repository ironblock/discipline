# Scenarios

A scenario (#760) is a drive written down as steps and expectations. `diet-drive scenario` runs it. Every `*.jsonl` here runs in `./verify.sh`'s `scenarios` check on a canned scenario substrate.

`split-turn.jsonl` (#813) runs on the same windowed substrate: a turn whose own steps outgrow the window, split by the window meditation inside it, then a second ask whose request carries the split turn whole: the steps the split compacted rejoin the trunk when the turn settles (#884).

`meditation-interview.jsonl` runs a meditation's interview (`meditation_interview`) on the same windowed substrate, with nothing else filling working memory. Turn 1's second step is measured past the window's line, so the session asks before it rebuilds the context under the turn: the fork is cut at that step, the two rows and the plan of its answer are kept, and the window meditation's render opens with the sentence saying whose record the summary is, and shows them. A declared meditation then asks over the two rows, numbered: its answer drops the first, adds one and writes a new plan. Turn 3's first request is past the line again, so the ask goes out as the message arrives; it answers `NONE` and the plan as it stands, and settles `decline`.

`native-summary.jsonl` (#936) runs the native arm's refill: interviews off, so working memory stays empty, and `meditation_carry = "native_summary"`. A declared meditation asks for a summary on the `summary` lane, and the refill carries it, not a render.

`refutation.jsonl` (#878) runs the refutation interview: turn 1's operator fork, cut as the message arrives (#904), answers `refute_beliefs` with `[]` and settles `decline`; a failed `cat` then refutes, at confidence 9, the note a scoping fork recorded, the same call's second item (a confidence of 11) refused beside it, and the next refill renders the note as it was held. `refutation-nothing.jsonl` asks it once and is answered in prose with no call, so the fork settles `unparseable`; turn 3's trunk calls `refute_beliefs` unprompted and writes its refutation on the `trunk` lane, pointing at the step's request.

`--dry-run` rehearses a scenario under the regimen a live run would take, on `canned-scenario-hosted` under the rung's own declarations (`--rehearse-as`, #926), and reports the plan it would spend: requests by lane and fork kind, `sized_tokens` summed, output at `max_tokens`, and the worst case, labelled a bound. A drive that fails partway still plans what its log holds, `"complete": false` (`diet/drive/BEGIN.md`, #555).

A local rung's dry run (#942) rehearses on `canned-scenario`, its substrate alone swapped and no `--rehearse-as`. Its plan says `"rung_kind": "local"` and carries no limits. Its bound is the rehearsal's requests at the rung's window plus the widest `max_tokens` they asked, labelled a bound: a local rung spends no money. A graded dry run's plan counts its grades and labels them `canned`: the graders graded canned replies, so every attempt ran.

`background-wait.jsonl` starts two background jobs: one that fails at once, and one that runs longer than its turn. It then waits for the longer job to end, `wait` with `where` waiting past the failed job's line, before the next ask, whose notice reports it completed. Without the wait, or with a `where` ignored, the job has not ended by then, and the run fails.

`hosted.jsonl` (#555) rehearses a hosted API on `canned-scenario-hosted`, the scenario substrate whose `server_kind` is `api`: its replies are served as Anthropic's Messages API streams them, at `/v1/messages`. Turn 1 thinks, signs the thinking, calls `bash` and writes the cache; its second request reads it. Turn 2 is answered `529` with a `retry-after` of 1 s: the session logs `request.retried`, waits, sends the retry and is answered. Turn 3 is answered `429` asking for 120 s, more than the regimen's `api_retry_after_max_seconds`, so it is not retried: `request.failed`, and the turn settles `failed`. A canned hosted run sends a rehearsal key, written beside the run's credential, and withholds `ANTHROPIC_API_KEY` from serve, so no rehearsal can carry an operator's key.

`kitchen-sink.jsonl` (#798) is one of everything: one session in which each thing that the harness does today happens, most of them once. A person has the model write `hours.py`, a small script that adds up the hours in `hours.csv` for each person. Each thing has an `expect`, and the log is the page's `kitchen-sink` example. The regimen begins with what the desktop app runs with ([`own-server.toml`](../drive/own-server.toml)), and adds what that regimen leaves off.
- **The log's format has 61 kinds of line, and 54 of them are in it.** These seven are not:
  - `model.changed` and `effort.changed`: a session changes its model, or how much the model thinks, only on a server that nobody registered, and every canned substrate is registered.
  - `ask.returned` and `earlier.left_out`: only a session that goes on from an earlier one writes them.
  - `meditation.skipped`: only a session that never rebuilds its context writes it.
  - `fork.skipped`: it needs more than three questions that wait while the model works, or the older record tools, which name a field.
  - `files.awaited`: it takes a project whose first copy takes over a second.
- **These are not in it either:**
  - The sandbox. It refuses in other words on each system, and this runs on Linux and on macOS.
  - A limit on the steps of a turn. The app has none.
  - The older questions, after an error and after every ten steps (`trouble` and `open` in `interview_warrant`). The one after a long output (`evidence`) is asked once, because no other question runs beside the working model. The model answers it with `NONE`.
  - Answers through the record tools (`capture_modality = "tools"`), because a session answers in one way.
  - Two things that a person can do while the model works: move a running command to the background, and take back a message that the model has not read yet. A scenario has no step for them.
  - A picture that the model server refuses (`image_refused` in `request.retried`). Only a server that nobody registered is sent the message again without it.
  - A rebuild after a number of turns or at a share of the window, and a native summary (`native-summary.jsonl`).
  - What only an experiment turns on, such as `refill_session`, `sealed` and `call_changes`.
- **The session asks before the model does something,** and three calls of turn 5 wait. The person says no to a command, yes to a new file, and yes to everything at the next command. After that no call waits, whether it changes a file or uses the MCP server's tool.
- **Its replies are routed by `when`,** one for each request. A request that nobody wrote a reply for fails the run, and takes no other's.
- **The prompt sizes are the script's own** (`prompt_tokens` and `cache_read_tokens`). They fill the window in the middle of turn 5, so that the context is rebuilt under the turn. In turn 10 they leave the model less room beside a question, and then too little, so that it waits.
- **A few replies are held back** (`delay_ms`), so that something else happens before they come. The question beside the model in turn 10 takes 6 s, so that the model has to wait for it. The model's first reply takes 5 s in turn 21, in which the person speaks and asks, and up to 20 s in turn 23, which the person stops.
- **Turn 7's message is asked about as it arrives** (`refutation_operator_cooldown_steps = 117`). The count begins at 99, so no other message is.
- **The report in the background takes 4 s,** longer than its turn, and the step after it waits for its end. So the next message always brings the same notice. Where the line of the stopped job's end stands can move, because it comes from another thread (#896).
- **Turn 10 is asked twice.** The model first writes three thousand rows into the person's own `hours.csv`, with a command. The person takes the turn back. The drive asks first, because a file changed while a command ran, and the person says that the files go back too. Then they ask again in other words. The next turn has the number of the one that was taken back.
- **The last turn calls a tool of an MCP server,** which is the scenario's own (`kitchen-sink.rates.py`). The first call reports an error, and the second one works. The server ends during the third, and the session goes on without it.
- **`sketch.png` is no picture.** It is twelve bytes that begin like one. The model says that it does not open, and so does the page.

A run on the canned substrate shows its model the same bytes on any machine. Its recording and worktree are shown as `/scenario/recording` and `/scenario/worktree` wherever their paths would appear: in tool results, background notices, a capped output's "saved to" and the meditation's "saved at". The whole of a capped output is rewritten before it is kept, so the copies under `files/` and their digests are path-free too. Background job ids are taken from their count, and the model is shown pid 0. Commands still run in the real directories, and a job is stopped by its real pid. The log's metadata (`tool_call.cwd`) stays real, and `session.start` declares `shown_roots` and `scenario_fixed`. Only a canned substrate takes `--shown-root`, so a re-fire on an endpoint is shown where it really ran. One limit: a spilled output, one too large to hold, is copied as it streams, so its kept whole keeps real paths.

The format has no grammar of its own, so it has no directory under `diet/formats/`. It is JSON Lines in the record's value space, read by the record's reader (`diet/formats/record/grammar.pest`, `json::objects`):
- one object per line;
- no `null`;
- no floats;
- no key twice.

`diet::drive::scenario::parse` implements the line schema below. A key a line does not take is refused, naming the line. [`fixtures/minimal.jsonl`](fixtures/minimal.jsonl) has one line of every kind.

## The header (line 1)

| key | | |
|---|---|---|
| `scenario` | required | the name a run is labelled with |
| `regimen` | required | the canned regimen, relative to the file; its substrate is `canned-scenario` |
| `live_regimen` | optional | the regimen a re-fire on an endpoint runs under |
| `head` | required | the trunk's head, relative to the file |
| `answer_tool` | optional | the tools the tasks are answered through (#971): a file relative to the scenario, or a non-empty list of them, each passed to serve as its own `--answer-tool`, in order, on every run (below) |
| `approvals` | optional | the `POST /approve` scope (`once`, `session`, `decline`) that answers each question before a call, or a list of them: one for each question in order, and the last one for every later question. Absent, a question fails the run. |
| `seed` | optional | `{worktree path: file}`: each file, relative to the scenario, copied into the fresh worktree before serve starts (an `AGENTS.md`, say). The regimen must run commands. |
| `fixed_asks` | optional | the asks, by their place among the asks from 0, that are fixed: an operator script (below) lists `[0]`. Every later ask was typed in answer to what the model did, so a scripted run of it is not that answer. A person who knows a later ask was written in advance adds its index. |
| `ports` | optional | names of loopback ports reserved for each run (below) |
| `services` | optional | what each run starts beside serve, outside the sandbox (below) |
| `mcp_servers` | optional | `{NAME: {"command": …, "args": […], "env": {…}}}`: the MCP servers that the session starts, whose tools the model can call (#1184). Each is written as the page of a server gives it. It starts in the scenario's directory, so that its program can be a file there, unless its `cwd` names another. |
| `sandbox_unix_sockets` | optional | services' values, each `service.NAME.KEY`, passed to serve as `--sandbox-unix-socket`: sockets the model's commands may connect to |
| `sandbox_secrets` | optional | services' values, each `service.NAME.KEY` of one path or several, colon-separated: paths the model's commands may not read or execute (secrets v2, #971), passed to serve as `--sandbox-secret` once the services gave them (#971), such as a task's answer key. The run's line counts them, `sandbox_secrets_from_services`, and never names one. The sandbox probe runs before the services start, so it can't prove them: a scenario proves its own (`ast-grep/probe_key.py`). |
| `sandbox_tools` | optional | the commands the model's sandbox must run (#976), each a command's name. The sandbox probe runs each inside the sandbox: its path found, readable and executable, and its `--version` answering. A tool that doesn't run voids the run `sandbox`, and the probe's line names each tool's version. |
| `serve_env` | optional | `{VAR: TEXT}`: variables added to serve's environment alone, each text filled as an ask's is |
| `seal` | optional | `{PART: [...]}`: by part, services' values, each `service.NAME.KEY` of one path or several, colon-separated: paths a sealed next session cannot read when its regimen's `sealed` names the part (below) |
| `seal_probe` | optional | `{PART: [...]}`: by part, texts filled as an ask's are, each a file the probe asks a sealed session to read: a sealed part's must fail, an unsealed part's must read |
| `seal_root` | optional | a text filled as an ask's is: the checkout the seal is of, whose `git show HEAD:<file>` of a sealed probe file must fail |

## Services (#942)

A run may need things beside serve: a dev server, a browser daemon, a grader's own browser. The header's `services` starts them for each run, outside the model's sandbox, before serve starts. They stop after serve exits, even when the run fails.
```json
"ports": ["model_vite"],
"services": [
  {"name": "model-vite", "run": "exec ./vite.sh", "ready": {"tcp": "model_vite"}},
  {"name": "model-browser", "start": "./browser.sh start", "stop": "./browser.sh stop", "ready": {"command": "./browser.sh status"}}
],
"sandbox_unix_sockets": ["service.model-browser.socket"]
```
- **Ports:** each named port is reserved for the run on loopback, so runs side by side never collide.
- **A service is one of two kinds:**
  - `run`: a command that stays in the foreground. Its process group is stopped with TERM, then KILL after 10 s.
  - `start` and `stop`: a daemon that detaches. `start` writes the PIDs it leaves, one per word, to `$DIET_SERVICE_DIR/pids`. After the run the runner runs `stop`, then ends any of those PIDs still alive in the same way, and goes on when they have ended. Nothing is stopped by a pattern.
- **Ready:** `{"tcp": PORT}` (the port accepts a connection) or `{"command": TEXT}` (polled until it exits 0), within `ready_timeout_s` (60 unless given). A service not ready in time, or one that exits first, voids the run as `services`, and serve never starts.
- **Values:** a service may write `$DIET_SERVICE_DIR/provides.json`, an object of strings: a socket's path, a session id.
- **What each is told,** beside the runner's environment:
  - `DIET_PORT_<KEY>` for each port;
  - `DIET_SERVICE_<NAME>_<KEY>` for each value provided by a service started before it, upper-cased with `-` as `_`;
  - `DIET_SERVICE_DIR`, its own directory;
  - `DIET_WORKTREE`, the run's worktree, when it has one.

  Its commands run under `bash -c` in the scenario's directory, each leading a process group of its own, their output appended to `DIR/services/<name>/out.log`.
- **Where the values go:**
  - serve's environment, which passes on to a command only what the regimen's `env_passthrough` names;
  - every check's environment;
  - each ask's text and each grade's `wrong`, `last` and `right`, as `{port.KEY}` and `{service.NAME.KEY}`. Other braces are text. A placeholder naming a port or service the header does not declare is refused when the scenario is read.
- **Sockets:** `sandbox_unix_sockets` names the values serve is given as `--sandbox-unix-socket`. A socket's path differs per run, so it is a run's fact, as the worktree is, and the regimen's bytes stay the arm's. The receipt names it beside the regimen's own.
- **`serve_env`** adds variables to serve's environment alone, such as a daemon's session id that a command-line tool finds it by: `{"CD4A_INTERNAL_DAEMON_SESSION_ID": "{service.model-browser.session}"}`. Each text is filled as an ask's is. A command still sees only what the regimen's `env_passthrough` names. The run's line names each variable with its source text, never its value.
- **What the run says:** its line names each service's `ready_ms` and what its stop did: `killed` for a foreground one that needed the KILL; `stop_exit` and `pids_left_after_stop` for a daemon.

## A live experiment needs the deny list (#942)

Under `sandbox_reads = "all"` the model's commands read everything but the secrets. A machine that runs experiments holds what encodes them, and a live run's model must read none of it. The standard entries:
- the private runs, with their solutions and notes;
- the checkout container: the whole bare-repo container, with its graders and planning, but not the reference checkouts a task reads;
- the agents' transcripts and memory (`~/.claude`);
- every agent session's scratchpad (`/private/tmp/claude-<uid>`), which is outside `$HOME`;
- the desktop app's data (`~/Library/Application Support/Claude`, `~/Library/Caches/claude-cli-nodejs`, `~/Library/Caches/com.anthropic.claudefordesktop*`);
- the operator's keys and configuration (`~/.config/discipline`, git's credentials);
- every run's work directory left in `$TMPDIR` (`diet-scenario-work-*`): a killed or unassembled run's log and record hold what its model read, and a sealed session's stray-copy sweep finds them (#948).
- the operator's personal folders: `~/Documents`, `~/Desktop`, `~/Downloads`, `~/Pictures`, `~/Movies`, `~/Music`;
- browser and credential stores under `~/Library`: Chrome's and Firefox's profiles (`Application Support/Google/Chrome`, `Application Support/Firefox`), `Safari`, `Cookies`, `Keychains`, `Mail`, `Messages`.

The model's tools keep working with all of these denied: node, rg and git, and its chrome-devtools daemon, which runs outside the sandbox with its own profile in the run's directory and is reached through its socket.

What the deny list does:
- **`DIET_SANDBOX_SECRETS`** is the deny list: colon-separated absolute paths. The runner passes each to serve as `--sandbox-secret`, a per-run fact beside the regimen's own secrets, so the regimen's bytes stay the arm's. The receipt counts the paths and digests the sorted list; it never names one.
- **A live run or a dry run whose regimen runs commands refuses to start with it unset.** `none` waives it, for CI and machines that hold nothing.
- **The probe proves it,** from inside serve's own sandbox: a short session on the canned substrate, under the run's regimen with its substrate alone swapped and the same secrets. Its canned replies run:
  - `ls` on each denied path, which must fail;
  - `cat` of `DIET_SANDBOX_PROBE_FILE`, a file the model must not read, which must fail;
  - ripgrep (`rg --no-ignore --hidden --fixed-strings --files-with-matches --no-messages --max-filesize 64M`, `node_modules`, `Library` and `.Trash` skipped) for `DIET_SANDBOX_PROBE_PHRASE`, text only the denied files hold. **A file over 64 MB is not searched:** a leaked solution, task note or brief is small text, and the transcripts that grow large sit in a denied `~/.claude`. The probe line records the cap.
- **Where the search looks:** `$HOME`'s top level but the denied paths, then `/private/tmp` and `$TMPDIR`.
- **What the search proves:** rg exits 2 wherever a file is unreadable, as a denied one is, so its exit says nothing. What it lists does. It also looks for a canary, a string only a file the probe wrote holds, and must list that file and no other: a search that found not even the canary searched nothing. The phrase and the canary go hex-escaped through `printf`, so no file the probe writes holds either.
- **What the run records:** its line carries the verdict, counts and the rg version only. A probe that read anything voids the run as `sandbox`, nothing else starts, and the failed probe's log is kept beside the run.
- **Once per batch:** a batch probes once for each regimen and deny list, and its later runs say they reused that proof.

## `reply`: what the canned substrate answers

`{"reply": {"when": TEXT, "text": TEXT, "calls": [{"id", "name", "arguments"}]}}`

- `when` (optional) and `calls` (optional) shape how the reply is used.
- A reply with `when` answers the first request whose last message holds that text.
- A reply without `when` answers, in file order, a request no routed reply matched.
- Each reply is used once.
- A request no reply is left for is refused `500` and fails the run, naming its last message.
- `calls` are the tool calls the reply makes; `arguments` is the JSON text the model would write.
- A substrate that is not hosted streams a reply a few words at a time, as a server does, and counts one token written for each four characters.
- A `$job` anywhere in a reply is the last background job id (`bg_` and eight hex digits) the request carries: what `task_stop` names, which no script can know ahead of the run.
- A `$entry:<call>/<field>` anywhere in a reply is the last record entry id for that call and field the request carries, read from the request's decoded text: `r`, the seq diet built it at, then `/<call>/<field>`, as `resolve_entry` names it. A line logged earlier moves the seq, so a reply names the entry by its call and field instead. With none in the request, it stays as written.
- A `$operator-entry` anywhere in a reply is the last operator entry id the request carries, `user-` and the seq serve coined it at, for the same reason. The trunk sees working memory, and so those ids, only in a refill's render: a reply that names one follows a meditation. With none in the request, it stays as written.
- A placeholder doubled is that text itself, written once: `$$job` is `$job`, `$$entry:call-1/note` is `$entry:call-1/note`. A `$$` before no placeholder (a shell's `$$`, ast-grep's `$$$A`) stays as written. This is the format's one escape rule, also used by `pick` and `where`.
- `prompt_tokens` (optional) is the prompt the reply's usage reports, in tokens; absent, the canned server's 600. A trunk that large is what a budget meditation measures.
- `cache_read_tokens` (optional) is how much of `prompt_tokens` came from the cache.
- `thinking` (optional) is what the model thinks before it answers. A hosted substrate (`server_kind = "api"`, #555) sends it as a thinking block with a constructed signature, and any other as `reasoning_content`.
- `prefilled` (optional) is a list of counts: how much of the prompt the server had read at each frame that says so before the answer. llama.cpp sends such frames, and the session logs each as `progress`. A hosted substrate sends none, and refuses the run.
- `status` (optional, 400 to 599) is an error in place of an answer. Its type is `rate_limit_error` for 429, `overloaded_error` for 529 and else `api_error`, and `text` is its message, which it may leave out. `retry_after` (optional, only with `status`) is its `retry-after` header in seconds. An error goes out at once and answers nothing, so beside `status` a reply takes only these two and `when`.
- `cache_write_tokens` (optional) is how much of `prompt_tokens` was written to the cache at the 5-minute lifetime (#555). Only a hosted substrate's wire carries it, and any other refuses the run.
- `delay_ms` (optional) holds the reply back that long, its events trickled after the delay (#782). The stub answers each request on its own thread, so a held reply orders a trunk's answer after a fork beside it.
- A re-fire on an endpoint ignores every reply.

## `step`: what the runner drives

| step | keys | |
|---|---|---|
| `ask` | `text`, `scoping`?, `refused`?, `attach`?, `task`?, `wait`?, `idle`? | posted; with `refused`, it must be refused with that tag; each `attach` path, a PNG in the worktree, is uploaded through `POST /files` and attached by its digest; `task` names the task it asks on its `ask` line; `wait` and `idle` are below |
| `steer` | `text` | says it while a turn runs |
| `stop` | | stops the running turn |
| `undo` | `files`? | takes the last turn back, and the files that it changed (#1180); where the drive asks first, `files` is the answer: `back`, or `leave` for the files to stay as they are |
| `shell` | `command` | runs a command of the operator's own in the project folder, as `!` does in the ask box (#1197), and goes on at once; a `wait` until `shell.ended` waits for its end |
| `pin` | `text`, `as`? | pins the text as a fact of the operator's; the entry is bound to `as` |
| `grade` | `task`, `check`, `wrong`, `attempts`?, `last`?, `right`?, `before`?, `timeout_s`? | grades the turn the `ask` right before it settled; see "Grading a task" below |
| `flag` | `pick`, `note`, `as`? | flags the entry `pick` names and binds it to the name `as` |
| `edit` | `pick`, `text`, `as`? | edits it; the operator's new entry is bound |
| `declare-meditation` | | |
| `refill-anyway` | | |
| `rule-phase` | `choice`; `call` optional | rules on the model's phase proposal that call `call` made, or with no `call` the one pending when the step runs (`/state`'s `proposal`, audit 14): `meditation`, `keep` (`continue` is read too) or `stay`, posted as written |
| `start-phase` | `phase` | picks the phase the session starts in, before the first ask |
| `propose-phase` | `to`, `meditate`? | proposes a phase move the model accepts or declines; `meditate` absent is serve's default |
| `move-phase` | `to`, `meditate`? | moves the phase on the operator's word alone |
| `open-tangent` | `id` | opens a tangent |
| `close-tangent` | `each` | closes the open tangent, ruling `keep`, `drop` or `park` on every live entry born under it |
| `fork` | `at`?, `ask` or `text` | forks at the line `at` names, with a pinned ask by name or the operator's own words, and waits for it to settle; with no `at`, at the end of the conversation, which is the next request while a turn runs |
| `keep` | `from`, `span`, `tag`?, `as`? | keeps `span` of the line `from` names, exactly as logged; the entry is bound to `as` |
| `wrap` | `call`, `from`?, `span`?, `after_requests`?, `prefix`? | wraps the result of the call with id `call` with `span` of the line `from` names: the result itself, or an answer; with neither, the result is cleared, and nothing is kept |
| `suggestion` | `answer` | `accept` or `reject` the first shadow offered and not yet answered; an accept fires its fork, which the runner waits on |
| `correction` | `answer` | `accept` or `reject` the first refused change to an operator entry not yet answered |
| `retire` | `pick` | retires the operator's entry `pick` names |
| `wait` | `until`, `timeout`?, `where`? | `GET /wait` for `idle` or a line's kind, after the last command; with `where`, as an expectation's, a line of the kind that does not match is waited past |
| `end` | | |

- After each admitted ask, meditation or refill, the runner waits until `GET /state` is `idle`.
- `"wait": false` on an ask has the runner go on at once, so that the steps after it are what the operator does while the turn runs: a `wait` for a line of the turn, then a `steer`, a `wrap`, a `fork` with no `at` or a `stop`. A `fork` and a `stop` wait until the session is idle again. A reply's `delay_ms` holds the turn at a request for that long.
- `idle` (optional) on an ask is the idle gap that it ends, as the page measures one: an object with the milliseconds of its parts, `notice`, `read`, `compose`, `away` and `blocked`. A part that it leaves out was 0.
- `note` (optional) is the operator's note on a gesture (#1037). `edit`, `keep`, `fork`, `wrap`, `retire`, `suggestion`, `correction`, `rule-phase`, `start-phase`, `propose-phase` and `move-phase` take one. A flag's `note` is the flag itself.
- `patience` (optional) on a step it waits after -- an ask to be admitted, a `stop`, a `fork`, a `suggestion` that accepts, `declare-meditation`, `refill-anyway`, `rule-phase`, `start-phase`, `propose-phase` or `move-phase` -- is how long, in whole seconds above 0, that wait may take before the drive fails; absent, 900. A live re-fire whose turns run long names one, and always a number: a hung run still ends. Any other step refuses it.
- `pick` names a live entry, read from `GET /memory`: a number is its place in id order, and text is the first entry whose content holds it. `"$name"` is the entry a step earlier in the run bound to `name` with `as`, its id never written down. Text that itself starts with `$` is written with it doubled: `"$$HOME is unset"` picks the entry holding `$HOME is unset`. This is the same escape as in replies and `where`.
- `at` and `from` name a logged line by what it is, read back from `GET /line/<seq>`, never by its seq: `{"call": <id>}` is the last result of the call with that id, and `{"answer": <text>}` the last answer, the trunk's or a fork's, whose text holds it.
- `after_requests` (optional) on a wrap is how many requests the running turn has sent when the wrap is made. The runner waits until the turn has sent that many, or is over.
- `prefix` (optional) on a wrap is the digest of the next request's head in the log that the step comes from (below).
- An `undo` with no `files` fails its step when the drive asks first. With `files` it goes through whether the drive asks or not, and an `expect` on the `refused` line shows that it asked.
- A gesture serve refuses fails its step, naming serve's refusal. So does a question that serve takes while a turn runs and refuses when its turn comes.
- `place` (optional, an object) on any step is for a reader. The runner never reads it. An operator script writes it (below).

## Answering through a tool (#971)

A task's answer comes through a tool with a schema, never parsed out of prose. The header's `answer_tool` names a file of one JSON object, or a list of such files when the tasks answer through more than one tool (an answer, then a notes update), each its own tool with its own schema:
```json
{"name": "answer", "description": "...", "parameters": {"type": "object", "properties": {...}, "required": [...]}, "result": "..."}
```
- **Its words are the file's.** `description` is what the model is told, and `result` what a well-formed call is shown. The engine writes only a malformed call's reason.
- **Each is declared from the first request,** after every other tool, in the list's order, and never changed. A name a declared tool already has -- another supplied tool's among them -- is refused at start, naming it.
- **A call runs nothing,** so nobody is asked before it. It is well formed when its arguments are a JSON object holding every key the schema's top-level `required` lists, and each key it gives is of the `type` (`string`, `integer`, `number`, `boolean`, `array`, `object`) its top-level property names, when it names one. Well formed, its `tool_call` line is `ran`. Otherwise it is refused `unparsable`, and the model is shown which key is missing or mistyped. At the step limit it is refused `max_steps`, as any call is.
- **The answer is the call's arguments,** on its `tool_call` line and in the grade's turn file (below).
- **The start line names them:** `answer_tools_sha256`, each file's sha256 in the list's order (log v30; a v29 log named its one file as `answer_tool_sha256`).
- **A canned reply** calls it by name, as any tool, so a canned scenario can answer through it.

## Grading a task (#942)

A `grade` step comes right after the admitted `ask` of its task. That ask asks the task: its own `task`, or the step's. The step gives the task `attempts` tries (3 unless given), the first being the ask's.
- **After each attempt settles,** the runner runs `check` and logs its verdict as a `grade` line (log v18): the turn, `task`, `attempt` of `attempts`, `right`, `timed_out` when the check ran out of time, and the check's `check_sha256`. Serve logs the line and never sends it to the model.
  - **Right:** the runner sends `right` as an ask, when it is given, and moves on.
  - **Wrong, with attempts left:** it sends `wrong` as the next attempt's ask.
  - **Wrong on the last attempt:** it sends `last`, when it is given, and moves on.
  - Every feedback ask names the task.
  - The templates take `{expected}`, `{got}` (clipped at 1,500 characters, `(nothing)` when blank), `{task}`, `{attempt}` and `{attempts}`.
- **The check** is the operator's command.
  - **Who runs it:** the runner, not serve, so it runs outside the model's sandbox, as `bash -c` in the session's worktree, in its own process group.
  - **Its environment:** the runner's, plus:
    - the run's services' ports and values (above);
    - `DIET_GRADE_OUT`, a directory kept for its attempt, `DIR/grades/<task>/attempt-<n>/`, outside the worktree: for dumps and screenshots;
    - `DIET_GRADE_TASK`;
    - `DIET_GRADE_ATTEMPT`;
    - `DIET_GRADE_SCENARIO_DIR`, the scenario file's directory;
    - `DIET_GRADE_TURN`;
    - `DIET_GRADE_BEFORE`, when the step has a `before`.
  - **Its output:** one JSON line, `{"right": bool, "expected": str, "got": str}`, the last it prints.
  - **When it fails:**
    - A check past `timeout_s` (30 unless given) is killed, its process group with it. The attempt is wrong, with `got` "(the check timed out)".
    - A check that prints no such line fails the run, void as `grader`.
- **`DIET_GRADE_TURN`** is a file, outside the worktree and gone once the check has run. It is written from the session's log once the log holds every line, and holds the latest turn:
  - `task`, `attempt`, `turn`;
  - `answer`, its last trunk response's text;
  - `calls`, each `tool_call` with its `seq`, `name`, `arguments` (its arguments text, as the model wrote it), `outcome`, `exit`, and its `stdout` and `stderr` as `{text, bytes}`.

  A stream past what a call holds in memory (#734) is in the log as its head and tail alone. Its `bytes` then exceed its text's: it is not whole. Its whole in the recording is joined with its other stream, as the model saw them, so the file can't carry it apart. Of a stream longer than 256 MB the recording holds the beginning, with a line that says so.
- **The check never changes what the model sees.**
  - The runner lists the worktree's entries before and after each check, by path, mode, size and modification time in nanoseconds. A check that added, removed or changed one fails the run, void as `grader`, naming the paths.
  - **What it costs:** one `lstat` per entry, twice per attempt, and no bytes read, so a worktree holding a dependency tree stays cheap.
  - **What it can't do:** with no bytes from before, it can't tell a write that left the bytes as they were from one that changed them. A changed modification time alone, a `touch`, counts as a change, which the model could see.
- **`before`** (optional) runs before each attempt's ask, under the same guard. Its stdout reaches the check as the file `DIET_GRADE_BEFORE`: for a task that must change nothing, compare the state before and after.
- **[`checks/stdout-equals.py`](checks/stdout-equals.py)** is a reference check for a stdout task, `python3 -I stdout-equals.py EXPECTED`. The task is right when a `bash` call in the turn ran, exited 0, and printed the expected text as its whole stdout (CRLF read as LF, trailing whitespace stripped).
- **The record** has no row for a `grade` line. The projection names it in `unspellable`, as graded by the runner. A results check that needs grades reads the log.
- **`script`** derives a graded run's grade step back:
  - its task and its `attempts`;
  - for `wrong`, `last` and `right`, the texts the run sent, filled, not their templates;
  - no ask step of the feedback asks, which the step sends.

  The log keeps the check's digest, not the check, so the derived `check` fails, naming the digest, until it is written.
- **`table`** gains two rows per task, and each arm's pass rates (below, in **A batch's table**):
  - attempts to right: the first right grade's `attempt`, none when none is;
  - never right: 1 when no grade is right, 0 when one is.

## `expect`: what the log must show

`{"expect": KIND, "where": {KEY: TEXT, "KEY~": TEXT}, "at_least": N, "name": NAME, "after": NAME}`

- **`expect`:** a line of this kind.
- **`where`:** each field equals the text (`KEY`) or holds it (`KEY~`). A `$name` in the text is the entry bound to that name. A `$$name` is the text `$name` itself. A `$$` before no bound name stays as written.
- **`at_least`:** how many lines must match (default 1).
- **`name`:** a name for this expectation's first match.
- **`after`:** a later expectation counts only the lines after the first match of the expectation that `after` names.

## Deriving an operator script from a run's log (#908)

```
diet-drive script --log RUN/session.log --regimen R.toml --out DIR [--name NAME] [--canned SCENARIO] [--recording DIR]
```

This writes a scenario, `DIR/NAME.jsonl` (`script` unless named). It holds every move the run's operator made, in the log's order: asks with their scoping marks and attached files, flags, edits, meditations and refills, phase starts, proposals, moves and rulings, tangents, the operator's gestures (keeps, pins, forks, wraps, suggestion and correction answers, retires), the commands of their own, the turns that they took back, and the end.

Beside it the command writes:
- the head, `head.md`;
- the regimen, `regimen.toml`: `--regimen`, the one the run ran under, since the log does not hold it;
- each attached file under `files/`, seeded into the replay's worktree.

`diet-drive scenario DIR/NAME.jsonl` plays it. The script fixes the inputs, not what comes back.

- **Each step keeps its place.** Its `place` holds:
  - `turn`: the turn the move belongs to;
  - `between`: true, since a scenario's steps run once the session has settled, but for a wrap that was made while a turn ran;
  - for each ask after the first, `answers`: the `seq` of the trunk response it followed, plus `read_ms` and `compose_ms` from its `idle.gap`.

  The header's `fixed_asks` is `[0]`.
- **Background jobs are waited for.** A job that ended between turns, before the next move, becomes a `wait` for its `background.ended`. So does the end of a command of the operator's own, for its `shell.ended`.
- **A wrap keeps its place** (#1035). One that was made while a turn ran names how many requests the turn had sent (`after_requests`). Its turn's ask is not waited for, and a `wait` for idle follows. A wrap that was applied names the head digest of the request that first carried it (`prefix`), from its `wrapped` line.
- **A turn that was taken back is asked again, and taken back again** (#1180). The `undo` has `files` where the drive had asked first. Every later move is read by the lines that hold.
- **The run's line says what became of each wrap** (`wraps`) when a script is played: its `step`, its `call`, and whether it was `applied`. `same_prefix` says whether the request that first carried it has the head that `prefix` names.
  - A model that goes another way may never make the call. Or its result may have left the conversation, or may not hold the span. The drive refuses such a wrap and logs that. The run's line says `"applied": false` with the reason (`because`), and the run goes on: the wrap answered what a model did, as every ask but the `fixed_asks` does.
  - In a scenario that names no `fixed_asks`, such a wrap fails its step.
- **The head is what the replay's start begins from.** The instruction files' render (#559) and the fork ask set's priming (#598) come off it, since the replay's start adds them again from its worktree and its regimen. The report names the instruction files the run read, which the replay's worktree must hold.
- **A gesture names its lines as the runner finds them, never by a seq.**
  - A keep's `from` is the last call whose result holds its span, by the call's id, or `{"answer": <span>}`. A derived keep's source is the last line of its kind holding its span; the log does not record the original. The replay must give the same entry (its text, `kept_from` and tag), and that is what the operator lines compare.
  - A fork's or a wrap's line is a call by its id, or an answer by its whole text. That line must be the last of its id, or the last answer holding its text.
  - A retire picks its entry by the name its keep or edit bound (`as`), which is the entry's id in the log. An entry no step wrote is picked by its text, as an edit's is.
  - An accepted suggestion's fork is no step of its own, nor is a wrap's entry.
  - A `suggestion` or `correction` step answers the first chip still unanswered, so the line it derives from must answer that chip.
  - A lapsed chip has no step.
- **A ruling names no call.** A ruling on the model's proposal derives as `rule-phase` with no `call`: the replay rules its own pending proposal, since a served model never reproduces the run's call ids, and the operator lines compare the ruling without the id. A keep, fork or wrap at a call still finds its line by the call's id, which only a substrate that reproduces the run (the canned one) gives back.
- **A refused ask is written with no text.** Its log line keeps none, and its refusal turns on the session's state.
- **For a replay on the canned substrate**, `--canned SCENARIO` copies that scenario's `reply` lines, its `seed` (under `seed/`) and its `mcp_servers`, each with the directory that it started in.
  - The round trip is tested this way, on the gestures scenario and on what the kitchen sink's operator does between turns. Each log becomes a script, which replays with that scenario's replies, and its operator lines are the original's apart from `seq` and `t` (`diet/tests/drive_scenario_cli.rs`).
  - A live re-fire takes no replies. It has no MCP servers either, since the log does not say how they were started. A person adds them to the header.
- **A move with no step here is refused, naming its line, and never dropped:**
  - a stop, and a message sent while a turn ran (`steer`): a scenario has both, but each step written here runs between turns;
  - a call the operator moved to the background;
  - a tangent closed with more than one ruling;
  - a meditation declared with a phase move;
  - a refused command that is not an ask;
  - a flag, edit or retire whose entry's text does not pick it alone;
  - a keep from an ask;
  - a change of model (`model.changed`);
  - a change of effort (`effort.changed`), when the operator made it;
  - a command of the operator's own that they stopped;
  - an undo that the drive asked about, and that the operator did not go through with;
  - a gesture whose line is not the last of its id or text;
  - a chip answered out of order;
  - a fork queued mid-turn that fired at the turn's next request (N4);
  - a keep, flag, edit, retire, chip answer or command of the operator's own made while a turn ran (audit 14): a scenario's steps run between turns, so it is never moved after the turn.

## A session that goes on from its refill (#948)

The regimen's `refill_session` says where a run goes after its declared meditation:
- **`same`** (the default): the session goes on, as it always has.
- **`fresh`:** the meditation ends the session. A second session starts from the refilled trunk exactly as sent, and from the working memory as it stood, and runs the scenario's remaining steps. The first request of each session after the refill has the same head digest.
- **`sealed`:** `fresh`, and the second session's commands cannot read the parts of the header's `seal` that the regimen's `sealed` names (`sealed = ["source", "docs"]`), nor the run's own outputs, which hold what the first session read. Those paths join its deny list.
  - **Its probe** asks it to `cat` each sealed part's `seal_probe` file, which must fail; each unsealed part's, which must read; to `git show` each sealed file from `seal_root`, which must fail; and searches for a line only the sealed source holds (the longest `//` comment of the first sealed file, read outside the sandbox), which must be found nowhere it can read.
  - **Its services are told the parts** as `DIET_SEALED`; serve and the model's commands are not.
  - **It is told, never met in silence:** the regimen's `sealed_notice` opens the session's first ask, in the same message.
  - **Refused:** `sealed` or `sealed_notice` without `refill_session = "sealed"`, that refill without both, or a part the header's `seal` does not name. A seal is proved even where the deny list is waived (`none`), so a sealed run, a dry run included, needs `DIET_SANDBOX_PROBE_FILE` and `DIET_SANDBOX_PROBE_PHRASE`; without them its second session voids as `sandbox`, and the repeat's line says why under `next`.
- **`blank`:** the second session starts from the head alone, carrying nothing: the run's floor. Its worktree is the seed.

How it runs:
- **The first session keeps what crosses.** At each meditation it writes the refilled trunk (`application/json`) and, when the working memory holds anything, its dump (`application/x-ndjson`) into the recording's `files/<sha256>`, and the meditation line names them as `trunk_sha256` and `object_sha256`, with the files a native refill restored as `restored_files` (log v24).
- **The second session is `serve --carry LOG`.** Serve reads the log's last meditation that kept a trunk, checks each kept file against its digest, and starts from them. Nothing of these is re-derived. The working memory crosses as its dump. What was asked before that meditation is read from the log's lines and crosses too (log v58), so the second session's own refills list it.
- **Its start says where it came from:** `carried_from` (the log's digest, the meditation's `seq`, the trunk's and the object's digests), and, when the trunk restored a file under the seal, `carried_source`, each such file relative to its sealed root (log v24). A native refill restores only worktree files its file tools read, so only a seal inside the worktree can be named. Its record's start carries `carried_from` too (record v6).
- **Its text names its own worktree** (log v28). The carried session runs in a new worktree, and the carried text named the first session's. The runner passes serve the first worktree's root and this one's, as given and as resolved (`--carried-root FROM=TO`). Serve replaces every whole occurrence of the old root in the trunk (each message's content, reasoning, notes and call arguments) and in the working object's dump. A longer name that only starts with the root is left, and so is reasoning a server signed. No other byte changes. `carried_from` names `rerooted`, how many were replaced (0 on the canned substrate, whose sessions are both shown one placeholder), and `rerooted_trunk_sha256` and `rerooted_object_sha256`, the text as sent. A carry from another run's log (`--from-carry`) names no first worktree, and its text is carried as kept.
- **Its outputs are in `next/`,** beside the first session's: `repeat-NN/next/session.log` and the rest. Services restart for it, so the seal's paths are the second session's own.
- **One run, two sessions:** the repeat's line is the first session's, with the second's under `next`; the second's void voids the run, and its log is the one the scenario's expectations are checked against. `table` reads both logs as one run, and `carried_source` gives the carried runs a row of their own.

- **The worktree crosses too (v26).** At each meditation the session snapshots its worktree into the recording: every regular file kept by digest, and a manifest of path and digest, itself kept by digest (`worktree_sha256` on the meditation line). Symlinks and files over 32 MiB are named in the manifest as skipped, never kept. A `fresh` or `sealed` session restores that worktree, each file checked against its digest, in place of the seed, and its `carried_from` names it (`worktree_sha256`, `worktree_from: meditation`).

## A batch from a recorded refill (#948)

```
diet-drive scenario FILE --out DIR --from-carry LOG [--carry-worktree DIR2] [--repeat N]
diet-drive arms FILE --arms ARMS.toml --repeat N --out DIR --from-carry LOG [--carry-worktree DIR2]
```

Every run starts from the same refill: LOG's last meditation that kept a trunk, carried as a `fresh` session is, and the drive takes up FILE after its declared meditation. So every arm or variant starts from an identical trunk, working memory and worktree, each digest-checked.
- **The script is the one LOG ran:** LOG's `run.script_sha256` must be FILE's digest, so LOG must be a repeat's or a batch's (a single run's log names no run). A different script is refused.
- **The worktree:** the snapshot LOG's meditation kept. A log written before v26 kept none, so `--carry-worktree DIR2` supplies one: it is snapshotted into the run's own recording, restored from there, and named `worktree_from: given`. Verifying that DIR2 is the worktree as it stood at the refill is the supplier's job, and the start line says so by its tag. A `--carry-worktree` beside a log that keeps its own is refused.
- **A delivery variant (v27):** `--carry-trunk FILE` sends FILE's messages, in the recording's trunk format, in place of the kept trunk: the same notes delivered another way. The start line names its sha256 as `carried_from.variant_sha256`, beside the `trunk_sha256` it varies. A variant on a run that is not carried is refused, never dropped.
- **The phase tool's description (v27):** `--phase-tool-description FILE` replaces the pinned description where the regimen declares phases, and the start line names its sha256 as `phase_tool_description_sha256`. Where no phase tool is declared it is refused.
- **A first-move probe:** `--only-task TASK` runs only that task's ask, the first after the meditation that names it, and then ends: no grade, and nothing after it. It needs `--from-carry`. A regimen's `[limits] max_steps` caps the probe at K calls, and `lite/grader/first_move.py` measures it (`lite/README.md`).

### From a chosen refill, of any drive (#1151)

```
diet-drive scenario FILE --out DIR --from-carry LOG --carry-at SEQ [--stop-after N] [--carried-root DIR] [--repeat N]
diet-drive arms FILE --arms ARMS.toml --repeat N --out DIR --from-carry LOG --carry-at SEQ [--stop-after N] [--carried-root DIR]
```

- **The meditation at SEQ,** in place of LOG's last. LOG may be any log this build reads: a live drive's, which names no run, as well as a scenario's. FILE runs from its first step: FILE is the seam's script, with the replies, approvals and expectations of the run from that seam. A LOG whose run names FILE's own digest is refused: from its first step, FILE would replay LOG's script on the carried trunk. Without `--carry-at`, `--from-carry` takes it up after its declared meditation.
- **Its worktree** is that meditation's snapshot, restored by serve (`serve --carry LOG --carry-at SEQ`) into the run's fresh worktree, each file checked against its digest. Serve refuses a `--worktree` that is not empty. A log written before v26 still takes `--carry-worktree`.
- **The turn the refill cut resumes.** A refill under a turn (a `window` one, or a model's move at the boundary) left the turn's ask, its notes and every step the split kept riding after the refilled trunk, and they are not in the kept trunk. The carried session's first request is the kept trunk, then what rode. What rode is rebuilt from LOG as the projection rebuilds every head, the ask's files read back from LOG's recording. The run settles that turn before FILE's first step. The resumed request is sent with no refill before it, sized from what LOG measured of it. A meditation made between turns resumes nothing. A carry reads LOG only through what it uses -- the meditation, the turn's next trunk request and its outcome, and the next trunk request before another refill or tangent -- so a line after them that this build's checks refuse leaves it alone.
  - **What is checked:** where LOG's tools rebuild here, the head LOG names for the request it sent after the refill must be the kept trunk and what rode. A head leaves out its request's last message, so that check covers all of what rode but its last message. The last is checked against the head of LOG's next trunk request, when LOG sent one before another refill or tangent and it still carries what rode as it rode. A ride with nothing sent after it is not checked; from a log that was itself carried (`carried_from`), it is refused.
  - **The resumed `ask`** is the cut turn's ask: its words, its files kept in the run's recording, its notes on `notice` lines. It names the meditation it resumed from, how many steps rode and the digest of their messages, `resumed_meditation_seq`, `resumed_turn_steps_kept` and `resumed_steps_sha256` (log v50); the steps are kept in the run's recording, and so is the trunk the session started from, so this log's heads rebuild and a later carry from it rebuilds what rode. Where the steps cannot be read back they are only counted, and a later carry that keeps any is refused.
  - **The step budget:** every step the recorded turn took counts against `max_steps`, from LOG's meditation lines: each earlier refill's compacted steps in the turn, then this refill's compacted and kept ones. A log whose compactions did not persist counts this refill's alone, which covered the turn. From a carried log, the count starts at its own resumed turn's steps; the steps its first session compacted before that are not in it.
- **The start names the source:** `carried_from`'s `log_sha256` and `meditation_seq`, with the trunk, working memory and worktree by digest.
- **Its working directory:** a refill names the directory its commands ran in; a log older than that line names it on its `tool_call` lines' `cwd`. A carry naming another directory than the one this run's commands run in is refused. `--carried-root DIR` names the recorded drive's worktree root (a live drive's checkout): serve reroots the carried text from it, its `~` spelling too, into the run's own worktree as the run shows it (`carried_from.rerooted`). A root that replaces nothing, where the carry did not already run here, is refused.
- **The stop:** `--stop-after N` (serve's own flag) stops the session after its Nth trunk call, or at its next refill, whichever comes first. The next trunk request is never sent, the turn settles `stopped` (log v50), and the session ends. A refill that replaced nothing is not the stop. A turn that settles with the stop come (its Nth call answered), or a refill made while the session awaits, ends the session too, so no later ask settles `stopped` with no request. FILE's steps after that are not run.
- **A carry trunk per arm:** an arm's `carry_trunk` sends its own trunk beside the baseline's kept one, named on its start as `variant_sha256`; the batch line's `against` names it as `carry_trunk`, each arm's trunk by digest or `kept`.
- **A carried session sends this build's tools and wording,** not the recording's: the request after the refill is the one the recording sent except for its tool definitions, and every request after it is this build's. Its baseline is a carry with no lever moved, never the recorded continuation.
- **A killed run's raw outputs:** while the assembler runs, a run's own `services/`, `grades/` and `next/` wait in `.<repeat>.parts` beside its directory (#960). A run killed then leaves them there; that is where to look.

## Repeating a scenario (#910)

```
diet-drive scenario FILE --out DIR --repeat N [--stop-file PATH] [--void-cap K]
```

This runs the scenario N times. Each repeat ends before the next starts.
- **Each repeat is its own session.** It gets a fresh worktree, so `--worktree` is refused, and its own outputs in `DIR/repeat-NN/`, from `repeat-01`.
- **Each repeat says which it is.** Serve is told with `--run`: the scenario file's `script_sha256`, the `repeat` and the count, `of`. Its log's `session.start` carries them as `run` (log v17), and so does its record's start (record v3).
- **Each batch has an id** (#932): `batch`, 16 hex digits, drawn once per invocation and named in every run's `run` (log v25, record v7), on every `runs.jsonl` line and on the batch's line. A void attempt's re-run at its slot keeps it. A head nonce is drawn from the run, its `batch` included, so two batches of one manifest never send the same nonce, and a run's nonce re-derives from its `run` alone. Runs from before v25 have no `batch`, and two batches of one manifest shared their nonces.
- **One JSON line per repeat** as it ends, then the batch's line. A repeat's line holds:
  - `repeat`, `of` and `attempt`;
  - `void`: why it was void, or `null`;
  - `turns`, the `turn.settled` lines, and `settles`, counted by reason;
  - `tokens`, every response's prompt and completion tokens;
  - `captures`, the `patch` lines, and `refusals`, the `refused` lines;
  - `unmet`, the expectations the log did not meet, and `record`, its path.
- **Unmet expectations are data.** A repeat that misses one is still assembled, and the batch still passes. So is a failed turn, a `summary_failed` and the API cap.
- **What a run writes in its own directory stays beside its assembled run.** Its services' files (`services/`), its grader's (`grades/`) and a carried session's (`next/`) are set aside while the assembler builds the directory, then moved back in, whatever the assembler answered. The assembler refuses a directory that exists, and before this every run with services or grades was refused. These files are the run's raw outputs: unlike the assembled log and record, they are not scrubbed or hygiene-scanned.
- **A void repeat is re-run at its slot.** Void means serve could not run the session to its end for a reason outside the model:
  - serve did not start, crashed or never exited, or the assembler crashed (a refusal is the assembler's answer, not a crash);
  - the worktree, its seed or the run's directories could not be made;
  - a transport failure at any point: a `request.failed` whose reason is `transport` or `crashed`, or `timeout` with nothing arriving.

  An HTTP error the server returned is data. A void attempt's outputs are kept beside the slot, as `repeat-NN.void-M/`. After `--void-cap` re-runs (2 unless given) have voided too, the batch stops, names the slot in `void_cap_reached`, and fails.
- **The batch keeps its lines** in `DIR/runs.jsonl`, one per attempt, void ones included (#914). It is the one source of a run's unmet expectations. A line that cannot be written fails the batch and is named as `runs_failed`.
- **The stop file stops the batch between repeats.** It is `DIR/STOP` unless `--stop-file` names another. It is read before each repeat starts, and the batch's line says where it stopped (`stopped_at`).

## Running a pair (#912)

```
diet-drive pair FILE --a R1 --b R2 --repeat N --out DIR [--endpoint URL --model NAME [--key-file FILE]] [--no-assemble] [--stop-file PATH] [--void-cap K] [--contrast L1,L2,...]
```

This runs the scenario under two regimens, N times each, so their records can be compared.
- **The two regimens must differ in exactly one lever.**
  - The levers are compared as `session.start` names them.
  - Each key the regimens bind differently is also tried alone: `R2` with only that key as `R1` binds it. A key whose change moves no lever, such as a sampler setting, counts as a difference.
  - **`arm` is the one exempt key.** It is a label no request carries: two regimens that differ only in `arm` send byte-identical request bodies (`a_regimens_arm_reaches_no_request`, `diet/tests/drive_serve_cli.rs`).
  - Otherwise the pair is refused before any run. The refusal names the levers that differ (with each state), the keys, and the keys that move no lever.
- **`--contrast L1,L2,...` declares a bundle** (#932: interviews on against native). The pair then differs in exactly what it names, no more and no fewer.
  - A lever is named by its own name, or by a key that moves it.
  - A key that moves no lever is named by its dotted name.
  - A difference left out, or a member that names none, is refused before any run, as `missing` and `extra`.
  - The batch's line names the declared set and each lever's states, as `contrast`. `pair` is the regimens' digest as before, and the two regimens fix the set.
- **The arms interleave ABBA ABBA,** so drift on the box falls on both arms. Each arm's repeats go in `DIR/a/repeat-NN/` and `DIR/b/repeat-NN/`.
- **Each run's `run`** names its `arm` (`a` or `b`), the batch's digest as `arms`, the script's digest and its repeat of its arm, on its log's `session.start` and its record's start. The digest is the sha256 of the two regimens' sha256s, `R1`'s then `R2`'s, as lowercase hex with nothing between. Before log v22 and record v5 it was spelled `pair`, which both still read.
- **Each run is a repeat as above.** The same mechanics apply: a fresh worktree, a void run re-run at its slot up to the cap, the stop file read before each run, and one line per run, which names its `arm`. The batch's line names the `pair`, the `lever` with its state under each arm, and how many runs each arm `ran`.

## Running k arms (#932)

```
diet-drive arms FILE --arms ARMS.toml --repeat N --out DIR [--endpoint URL --model NAME [--key-file FILE]] [--no-assemble] [--stop-file PATH] [--void-cap K]
```

This runs the scenario under each of a manifest's regimens, N times each. A pair is its k = 2 case: `pair` is `arms` with arms `a` (the baseline) and `b`.
- **The manifest** names its `baseline`, then one table per arm:
  ```toml
  baseline = "native"
  [arm.native]
  regimen = "native.toml"
  [arm.refute]
  regimen = "refute.toml"
  [arm.captured]
  regimen = "captured.toml"
  contrast = ["refutation_interview", "mechanical_capture"]
  ```
  - An arm's name is a directory its runs go in: 1 to 32 lowercase letters, digits, `-` and `_`, starting with a letter or digit.
  - `regimen` is relative to the manifest. `contrast` is optional, as `--contrast` is for a pair, and the baseline declares none.
  - `carry_trunk` is optional, relative to the manifest: the trunk the arm's runs from a recorded refill send in the kept one's place, beating the batch's `--carry-trunk` (#1151; "A batch from a recorded refill").
  - Two or more arms, and no other key.
- **Every other arm must differ from the baseline in exactly one lever, or in exactly its contrast,** checked as a pair's are. Otherwise the batch is refused before any run, naming the `arm`. An arm whose carry trunk is not the baseline's has that one difference, `carry_trunk`: its regimen then differs in nothing else, unless its `contrast` names `carry_trunk` and the rest.
- **The order is a Williams design.** Block b runs the arms in row b of the design, cycling through its rows.
  - Over a whole cycle, every arm runs in every position equally often and follows every other arm once. So a linear drift on the box, and a carryover from the run before (the server's cache), balance across arms.
  - A cycle is k rows when k is even and 2k when it is odd. Two arms' rows are AB and BA, so a pair runs ABBA ABBA as before.
  - The batch's line says the design, its rows, the blocks run, and whether N is a whole number of cycles (`balanced`). When it is not, it says so: positions and carryover balance only at a multiple of the cycle.
- **Each run's `run`** names its `arm` by name, the batch's digest as `arms`, the script's digest and its repeat of its arm. The digest is the sha256 of every arm's regimen sha256, in arm-name order, as lowercase hex with nothing between.
- **Each run is a repeat as above,** in `DIR/<arm>/repeat-NN/`. The batch's line names the `baseline`, the digest, what each other arm differs in (`against`), the `order`, and how many runs each arm `ran`. It is also kept as `DIR/batch.json`.

## A batch's table (#914)

```
diet-drive table DIR [--seed S]
```

This reads a `pair` or `arms` batch and writes `DIR/table.md` and `DIR/table.json`. It is a table, not a claim.
- **The baseline** is what `DIR/batch.json` names. A pair batch written before it was kept has arms `a` and `b`, and its baseline is `a`.
- **What it reads:** the batch's `runs.jsonl`, skipping void attempts, and each run's log at `DIR/<arm>/repeat-NN/session.log`. Each log's `run` must be the run `runs.jsonl` names there. A run that went on in a second session (#948) also has `next/session.log`: counts and times are summed over both, each turn's time kept, and a task's grades are wherever it was graded. No model is asked.
- **The turns** (#1085) stand above the table in `table.md`, and under `turns` in `table.json`. Each run is shown in the order of `runs.jsonl`, and each turn of it on a line of its own. A run that went on in a second session shows that session's turns after the first's. No model is asked, and nothing judges a turn. Each part names the kind of line it comes from:
  - the reply: the first 200 characters of the turn's last non-empty `response` on the `trunk` lane;
  - the phase the turn opened in, for a run that has phases: the last of `session.start`'s `opening_phase`, `phase.started`, a `phase.ruled` that kept the move, and a `meditation`'s move, before the turn's `ask`;
  - each phase proposal of the turn, as a `phase.proposed` line, with the `phase.answered` and `phase.ruled` lines that name its call. A proposal of the operator's takes the call of the next `phase.answered`. A run with no phases shows no phase, and the table says nothing of phases.
  - So a defect that changes how a run's turns begin, such as an opening in the wrong phase, shows on its first line, before any mean.
- **Per arm:** each row's median, range and mean over the arm's runs. The JSON also holds every run's value.
- **Per other arm:** two deltas against the baseline, the arm's minus the baseline's, of the medians and of the means. For a pair, B − A.
  - Each has a 95% percentile interval from the same draws: each arm's runs are resampled with replacement, independently, 10,000 times.
  - The interval's ends are the 250th and 9,750th sorted draws.
  - The seed is 0 unless `--seed` is given, and both files print it.
  - **At small N the interval describes the runs; it is not a test.** A median over five runs is lumpy, and a mean is pulled by one outlier, so both are shown.
- **The pass rates** (#965), under the rows, where the batch graded a task. They sum up its repeats in two ways:
  - **`pass@k`** is the chance that at least one of k runs of a task is right: whether an arm can do it at all.
  - **`pass^k`** is the chance that all k are right: whether it does it each time. An arm can gain in one and lose in the other.
  - A run is right on a task when one of its grades is. Of n runs that were graded on it, c are right, and k of them are drawn without putting one back: `pass@k` is 1 − C(n−c, k) / C(n, k), and `pass^k` is C(c, k) / C(n, k).
  - k is 1 and 3. For one run both are the share of runs that are right.
  - `table.md` gives each arm's mean over the tasks, and `table.json` gives every task's value too, under `pass_rates`. A task with fewer than k graded runs has none: it is left out of the mean, `null` in the JSON, and an arm with no such task reads `n/a`, never 0.
- **The rows, and each one's source:**
  - the primary measure (#932): `not declared`, with no numbers, until the maintainer writes it;
  - failed commands: `tool_call` with `name: bash`, `outcome: ran` and `exit` ≠ 0, plus `background.ended` with `exit` ≠ 0;
  - beside them, with no failure dropped: commands ended by a signal (`outcome: ran`, no `exit`), and commands their confinement failed (`outcome: command_failed`);
  - output and prompt tokens, per run and per turn: `response.usage`'s `completion_tokens` and `prompt_tokens`, summed, and per turn divided by the `turn.settled` lines;
  - wall ms per run: the last line's `t`;
  - wall ms per turn: each `turn.settled`'s `t` less its `ask`'s, the run's median;
  - turns (`turn.settled`), forks (`fork`), captures (`patch`), refusals (`refused`), and settles, one row per `reason`;
  - unmet expectations: `runs.jsonl`'s `unmet`.
  - **carried sealed source** (#948), only when a run of the batch went on in a second session: 1 for a run whose carry held a file under the seal (its second start's `carried_source`), 0 for one whose did not. Memory alone is told apart from memory carrying restored source.
  - **cached and new prefill, per lane** (#932): each `response`'s `timings` `cache_n` and `prompt_n` (llama.cpp, TabbyAPI), else its `usage` `cached_tokens` and the rest of `prompt_tokens` (a hosted API, cache writes counted new), summed by its `request`'s lane.
    - A run's lane value counts only when every response on the lane reported it. Otherwise it prints `not reported`, never 0, and the JSON's `notes` say `reported k of n`.
    - The rows are labelled carryover-free only when every run's head carried its own nonce (`head_nonce = "per_run"`) and no two runs' heads carried the same one (#969). Otherwise they say the cached prefill may include the server's cache of the run before, or of another run: two replays from one recorded refill send the carry's head, and its nonce, and `session.start` names the nonce the head sent.
