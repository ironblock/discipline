//! The session event log, v4 (#388), which reads v3, v2, v1 and v0.
//!
//! `diet/formats/log/grammar.pest` says what a log document is: one event
//! per line, in the record's value space. This module is its one reader and
//! its one writer. What each `kind` carries, and the rules that span lines,
//! are checked here under a name, as the record checks its own.
//!
//! Every line carries `seq` (its position, the primary key), `t`
//! (milliseconds since the session opened) and `kind`. The vocabulary is
//! CLOSED: an unknown kind is not a line of any version, and a later kind is
//! a versioned bump, because a line nobody can conformance-test is a line two
//! readers can disagree about.
//!
//! # Versions
//!
//! v1 (#117 R3, `diet/drive/plans/r3-proposal.md` D7) adds a `response`'s
//! `timings` and `reasoning`, the `progress` kind, and the `request.failed`
//! reason `context_overflow`. The writer writes [`VERSION`]; the reader
//! reads every version in [`READS`]. What arrived in v1 is scoped by the
//! version `session.start` declares: a whole log that declares 0 and carries
//! a v1 kind, key or tag is refused ([`parse`]). [`line`] reads a line alone
//! -- a reader resuming mid-log never sees `session.start` -- so it reads the
//! union, and the scoping is the whole-log reader's.
//!
//! v2 (#157 and #30's I0, applied from the #117 courier) adds a `response`'s
//! `usage` (for a server that reports no `timings`, until #645: a server
//! that reports both, as `TabbyAPI` and llama-server do when `include_usage`
//! is asked for, now logs both) and `capped`, a `session.start`'s `serving`, and a
//! `request`'s `head_sha256`. A log that declares 0 or 1 and carries one is
//! refused the same way.
//!
//! v3 (#297, from the #117 courier) adds the `tool_call` kind, one line per
//! call the model made, written at its outcome, whose keys must fit that
//! outcome ([`outcome_keys`]) and its name (only `bash` carries the [`EXEC`]
//! keys, `policy` among them, and only `bash` must carry its streams; a
//! `policy` only under an `isolation` that names a profile, `sandbox` or
//! `vm`), whose
//! streams' byte counts are `0` exactly when their text is empty and are not
//! otherwise compared with it (output that is not UTF-8 is written as lossy
//! text), whose `isolation` and
//! `network` each admit `unrecorded` on its own, only where no substrate
//! claim was made (a placed replay), and which names its request's turn and is
//! written at most once per call; a `delta`'s `id` and `name` only on a
//! call's first fragment, and a line for every streamed call, are the
//! writer's obligations, not read here; a `session.start`'s substrate claim, its four
//! keys together or not at all ([`all_or_none`]); a `session.start`'s
//! `provenance`, `placed` or `constructed`, absent when a session wrote the
//! log as it ran; a `delta`'s third piece,
//! `tool_call`, a fragment of a streamed call; `turn.settled`'s reason
//! `capped`, which requires the turn's trunk `response` to carry `capped:
//! true`; and a `cancelled`'s `reasoning`. A log that declares 0, 1 or 2 and
//! carries one is refused the same way. `lane` on a `tool_call` is reserved
//! until #80's Q1 and refused as any undeclared key is.
//!
//! v4 (#388, ruled on #298 point 10 and at 5981578575, 5981588394 and
//! 5982826236) adds a `tool_call`'s `approval`, the decision it ran under: an
//! object of its `scope` ([`ApprovalScope`]: `once`, `session`, `workspace`
//! or `preseeded`), `decided_at`, a count of milliseconds on the line's own
//! clock, never greater than the line's `t`, and `why`, the prompting
//! segment's reason, one word of an open set whose first words are the gate
//! module's `unparsable`, `dynamic` and `not_approved` (#402; #298
//! 5983544366). `decided_at` and `why` are
//! required of `once`, `session` and `workspace`, where the call prompted and
//! an operator decided it, and refused on `preseeded`, which no prompt decided
//! ([`decided_as_its_scope_says`]). `approval` is optional under `ran`, `command_failed` and
//! `cancelled`, on any name -- a free read or an unconfined scripted call
//! carries none -- and refused under `refused` ([`outcome_keys`]). v4 also
//! adds the [`ToolRefusal`]s `denylist` and `declined`; each is refused after
//! the call parsed, so a refused `bash` call carries its `argv`
//! ([`argv_if_it_parsed`], ratified at 5982002587). And v4 adds a `bash`
//! call's `cwd`, the command's working directory as the runner passed it,
//! absolute or a tilde form never expanded to a user ([`is_a_working_directory`]):
//! it comes with `argv` -- a `cwd` without an `argv` is refused on any line,
//! and in a log that declares v4 an `argv` without a `cwd` is refused
//! ([`cwd_with_argv`]), so `cwd` is required, optional and forbidden exactly
//! where `argv` is. `not_allowed` stays readable and no v4 writer
//! writes it. An unanswered prompt is the `cancelled` outcome, unchanged;
//! `lane` stays reserved, and there is no `operator` kind. And v4 adds a
//! `tool_call`'s `files` (ruled at 5983588924): the files a call left, each
//! by reference -- its `path` relative to the recording's directory, its
//! `sha256`, `media_type` and `bytes` -- and never its content
//! ([`RECORDED_FILE`]), optional under `ran` and `command_failed` on any name
//! and refused under `refused` and `cancelled` ([`outcome_keys`]). A log that
//! declares 0 to 3 and carries `approval`, `cwd`, `files`, `denylist` or
//! `declined` is refused the same way. v4 is closed with `files`.
//!
//! v6 (#493) adds the `meditation` kind: the operator declared a meditation, and the
//! trunk was refilled from working memory -- the session's head with the
//! working object rendered after it, and no turn of the old trunk carried
//! (a total compaction, the maintainer's intent on #493). It carries the turn
//! it follows (`at_turn`), why it fired (`reason`, a [`MeditationReason`]), the
//! digests of the trunk's head before and after (`prefix_hash_before`,
//! `prefix_hash_after`), the frame the render was built with and the render
//! itself (`frame`, `render`), and what the refill carried (`carried_entries`,
//! `carried_turns`), so a later strategy that carries a tail is told apart
//! from this one. There is no ratification in v6: the audit's answer grammar
//! is unwritten. Whole-log rules: a meditation follows the latest turn,
//! settled, while the state is `awaiting` and no fork is unsettled; a fork of
//! a turn at or before a meditation is refused, since its warm tail is gone.
//! `meditation-not-built` stays readable, and no v6 writer writes it; v6 adds the
//! refusal `nothing-to-meditate`, for a meditation declared before any turn settled or
//! over empty working memory. A log that
//! declares 0 to 5 and carries a `meditation` line is refused the same way.
//!
//! v7 (#509, the duty-of-care ruling of 2026-10-07) replaces the substrate
//! claim's `engine_build` and `engine_identity` with `served`: each field of
//! the served configuration the registry declares, by its registry key, with
//! its `value`, its `provenance` ([`FieldProvenance`]: `declared` when the
//! engine reports nothing on it, `corroborated` when it reports it and the
//! report agreed), and under `corroborated` what the engine `reported`. A
//! claim carries `served` or the two older keys, never both; a log that
//! declares 0 to 6 and carries `served` is refused the same way, and one that
//! declares 7 and carries `engine_build` or `engine_identity` is refused. A
//! contradiction is never logged: `serve` refuses to start on one. v7 also
//! adds a `session.start`'s `template_kwargs` (R1): the template variables
//! every request of the session sends, as sent -- `enable_thinking` and
//! `reasoning_effort` -- an object never empty -- and its `unsent`, what the
//! regime declares and no request carries (`budget_tokens`), recorded rather
//! than refused. And v7 adds the [`ApprovalScope`] `off` and a
//! `session.start`'s `approvals_off`, `true` or absent: the approval lever's
//! `none`, under which no gate decided a call and nothing prompted. A v7
//! `meditation` may carry `tail_tokens`, the compaction depth it ran at, and
//! `carried_tokens`, the estimated tokens of the whole turns it kept after
//! the refill (#552); absent, the total refill, and `carried_turns` 0. A
//! v7 `meditation` may carry `tool_outputs`, the meditation's tool-output state (#553),
//! and, when it carried any, `outputs` -- the section of the refill after
//! the render, as sent -- with `carried_outputs`, the outputs it carried,
//! and `carried_output_bytes`, the section's bytes; absent, `evict`. A
//! v7 `meditation` may carry `placement`, where the refill put the render (#597):
//! `message`, a user message after the head, which is never changed;
//! absent, `system`, appended to the head's system message, as every meditation
//! before #597 did. A v7 `meditation` may carry `background`, the list of each
//! background command still running (#614), as sent after the summary in
//! the refill's message: present exactly when one was running.
//!
//! A v7 `fork` may carry `trigger`, what fired it under the interview
//! cadence (#564): `turn_end`, or `call:<class>:<id>`. Forks that carry one
//! may share a gap, each opened after the one before it settled; a fork
//! with none is still its gap's only fork.
//!
//! v10 (#904) adds a fork cut as the operator's message arrives: `timing`
//! `arrival`, its `at` the turn's `ask`. It is the refutation interview's
//! operator fork, on `interview`, of the latest turn, logged before that
//! turn's first trunk `request`, which waits for it: no trunk `request` of
//! the turn while it is unsettled. A log that declares 9 or less and carries
//! one is refused. For a reader of v9 logs, the migration is this one line
//! shape: a v9 log's operator refutation fork is a gap fork, `at` its turn's
//! trunk `request`, and reads in v10 unchanged; a v10 log's is an arrival
//! fork, and its `at` names an `ask`, never a `request`.
//!
//! v11 (#555) adds `api_unchecked` to `session.start`: on a hosted API's
//! session, the registry keys its entry leaves out of what the API would
//! refuse with a 400 (`serving_context`, `max_output_tokens`, `efforts`,
//! `api_temperature`, `api_top_p`, `api_top_k`,
//! `api_temperature_with_top_p`), which serve therefore did not check at
//! start. Never empty: a session that checked every one carries none. With
//! it, `sampler_pins`: `none` when the regimen pinned no sampler setting on
//! purpose (`[sampler] pins = "none"`), the provider's defaults sampling. A
//! log that declares 10 or less and carries either is refused. For a reader of v10
//! logs, the migration is nothing: no v10 log carries it, and a v10 hosted
//! session's start checked nothing the entry declared.
//!
//! v12 (#555) adds a hosted API's request cap. `session.start` carries
//! `max_api_requests`, the requests the session may send, every lane's and
//! every retry. The request that would pass it is never sent: its
//! `request.failed` says `api_cap`, without a `status`, and its turn settles
//! `api_cap`; every later ask is refused `api-cap`. A meditation's
//! pre-warm, sent before v12 with no line of its own, is a `request` on lane
//! `warm`, `max_tokens` 1 and no `fork`, answered like any other. A log that
//! declares 11 or less and carries any of them is refused. For a reader of
//! v11 logs, the migration is this: a v11 meditation's `warm` timings were
//! a request the log does not show; from v12 the request is shown, and the
//! meditation's `warm` still carries its timings.
//!
//! v13 (#555) adds `request.retried`: a hosted API's 429 or 529, retried
//! under the regimen's `api_retries` and `api_retry_after_max_seconds`. It
//! names its `request`, the refused attempt's `status`, its `retry_after`
//! when it sent one, which retry it is (`attempt`, from 1), and `wait_ms`,
//! the wait before the next attempt, which counts against
//! `max_api_requests` as the first did. It comes after its `request` and
//! before that request's answer. `session.start` names the policy beside
//! the cap: `api_retries` and `api_retry_after_max_seconds`. A log that
//! declares 12 or less and carries any of them is refused. For a reader of v12 logs, the migration is nothing: no
//! v12 session retried.
//!
//! v14 (#555) adds `sized_tokens` to `request`: the session's own estimate
//! of the request's prompt, in tokens, its messages' text estimated as the
//! session sizes them, with no pad and nothing measured, on every lane. A
//! dry run sums it; a live run's `usage.prompt_tokens` can be read against
//! it. A log that declares 13 or less and carries it is refused. For a
//! reader of v13 logs, the migration is nothing: no v13 request carried it.
//!
//! v15 (#931) adds `native_reserve` and `fork_room` to a `window`
//! meditation: the two parts of the reserve its line was drawn at, the
//! native reserve and, with interview forks on, a fork's room on top. A log
//! that declares 14 or less and carries either is refused, and no other
//! meditation carries them. For a reader of v14 logs, the migration is
//! nothing: a v14 window meditation's reserve was the larger of 20,000 and
//! the output cap, and it named neither part.
//!
//! v16 (#936) adds what a meditation carries: `carry` on `meditation`,
//! `render` or `native_summary`, and under `native_summary` the summary's
//! `summary_tokens`; the `summary` lane, the request that asks the model for
//! that summary; and the settle reason `summary_failed`, a turn whose
//! native summary failed. A log that declares 15 or less and carries any of
//! them is refused. For a reader of v15 logs, the migration is nothing:
//! every v15 meditation carried its render.
//!
//! v17 (#910) adds `run` on `session.start`: which repeat of which script
//! the session is, as `diet-drive scenario --repeat` or `pair` told serve.
//! It holds `script_sha256`, the scenario file's digest; `repeat`, from 1;
//! and `of`, the repeats asked for. A paired run (#912) adds `arm`, `a` or
//! `b`, and `pair`, the digest of the two regimens' digests, both or
//! neither. A log that declares 16 or less and carries it is refused. For a
//! reader of v16 logs, the migration is nothing: a v16 session was no
//! repeat anyone counted.
//!
//! v18 (#942) adds the scenario runner's grades: the `grade` line, one per
//! graded attempt -- its `turn`, `task`, `attempt` of `attempts`, whether it was `right`,
//! `timed_out` when the check ran out of time, and the check command's
//! `check_sha256` -- logged from the operator command `grade`, which no
//! request carries; and an optional `task` on `ask`, the task an ask asks
//! or answers the grade of. A log that declares 17 or less and carries any
//! of them is refused. For a reader of v17 logs, the migration is nothing:
//! no v17 session was graded.
//!
//! v19 (#926) adds `rehearsing_as` on `session.start`: the rung a
//! rehearsal on a canned substrate ran under the declarations of -- its
//! window, output cap, efforts, sampler, vision and thinking -- while its
//! claim stays the canned one. A log that declares 18 or less and carries
//! it is refused. For a reader of v18 logs, the migration is nothing: every
//! v18 session ran under its own substrate's declarations.
//!
//! v20 (#932) adds `head_nonce` on `session.start`: the nonce the
//! `head_nonce` lever put on the head's first line, so no two runs share a
//! prefix a server could carry its cache across. A log that declares 19 or
//! less and carries it is refused. For a reader of v19 logs, the migration
//! is nothing: no v19 head carried one.
//!
//! v21 (#932) adds `meditation.skipped`: a meditation a session under
//! compaction depth `none` (never meditate) was asked for and did not make,
//! its `at_turn`, its `reason`, and the phase `to` it named, which the
//! session moved to with no refill. A log that declares 20 or less and
//! carries one is refused. For a reader of v20 logs, the migration is
//! nothing: no v20 session declined a meditation.
//!
//! v22 (#932) widens `run` to a k-arm batch: its `arm` is the arm's name,
//! not `a` or `b` alone, and the batch's digest -- of every arm's regimen
//! digest, in name order -- is `arms`, where v17 to v21 wrote `pair`. A log
//! that declares 21 or less and carries `arms` is refused. For a reader of
//! v17 to v21 logs, the migration is nothing: their `pair` reads as the
//! batch's digest, and their `a` and `b` as arm names.
//!
//! v24 (#948) carries a session into the next. A `meditation` names the
//! refilled trunk and the working object it kept in the recording,
//! `trunk_sha256` and `object_sha256`, and a session started from that
//! carry says so on its `session.start`: `carried_from`, the first log's
//! digest, the meditation's `seq` and the two digests, and `carried_source`,
//! the files the carry restored from under the run's sealed paths. A log
//! that declares 23 or less and carries them is refused. For a reader of
//! earlier logs, the migration is nothing: no session was carried.
//!
//! v29 (#971) names an answer tool. A session whose scenario's tasks are
//! answered through a supplied tool (`serve --answer-tool FILE`: its name,
//! description, parameters and the result a well-formed call is shown)
//! names the file's sha256 as `answer_tool_sha256` on `session.start`. A
//! call to it is a `tool_call` like any other, its arguments on the line. A
//! log that declares 28 or less and carries it is refused. For a reader of
//! earlier logs, the migration is nothing: no session declared one.
//!
//! v61 (#1251) says what the operator said yes to. A session asks before each
//! command, each `write` and `edit`, and each call to a tool of an MCP server,
//! or it asks before none of them. So the `approval` of a `tool_call` stands on
//! any of those, and it has no `why`: nothing judges a call. `once` is a yes to
//! that call. `session` is a yes to everything until the session ends, and the
//! line of each call after it has the `decided_at` of that one yes. No session
//! writes the scopes `workspace` and `preseeded` any more, nor the refusal
//! `denylist`. An operator's approval without a `why` is refused in a log that
//! declares an earlier version. For a reader of earlier logs: a session asked
//! before commands alone, and `session` was a yes to the commands of one shape.
//!
//! v60 (#1184) carries the tools of MCP servers. The start's `mcp_servers`
//! lists each server that the session was started with, in the order of their
//! names: its `name`, as the operator named it, and the `program` and the
//! `program_version` that it gives for itself. One that started has the names
//! of its `tools`, which stand in the start's `tools` after every other, and
//! about how many tokens their definitions add to each request, `tools_tokens`.
//! Its `titles` are what it calls each of them for a person, as many as they
//! are and in their order. The definitions as they were offered are kept in the
//! recording by `tools_sha256`, which every head here rebuilds from. One that
//! did not start says why it `failed`, and what it `said`: the last lines that
//! it wrote to its standard error. A call of such a tool is a `tool_call` like
//! any other. An `mcp.ended` line says that a server stopped while the session
//! ran, with its `exit` and what it `said`, and a call to it after that is
//! refused `server_gone`. That line `stays` where the turn is taken back that
//! it came in, since nothing starts the server again. No line has a place for a
//! server's arguments or its environment. Where a server repeats a key of them,
//! `[hidden]` stands in its place. A rebuild of the context that keeps a step
//! collapsed never sends the model to a call of such a tool again, since the
//! call may do more than show something. The line in the place of its result
//! names the file that holds it: the one that its own notice named, or one by
//! its digest in `mcp_results`, the start's folder for them, as the model is
//! told it. And `too-long` refuses a model, too, whose window has too little
//! room beside the tools of the servers. Each is refused in a log that declares
//! an earlier version. For a reader of earlier logs, the migration is nothing:
//! no session offered such a tool.
//!
//! v60 also says which images the model did not get. A server that nobody
//! registered may refuse a request for an image in it, because its model takes
//! none, or not this one. The request goes again with words in the place of each
//! image that came since the model's last answer, and of every image where none had
//! come since. An image that was refused is words in every later request to that
//! model, and a new one is tried. The `request.retried` line of the refusal carries
//! `image_refused`: what the server said, or an empty text where nothing of it can
//! be read. On the trunk, the first such line of a request is about the images that
//! came since the trunk's last answer, with an ask, with a message that joined the
//! turn or out of a call. The model never got those. A second one is about the
//! images from before, and so is the first where none had come. Another model had
//! them, or an earlier session has them. The key is refused in a log that declares
//! an earlier version, and beside a status that only limits the rate. For a reader
//! of earlier logs: an image that went as words is not told from one that went.
//!
//! v59 (#1180) says which files each turn changed, and lets a turn be taken
//! back. A `files.changed` line follows a turn that ran a call, once the state
//! of the project's files after it has been compared with the state before it.
//! It names each file, whether it is new or gone, and the lines that came in
//! and went out, whoever wrote them. `more` counts the files that it does not
//! name, and `lines_sha256` names a text beside the log that gives the changed
//! lines. A file is `by_command` that changed while a command ran, or a tool of
//! an MCP server, also where an `edit` or a `write` wrote it too: the operator
//! may have saved it then, and an undo takes that back as well. A file that git
//! does not list, or that stands outside the project folder, is named when an
//! `edit` or a `write` wrote it, and nothing more is said of it. A turn with no
//! such line says nothing about its files. A `files.awaited` line says that a
//! call waits for the first copy of the project's files, and a second one, with
//! `wait_ms`, that it waits no more. A `turn.undone` line takes the last turn
//! back, between turns: its `turn`, with the `ask` line `from` that it began
//! on. No line from that one on holds any more, and the next turn has its
//! number. Two kinds of lines are left out of that: the ones after this one,
//! and the ones that it says `stays`, which are the operator's own and what a
//! turn before it began ([`may_stay`]). And one kind of line before it leaves
//! too: the `steer` of a message that was held until this turn took it
//! ([`took`]). [`holding`] gives the lines that hold, and every rule that spans
//! lines is about those, here and wherever an undo came.
//! The line names each file that went `back`, each that is `left` as it is and
//! why, the `commit` that stays, and the folder that they are `kept_in` as the
//! turn had left them; or it says why `all_stay` as they are, and `left` names
//! the ones that are known, with no reason of their own. `stopped` names the
//! commands that the turn had left running, and that the undo ended. The
//! command `undo` arrives, with the refusals `nothing-to-undo`, `not-rebuilt`
//! and `asks-first`. Each is refused in a log that declares an earlier version.
//! For a reader of earlier logs, the migration is nothing: no turn was ever
//! taken back.
//!
//! v58 (#1209) names what stood beside the conversation that a session is
//! carried with. The `carried_from` of its start has `beside_sha256`, as
//! `resumed_from` does: what the operator had said, and whether the server had
//! answered the end of that conversation. What they had said there with no
//! answer to it is no part of the conversation that the session starts from,
//! which `variant_sha256` then names, and an `ask.returned` line gives it back.
//! The session's next refill takes the place of the one that it started from.
//! And a `wrapped` result is wrapped as well in the conversation that an open
//! tangent's close goes back to (#1214). An `earlier.left_out` line says what
//! had come with the conversation and left it in this session: how many
//! `outputs` of its last calls gave way to a line, and what the operator had
//! `said` with them, which comes back to them with its `files`. A server may
//! refuse for good what another one had answered. So an end that had an answer
//! goes at the second refusal in a row, and one that had none at the first. The
//! key, the line, and an `ask.returned` in a carried session are refused in an
//! older log. A server may also refuse what stands further back. Once it has
//! refused a second message and answered none, a refill that the operator asks
//! for carries working memory alone (#1223). A message that was only too long
//! counts there after a refill. The `meditation` line says `earlier_left_out`,
//! and no later refill lists what was said before it. A file that comes back is
//! named even where the earlier recording has no copy of it, so that the surface
//! can say so. For a reader of earlier logs: a carried session's next refill
//! kept the one before it as a turn, a tangent's close brought back the result
//! as it was before its wrap, and an `ask.returned` line left out a file that
//! had no copy.
//!
//! v57 (#1182) changes how much the model is asked to think within a session,
//! on a server that nobody registered. An `effort.changed` line names the
//! level before it, `from`, and the one that every later `request` asks for,
//! `to`: a reader rebuilds every later head with it as the
//! `reasoning_effort` that `session.start`'s `template_kwargs` begin with.
//! Either is absent for the server's own default, which sends nothing. The
//! operator's change is made between turns. A line that names a `request` is
//! the server's refusal of the level that this request carried, in the words
//! `said`: the request went again at `to`, and so does every later one. A
//! refusal is one model's, so where the request's `fork` names another `model`
//! than the session's, the session's level stands. The command `change-effort`
//! arrives, with the refusal `effort-fixed` for a session on any other server.
//! Each is refused in a log that declares an earlier version. For a reader of
//! earlier logs, the migration is nothing: the level stood for the session.
//!
//! v56 carries the commands that the operator runs in the project folder. A
//! `shell` line is one as it starts: its `command`, the `cwd` it runs in, and
//! the `isolation` and `network` it runs under, as a `tool_call`'s. A
//! `shell.ended` line names it, by its `seq`, and says how it ended, its
//! `exit` when it exited, the `timeout_ms` that ended it, what it printed as
//! the model is `shown` it, and the `files` that hold the whole when that is
//! capped. A command may start and end while a turn runs, and each has ended
//! before the session does. The model is told with the operator's next
//! message, in a `notice` that names the command as its `shell`. The commands
//! `shell` and `stop-shell` arrive, and the refusal `no-commands`. Each is
//! refused in an older log. For a reader of earlier logs, the migration is
//! nothing: no session ran one. And a turn that ends on a request that the
//! server would not take ([`not_taken`]) takes out of the conversation what
//! came since the last answer (#1200): the results of that answer's calls,
//! each of which gives way to a line, and the messages that joined their turn
//! since. A turn of an older log left them there.
//!
//! v55 goes on from another session's end (`serve --resume`). The start's
//! `resumed_from` names that session's log by its digest and by when it
//! `opened`, and says how far it was read (`last_seq`) and how many `turns`
//! the conversation had: this log's first ask is the turn after them. The
//! conversation it started from is kept in the recording by `trunk_sha256`,
//! which every head here rebuilds from. `refilled` says that a meditation's
//! refill stands after its head. `tangent` names the one still open, and
//! `tangent_messages` how much of the conversation stood where it began.
//! Working memory is kept by `object_sha256`, and what stood beside the two
//! by `beside_sha256`. A `patch` line that says `carried` is an entry that
//! was live there, written before the first ask so that a reader of this
//! log alone holds it. An `ask.returned` line is something the operator said
//! there that the conversation does not hold, with its files as an `ask`'s:
//! the surface puts it back in the box. For every session, the start's `cwd`
//! names the directory its commands run in, as a `tool_call`'s does, and
//! `worktree_start_sha256` the kept list of the worktree's files, by digest,
//! that a refill's changed-files line counts from. Each is refused in a log
//! that declares 54 or less. For a reader of earlier logs, the migration is
//! nothing: no session went on from another's end.
//!
//! v54 (#1182) changes the model within a session, between turns, on a server
//! that nobody registered. A `model.changed` line names the model that was
//! asked before it, `from`, and the one that every later `request` asks,
//! `to`: a reader rebuilds every later head with that name. Its `window` is
//! the context window in force from there, in tokens, and `window_by` who said
//! so: `reported`, the server for that model; `flag` or `regimen`, the
//! session's own upper bound; `default`, the bound that serve takes where the
//! session has none of its own and the server offers more; `resumed`, the
//! session that this one goes on from (v55); `kept`, the server says none for
//! it, so the one that the conversation was last read in stands.
//! Where `from` is `to`, the operator picked the model in use again, and its
//! window is another now. A `fork` of a meditation's interview carries `model`
//! when it asks a model that the session changed from: one whose window still
//! holds the conversation where the present one's does not. Such a fork, cut on
//! `arrival`, may follow the turn's first `request` where that was refused as
//! longer than the window. The command `change-model` arrives, with three
//! refusals: `model-fixed`, for a session on any other server;
//! `no-such-model`; and `too-long`, for a conversation that the model has no
//! room for, in a session that makes no rebuild with it. Each is refused in a
//! log that declares an earlier version. For a reader of earlier logs, the
//! migration is nothing: the model stood for the session.
//!
//! v53 carries what the operator says while a turn runs. A `steer` line is
//! their message as it was taken, its `turn` the latest, its `text` and its
//! `files` as an `ask`'s: the conversation does not hold it yet. A
//! `steered` line names one, by its `seq`, as the conversation takes it: a
//! user message after the results of the turn's latest step, which the
//! turn's next trunk `request` is the first to carry. A `notice` between
//! the two rides in that message. Messages join in the order they were
//! taken, and never between a call and its result. A refill made under the
//! turn compacts none: what joined after a step that it compacts rides on
//! behind the turn's `ask`, in order. A turn that ends before
//! another request starts the next one with the oldest: an `ask` that names
//! it as its `steer`, in its words, and a `steered` line for each other one
//! before that turn's first request. A `steer.returned`
//! line names one the conversation never took: its turn was cancelled or
//! failed, the operator took it back, or the session ended. The commands
//! `steer` and `take-back` arrive. Each is refused in a log that declares 52
//! or less. For a reader of earlier logs, the migration is nothing: an ask
//! sent while a turn ran was refused.
//!
//! v52 carries the operator's pins, facts they wrote in their own words. A
//! `patch` entry's `pinned`, `true` or absent, says the entry is a pin: on
//! the operator's `add` that wrote it, and on the operator's `supersede` of
//! one, which is the pin from there. No other patch carries it. The next
//! ask tells the model of it in a `notice`, and each refill's render
//! carries it word for word. The command `pin` arrives. Each is refused in
//! a log that declares 51 or less. For a reader of earlier logs, the
//! migration is nothing: no session wrote one.
//!
//! v51 names the steps a refill under a running turn kept with their outputs
//! collapsed (`meditation_collapsed_tokens`): a `meditation` line's
//! `turn_steps_collapsed` is how many of its `turn_steps_kept` they are, the
//! oldest of them. Each rode as it was but for its tool results, collapsed by
//! `meditation::render::collapsed`, so a reader rebuilds every later head from
//! the calls' own lines. It is written only when it is above 0, and it is
//! never more than one less than `turn_steps_kept`, since the turn's last step
//! rides whole. A step kept whole that an earlier refill of the turn collapsed
//! rides as that one left it. A log that declares 50 or less and carries the
//! key is refused. For a reader of earlier logs, the migration is nothing: no
//! step rode collapsed.
//!
//! v50 (#1151) stops a session where it was told to: a `turn.settled`
//! whose `reason` is `stopped` is a turn whose next trunk request was never
//! sent because the session's stop came first (`serve --stop-after N`): its
//! Nth trunk call was made, or it refilled, since it started. The session
//! ends after it. A log that declares 49 or less and carries it is refused.
//! For a reader of earlier logs, the migration is nothing: no session was
//! told to stop. An `ask` that resumes a turn a carried refill cut names
//! that meditation's `seq` in the carried log, `resumed_meditation_seq`, and
//! how many of its steps rode after the refill, `resumed_turn_steps_kept`,
//! and the sha256 of those steps' messages kept in the recording,
//! `resumed_steps_sha256`: all three or none, and its `text` and `files`
//! are the ask that rode. A log
//! that declares 49 or less and carries them is refused too.
//!
//! v49 (audit 9) logs what an operator's fork was sent: under a set whose
//! operator forks carry the fields route's imperative (v6), a `fork`
//! line's `imperative` is the line sent before its `question`, which stays
//! the operator's own words or the pinned ask, so the message the fork
//! sent is `imperative`, a newline, then `question`. It is carried only by
//! a fork whose `why` is `operator`, and refused in a log that declares 48
//! or less. For a reader of earlier logs, the migration is a reading: a v6
//! operator fork before v49 was sent its set's imperative too, which only
//! `session.start`'s `fork_asks` names.
//!
//! v48 (audit 7) logs the operator's fork as it is queued: a `fork.queued`
//! line, its `question` the one the fork will ask, written when the
//! operator posts a fork while a turn runs, so that a reader of the log --
//! a page reloaded, or a second one -- knows a fork is waiting. The `fork`
//! that fires names that line's `t` as its `queued_at`, with the same
//! question; a v48 `queued_at` naming no unnamed `fork.queued` line is
//! refused. One whose turn ended with no trunk answer to cut at is refused
//! `not-a-source` at the gap, one where a meditation has followed that
//! answer `not-on-the-trunk`, and one the session ended before is never
//! named. It is refused in a log that declares 47 or less. For a reader of
//! earlier logs, the migration is nothing: a v46 or v47 fork's `queued_at`
//! is the moment it was posted, as before.
//!
//! v47 (N2) makes a move at the turn's next request boundary: a
//! `meditation` whose `reason` is `phase` -- the move the model accepted to
//! meditate into -- may refill under the running turn, as a `window` one may
//! since v7, the turn's exchange riding after the refill. A log that declares
//! 46 or less still refuses one under a turn. For a reader of earlier logs,
//! the migration is nothing: none refilled under a turn.
//!
//! v46 (N4) queues the operator's fork posted while a turn runs: a
//! `fork` line's `queued_at` is when the operator posted it, a count of
//! milliseconds on the line's own clock, never greater than the line's
//! `t` (the line itself is when it fired). It is carried only by an
//! operator's fork that waited for the turn: fired at the next request
//! boundary, `timing` `during_turn` and `cut` at the step's last
//! `tool_call`, or at the gap. It is refused in a log that declares 45
//! or less, and on any other fork. For a reader of earlier logs, the
//! migration is nothing: no fork was queued.
//!
//! v45 (N3, the maintainer's ruling of 2026-11-11) carries the operator's
//! asks through a refill: a `meditation` line's `asks` is the section of the
//! refill, after the render and any `outputs`, holding every ask the refill
//! compacts away, verbatim and in the order asked -- present exactly when it
//! carried one. It is refused in a log that declares 44 or less. For a reader
//! of earlier logs, the migration is nothing: their refills carried none.
//!
//! v44 withdraws a chip that can no longer be accepted: a `suggestion`
//! line's `outcome` may be `withdrawn`, logged when a refill has followed
//! the step the shadow would fork at, or a tangent's close has taken it off
//! the trunk, so that what the log offers is what the `suggestion` command
//! admits. It is refused in a log that declares 43 or less, and on a
//! `correction` line. For a reader of earlier logs, the migration is
//! nothing: no session declared one.
//!
//! v43 (#1094) names the tools of a fork's calls that ran nothing: a
//! `fork.settled` line's `not_run_tools` is the tool each such call named,
//! in call order, where v8 to v42 wrote only their count as `not_run`.
//! `not_run_tools` is required from v43 -- the validator enforces it, the
//! schema declaring it optional because `fork.settled` is older than the
//! key -- and is `[]` when every call ran. A log that declares 42 or less
//! and carries it is refused, and so is one that declares 43 or more and
//! carries `not_run` or lacks `not_run_tools`. For a reader of earlier logs,
//! the migration is nothing: their `not_run` reads as written.
//!
//! v42 (#1050) carries a note's check: a `patch` entry's `confirms`
//! names the entry an `observed` note checks against tool output (c4's
//! `confirms`). It is refused in a log that declares 41 or less. For a
//! reader of earlier logs, the migration is nothing.
//!
//! v41 (#1050) carries the operator's corrections: a `patch.refused` line
//! may name what a refused supersede would have written (`text`) and the
//! model's reason (`why`), for the chip that offers it; a `correction` line
//! answers that chip -- `accepted`, naming the entry the change wrote or
//! ruled on, `rejected` or `unanswered`; and the commands `correction` and
//! `retire-entry`, with the refusal `not-the-operators`, arrive. Each is
//! refused in a log that declares 40 or less. For a reader of earlier logs,
//! the migration is nothing.
//!
//! v40 (#1050) carries a wrap that keeps nothing: `wrap.accepted` and
//! `wrapped` may name no `entry`, the trunk carrying Qwen Code's
//! `[Old tool result content cleared]` in the result's place. A line with no
//! `entry` is refused in a log that declares 39 or less. For a reader of
//! earlier logs, the migration is nothing.
//!
//! v39 (#1050) carries where working memory's words came from: a
//! `patch` entry's `authority` may be `user-stated`, a note whose quote was
//! found in the user's ask and not the turn's tool output; and an operator's
//! keep names what it kept from in its entry's `kept_from` -- `ask`,
//! `tool-result` or `answer`. Both are refused in a log that declares 38 or
//! less. For a reader of earlier logs, the migration is nothing.
//!
//! v38 (#1050) changes no line: it marks what a session sent the model in
//! a phase. The phase tool's `to` is an enum of `session.start`'s `phases`,
//! with `to` and `reason` described, and a refill's ground rules close with
//! the sentence naming the phase's moves; a log of 37 or less rebuilds the
//! fixed tool and the rules alone. For a reader of earlier logs, the
//! migration is nothing.
//!
//! v37 (#1038) carries the operator's keep by anchors: its refusal
//! `anchor-not-unique`, a start or end anchor found more than once in the
//! line it names. It is refused in a log that declares 36 or less. And a
//! fork in the operator's own words now writes `ask: operator-text`, where
//! it wrote `generic`: `ask` is text, so no reader changes. For a reader
//! of earlier logs, the migration is nothing.
//!
//! v36 (#1037) carries the operator's reasons, and what the operator-entry
//! guard refused. An `operator.note` line holds the note the operator gave
//! a gesture -- `fork`, `keep`, `wrap`, `suggestion`, `edit-entry`,
//! `ratify-phase`, `start-phase`, `propose-phase` or `move-phase` -- logged
//! immediately before that gesture's outcome, as an idle gap is: its
//! `command`, and its `note`. A refused gesture's note is not logged. And a
//! `fork.settled` line's `passed_over` may say `guarded`: a field whose
//! patch the operator-entry guard refused, its text as written. Each is
//! refused in a log that declares 35 or less. For a reader of earlier logs,
//! the migration is nothing: no session wrote them.
//!
//! v35 (#1030) carries the operator's wrap, the one rewrite of the trunk
//! between meditations (#553's exception, for the operator alone). The
//! command `wrap` names a tool result on the trunk and a span the operator
//! keeps from its text or from an operator's fork's answer cut at it; the
//! span becomes an operator entry, as `keep`'s does, and takes the result's
//! place on the trunk at the next trunk request. A `wrap.accepted` line
//! says it was admitted: the call, the line the span came from and the
//! entry -- the operator's label that the result was too large, kept even
//! when the session ends before the next request. A `wrapped` line says so
//! when the replacement is applied: the turn whose request first carries it, the `tool_call`
//! it replaces, the line the span came from, the entry, the text the trunk
//! now carries, the bytes before and after, the digest of the next trunk
//! request's head before and after, and the tokens from the text in the
//! result's place to the trunk's end, which the server prefills again. A wrap names
//! an earlier `tool_call` that was shown and no other wrap named; its span comes
//! from that call's shown result or from the answer to an operator's fork
//! cut at it, and is in that text; its entry is an earlier operator patch;
//! `bytes_after` is the text's length. Each `wrapped` follows the
//! `wrap.accepted` of its call, source and entry; an accepted wrap with no
//! `wrapped` line was never applied. The command's refusal is
//! `wrapped-already`. Each is refused in a log that declares 34 or less.
//! For a reader of earlier logs, the migration is nothing: no session wrote
//! them.
//!
//! v34 (#1031) offers the shadow warrants' forks to the operator. A
//! `fork.shadowed` line carries `question`, the question its fork would
//! have asked. Under `interview_shadow_offer = "chips"` each is a
//! suggestion the operator answers with the command `suggestion`, and each
//! answer is a `suggestion` line: the `fork.shadowed` line it answers, the
//! outcome (`accepted`, `rejected`, or `unanswered` when the turn moved on
//! or the session ended first) and, accepted, the operator's fork it fired.
//! A suggestion names an earlier `fork.shadowed` line no other suggestion
//! answered; accepted, it names an earlier fork of `why: operator` at the
//! shadow's trunk request, and otherwise none. The command's refusals are `not-a-suggestion` and
//! `answered-already`. Each is refused in a log that declares 33 or less.
//! For a reader of earlier logs, the migration is nothing: no session wrote
//! them.
//!
//! v33 (#1022) records what a fork's answer wrote nothing of. A
//! `fork.settled` line may carry `passed_over`: each region of a
//! fields-route answer that wrote no entry, with why (`untagged`, prose or a
//! tag the grammar does not accept; `declined`; `no-value`; `refused`, an
//! answer the grammar refused whole), the tag as written when it carried
//! one, and the text as written. Any other `why`, an empty list, or the key
//! in a log that declares 32 or less is refused. For a reader of earlier
//! logs, the migration is nothing: no session wrote it.
//!
//! v32 (#1021) carries the operator's gestures and the shadow warrants,
//! under manual first. The commands `keep` (a span of a logged line, kept
//! as the operator's entry) and `fork` (the operator's fork at a step, a
//! tool result or the trunk's end), and their refusals `not-a-source`,
//! `not-in-source`, `no-working-memory`, `not-on-the-trunk` and
//! `not-a-pinned-ask`. A fork's `why` may be `operator`: on `interview`,
//! following the latest turn, at an answered trunk request -- that turn's or
//! an earlier one's -- the latest meditation did not replace, cut, when it
//! names one, at a `tool_call` at or after it; it answers to no gap.
//! And `fork.shadowed`, a fork a shadow warrant would have cut, never sent:
//! its turn, the trunk request at it, the warrant, the trigger and the ask.
//! Each is refused in a log that declares 31 or less. For a reader of
//! earlier logs, the migration is nothing: no session wrote them.
//!
//! v31 (#1016) names who vouches for a self-capture note. Under contract
//! set c3 a `patch`'s entry may carry `authority`: `observed` when the
//! note's evidence quote was found verbatim in what the model observed that
//! turn (its ask and tool output, never its own prose), `self-stated`
//! otherwise. Any other word is refused, and so is the key in a log that
//! declares 30 or less. For a reader of earlier logs, the migration is
//! nothing: no session wrote it.
//!
//! v30 (#971) names several supplied tools. `serve --answer-tool FILE` may
//! be given more than once, each tool declared in the order given, and
//! `session.start` names each file's sha256 in that order as the list
//! `answer_tools_sha256`, where v29 wrote one `answer_tool_sha256`. A log
//! that declares 29 or less and carries the list is refused, and so is one
//! that declares 30 or more and carries v29's key. For a reader of v29
//! logs, the migration is nothing: their `answer_tool_sha256` is a list of
//! one.
//!
//! v28 (#948) names a rerooted carry. A carried session runs in a worktree
//! of its own, and the carried text -- the refilled trunk and the working
//! object -- named the first session's. Every occurrence of the first
//! session's worktree root in it is replaced, mechanically, with the new
//! session's, and `carried_from` says so: `rerooted`, how many occurrences
//! were replaced (0 when the runner rerooted it and nothing named the old
//! root), with `rerooted_trunk_sha256` and, when an object crossed,
//! `rerooted_object_sha256`, the digests of the text as the session started
//! from it (the kept digests stay beside them). Neither root is named: they
//! are paths. A log that declares 27 or less and carries them is refused.
//! For a reader of earlier logs, the migration is nothing: no carry was
//! rerooted.
//!
//! v27 (#948) names a delivery variant. A carried session started from a
//! trunk other than the one its meditation kept -- the same notes delivered
//! another way, for the delivery screen -- names that trunk's sha256 as
//! `carried_from.variant_sha256`, beside the kept trunk it is a variant of.
//! A session whose phase tool's description was supplied names the text's
//! sha256 as `phase_tool_description_sha256` on `session.start`. A log that
//! declares 26 or less and carries either is refused. For a reader of
//! earlier logs, the migration is nothing: every session sent the trunk its
//! carry kept, and the pinned description.
//!
//! v26 (#948) carries the worktree. A `meditation` names a snapshot of the
//! session's worktree kept in the recording, `worktree_sha256`: a manifest of
//! every file by its path and sha256, each file kept by digest. A session
//! carried from it restores that worktree, and its `carried_from` names the
//! snapshot it restored, `worktree_sha256`, and where it came from,
//! `worktree_from`: `meditation`, or `given` for one supplied beside a log
//! written before v26. A log that declares 25 or less and carries either is
//! refused. For a reader of earlier logs, the migration is nothing: no
//! worktree crossed.
//!
//! v25 (#932) names a run's batch: `run.batch`, an id the runner draws
//! once per invocation, 16 hex digits, the same on every run of the batch
//! and on a void attempt's re-run at its slot. It is part of what the head
//! nonce is drawn from, so two batches of one manifest send different
//! nonces, and a run's nonce still re-derives from its `run` alone. A log
//! that declares 24 or less and carries it is refused. For a reader of
//! earlier logs, the migration is nothing: their nonces were drawn without
//! one, so two batches of one manifest shared them.
//!
//! v23 (#942) names an empty refill: a `meditation` that refilled from an
//! empty working memory, carrying nothing (`meditation_empty = "refill"`),
//! says `empty: true`. A log that declares 22 or less and carries it is
//! refused. For a reader of earlier logs, the migration is nothing: before
//! v23 a declared meditation over an empty working memory was refused.
//!
//! # A torn final line
//!
//! A writer killed mid-write leaves the start of an event with no line break
//! after it. [`read`] sets that one torn FINAL line aside and counts it
//! (`torn: 1`); the log's truth ends at the last complete event (#230). A
//! torn line anywhere else is refused, as any line no version reads is.
//!
//! The draft is `diet/drive/plans/r2c-proposal.md`, D4, as ruled on #117:
//! names from a ruling first, then the record, then the drive's own tags. A
//! cancelled call is `cancelled`, never a `response`; the drive's rejected,
//! failed and crashed calls are one `request.failed` with a reason, because
//! the record's `rejected` means something else. References are the `seq` of
//! the `request` they answer -- an identifier the log issues, not one anybody
//! invents.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use pest::Parser;
use pest_derive::Parser;

use super::record::json::{self, Value};
use super::record::vocabulary;

#[derive(Parser)]
#[grammar = "../formats/record/grammar.pest"]
#[grammar = "../formats/log/grammar.pest"]
#[grammar = "../formats/number.pest"]
struct LogParser;

/// The version this module writes, as `session.start` states it.
pub const VERSION: i64 = 61;

/// Every version this module reads.
pub const READS: &[i64] = &[
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
    26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49,
    50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61,
];

/// The version a change of model arrived in (#1182): its line, its command
/// and its refusals, and a `fork`'s `model`.
const CHANGED_MODEL: i64 = 54;

/// The version a session that goes on from another's end arrived in.
const RESUMED_IN: i64 = 55;

/// The version that carries the commands the operator runs: their lines and
/// their tags, and a `notice`'s `shell`.
const SHELL: i64 = 56;

/// The version a change of effort arrived in (#1182): its line, its command
/// and its refusal.
const CHANGED_EFFORT: i64 = 57;

/// The version in which a carried session names what stood beside its
/// conversation (#1209), and a wrap holds after a tangent's close (#1214).
pub(crate) const BESIDE_A_CARRY: i64 = 58;

/// The version the tools of MCP servers arrived in (#1184): a start's
/// `mcp_servers`, the line of a server that stopped, and the refusal of a call
/// to it.
const MCP: i64 = 60;

/// The version in which a refused request says that its images were why.
const IMAGE_REFUSED: i64 = 60;

/// The version in which an operator's approval has no `why` (#1251).
const NO_WHY: i64 = 61;

/// Why a line that leaves out what an earlier session had is refused in a
/// session that goes on from none.
const EARLIER_OF_NONE: &str = "left out of an earlier session, and this one goes on from none";

/// The version in which a turn can be taken back, and a line says which files
/// a turn changed (#1180).
const UNDO: i64 = 59;

/// How recent an input event must be, at the moment a turn settles, for the
/// person to count as already present: `notice` is then zero (Q4 (a), ruled
/// on #117, comment 5883557987). Declared here so the fold can name it and a
/// later session can change it as data rather than as a reading.
pub const PRESENCE_WINDOW_MS: u64 = 2000;

/// The most bytes of one output stream of a command that a file holds, from
/// the stream's beginning. A `tool_call` whose streams have more bytes than
/// its file, which has as many as this, is one of whose output the recording
/// holds the beginning. Declared here so that the page can say so.
pub const OUTPUT_FILE_MOST: u64 = 256 * 1024 * 1024;

/// The most bytes that the output file of a background command may have. One
/// that has more is stopped, and its `background.ended` is `cancelled` and
/// names a larger file. Declared here so that the page can say why.
pub const BACKGROUND_OUTPUT_MOST: u64 = 1024 * 1024 * 1024;

vocabulary! {
    /// What each line is.
    Kind {
        /// The session opened. The first line, and only the first.
        SessionStart => "session.start",
        /// An ask was admitted, and a turn begins on it.
        Ask => "ask",
        /// The session's state moved.
        Settlement => "settlement",
        /// A call was made to the model.
        Request => "request",
        /// A command was refused.
        Refused => "refused",
        /// A piece of a call's answer arrived.
        Delta => "delta",
        /// A stop was asked for a turn's call.
        StopAsked => "stop.asked",
        /// A call answered.
        Response => "response",
        /// A call was stopped.
        Cancelled => "cancelled",
        /// A call ended without an answer: refused by the server, failed, or
        /// its thread crashed.
        RequestFailed => "request.failed",
        /// A turn is over.
        TurnSettled => "turn.settled",
        /// A person's idle gap after a settled turn, as the surface measured
        /// it (Q4, ruled on #117 2026-09-27).
        IdleGap => "idle.gap",
        /// The server's count of a call's prompt prefilled so far (v1).
        Progress => "progress",
        /// A call the model made, and what became of it (v3).
        ToolCall => "tool_call",
        /// A side call off the trunk's warm tail, in the gap after a settled
        /// turn, under the regimen's warrant (v5, #374).
        Fork => "fork",
        /// How a fork ended (v5, #374).
        ForkSettled => "fork.settled",
        /// One entry a fork's answer patched into working memory (v5, #374).
        Patch => "patch",
        /// The trunk refilled from working memory (v6, #493).
        Meditation => "meditation",
        /// Forks' patches delivered at the tail of a trunk request (v7, the
        /// fork delivery lever).
        Delivered => "delivered",
        /// Archived items recalled at the tail of a trunk request (v7, #566).
        Recalled => "recalled",
        /// The operator flagged a working-memory entry (v7, #150).
        Flag => "flag",
        /// A meditation held for the operator: an operator change still
        /// unaddressed under `reconcile_gate = "refuse"` (v7, #150).
        MeditationHeld => "meditation.held",
        /// A model's patch refused: its target is the operator's (v7, #150).
        PatchRefused => "patch.refused",
        /// A tool result the operator wrapped, replaced on the trunk at the
        /// next trunk request (v35, #1030).
        Wrapped => "wrapped",
        /// The operator's wrap of a tool result, accepted, applied at the
        /// next trunk request (v35, #1030).
        WrapAccepted => "wrap.accepted",
        /// The operator's note on a gesture, before its outcome (v36,
        /// #1037).
        OperatorNote => "operator.note",
        /// The operator's fork posted while a turn runs, queued for the
        /// turn's next request boundary (v48, audit 7).
        ForkQueued => "fork.queued",
        /// The operator's message taken while a turn runs, which the
        /// conversation does not hold yet (v53).
        Steer => "steer",
        /// A held message joined the conversation (v53).
        Steered => "steered",
        /// A held message the conversation never took (v53).
        SteerReturned => "steer.returned",
        /// The operator changed the model that the session asks (v54, #1182).
        ModelChanged => "model.changed",
        /// The level of effort that the session asks for changed (v57, #1182).
        EffortChanged => "effort.changed",
        /// Something the operator said in the session this one goes on from,
        /// which the conversation does not hold (v55).
        AskReturned => "ask.returned",
        /// Something that came from an earlier session is left out of the
        /// conversation from here on (v58, #1214).
        EarlierLeftOut => "earlier.left_out",
        /// A command the operator runs in the project folder, as it starts.
        Shell => "shell",
        /// The operator's command ended.
        ShellEnded => "shell.ended",
        /// An MCP server stopped while the session ran.
        McpEnded => "mcp.ended",
        /// The operator's ruling on the model's phase proposal (v7, #124).
        PhaseRuled => "phase.ruled",
        /// A phase move proposed, by the model or the operator, with the
        /// evidence its ruling is made on (v8, #788).
        PhaseProposed => "phase.proposed",
        /// The model's answer to the operator's phase proposal (v8, #788).
        PhaseAnswered => "phase.answered",
        /// The starting phase the operator chose (v8, #788).
        PhaseStarted => "phase.started",
        /// A tangent opened at the operator's word (v7, #22).
        TangentOpen => "tangent.open",
        /// A tangent closed: its entries disposed and the trunk rolled back
        /// to the fork point (v7, #22).
        TangentClose => "tangent.close",
        /// A self-capture call the model elected, and what it wrote to
        /// working memory (v7, #609).
        Capture => "capture",
        /// The self-capture reminder, as a note after an ask (v7, #609).
        Reminded => "reminded",
        /// A background command ended (v7, #614).
        BackgroundEnded => "background.ended",
        /// What background commands that ended said, delivered after an
        /// ask (v7, #614).
        Notice => "notice",
        /// A running call near its timeout (v7, #613): for the surface's
        /// warning, never the model's.
        TimeoutNear => "timeout.near",
        /// A fork the turn's own self-capture already recorded, screened out
        /// of its gap (v7, #611).
        ForkSkipped => "fork.skipped",
        /// A fork a shadow warrant would have cut, never fired (v32, #1021).
        ForkShadowed => "fork.shadowed",
        /// The operator's answer to a shadow's fork offered as a suggestion
        /// (v34, #1031).
        Suggestion => "suggestion",
        /// The operator's answer to a model's refused change to their entry,
        /// offered as a chip (v41, #1050).
        Correction => "correction",
        /// A phase's ground rules, as a note on an ask (v8, #787).
        PhaseNoted => "phase.noted",
        /// A trunk request's output cap cut below what the window alone
        /// gives it, to what the forks in flight leave of the pool (v8).
        TrunkClamped => "trunk.clamped",
        /// A trunk request held until the forks in flight settled: even its
        /// prompt and the clamp's floor did not fit beside them (v8).
        TrunkWaited => "trunk.waited",
        /// A hosted API's 429 or 529, retried (v13, #555): the next attempt
        /// of the same request, after a wait. Or a refusal of an optional
        /// field, by a server nobody registered: the same request without it,
        /// with no wait.
        RequestRetried => "request.retried",
        /// A scenario runner's grade of an attempt (v18, #942): logged at the
        /// operator's word, never sent to the model.
        Grade => "grade",
        /// A meditation a session that never meditates was asked for and
        /// did not make (v21, #932).
        MeditationSkipped => "meditation.skipped",
        /// A call that waits for the first copy of the project's files (v59,
        /// #1180): for the surface, never the model's.
        FilesAwaited => "files.awaited",
        /// The files that a turn changed (v59, #1180).
        FilesChanged => "files.changed",
        /// The last turn, taken back (v59, #1180).
        TurnUndone => "turn.undone",
    }
}

vocabulary! {
    /// What a turn did to a file that was not there before it, or is not there
    /// after it (v59, #1180).
    FileChange {
        /// It made the file.
        New => "new",
        /// It took the file away.
        Gone => "gone",
    }
}

vocabulary! {
    /// Why an undo leaves a file as it is (v59, #1180).
    FileStays {
        /// It changed after the turn.
        ChangedSince => "changed-since",
        /// It changed while the turn ran, and none of the turn's calls did, or a
        /// command of the operator's ran too.
        NotTheTurns => "not-the-turns",
        /// It changed while none of the turn's calls ran, and one of them changed it
        /// too.
        ChangedMeanwhile => "changed-meanwhile",
        /// The turn brought it here and did not make it.
        Older => "older",
        /// There is no copy of what it was.
        NoCopy => "no-copy",
        /// Something that is not the turn's stands where it was.
        InTheWay => "in-the-way",
        /// It could not be written.
        Unwritable => "unwritable",
        /// Git does not list it: it ignores it, or the file is in a submodule. An
        /// `edit` or a `write` of the turn wrote it, and no copy of it is made.
        Ignored => "ignored",
        /// The same, of a file outside the project folder.
        Outside => "outside",
        /// It changed while a command of the turn ran, or a tool of an MCP server, and
        /// the operator wanted it to stay.
        AsAsked => "as-asked",
    }
}

vocabulary! {
    /// How a background command ended (v7, #614): Qwen Code's words.
    BackgroundStatus {
        /// It exited 0.
        Completed => "completed",
        /// It exited otherwise, or a signal no stop sent ended it.
        Failed => "failed",
        /// A stop ended it: `task_stop`, or the session's end.
        Cancelled => "cancelled",
    }
}

vocabulary! {
    /// How a command of the operator's ended.
    ShellOutcome {
        /// It exited.
        Exited => "exited",
        /// A signal ended it that no stop of the session's sent.
        Killed => "killed",
        /// The operator stopped it, or the session's end did.
        Stopped => "stopped",
        /// It ran for longer than a command may.
        TimedOut => "timed-out",
        /// It could not be run.
        NotRun => "not-run",
    }
}

vocabulary! {
    /// The tool output disposition lever's arrival state (v7, #554): whether
    /// what the model is shown of a tool's output is capped as it arrives.
    ToolOutputState {
        /// Capped at a line and a byte limit, the whole kept by digest.
        Capped => "capped",
        /// Kept whole: the cap turned off.
        Keep => "keep",
    }
}

/// The cap a session's tool outputs arrived under (v7, #554): on the wire,
/// `tool_output` and, when capped, `tool_output_max_lines` and
/// `tool_output_max_bytes`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolOutput {
    /// Capped or kept.
    pub state: ToolOutputState,
    /// The line limit, when capped.
    pub max_lines: Option<u64>,
    /// The byte limit, when capped.
    pub max_bytes: Option<u64>,
}

/// A `session.start`'s cap on tool output, from its three flat keys: the
/// limits present exactly when it is `capped`.
fn tool_output(fields: &Fields<'_>) -> Result<Option<ToolOutput>, String> {
    let state = fields.optional_tag("tool_output", ToolOutputState::from_tag)?;
    let max_lines = fields.optional_count("tool_output_max_lines")?;
    let max_bytes = fields.optional_count("tool_output_max_bytes")?;
    let limited = max_lines.is_some() || max_bytes.is_some();
    match state {
        None if limited => Err(
            "`tool_output_max_lines` or `tool_output_max_bytes` without `tool_output`".to_owned(),
        ),
        None => Ok(None),
        Some(ToolOutputState::Capped) if max_lines.is_none() || max_bytes.is_none() => Err(
            "`tool_output` is `capped` without both `tool_output_max_lines` and \
             `tool_output_max_bytes`"
                .to_owned(),
        ),
        Some(ToolOutputState::Keep) if limited => {
            Err("`tool_output` is `keep` and carries a limit".to_owned())
        }
        Some(state) => Ok(Some(ToolOutput {
            state,
            max_lines,
            max_bytes,
        })),
    }
}

vocabulary! {
    /// The fork delivery lever's state (v7): how a fork's patches reach the
    /// trunk.
    ForkDelivery {
        /// At the next meditation's render only: today's behaviour, the default.
        Meditation => "meditation",
        /// As a note at the tail of the next trunk request, framed as advice.
        Advisory => "advisory",
        /// The same, framed as an instruction.
        Imperative => "imperative",
    }
}

vocabulary! {
    /// Where a meditation's refill put the render (v7, #597).
    RenderPlacement {
        /// Appended to the head's system message: every meditation before #597.
        System => "system",
        /// A user message after the head, which stays as the session sent it.
        Message => "message",
    }
}

vocabulary! {
    /// What a meditation's refill carries of the tool outputs it compacts away
    /// (v7, #553): those in the turns before the kept tail.
    MeditationToolOutputs {
        /// Nothing: today's behaviour, the default.
        Evict => "evict",
        /// A line per output naming its tool, arguments, size and sha256,
        /// the whole saved by digest in the recording.
        Reference => "reference",
        /// The verbatim excerpts the read fork quoted from each output.
        Salient => "salient",
        /// Each output as the trunk had it, after the cap.
        Keep => "keep",
    }
}

vocabulary! {
    /// What a meditation's refill carries in place of the trunk (v16, #936).
    MeditationCarry {
        /// Working memory, rendered: today's behaviour, the default.
        Render => "render",
        /// A compaction summary the model writes with the vote's prompt,
        /// and what Qwen Code puts beside it.
        NativeSummary => "native_summary",
    }
}

impl Default for MeditationCarry {
    /// `render`: today's behaviour.
    fn default() -> Self {
        Self::Render
    }
}

impl Default for MeditationToolOutputs {
    /// `evict`: today's behaviour.
    fn default() -> Self {
        Self::Evict
    }
}

vocabulary! {
    /// How an archive recall matched (v7, #566): the `archive_recall`
    /// lever's states that recall anything.
    RecallState {
        /// By the ask's anchors, matched whole.
        Literal => "literal",
    }
}

vocabulary! {
    /// How a fork's patches reach the trunk before a meditation (v7): the fork
    /// delivery lever's two mid-turn states, each a (b′) framing.
    Framing {
        /// "may be affected ... If it no longer holds, say so; otherwise
        /// carry on."
        Advisory => "advisory",
        /// "is superseded ... Update it now".
        Imperative => "imperative",
    }
}

vocabulary! {
    /// Why a meditation fired (v6, #493): `meditation::Reason`'s words. `serve` writes
    /// `operator`, and `cadence` and `budget` when the regimen declares them
    /// (#520); `phase` is read so that a session that fires it needs no new
    /// version.
    MeditationReason {
        /// The operator declared it.
        Operator => "operator",
        /// The phase graph ratified a transition.
        Phase => "phase",
        /// The declared budget was reached: a share of the context window
        /// (#520).
        Budget => "budget",
        /// The declared cadence came round.
        Cadence => "cadence",
        /// The next trunk request's prompt would not have fit the context
        /// window with room for its output (v7, #617): the automatic meditation,
        /// checked before every trunk request, between a turn's steps too.
        Window => "window",
    }
}

vocabulary! {
    /// What ended an idle gap.
    GapEnd {
        /// An ask was sent.
        Ask => "ask",
        /// A meditation was declared.
        Meditation => "meditation",
        /// A stop was sent.
        Cancel => "cancel",
        /// The session ended.
        End => "end",
    }
}

vocabulary! {
    /// What the session is doing.
    State {
        /// Nothing in flight; an ask is welcome.
        Awaiting => "awaiting",
        /// The trunk is answering.
        Turn => "turn",
        /// The idle-gap work after a settled turn.
        Capture => "capture",
        /// Over.
        Ended => "ended",
    }
}

vocabulary! {
    /// A command a person sent.
    Command {
        /// An ask.
        Ask => "ask",
        /// A stop.
        Cancel => "cancel",
        /// A meditation.
        DeclareMeditation => "declare-meditation",
        /// The end.
        End => "end",
        /// Open a tangent (v7, #22).
        OpenTangent => "open-tangent",
        /// Close the open tangent (v7, #22).
        CloseTangent => "close-tangent",
        /// Move the running command to the background (v7, #614).
        Background => "background",
        /// Rule on the model's pending phase proposal (v7, #124).
        RatifyPhase => "ratify-phase",
        /// The operator corrected a working-memory entry (v7, #150).
        EditEntry => "edit-entry",
        /// The operator flagged a working-memory entry (v7, #150).
        FlagEntry => "flag-entry",
        /// The operator refilled a held meditation anyway (v7, #150's gate).
        RefillAnyway => "refill-anyway",
        /// The operator chose the starting phase (v8, #788).
        StartPhase => "start-phase",
        /// The operator proposed a phase move to the model (v8, #788).
        ProposePhase => "propose-phase",
        /// The operator moved the phase alone (v8, #788).
        MovePhase => "move-phase",
        /// A scenario runner graded an attempt (v18, #942).
        Grade => "grade",
        /// The operator kept a span of a logged line (v32, #1021).
        Keep => "keep",
        /// The operator forked off the trunk (v32, #1021).
        Fork => "fork",
        /// The operator answered a shadow's suggestion (v34, #1031).
        Suggestion => "suggestion",
        /// The operator wrapped a tool result (v35, #1030).
        Wrap => "wrap",
        /// The operator answered a correction's chip (v41, #1050).
        Correction => "correction",
        /// The operator retired an entry of their own (v41, #1050).
        RetireEntry => "retire-entry",
        /// The operator pinned a fact in their own words (v52).
        Pin => "pin",
        /// The operator said something while a turn ran (v53).
        Steer => "steer",
        /// The operator took back what they said before it was sent (v53).
        TakeBack => "take-back",
        /// The operator picked another of the server's models (v54, #1182).
        ChangeModel => "change-model",
        /// The operator asked for another level of effort (v57, #1182).
        ChangeEffort => "change-effort",
        /// The operator ran a command in the project folder.
        Shell => "shell",
        /// The operator stopped a command of theirs.
        StopShell => "stop-shell",
        /// The operator took the last turn back (v59, #1180).
        Undo => "undo",
    }
}

vocabulary! {
    /// Why a command was refused.
    Refusal {
        /// A turn or a capture is in flight.
        InFlight => "in-flight",
        /// The session has ended.
        Ended => "ended",
        /// The turn named has no call in flight.
        NothingInFlight => "nothing-in-flight",
        /// Meditations are not built yet. Readable; no v6 writer writes it.
        MeditationNotBuilt => "meditation-not-built",
        /// Nothing to refill from: no turn has settled, or working memory
        /// holds no entry (v6).
        NothingToMeditate => "nothing-to-meditate",
        /// A meditation asked to move to a phase under no phase graph (v7, #563).
        NoPhaseGraph => "no-phase-graph",
        /// A meditation asked to move to a phase the graph does not declare (v7).
        NotAPhase => "not-a-phase",
        /// A meditation asked to move to the phase the session is in (v7).
        AlreadyInPhase => "already-in-phase",
        /// A meditation asked for a move the graph does not allow from the current
        /// phase (v7).
        NoPhaseEdge => "no-phase-edge",
        /// A stop named a turn older than the latest; or an undo named another
        /// than the last (v59).
        Stale => "stale",
        /// A meditation, or a second tangent, while a tangent is open (v7, #22);
        /// or an undo of a turn before it (v59).
        TangentOpen => "tangent-open",
        /// A close with no tangent open (v7, #22).
        NoTangent => "no-tangent",
        /// A tangent asked of a session that keeps no working memory, or
        /// under an id it cannot take (v7, #22).
        BadTangent => "bad-tangent",
        /// A close whose dispositions name an entry the tangent did not
        /// create, or leave one it did unruled (v7, #22).
        NotTheScope => "not-the-scope",
        /// A move to the background with no command running (v7, #614), or a
        /// stop of a command of the operator's that does not run.
        NothingRunning => "nothing-running",
        /// A phase ruling named no pending proposal (v7, #124): none is
        /// pending, or the call it names is not the one that is.
        NoProposal => "no-proposal",
        /// An edit or flag naming no entry working memory holds (v7, #150).
        UnknownEntry => "unknown-entry",
        /// An edit or flag naming an entry no longer live (v7, #150).
        NotLive => "not-live",
        /// An edit with no content, or a flag with no note (v7, #150).
        Empty => "empty",
        /// An ask while a meditation is held for the operator (v7, #150's gate).
        MeditationHeld => "meditation-held",
        /// A refill-anyway with no meditation held (v7, #150's gate), or a
        /// take-back of a message that is not held (v53).
        NothingHeld => "nothing-held",
        /// An edit that restates an entry working memory holds (v8, #729).
        Restates => "restates",
        /// A move the operator made alone where `operator_unilateral` is off
        /// (v8, #788).
        NotUnilateral => "not-unilateral",
        /// A starting phase chosen after the first ask (v8, #788).
        AlreadyAsked => "already-asked",
        /// The operator's proposal while the model's waits on a ruling (v8,
        /// #788).
        ProposalPending => "proposal-pending",
        /// An ask carrying an image to a substrate served without vision
        /// (v8, #815).
        NoVision => "no-vision",
        /// An ask after the session's `max_api_requests` was reached (v12,
        /// #555): nothing more is sent.
        ApiCap => "api-cap",
        /// A keep naming no line with text to keep from (v32, #1021).
        NotASource => "not-a-source",
        /// A keep whose span is not in the line it names (v32, #1021).
        NotInSource => "not-in-source",
        /// A keep in a session that keeps no working memory (v32, #1021).
        NoWorkingMemory => "no-working-memory",
        /// An operator's fork at a line that the trunk no longer holds, or that
        /// a meditation has followed (v32, #1021).
        NotOnTheTrunk => "not-on-the-trunk",
        /// An operator's fork naming no pinned fork ask (v32, #1021).
        NotAPinnedAsk => "not-a-pinned-ask",
        /// A suggestion's answer naming no shadow offered to the operator
        /// (v34, #1031).
        NotASuggestion => "not-a-suggestion",
        /// A suggestion's answer to a shadow already answered, or logged
        /// unanswered (v34, #1031); or a correction's (v41, #1050).
        AnsweredAlready => "answered-already",
        /// A retire of an entry the operator did not write (v41, #1050).
        NotTheOperators => "not-the-operators",
        /// A wrap of a tool result already wrapped, or waiting to be (v35,
        /// #1030).
        WrappedAlready => "wrapped-already",
        /// A keep by anchors whose start or end anchor is in its line more
        /// than once (v37, #1038).
        AnchorNotUnique => "anchor-not-unique",
        /// Another model asked for in a session that is not on the operator's
        /// own server, and keeps the one it started with (v54, #1182).
        ModelFixed => "model-fixed",
        /// A model that the server's list does not name (v54, #1182).
        NoSuchModel => "no-such-model",
        /// A model with no room for the conversation, in a session that makes
        /// no rebuild with it (v54, #1182).
        TooLong => "too-long",
        /// Another effort asked for in a session that is not on the operator's
        /// own server, and keeps the one it started with (v57, #1182).
        EffortFixed => "effort-fixed",
        /// A command of the operator's in a session that runs none: it has no
        /// project folder.
        NoCommands => "no-commands",
        /// An undo in a session whose log holds no turn (v59, #1180).
        NothingToUndo => "nothing-to-undo",
        /// An undo of a turn before which the conversation cannot be rebuilt
        /// from the log (v59, #1180).
        NotRebuilt => "not-rebuilt",
        /// An undo that would take back files which the operator may have saved, or
        /// that can take none back: it asks them first (v59, #1180).
        AsksFirst => "asks-first",
    }
}

vocabulary! {
    /// Which lane a request was made on.
    Lane {
        /// The canonical session.
        Trunk => "trunk",
        /// A fork's single call off the trunk's warm tail, never appended
        /// to it (v5, #374).
        Interview => "interview",
        /// A meditation's audit (v7, #504): a fork's call, put the dogma's audit
        /// ask over working memory before the refill.
        Audit => "audit",
        /// A meditation's pre-warm (v12, #555): the refilled trunk sent once
        /// with an output cap of one, so its forks read a cache it wrote.
        Warm => "warm",
        /// A meditation's native summary (v16, #936): the history put to
        /// the model under the vote's compaction prompt.
        Summary => "summary",
    }
}

vocabulary! {
    /// What warranted a fork: the regimen's rule, never the model's choice
    /// (v5, #374, ruled at 5985110649).
    Warrant {
        /// The settled turn read a file.
        Read => "read",
        /// The settled turn's ask was marked a scoping question.
        Scoping => "scoping",
        /// A meditation (v7, #504): its audit, on the `audit` lane; or, on
        /// the `interview` lane, the interview it asks before it rebuilds
        /// the context (`meditation_interview`). Never a regimen's interview
        /// warrant.
        Meditation => "meditation",
        /// A step's large output (v8, #783): the EVIDENCE ask.
        Evidence => "evidence",
        /// A step's error, or a surprise in what the model said (v8, #783):
        /// the `GOTCHAS`, `DECISIONS` and `CONSTRAINTS` asks.
        Trouble => "trouble",
        /// Every so many steps (v8, #783): the `OPEN_NEXT` ask.
        Open => "open",
        /// A failed command, or the operator's message (v9, #878): the
        /// `REFUTE_Q` ask, what it shows was wrong of what the model believed.
        Refutation => "refutation",
        /// The operator, at the moment it was needed (v32, #1021): a pinned
        /// ask or the operator's own words, at a step or tool result. Never
        /// a regimen's interview warrant.
        Operator => "operator",
    }
}

vocabulary! {
    /// How a fork ended (v5, #374).
    ForkOutcome {
        /// It answered, and its answer was folded into patches.
        Value => "value",
        /// It answered that it had nothing to record.
        Decline => "decline",
        /// It answered in a shape the fold could not read.
        Unparseable => "unparseable",
        /// Its call stopped at its output cap.
        Truncated => "truncated",
        /// Its call ended without an answer.
        Failed => "failed",
        /// It was stopped.
        Cancelled => "cancelled",
        /// It was never sent (v7, #406): `refused` names why.
        Refused => "refused",
    }
}

vocabulary! {
    /// How the operator answered a shadow's suggestion (v34, #1031).
    SuggestionOutcome {
        /// Accepted: its fork fired as the operator's.
        Accepted => "accepted",
        /// Rejected.
        Rejected => "rejected",
        /// Not answered before the turn moved on or the session ended.
        Unanswered => "unanswered",
        /// Withdrawn unanswered (v44): a refill has followed the step it would
        /// fork at, or a tangent's close has taken it off the trunk, so it could
        /// no longer be accepted. A suggestion's word only; a correction is
        /// never withdrawn.
        Withdrawn => "withdrawn",
    }
}

vocabulary! {
    /// What a patch does to working memory: `object::Patch`'s variants
    /// (v5, #374).
    PatchOp {
        /// A new entry.
        Add => "add",
        /// An entry that replaces an earlier one.
        Supersede => "supersede",
        /// An entry resolved.
        Resolve => "resolve",
        /// An entry retired.
        Retire => "retire",
        /// An entry parked.
        Park => "park",
    }
}

vocabulary! {
    /// Who a head message is from.
    Role {
        /// The standing instruction.
        System => "system",
        /// The person.
        User => "user",
        /// The model.
        Assistant => "assistant",
    }
}

vocabulary! {
    /// Why a call ended without an answer.
    FailReason {
        /// The server refused it.
        Server => "server",
        /// It ran out of time.
        Timeout => "timeout",
        /// The connection failed.
        Transport => "transport",
        /// The thread making it crashed.
        Crashed => "crashed",
        /// The server refused it before any prefill, because the prompt is
        /// longer than its context -- read from the refusal's typed field,
        /// never its message (v1; R3.0's C3).
        ContextOverflow => "context_overflow",
        /// The model refused to answer: a hosted API's `stop_reason`
        /// `refusal` (v7, #555).
        Refusal => "refusal",
        /// Never sent: the session's `max_api_requests` was reached (v12,
        /// #555).
        ApiCap => "api_cap",
    }
}

/// A context overflow's sizes (v7, #616): `prompt_tokens`, `window` and
/// `inferred`, all three or none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Overflow {
    /// The call's prompt, in tokens, as serve sized it: the latest measured
    /// prompt plus the estimate of what was added since (#588).
    pub prompt_tokens: u64,
    /// The engine's context window, in tokens, as serve read it at start.
    pub window: u64,
    /// Whether the overflow was told from the sizes alone -- the prompt and
    /// its output cap reached into the window's margin, and the server's
    /// refusal named no kind -- rather than from the refusal's typed field.
    pub inferred: bool,
}

vocabulary! {
    /// How a turn ended.
    SettleReason {
        /// Answered.
        Final => "final",
        /// Stopped.
        Cancelled => "cancelled",
        /// The tool loop ran out of steps.
        MaxSteps => "max_steps",
        /// Out of time.
        Timeout => "timeout",
        /// Anything else that ended it without an answer.
        Failed => "failed",
        /// Its trunk call stopped at its output cap (v3, #290).
        Capped => "capped",
        /// Its trunk's next request was never sent: the session's
        /// `max_api_requests` was reached (v12, #555).
        ApiCap => "api_cap",
        /// A window meditation under it carries a native summary, and the
        /// summary's request failed or its answer was empty (v16, #936):
        /// the render is never carried in its place.
        SummaryFailed => "summary_failed",
        /// Its trunk's next request was never sent: the session's stop
        /// (`serve --stop-after N`) came first, its Nth trunk call made or
        /// a refill made since it started (v50, #1151). The session ends.
        Stopped => "stopped",
    }
}

vocabulary! {
    /// What became of a call the model made (v3).
    ToolOutcome {
        /// The command ran and exited, or a signal ended it.
        Ran => "ran",
        /// The drive did not run it.
        Refused => "refused",
        /// The command failed under its confinement's policy (#29's I5).
        CommandFailed => "command_failed",
        /// Its outcome never arrived: the turn was cancelled, or the session
        /// ended, mid-command. Or the answer that made it hit its output cap
        /// (its `response` says `capped`), and the drive ran no call of it. A
        /// `shown` then says that the turn went on, and what the model was told
        /// (#1205).
        Cancelled => "cancelled",
    }
}

vocabulary! {
    /// How confined a call's command was: `diet/src/isolation`'s
    /// `Isolation::tag`, word for word (v3).
    Isolation {
        /// Unconfined, declared.
        None => "none",
        /// The sandbox.
        Sandbox => "sandbox",
        /// A virtual machine.
        Vm => "vm",
        /// Not recorded: a placed replay's call, whose confinement the
        /// recording does not say (#297). Not one of the isolation module's
        /// words; a served session may not write it.
        Unrecorded => "unrecorded",
    }
}

vocabulary! {
    /// What a call's command could reach on the network:
    /// `diet/src/isolation`'s `Network::tag`, word for word (v3).
    Network {
        /// Nothing.
        None => "none",
        /// The host's network.
        Host => "host",
        /// Not recorded, as [`Isolation::Unrecorded`] (#297).
        Unrecorded => "unrecorded",
    }
}

vocabulary! {
    /// Why the drive did not run a call (v3, ruled on #297; v4, #388).
    ToolRefusal {
        /// The allowlist does not admit it. Readable; no v4 writer writes
        /// it (#298 point 10).
        NotAllowed => "not_allowed",
        /// The tool loop's step limit was reached.
        MaxSteps => "max_steps",
        /// Its arguments are not what the tool takes.
        Unparsable => "unparsable",
        /// It names a tool the session did not declare.
        UnknownTool => "unknown_tool",
        /// The destructive denylist refuses it (v4). Readable; no v61 writer
        /// writes it.
        Denylist => "denylist",
        /// The operator was asked and said no (v4).
        Declined => "declined",
        /// It names a tool of an MCP server that has stopped.
        ServerGone => "server_gone",
    }
}

vocabulary! {
    /// How far an approval a call ran under reaches (v4, #388): the
    /// operator's choice at the prompt, or none was asked for.
    ApprovalScope {
        /// This call only.
        Once => "once",
        /// Everything, until the session ends. Before v61, every call of the
        /// same shape.
        Session => "session",
        /// Every call of the same shape in the workspace, persisted. Readable;
        /// no v61 writer writes it.
        Workspace => "workspace",
        /// The session started with it allowed: no prompt decided it. Readable;
        /// no v61 writer writes it.
        Preseeded => "preseeded",
        /// The session asks before nothing (v7).
        Off => "off",
    }
}

vocabulary! {
    /// How the engine's identity was established at the start-time check
    /// (v3, ruled on #297 Q4).
    EngineIdentity {
        /// The server's `build_info` named a commit, and it was checked.
        CheckedCommit => "checked_commit",
        /// The server names no commit; its literal `build_info` matched.
        LiteralMatched => "literal_matched",
    }
}

vocabulary! {
    /// Where a served field's value comes from (v7, #509, the duty-of-care
    /// ruling of 2026-10-07).
    FieldProvenance {
        /// Whoever ran the test declared it; the engine did not report it.
        Declared => "declared",
        /// The engine reported it, and the report agreed with the
        /// declaration.
        Corroborated => "corroborated",
    }
}

vocabulary! {
    /// Who wrote a log that a session did not write as it ran (v3, ruled on
    /// #297 at 5976392264). Absent, a session wrote it as it ran.
    Provenance {
        /// A recording placed into the log, replayed rather than served.
        Placed => "placed",
        /// Written by hand, as a fixture is: no session ran it.
        Constructed => "constructed",
    }
}

/// One message of the head the trunk starts from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeadMessage {
    /// Who it is from.
    pub role: Role,
    /// What it says.
    pub content: String,
}

/// What one delta carries: exactly one of the three.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    /// Answer text.
    Text(String),
    /// Reasoning text, from a model that thinks.
    Reasoning(String),
    /// A fragment of a streamed tool call, as the server sent it (v3). The
    /// stream's `type` is not kept: it is always `"function"`.
    ToolCall {
        /// Which call of the response it belongs to.
        index: u64,
        /// The call's id, on its first fragment only.
        id: Option<String>,
        /// The function's name, on its first fragment only.
        name: Option<String>,
        /// This fragment of the arguments text.
        arguments: String,
    },
}

/// What a fork refused for the pool did not fit beside (v8, #782): the
/// window it was sized against, the trunk's prompt in it, the prompts of
/// the forks in flight beside it, and its own prompt, in tokens. Its four
/// keys come together or not at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolRoom {
    /// The pool's window.
    pub window: u64,
    /// The trunk's prompt, resident in it, and since #826 its output cap:
    /// the room its next request is sized into.
    pub trunk: u64,
    /// The prompts of the forks in flight beside it, and since #826 their
    /// output caps.
    pub beside: u64,
    /// The fork's own reservation: its prompt, less the prefix it shares
    /// with the trunk's on a server that declares `served_prefix_shared`
    /// (#797).
    pub prompt: u64,
}

/// The evidence a phase move is proposed with (v8, #788): what the operator
/// rules on, the same numbers on either key's proposal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhaseEvidence {
    /// Trunk steps since the session entered its phase.
    pub phase_steps: u64,
    /// The trunk's tokens added since then.
    pub phase_tokens: u64,
    /// The trunk's tokens added since the latest meditation.
    pub tokens_since_meditation: u64,
    /// The latest meditation was the operator's, with no turn since.
    pub meditated_by_hand: bool,
}

/// The fork ask set a session asks in (v7, #595), by name and digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForkAsks {
    /// The set's name: `dogma::asks`' directory.
    pub name: String,
    /// The set's digest, recomputable from the dogma's manifest; best
    /// effort, so a name read without one is kept.
    pub digest: Option<String>,
}

/// What a `session.start` claims serves it (v3, #292): the regimen's
/// substrate, the registry it was read from, and the engine the start-time
/// check passed. Its four keys come together or not at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubstrateClaim {
    /// The substrate's registry id.
    pub substrate: String,
    /// The sha256 of the registry the id was read from.
    pub registry_sha256: String,
    /// What the start-time check established about the engine.
    pub engine: ClaimedEngine,
}

/// What a substrate claim says of the engine: in v3 to v6, the build the
/// check passed and how; from v7 (#509), each served field and where its
/// value comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClaimedEngine {
    /// `engine_build` and `engine_identity` (v3 to v6).
    Checked {
        /// The `build_info` the engine check passed.
        build: String,
        /// How the engine's identity was established.
        identity: EngineIdentity,
    },
    /// `served` (v7): never empty.
    Served(Vec<ServedField>),
}

/// The template variables a session sends on every request (v7, R1): what
/// reaches the chat template, as sent. At least one is carried.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TemplateKwargs {
    /// `enable_thinking`: whether thinking was requested.
    pub enable_thinking: Option<bool>,
    /// `reasoning_effort`: the level, in the template's own words.
    pub reasoning_effort: Option<String>,
    /// `preserve_thinking`: whether earlier turns' reasoning renders in
    /// history, as the substrate's model convention needs.
    pub preserve_thinking: Option<bool>,
}

/// What a session's regime declares and its requests cannot carry (v7, R1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unsent {
    /// `[reasoning]`'s token budget: no chat template variable carries one.
    pub budget_tokens: u64,
}

/// One of the operator's changes a meditation carried (v7, #150): the entry, and
/// `edit` or `flag`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperatorChange {
    /// The entry: an edit's new entry, or the entry flagged.
    pub entry: String,
    /// `edit` or `flag`.
    pub kind: String,
}

/// One file that a turn changed (v59, #1180).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedFile {
    /// Its path, from the project folder.
    pub path: String,
    /// Whether the turn made it, or took it away.
    pub change: Option<FileChange>,
    /// The lines that came in, and the ones that went out: neither of a file
    /// that is no text.
    pub added: Option<u64>,
    pub removed: Option<u64>,
    /// Whether it changed while a command ran, or a tool of an MCP server, also
    /// where an `edit` or a `write` wrote it too: then the operator may have saved
    /// it, and an undo takes that back as well.
    pub by_command: Option<bool>,
}

/// One file that an undo leaves as it is (v59, #1180).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftFile {
    /// Its path, from the project folder.
    pub path: String,
    /// Why, unless [`UndoneFiles::all_stay`] says it of all of them.
    pub why: Option<FileStays>,
}

/// What an undo did to the project's files (v59, #1180).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UndoneFiles {
    /// The ones that are as they were before the turn, and how many more.
    pub back: Vec<String>,
    pub back_more: Option<u64>,
    /// The ones that stay as they are, and how many more.
    pub left: Vec<LeftFile>,
    pub left_more: Option<u64>,
    /// The commit that the turn left the project at, where that is another than
    /// before it: one that it made, or another branch's. The undo leaves it there.
    pub commit: Option<String>,
    /// The folder that holds each file which the undo changed or took away, as
    /// the turn had left it, by its path.
    pub kept_in: Option<String>,
    /// Why every file stays as it is, in a sentence. `left` has the ones that are
    /// known.
    pub all_stay: Option<String>,
}

/// One region of a fields-route fork answer that wrote nothing (v33,
/// #1022): why, the tag as written when it carried one, and its text as
/// written -- so nothing a fork answers is lost without a record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PassedOver {
    /// One of [`PASSED_OVER_WHYS`]: `untagged`, prose or a tag the grammar
    /// does not accept; `declined`, a decline such as `NONE`, its reason
    /// with it; `no-value`, a tag with nothing after it, or a row that only
    /// repeats its question's example (#20); `refused`, an answer the grammar
    /// refused whole.
    pub why: String,
    /// The tag as written, when the region carried one the grammar read.
    pub tag: Option<String>,
    /// The region's text exactly as written; the whole answer, when refused.
    pub text: String,
}

/// What a [`PassedOver`] region's `why` may say (v33, #1022).
pub const PASSED_OVER_WHYS: &[&str] = &["untagged", "declined", "no-value", "refused", "guarded"];

/// The [`PASSED_OVER_WHYS`] word that arrived in v36 (#1037): a field whose
/// patch the operator-entry guard refused.
pub const PASSED_OVER_GUARDED: &str = "guarded";

/// One item a recall carried (v7, #566): its archive key, the digest of its
/// text, and its score -- under `literal`, how many of the ask's anchors it
/// holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecalledItem {
    /// The archive's key for it.
    pub key: String,
    /// The sha256 of its text.
    pub sha256: String,
    /// Its score.
    pub score: u64,
}

/// One line of a delivered note (v7): the patch it delivers, by its entry
/// and op, and the dogma template it was written with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteLine {
    /// The entry the line names: the voided one for a `supersede`, the
    /// target for a `resolve`, `retire` or `park`.
    pub entry: String,
    /// The patch's op.
    pub op: PatchOp,
    /// The template's dogma name.
    pub template: String,
}

/// A move between two phases of a phase graph (v7, #563): a meditation's move, or
/// one of the graph's allowed transitions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhaseMove {
    /// The phase moved from.
    pub from: String,
    /// The phase moved to.
    pub to: String,
}

/// The phase document a session is in (v8, #787): its name and digest, the
/// moves it lists, and its ground rules as the model is given them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhaseDocument {
    /// The phase's name.
    pub name: String,
    /// The sha256 of the document's bytes.
    pub digest: String,
    /// The moves it lists, in the document's order; empty when none.
    pub transitions: Vec<PhaseOption>,
    /// Its ground rules.
    pub ground_rules: String,
}

/// One move a phase document lists (v8, #787): to which phase, and how it
/// is presented -- `suggested` or `allowed`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhaseOption {
    /// The phase it moves to.
    pub to: String,
    /// `suggested` or `allowed`.
    pub kind: String,
}

/// An MCP server that a session was started with (#1184).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpServer {
    /// Its name, as the operator named it.
    pub name: String,
    /// The name and the version that its program gives for itself.
    pub program: Option<String>,
    pub program_version: Option<String>,
    /// What it offers, or why it did not start.
    pub offers: Result<McpTools, String>,
    /// The last lines that it wrote to its standard error, where it did not
    /// start.
    pub said: Option<String>,
}

/// The tools that an MCP server offers, as a session's requests declare them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpTools {
    /// Their names, in the order the requests declare them.
    pub names: Vec<String>,
    /// What the server calls each of them for a person, in the same order.
    pub titles: Vec<String>,
    /// The sha256 of their definitions, kept in the recording.
    pub sha256: String,
    /// About how many tokens the definitions add to each request.
    pub tokens: u64,
}

/// One instruction file a session's system prompt carries (v7, #559).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstructionFile {
    /// Its path relative to the worktree: never absolute, never a home's.
    pub path: String,
    /// The sha256 of its bytes.
    pub sha256: String,
}

/// One field of the served configuration (v7, #509).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServedField {
    /// The field, by its registry key.
    pub field: String,
    /// The declared value.
    pub value: String,
    /// Where the value comes from.
    pub provenance: FieldProvenance,
    /// What the engine reported, under `corroborated` only.
    pub reported: Option<String>,
}

/// One output stream of a call's command: its text, whole, and its length
/// in bytes beside it, so a reader can size a line before parsing it (v3,
/// ruled on #297 Q3). The count is what the command produced and the text
/// its decoding, lossy where the output is not UTF-8, so the two may
/// differ and the reader does not compare them; it refuses only a count
/// that is `0` beside a text that is not empty, or not `0` beside one that
/// is (ruled at 5975957135). A stream past what a call holds in memory
/// (#734) is its head and tail alone, joined, and the whole is kept in the
/// recording by digest, named on the line's `files`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    /// What it printed.
    pub text: String,
    /// How many bytes the command produced on this stream, which may differ
    /// from the text's length.
    pub bytes: u64,
}

/// The decision a call ran under (v4, #388): its scope, and when an
/// operator decided it, on the line's own clock. A `preseeded` approval was
/// decided by no prompt and carries no `decided_at`; every other scope
/// carries one, never after the line's `t`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approval {
    /// How far it reaches.
    pub scope: ApprovalScope,
    /// When it was decided: milliseconds since the session opened.
    pub decided_at: Option<u64>,
    /// Why the call prompted: the prompting segment's reason, one word of an
    /// open set (ruled at 5982826236). None from v61 on.
    pub why: Option<String>,
}

/// A file a call left, recorded by reference and never inlined (v4, ruled
/// at 5983588924).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedFile {
    /// Where it is, relative to the recording's directory.
    pub path: String,
    /// The sha256 of its bytes.
    pub sha256: String,
    /// Its media type, `type/subtype`.
    pub media_type: String,
    /// How many bytes it is.
    pub bytes: u64,
}

/// Where a resumed turn came from (v50, #1151): the meditation of the
/// carried log that cut it, by its `seq`, and how many of its steps rode
/// after that refill: no line of this log records them, and their messages
/// are kept beside it by `steps_sha256`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resumed {
    /// The `seq` of the meditation in the log the session was carried from.
    pub meditation_seq: u64,
    /// The steps that rode, each an assistant message and its results.
    pub turn_steps_kept: u64,
    /// The sha256 of those steps' messages, kept in the recording as a
    /// trunk is (#1151's re-review): what a reader rebuilds the turn's heads
    /// from.
    pub steps_sha256: String,
}

/// What happened.
// `SessionStart` is the large one, and a log holds one: the size each other
// event carries for it is not worth a box per field (as session's `Event`).
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The session opened.
    SessionStart {
        /// The format version the log declares: one of [`READS`]. A writer
        /// writes [`VERSION`].
        version: i64,
        /// When: milliseconds since the Unix epoch.
        opened: u64,
        /// The model name requests are sent with -- a name, not an identity.
        model: String,
        /// The messages the trunk starts from.
        head: Vec<HeadMessage>,
        /// What serves the session, as the client declares it (v2, #30
        /// D7/N10): its dialect, and its concurrency when declared.
        serving: Option<Serving>,
        /// What the session claims serves it (v3, #292), when it was started
        /// against a regimen.
        claim: Option<SubstrateClaim>,
        /// Who wrote the log, when a session did not write it as it ran (v3).
        provenance: Option<Provenance>,
        /// The tools the session declared to the model, by name, in the
        /// order its requests carry them (v5, #472): what a head is rebuilt
        /// with.
        tools: Option<Vec<String>>,
        /// The `chat_template_kwargs` every request of the session carries
        /// (v7, R1): the reasoning state as it was requested on the wire.
        template_kwargs: Option<TemplateKwargs>,
        /// What the regime declares and no request carries (v7, R1): best
        /// effort in the duty-of-care sense, recorded rather than refused.
        unsent: Option<Unsent>,
        /// Approvals were off for the session (v7, the approval lever's
        /// `none`): `true`, or absent.
        approvals_off: Option<bool>,
        /// The fork delivery lever's state (v7), for a session that forks.
        fork_delivery: Option<ForkDelivery>,
        /// Each lever's state the session runs at (v7, #573), by lever, in
        /// `docs/program.md` §2's words: the record's start row's `levers`,
        /// from the same reading, so the two agree by construction.
        levers: Option<BTreeMap<String, String>>,
        /// Whether a turn's notes ride in its ask's own user message, before
        /// the operator's words (v7, #609): `true` from this build on;
        /// absent, an earlier log's notes followed the ask as messages of
        /// their own.
        notes_in_the_ask: Option<bool>,
        /// Whether a window meditation's compaction of a running turn
        /// persists (v8, #886): `true` from this build on; absent, an
        /// earlier log's compacted steps rejoined the trunk when the turn
        /// settled.
        compaction_persists: Option<bool>,
        /// The commit the serving binary was built from (v8, #757): 40 hex
        /// digits, from the build script, so a run's build is read off its
        /// log rather than typed from memory. With `build_dirty`, or neither.
        build_commit: Option<String>,
        /// Whether that build's tracked files differed from the commit (v8,
        /// #757).
        build_dirty: Option<bool>,
        /// The fork ask set a session that forks asks in (v7, #595): its name
        /// and digest, `fork_asks` and `fork_asks_digest`.
        fork_asks: Option<ForkAsks>,
        /// With thinking on and no `reasoning_effort` sent, the level the
        /// chat template renders by default, as the registry declares it
        /// (v7): what the model was asked for, named.
        reasoning_effort_default: Option<String>,
        /// The phase graph a served session runs under (v7, #563): its
        /// phases, in declared order, and the moves it allows; absent when it
        /// declares none.
        phases: Option<Vec<String>>,
        /// The graph's allowed moves.
        phase_transitions: Option<Vec<PhaseMove>>,
        /// The phase the session opens in: the graph's first. Named so
        /// because recordings placed in older versions carry a `phase` of
        /// their own on this line.
        opening_phase: Option<String>,
        /// The opening phase's document (v8, #787).
        phase_document: Option<PhaseDocument>,
        /// The instruction files the system prompt carries (v7, #559): each
        /// by its path relative to the worktree and its digest. Their text
        /// is in `head`.
        instruction_files: Option<Vec<InstructionFile>>,
        /// The cap tool outputs arrived under (v7, #554), when the session
        /// runs tools.
        tool_output: Option<ToolOutput>,
        /// The default timeout of a `bash` call, in milliseconds (v7,
        /// #613), when the session runs commands; 0 is none. Absent, a
        /// session before #613: no call timed out.
        bash_timeout_ms: Option<u64>,
        /// The roots a scenario's model was shown in place of where it ran
        /// (v8, path-free scenario outputs): each placeholder, with the real
        /// root it stood for. Absent, the model was shown the real paths.
        shown_roots: Option<BTreeMap<String, String>>,
        /// What else a scenario fixed in what its model was shown (v8):
        /// `job_ids`, each background job's id derived from its count, and
        /// `pids`, each background shell's pid shown as 0. The real pid
        /// stays the one the job is stopped by. Absent, both were real.
        scenario_fixed: Option<Vec<String>>,
        /// On a hosted API's session (v11, #555): the registry keys its entry
        /// leaves out of what the API would refuse with a 400, unchecked at
        /// start. Never empty.
        api_unchecked: Option<Vec<String>>,
        /// `none` when the regimen pinned no sampler setting on purpose (v11,
        /// #555): `[sampler] pins = "none"`, on a hosted API or the operator's
        /// own server, whose defaults sampled. Absent, the regimen's pins were
        /// sent.
        sampler_pins: Option<String>,
        /// On a hosted API's session (v12, #555): the requests it may send,
        /// every lane's and every retry.
        max_api_requests: Option<u64>,
        /// On a hosted API's session (v13, #555), or the operator's own
        /// server's: the retries a 429 or 529 is given after its first attempt.
        api_retries: Option<u64>,
        /// Beside it: the longest `retry-after` waited, in seconds, and the
        /// backoff's ceiling.
        api_retry_after_max_seconds: Option<u64>,
        /// Which repeat of which script the session is (v17, #910), when a
        /// repeating runner started it.
        run: Option<Run>,
        /// The rung whose declarations a rehearsal on a canned substrate
        /// ran under (v19, #926); the claim stays the canned one.
        rehearsing_as: Option<String>,
        /// The nonce the head's first line carries (v20, #932), under the
        /// `head_nonce` lever; under a carry, the carried head's (#969).
        head_nonce: Option<String>,
        /// The sha256 of the phase tool's description, when one was supplied
        /// in place of the pinned template (v27, #948).
        phase_tool_description_sha256: Option<String>,
        /// The sha256 of the answer tool's file, when the session declared
        /// one (v29, #971); read in a v29 log, never written: v30 writes
        /// `answer_tools_sha256`.
        answer_tool_sha256: Option<String>,
        /// The sha256 of each supplied tool's file, in the order the tools
        /// are declared, when the session declared any (v30, #971).
        answer_tools_sha256: Option<Vec<String>>,
        /// The session's start from another's meditation (v24, #948): the
        /// first log, the meditation and what it carried.
        carried_from: Option<Box<CarriedFrom>>,
        /// The files the carry restored that lie under the run's sealed paths
        /// (v24, #948), relative to them: a sealed arm whose carry held
        /// source, told apart from memory alone.
        carried_source: Option<Vec<String>>,
        /// The directory the session's commands run in (v55), as the model is
        /// told it: a `~` path under the home directory, never expanded.
        cwd: Option<String>,
        /// The session whose end this one goes on from (v55).
        resumed_from: Option<Box<ResumedFrom>>,
        /// The sha256 of the worktree's files as they stood when the
        /// conversation began (v55), by path to digest, kept in the recording:
        /// what a refill's changed-files line counts from.
        worktree_start_sha256: Option<String>,
        /// The MCP servers that the session was started with, in the order
        /// of their names.
        mcp_servers: Option<Vec<McpServer>>,
        /// The folder that keeps what their tools returned, by its digest,
        /// once a rebuild shows it no longer. The model is told it.
        mcp_results: Option<String>,
    },
    /// An ask was admitted.
    Ask {
        /// The turn it begins, from 1.
        turn: u32,
        /// What was asked.
        text: String,
        /// Whether the operator marked it a scoping question (v5, #374).
        scoping: Option<bool>,
        /// The files the operator attached to it, by reference: sent to the
        /// model as image parts of this message, never inlined here (v5,
        /// #372, ruled at 5989411005).
        files: Option<Vec<RecordedFile>>,
        /// The task it asks, or answers the grade of (v18, #942), as the
        /// scenario's `grade` step names it.
        task: Option<String>,
        /// The turn a carried refill cut, resumed (v50, #1151): this ask is
        /// the one that rode after the kept trunk, its steps sent with it.
        resumed: Option<Resumed>,
        /// The `steer` line it was taken on (v53), when the turn it was sent
        /// during ended before the conversation took it.
        steer: Option<u64>,
    },
    /// The state moved.
    Settlement {
        /// Where it was.
        from: State,
        /// Where it is now.
        to: State,
    },
    /// A call was made.
    Request {
        /// The turn it belongs to.
        turn: u32,
        /// The lane it was made on.
        lane: Lane,
        /// The sha256 of the head of the request as sent: the bytes its
        /// body starts with, as the client hashes them (v2, ruled on #157,
        /// so a live record's request names the prefix it sent). A log from
        /// before #1205 hashed a call's arguments as the model wrote them,
        /// also where they are no JSON object
        /// ([`crate::client::head::Head::logged_as`]).
        head_sha256: Option<String>,
        /// The `seq` of the fork it is the call of, on the `interview` lane
        /// (v5, #374).
        fork: Option<u64>,
        /// The `max_tokens` it was sent with, after the output cap was
        /// clamped to the room left in the context window (v7, #588).
        max_tokens: Option<u64>,
        /// How many forks were in flight beside it, on a trunk request of a
        /// session whose forks run during the turn (v8, #782): what its
        /// `timings` are read against for the decode penalty.
        beside: Option<u64>,
        /// The session's own estimate of its prompt, in tokens (v14, #555):
        /// its messages' text estimated as the session sizes them, with no
        /// pad and nothing measured. What a dry run sums, and what a live
        /// run's `usage.prompt_tokens` can be read against.
        sized_tokens: Option<u64>,
    },
    /// A command was refused.
    Refused {
        /// Which command.
        command: Command,
        /// Why.
        because: Refusal,
        /// What the session was doing.
        during: State,
    },
    /// A piece of an answer.
    Delta {
        /// The `seq` of the `request` it answers.
        request: u64,
        /// What arrived.
        piece: Piece,
    },
    /// A stop was asked.
    StopAsked {
        /// The turn it was asked for.
        turn: u32,
    },
    /// A call answered.
    Response {
        /// The `seq` of the `request` it answers.
        to_request: u64,
        /// The whole answer.
        text: String,
        /// Why the server stopped, as it spelled it, if it said.
        finish_reason: Option<String>,
        /// The whole reasoning, as its deltas streamed it, byte for byte;
        /// absent when none arrived (v1, D4).
        reasoning: Option<String>,
        /// What the server measured of the call, as it reported it (v1, D1).
        timings: Option<Timings>,
        /// The server's token counts, as it reported them, for a dialect
        /// whose server reports no `timings` (v2, ruled on #157).
        usage: Option<Usage>,
        /// Whether the answer stopped at its output cap (v2, #30 D3/N10);
        /// absent when the writer did not say. The server's count of its
        /// tokens may say so where `finish_reason` does not (#1205).
        capped: Option<bool>,
        /// The signature a hosted model signed `reasoning` with (v7, #555):
        /// sent back with it, verbatim.
        reasoning_signature: Option<String>,
        /// Thinking the provider redacted, each block's opaque data (v7,
        /// #555): sent back as it came.
        redacted: Option<Vec<String>>,
    },
    /// A call was stopped.
    Cancelled {
        /// The `seq` of the `request` stopped.
        request: u64,
        /// What arrived before the stop. Never an answer.
        partial: String,
        /// The reasoning that streamed before the stop, beside `partial`
        /// (v3, #291).
        reasoning: Option<String>,
    },
    /// A call ended without an answer.
    RequestFailed {
        /// The `seq` of the `request`.
        request: u64,
        /// Why.
        reason: FailReason,
        /// What the server, the transport or the panic said.
        message: String,
        /// The HTTP status, when the server refused it.
        status: Option<u16>,
        /// What arrived before it ended, when anything did.
        partial: Option<String>,
        /// Its prompt against the context window, when its reason is
        /// `context_overflow` and serve knew the window (v7, #616).
        overflow: Option<Overflow>,
    },
    /// A turn is over.
    TurnSettled {
        /// The turn.
        turn: u32,
        /// How it ended.
        reason: SettleReason,
    },
    /// An idle gap, emitted by the surface once, at the command that is
    /// finally admitted. Integer milliseconds on the surface's monotonic
    /// clock; durations only, never content (Q4, as ruled on #117 in
    /// comments 5883557987 and 5885438738).
    ///
    /// A refused command ends no gap: the person is still in it, about to
    /// retry. The gap continues, the refusal's span is added to `blocked`,
    /// and the gap is logged once, at the command finally admitted. The gap
    /// measures the person, not the server. The surface's *expectation* of
    /// admission decides only whether an attempt is made; it never decides
    /// whether a gap ends.
    IdleGap {
        /// The `seq` of the `turn.settled` that opened the gap.
        opened_by: u64,
        /// From the settling to the first sign the person is present: an
        /// input event, the settled block entering the viewport after the gap
        /// opened, or a scroll by hand (wheel, touch, pointer, keys -- never
        /// the page's own follow-to-bottom). Zero when an input event came
        /// within [`PRESENCE_WINDOW_MS`] before the settling.
        notice: u64,
        /// From the end of `notice` to the first keystroke or meditation click.
        read: u64,
        /// From the first keystroke to the accepted send or declare.
        compose: u64,
        /// The time the page was hidden, taken out of the phase it
        /// interrupted.
        away: u64,
        /// From the first held or refused attempt to the accepted send. A
        /// held attempt emits nothing itself.
        blocked: u64,
        /// What ended it.
        ended_by: GapEnd,
    },
    /// The server's count of a call's prompt, prefilled so far: one line per
    /// progress frame the server streams, before the call's first delta (v1,
    /// D2; its keys are the frame's own, R3.0's C1).
    Progress {
        /// The `seq` of the `request` it counts.
        request: u64,
        /// Prompt tokens in all.
        total: u64,
        /// Prompt tokens reused from the slot's cache.
        cache: u64,
        /// Prompt tokens processed so far.
        processed: u64,
        /// Milliseconds of prefill so far, by the server's clock.
        time_ms: u64,
    },
    /// A call the model made, written once its outcome is known: every call
    /// leaves exactly one (v3, ruled on #297). Which keys it carries is
    /// [`outcome_keys`]'s.
    ToolCall {
        /// The `seq` of the `request` whose response carried the call.
        request: u64,
        /// The turn.
        turn: u32,
        /// The call's id, as streamed; or the one that the drive gave it,
        /// where the server sent none, or one that an earlier call has. Its
        /// `delta` lines keep what the server sent. A request's calls have
        /// their lines in the order of their `index`.
        id: String,
        /// The function's name.
        name: String,
        /// The arguments text assembled from the streamed fragments, byte for
        /// byte, never parsed. Where it is no JSON object, later requests
        /// carry what can be read of it ([`crate::client::arguments`]).
        arguments: String,
        /// What became of it.
        outcome: ToolOutcome,
        /// The command as the drive asked for it.
        argv: Option<Vec<String>>,
        /// Its working directory, as the runner passed it (v4).
        cwd: Option<String>,
        /// What actually ran, runner and all.
        confined: Option<Vec<String>>,
        /// The confinement it ran under.
        isolation: Option<Isolation>,
        /// The network it had.
        network: Option<Network>,
        /// Its exit status; absent when a signal ended it.
        exit: Option<u64>,
        /// Why it was refused.
        reason: Option<ToolRefusal>,
        /// The sha256 of the confinement policy it failed under.
        policy: Option<String>,
        /// What it printed.
        stdout: Option<Output>,
        /// What it printed on standard error.
        stderr: Option<Output>,
        /// The decision it ran under, when it ran under one (v4).
        approval: Option<Approval>,
        /// The files it left, by reference (v4).
        files: Option<Vec<RecordedFile>>,
        /// The result message this call produced, exactly (v5, #472): what
        /// the next step's head is rebuilt with. The model is given it only
        /// when the step's results reach the trunk: a turn that settles
        /// `failed` or `max_steps` on this step logs it and never sends it.
        shown: Option<String>,
        /// The text this call was recovered from (v7, #560): the block the
        /// model wrote in its answer, when the call was not a native one.
        /// Absent for a streamed call.
        recovered_from: Option<String>,
        /// The background job it started, or was moved into (v7, #614): a
        /// `bash` call that `ran` only.
        background: Option<String>,
        /// The timeout that ended it, in milliseconds (v7, #613): a `bash`
        /// call that `ran` only.
        timeout_ms: Option<u64>,
    },
    /// A side call off the trunk's warm tail (v5, #374).
    Fork {
        /// The lane its call is made on: `interview`.
        lane: Lane,
        /// The settled turn it follows.
        of_turn: u32,
        /// The `seq` of that turn's trunk `request`, whose answer it forks
        /// from.
        at: u64,
        /// What warranted it.
        why: Warrant,
        /// What it asks.
        question: String,
        /// What it saw of the trunk (v7, #567): `last_turn` or `last:N`;
        /// absent is the whole trunk.
        view: Option<String>,
        /// What fired it under the interview cadence (v7, #564): `turn_end`,
        /// or `call:<class>:<id>` -- the router's class of the call and its
        /// id. A gap may hold several forks that carry one, each after the
        /// last settled; absent (a log before #564), the gap's only fork.
        /// A meditation's interview says `meditation:<reason>`, the reason
        /// of the meditation it is asked before.
        trigger: Option<String>,
        /// Which ask of its set it sent (v7, #595): the router kind's tag;
        /// a pinned template's name, lower case (#783); or, from v37,
        /// `operator-text` for the operator's own words (#1038).
        ask: Option<String>,
        /// What its call may do to the trunk's server (v7, #406):
        /// `may-displace-trunk-cache` when it is sent to the trunk's own
        /// server with a prompt that is not the trunk's prefix.
        hazard: Option<String>,
        /// The `seq` of the meditation whose refilled trunk it is cut from (v7): a
        /// meditation's audit at a meditation declared with no turn since the last one,
        /// which reconciles the operator's changes made after that refill.
        /// It names the latest meditation; absent, the fork is cut from its turn's
        /// warm trunk.
        after_meditation: Option<u64>,
        /// The `seq` of the step's last `tool_call` it was cut at, during the
        /// turn (v8, #782): the trunk as it stood after that result.
        cut: Option<u64>,
        /// When it ran (v8, #782): `during_turn`; absent is the gap. Or
        /// `arrival` (v10, #904): cut as the operator's message arrived, at
        /// that `ask` (`at` names its seq), before the turn's first trunk
        /// `request`, which waits for it.
        timing: Option<String>,
        /// The `fork_view` the regimen declared that a cut during the turn
        /// overrode (v8, #782): such a fork sees the whole trunk at the cut,
        /// its warm prefix.
        view_overridden: Option<String>,
        /// The tokens of the pool a fork cut during the turn reserved (v8,
        /// #797): its prompt, less the prefix it shares with the trunk's
        /// when [`Self::Fork::prefix_shared`]. Written with it on every cut
        /// fork.
        reserved: Option<u64>,
        /// Whether a cut fork's prefix was counted as shared with the
        /// trunk's (v8, #797): the trunk's server declares
        /// `served_prefix_shared`, and the fork sends from the trunk's own
        /// server.
        prefix_shared: Option<bool>,
        /// Which chunk of its meditation's audit it asks over, from 1 (v8):
        /// a meditation's audit only, written at every
        /// `meditation_audit_concurrency`. Chunks of one audit may run beside
        /// each other; the gate's re-ask over the notes left carries none.
        chunk: Option<u64>,
        /// The live notes a refutation interview offered, by id (v9, #878):
        /// those most like its trigger's text, in that order; on every
        /// refutation fork, empty when no note was live. Or the rows a
        /// meditation's interview showed, by id, in the order its ask
        /// numbered them, which is what a `drop N` in its answer names; on
        /// every such fork, empty when no row was kept.
        offered: Option<Vec<String>>,
        /// When the operator posted it, on the line's own clock, never after
        /// its `t` (v46, N4): an operator's fork posted while a turn ran,
        /// which waited for the next request boundary or the gap. Absent, it
        /// fired as it was posted.
        queued_at: Option<u64>,
        /// The line sent before `question` (v49, audit 9): an operator's
        /// fork under a set whose operator forks carry the fields route's
        /// imperative (v6). Absent, `question` was sent alone.
        imperative: Option<String>,
        /// The model it asked (v54, #1182), when that is not the session's: a
        /// meditation's interview that the present model's window could not
        /// hold, asked of the one that read the conversation before the
        /// change.
        model: Option<String>,
    },
    /// How a fork ended (v5, #374).
    ForkSettled {
        /// The `seq` of the fork.
        fork: u64,
        /// How.
        outcome: ForkOutcome,
        /// Why a fork settled `refused` was never sent (v7, #406): `pool`,
        /// its prompt and tail not fitting the window. Present exactly when
        /// the outcome is `refused`.
        refused: Option<String>,
        /// What the fork's answer wrote after its last field, past a blank
        /// line (v7, levers run A): read and recorded as no entry, and kept
        /// here so it is seen.
        trailer: Option<String>,
        /// What a fork refused for the pool did not fit beside (v8, #782).
        pool: Option<PoolRoom>,
        /// How many calls the fork made that ran nothing (v8 to v42, #806):
        /// every call but a record tool's (`update_record`, `resolve_entry`),
        /// each on its `tool_call` line; absent when it made no such call.
        /// Read from a log that declares 42 or less; v43 writes
        /// `not_run_tools` in its place.
        not_run: Option<u64>,
        /// The tool each call the fork made that ran nothing named, in call
        /// order (v43, #1094): the calls v8's `not_run` counted. Required
        /// from v43 -- the validator enforces it -- and written `[]` when
        /// every call ran; `None` only on a line from a log that declares 42
        /// or less.
        not_run_tools: Option<Vec<String>>,
        /// Each region of a fields-route answer that wrote nothing, its text
        /// as written (v33, #1022); empty, and absent from the line, when
        /// every region wrote or there was no such answer.
        passed_over: Vec<PassedOver>,
    },
    /// One entry a fork's answer patched into working memory (v5, #374).
    Patch {
        /// The `seq` of the fork whose answer made it; absent for a patch the
        /// trunk made itself (v7, #609), which names its `lane` instead.
        fork: Option<u64>,
        /// The lane that made it, when no fork did (v7): `self-capture`.
        lane: Option<String>,
        /// What it does.
        op: PatchOp,
        /// The entry.
        entry: PatchEntry,
        /// The id of the entry it replaces, exactly when `op` is
        /// `supersede`.
        supersedes: Option<String>,
        /// The tangent it was made under (v7, #22), when one was open.
        tangent: Option<String>,
        /// Why the entry it voided or retired went (v8, #812): a fork's
        /// `SUPERSEDE: <id> — <reason>`. Only on a `supersede` or a
        /// `retire`.
        reason: Option<String>,
        /// What showed the entry a `supersede` voids wrong (v9, #878).
        refuted: Option<Refuted>,
        /// Whether the entry came with the session this one goes on from
        /// (v55): `true`, or absent. Only on an `add` before the first ask,
        /// its `lane` the one that wrote it there.
        carried: Option<bool>,
    },
    /// Forks' patches delivered to the trunk (v7, the fork delivery lever):
    /// one note at the tail of turn `turn`'s first request, after its ask,
    /// which stays on the trunk.
    Delivered {
        /// The turn whose request carried it.
        turn: u32,
        /// The framing every line used.
        framing: Framing,
        /// The note as sent: one line per patch.
        text: String,
        /// Each line, in order: the patch it delivers and the template it
        /// was written with.
        lines: Vec<NoteLine>,
    },
    /// A meditation a session under compaction depth `none` was asked for
    /// and did not make (v21, #932): never meditates.
    MeditationSkipped {
        /// The latest turn when it was asked for.
        at_turn: u32,
        /// What asked for it.
        reason: MeditationReason,
        /// The phase it named, which the session moved to with no refill.
        to: Option<String>,
    },
    /// A scenario runner's grade of an attempt (v18, #942), at the
    /// operator's word: never sent to the model.
    Grade {
        /// The turn graded.
        turn: u32,
        /// The task, as the scenario's `grade` step names it.
        task: String,
        /// Which attempt, from 1.
        attempt: u64,
        /// How many attempts the task is given: `attempt` is at most it.
        attempts: u64,
        /// Whether the check found it right.
        right: bool,
        /// The check ran out of time, and the attempt is wrong: `true`, or
        /// absent.
        timed_out: Option<bool>,
        /// The sha256 of the check command's text.
        check_sha256: String,
    },
    /// The operator flagged an entry (v7, #150): a note on it, kept until a
    /// meditation addresses it. The entry is unchanged.
    Flag {
        /// The latest turn when it was flagged; 0 before the first.
        turn: u32,
        /// The entry flagged.
        entry: String,
        /// The operator's note.
        note: String,
    },
    /// A meditation held for the operator (v7, #150's gate): under
    /// `reconcile_gate = "refuse"` an operator change was still unaddressed
    /// after the reconciling audit and its one re-ask, so the trunk was not
    /// refilled. The operator edits and meditations again, or refills anyway.
    MeditationHeld {
        /// The latest turn, settled, which the meditation follows.
        at_turn: u32,
        /// What fired the meditation.
        reason: MeditationReason,
        /// The entries whose changes no answer addressed, by the rule on
        /// `meditation`'s `unaddressed` (v8, #748).
        unaddressed: Vec<String>,
    },
    /// A model's patch refused (v7, #150): its target is an entry the
    /// operator wrote, which changes only by the operator. The fold went on.
    PatchRefused {
        /// The fork whose answer made it, when one did.
        fork: Option<u64>,
        /// The lane that made it, when no fork did.
        lane: Option<String>,
        /// What it would have done.
        op: PatchOp,
        /// The entry it targeted.
        entry: String,
        /// Why: `operator-entry`.
        reason: String,
        /// What a refused supersede would have written (v41, #1050): what its
        /// correction's chip shows.
        text: Option<String>,
        /// The model's reason for the change, when it gave one (v41, #1050).
        why: Option<String>,
    },
    /// Archived items recalled (v7, #566): one note after turn `turn`'s
    /// ask, at the tail of its first request, which stays on the trunk.
    Recalled {
        /// The turn whose request carried it.
        turn: u32,
        /// How it matched.
        recall: RecallState,
        /// The note as sent.
        text: String,
        /// Each item it carries, in rank order.
        items: Vec<RecalledItem>,
    },
    /// A background command ended (v7, #614): its job, how, its exit
    /// status when it exited, and its output, kept whole by digest.
    BackgroundEnded {
        /// The job's id, as its `tool_call`'s `background` names it.
        job: String,
        /// How it ended.
        status: BackgroundStatus,
        /// Its exit status, when it exited.
        exit: Option<u64>,
        /// Its output, kept in the recording by digest.
        files: Option<Vec<RecordedFile>>,
    },
    /// A running `bash` call near its timeout (v7, #613): the surface may
    /// warn the operator, who can move it to the background (#614). Never
    /// sent to the model.
    TimeoutNear {
        /// The `seq` of the request whose response carried the call.
        request: u64,
        /// The call's id.
        call: String,
        /// The timeout it runs under, in milliseconds.
        timeout_ms: u64,
    },
    /// What ended background commands said, as one note after turn
    /// `turn`'s ask, at the tail of its first request, which stays on the
    /// trunk (v7, #614).
    Notice {
        /// The turn whose request carried it.
        turn: u32,
        /// The note as sent.
        text: String,
        /// The command of the operator's that it tells of, by the `seq` of
        /// its `shell` line.
        shell: Option<u64>,
    },
    /// The operator's ruling on the model's pending phase proposal (v7,
    /// #124): `meditation`, a meditation that moves to `to`; `continue`, the phase moved
    /// to `to` with the trunk kept; `stay`, declined.
    PhaseRuled {
        /// The id of the `propose_phase_transition` call it rules on; absent
        /// on the operator's move alone (v8, #788).
        call: Option<String>,
        /// Who made the move (v8, #788): `operator`, alone, or `model`,
        /// accepting the operator's proposal. Absent, the operator ruling on
        /// the model's proposal, as v7.
        by: Option<String>,
        /// `meditation`, `keep` (v7's `continue`) or `stay`.
        choice: String,
        /// The phase the session was in; absent before any.
        from: Option<String>,
        /// The phase proposed.
        to: String,
        /// The document of the phase the session is in after the ruling
        /// (v8, #787), on a `meditation` or `continue`.
        phase_document: Option<PhaseDocument>,
    },
    /// A phase move proposed (v8, #788): by the model, through its
    /// `propose_phase_transition` call `call`, or by the operator; from the
    /// phase the session is in to `to`, with the evidence the other key
    /// rules on.
    PhaseProposed {
        /// `model` or `operator`.
        by: String,
        /// The model's call; absent on the operator's proposal.
        call: Option<String>,
        /// The phase the session is in; absent before any.
        from: Option<String>,
        /// The phase proposed.
        to: String,
        /// Why, in the model's words.
        reason: Option<String>,
        /// Whether the operator's proposal moves through a meditation.
        meditate: Option<bool>,
        /// The evidence: the phase's steps and tokens, the tokens since the
        /// latest meditation, and whether the operator just meditated.
        evidence: PhaseEvidence,
    },
    /// The model's answer to the operator's phase proposal (v8, #788),
    /// through its `propose_phase_transition` call `call`.
    PhaseAnswered {
        /// The model's call.
        call: String,
        /// Whether it accepted.
        accepted: bool,
        /// Why, in the model's words.
        reason: Option<String>,
    },
    /// A trunk request's output cap cut to what the forks in flight leave
    /// of the pool (v8): below what the window alone gives it. Every job is
    /// counted as the engine holds it, in whole chunks and two more.
    TrunkClamped {
        /// The turn.
        turn: u32,
        /// The cap the window alone gives the request.
        window_cap: u64,
        /// The cap it is sent with.
        cap: u64,
        /// The forks in flight beside it, `f/<seq>`.
        forks: Vec<String>,
    },
    /// A hosted API's 429 or 529, retried (v13, #555): logged before the
    /// next attempt of `request` is sent, which counts against the session's
    /// `max_api_requests` as the first did. On a server nobody registered, the
    /// same, and a 400 or 422 that refused an optional field, sent again
    /// without it (`crate::client::compatible`). An image can be refused with a
    /// 404, a 415 or a 500 too.
    RequestRetried {
        /// The `request` retried.
        request: u64,
        /// The refused attempt's HTTP status: 429 or 529, or one of a refusal.
        status: u16,
        /// Its `retry-after`, in seconds, when it sent one.
        retry_after: Option<u64>,
        /// Which retry: 1 for the second attempt.
        attempt: u64,
        /// How long the next attempt waits, in milliseconds.
        wait_ms: u64,
        /// What the server said, where it refused an image in the request (v60).
        /// Words go from here on in the place of each one that came since the
        /// model's last answer, and of every one where none had.
        image_refused: Option<String>,
    },
    /// A trunk request held until the forks in flight settled (v8): its
    /// prompt and the clamp's floor did not fit beside them. Logged before
    /// the request, once it fits.
    TrunkWaited {
        /// The turn.
        turn: u32,
        /// The forks it waited on, `f/<seq>`.
        forks: Vec<String>,
        /// How long it waited, in milliseconds.
        wait_ms: u64,
        /// The cap the window alone gives the request.
        window_cap: u64,
        /// The cap it is sent with.
        cap: u64,
    },
    /// The starting phase the operator chose before the first ask (v8,
    /// #788).
    PhaseStarted {
        /// The phase.
        phase: String,
        /// Its document.
        phase_document: Option<PhaseDocument>,
    },
    /// A phase's ground rules, as a note on turn `turn`'s ask (v8, #787):
    /// the session entered the phase with no meditation to carry them in
    /// the system prompt.
    PhaseNoted {
        /// The turn whose request carried it.
        turn: u32,
        /// The note as sent.
        text: String,
    },
    /// The operator's wrap of a tool result, accepted (v35, #1030): applied
    /// at the next trunk request, when a `wrapped` line says so, or never.
    WrapAccepted {
        /// The `seq` of the `tool_call` whose result it wraps.
        call: u64,
        /// The `seq` of the line the span came from: the call itself for a
        /// wrap with no span.
        from: u64,
        /// The operator entry that holds the span; absent for a wrap with no
        /// span, which keeps nothing (v40, #1050).
        entry: Option<String>,
    },
    /// The operator's note on a gesture (v36, #1037), logged immediately
    /// before the gesture's outcome.
    OperatorNote {
        /// The gesture it is the reason for.
        command: Command,
        /// The note, as the operator wrote it.
        note: String,
    },
    /// The operator's fork posted while a turn runs (v48, audit 7), queued
    /// for the turn's next request boundary: the `fork` that fires names
    /// this line's `t` as its `queued_at`.
    ForkQueued {
        /// The question the fork will ask, as its `fork` line will carry it.
        question: String,
    },
    /// The operator's message taken while a turn runs (v53), held until a
    /// `steered` line, an `ask` or a `steer.returned` line names it.
    Steer {
        /// The latest turn: the one that runs, or the one whose gap does.
        turn: u32,
        /// What the operator said.
        text: String,
        /// The files the operator attached to it, as an ask's.
        files: Option<Vec<RecordedFile>>,
    },
    /// A held message joined the conversation (v53): after the results of
    /// the turn's latest step, or, before the turn's first request, after
    /// its ask. The turn's next trunk request is the first to carry it.
    Steered {
        /// The turn it joined.
        turn: u32,
        /// Its `steer` line, by `seq`.
        steer: u64,
    },
    /// A held message the conversation never took (v53): its turn was
    /// cancelled or failed, the operator took it back, or the session
    /// ended.
    SteerReturned {
        /// Its `steer` line, by `seq`.
        steer: u64,
    },
    /// The operator changed the model (v54, #1182): between turns, on a
    /// server that nobody registered. Or they picked the same one again, and
    /// its context window is another now.
    ModelChanged {
        /// The model asked before this line.
        from: String,
        /// The one that every later request asks.
        to: String,
        /// The context window in force from here, in tokens.
        window: u64,
        /// Who said it: `reported`, `default`, `flag`, `regimen`, `resumed`
        /// or `kept`.
        window_by: String,
    },
    /// The level of effort changed (v57, #1182). None is the server's own
    /// default.
    EffortChanged {
        /// The level before it: the one that `request` carried, where the
        /// server refused it.
        from: Option<String>,
        /// The one that every later request asks for.
        to: Option<String>,
        /// The request whose level the server refused, by `seq`: it went again
        /// at `to`. None where the operator made the change.
        request: Option<u64>,
        /// What the server said as it refused.
        said: Option<String>,
    },
    /// Something the operator said in the session this one goes on from
    /// (v55), which the conversation does not hold: the ask of a turn that
    /// ran nothing before that session's log stopped, or a message it still
    /// held. Before the first ask, in the order they were said.
    AskReturned {
        /// What they said.
        text: String,
        /// The files they attached to it, as an ask's.
        files: Option<Vec<RecordedFile>>,
    },
    /// Something at the end of the conversation that came from an earlier
    /// session is left out of it from here on (v58, #1214). The server refused
    /// what held it, and has answered nothing in this session. Or it had come
    /// with a turn that went on here (#1151) and that left nothing.
    EarlierLeftOut {
        /// The turn that ends with it.
        turn: u32,
        /// How many results of calls gave way to a line.
        outputs: u64,
        /// What the operator had said, which comes back to them, in the order
        /// they said it. One is blank where they had sent a picture alone.
        /// Absent when it was nothing.
        said: Option<Vec<String>>,
        /// The files that they had attached to it, in that order, as the model
        /// was sent them.
        files: Option<Vec<RecordedFile>>,
    },
    /// A command the operator runs in the project folder, as the model's own
    /// `bash` runs: it starts.
    Shell {
        /// The command, as typed.
        command: String,
        /// Its working directory, as a `tool_call`'s.
        cwd: String,
        /// The confinement it runs under.
        isolation: Isolation,
        /// The network it has.
        network: Network,
    },
    /// The operator's command ended.
    ShellEnded {
        /// Its `shell` line, by `seq`.
        shell: u64,
        /// How it ended.
        outcome: ShellOutcome,
        /// Its exit status, when it exited.
        exit: Option<u64>,
        /// The timeout that ended it, in milliseconds, when one did.
        timeout_ms: Option<u64>,
        /// What it printed, as the model is told of it: as a `bash` call's
        /// own result is shown.
        shown: String,
        /// The whole of it, by reference, when `shown` is capped.
        files: Option<Vec<RecordedFile>>,
    },
    /// A call waits for the first copy of the project's files (v59, #1180): the
    /// surface may say so. Never sent to the model.
    FilesAwaited {
        /// The `seq` of the request whose response carried the call.
        request: u64,
        /// The call's id.
        call: String,
        /// How long it waited, in milliseconds, on the line that says that it
        /// waits no more.
        wait_ms: Option<u64>,
    },
    /// The files that a turn changed, whoever wrote them (v59, #1180).
    FilesChanged {
        /// The turn. Another can have begun since.
        turn: u32,
        /// Each file, by its path.
        changes: Vec<ChangedFile>,
        /// How many more there are.
        more: Option<u64>,
        /// The sha256 of the changed lines, kept in the recording: a JSON object
        /// of each path to its lines, as `diff -u` writes them.
        lines_sha256: Option<String>,
    },
    /// The last turn, taken back (v59, #1180).
    TurnUndone {
        /// The turn.
        turn: u32,
        /// Its `ask` line, by `seq`: that one and each line after it hold no
        /// more, but for the ones that stay. Nor does the `steer` line of a
        /// message that it had taken ([`took`]).
        from: u64,
        /// The lines since that hold on, by `seq`, in order.
        stays: Vec<u64>,
        /// The commands that the turn had left running in the background, and that
        /// were stopped for it.
        stopped: Vec<String>,
        /// What became of the files that the turn had changed.
        files: Box<UndoneFiles>,
    },
    /// An MCP server stopped while the session ran: no call reaches it from
    /// here on.
    McpEnded {
        /// Its name, as the start's `mcp_servers` has it.
        server: String,
        /// Its exit status, when it exited.
        exit: Option<u64>,
        /// The last lines that it wrote to its standard error.
        said: Option<String>,
    },
    /// A tool result the operator wrapped (v35, #1030): replaced on the
    /// trunk, from the trunk request this names on, by a span the operator
    /// kept.
    Wrapped {
        /// The turn whose trunk request first carries the replacement.
        turn: u32,
        /// The `seq` of the `tool_call` whose result it replaced.
        call: u64,
        /// The `seq` of the line the span came from: that `tool_call`, or the
        /// `response` of an operator's fork cut at it.
        from: u64,
        /// The operator entry that holds the span; absent for a wrap with no
        /// span (v40, #1050).
        entry: Option<String>,
        /// What the trunk carries in the result's place.
        text: String,
        /// The result's bytes as the trunk carried it.
        bytes_before: u64,
        /// The replacement's bytes.
        bytes_after: u64,
        /// The next trunk request's head digest had the result stayed.
        prefix_before: String,
        /// The next trunk request's head digest with the replacement.
        prefix_after: String,
        /// The estimated tokens from the text in the result's place to the
        /// trunk's end: what the server prefills again.
        tail_tokens: u64,
    },
    /// A tangent opened (v7, #22): its id, the turn it forks at, and how
    /// many messages the trunk held there, the fork point a close rolls the
    /// trunk back to.
    TangentOpen {
        /// The tangent's id, stamped into the provenance of every entry its
        /// forks patch in.
        id: String,
        /// The turns settled when it opened; 0 before the first.
        at_turn: u32,
        /// The trunk's messages at the fork point.
        trunk_messages: u64,
    },
    /// A tangent closed (v7, #22): every entry it created kept, dropped to
    /// the archive, or parked, and the trunk rolled back to the fork point.
    TangentClose {
        /// The tangent's id.
        id: String,
        /// The turns settled when it closed; 0 before the first.
        at_turn: u32,
        /// The entries kept live.
        kept: Vec<String>,
        /// The entries retired to the archive.
        dropped: Vec<String>,
        /// The entries parked as the tangent's.
        parked: Vec<String>,
        /// Whether working memory's trunk entries rendered at close as they
        /// did at the fork point (`object::tangent::Closed`).
        prefix_intact: bool,
        /// How many messages the rollback took off the trunk.
        rolled_back: u64,
    },
    /// A self-capture call (v7, #609): the model elected one of the
    /// contract's tools, and this is what it came to in working memory.
    Capture {
        /// The `seq` of the `request` whose answer made the call: the
        /// trunk's, or with `fork` the interview fork's.
        request: u64,
        /// The call's id.
        call: String,
        /// The tool.
        tool: String,
        /// What it came to: `recorded`, `dropped` (the groundedness gate
        /// kept nothing), `resolved`, `judged` (a verdict that changes no
        /// entry), `proposed` (advisory, writes nothing) or `refused` (the
        /// contract or the object refused it).
        outcome: String,
        /// The entries it wrote or ruled on, by id.
        entries: Vec<String>,
        /// Why, when it was dropped or refused.
        why: Option<String>,
        /// The interview fork that made the call (#610), when a fork
        /// answered through the capture tools; absent for the trunk's own.
        fork: Option<u64>,
        /// A phase proposal's move (v7, #124): the phase the session was in,
        /// when it was in one. Only on a `propose_phase_transition` call.
        from: Option<String>,
        /// The phase a `propose_phase_transition` call proposed (v7, #124).
        to: Option<String>,
    },
    /// The self-capture reminder (v7, #609): an advisory note after turn
    /// `turn`'s ask, when the model had recorded nothing for the cadence.
    /// A fork screened out of its gap (v7, #611): the turn's own
    /// self-capture already recorded what it would ask. Or, since v8, one
    /// cut during the turn and dropped from its queue unsent (#822):
    /// `reason` `backlog`.
    ForkSkipped {
        /// The turn it would have followed, or was cut in.
        of_turn: u32,
        /// What would have fired it (#564).
        trigger: String,
        /// The ask it would have sent (#595).
        ask: String,
        /// The id of the self-capture call that recorded it, as its
        /// `capture` line names it. Present exactly when `reason` is absent.
        call: Option<String>,
        /// The field that call recorded under, with `call`.
        field: Option<String>,
        /// Why, when not #611's screen (v8, #822): `backlog`, the in-turn
        /// queue past its bound, or a declared meditation dropping it.
        reason: Option<String>,
        /// The `seq` of the step's last `tool_call` it was cut at (v8, #822),
        /// with `reason`.
        cut: Option<u64>,
    },
    /// A fork a shadow warrant would have cut (v32, #1021): evaluated as
    /// the warrant is, logged here, never sent -- so a manual session can
    /// score the automated policy against the operator's own forks, offline.
    ForkShadowed {
        /// The turn it would have been cut in, or followed.
        of_turn: u32,
        /// The `seq` of the trunk `request` whose step or answer warranted it.
        at: u64,
        /// The warrant that would have fired it.
        why: Warrant,
        /// What would have fired it, as a real fork's `trigger` says.
        trigger: String,
        /// The ask it would have used: its pinned template's name, or the
        /// router's ask.
        ask: String,
        /// The question it would have asked (v34, #1031): what a suggestion
        /// shows the operator. Absent before v34.
        question: Option<String>,
    },
    /// The operator's answer to a shadow's fork offered as a suggestion
    /// (v34, #1031): accepted, rejected, or left unanswered.
    Suggestion {
        /// The `seq` of the `fork.shadowed` line it answers.
        shadow: u64,
        /// How it was answered.
        outcome: SuggestionOutcome,
        /// Accepted, the `seq` of the operator's fork it fired; otherwise
        /// absent.
        fork: Option<u64>,
    },
    /// The operator's answer to a model's refused change to their entry,
    /// offered as a chip (v41, #1050): accepted, rejected, or left
    /// unanswered.
    Correction {
        /// The `seq` of the `patch.refused` line it answers.
        refused: u64,
        /// How it was answered.
        outcome: SuggestionOutcome,
        /// Accepted, the entry the change wrote -- a supersede's -- or ruled
        /// on; otherwise absent.
        entry: Option<String>,
    },
    Reminded {
        /// The turn whose request carried it.
        turn: u32,
        /// The note as sent.
        text: String,
    },
    /// The trunk refilled from working memory (v6, #493).
    Meditation {
        /// The latest turn, which the meditation follows settled -- or, for a
        /// `window` meditation (v7, #617), guards in flight.
        at_turn: u32,
        /// Why it fired.
        reason: MeditationReason,
        /// The `head_sha256` a trunk request on the trunk before the refill
        /// would carry; `prefix_hash_after`'s is the next trunk request's.
        prefix_hash_before: String,
        /// The same, after.
        prefix_hash_after: String,
        /// The frame the render was built with (`meditation::render::FRAME_VERSION`).
        frame: String,
        /// The working object, rendered: what the refilled head carries after
        /// the session's own.
        render: String,
        /// How many working-memory entries the render carried.
        carried_entries: u64,
        /// How many turns of the old trunk the refill carried.
        carried_turns: u64,
        /// The compaction depth the meditation ran at (v7, #552): the estimated
        /// tokens of recent whole turns it could keep. Absent is 0, the
        /// total refill.
        tail_tokens: Option<u64>,
        /// The estimated tokens of the turns it kept (v7, #552), beside
        /// `tail_tokens`.
        carried_tokens: Option<u64>,
        /// The phases it moved between (v7, #563), when the operator named
        /// a move the graph allowed; absent when the session stayed in its
        /// phase.
        phase: Option<PhaseMove>,
        /// The document of the phase the session is in after it (v8, #787):
        /// its ground rules follow the head's system prompt on the refilled
        /// trunk.
        phase_document: Option<PhaseDocument>,
        /// What it carried of the tool outputs it compacted away (v7,
        /// #553). Absent is `evict`.
        tool_outputs: Option<MeditationToolOutputs>,
        /// The section of the refill after the render carrying them, as
        /// sent (v7, #553): present exactly when it carried any.
        outputs: Option<String>,
        /// The section of the refill after the render and `outputs` carrying
        /// the operator's asks it compacted away, verbatim and in order, as
        /// sent (v45, N3): present exactly when it carried one.
        asks: Option<String>,
        /// How many outputs the section carried (v7, #553).
        carried_outputs: Option<u64>,
        /// The section's bytes (v7, #553).
        carried_output_bytes: Option<u64>,
        /// The list of each background command still running, as sent
        /// after the summary in the refill's message (v7, #614): present
        /// exactly when one was running.
        background: Option<String>,
        /// Where the refill put the render (v7, #597). Absent is `system`.
        placement: Option<RenderPlacement>,
        /// The render's budget and what it did (v7, #565), on a meditation whose
        /// regimen declares one.
        render_budget: Option<RenderBudget>,
        /// The prompt that fired it and the window, on a `window` meditation (v7,
        /// #617): `prompt_tokens` and `window`, both or neither.
        fired: Option<MeditationFired>,
        /// The pre-warm's timings (v7, #504): the refilled trunk sent once
        /// with an output cap of one, so the next ask finds its prefix
        /// cached. Absent when none was sent, or it was cancelled or failed.
        warm: Option<Timings>,
        /// The operator's edits and flags this meditation carried (v7, #150).
        operator_changes: Option<Vec<OperatorChange>>,
        /// Of those, the entries the model's answer did not address (v7,
        /// #150): carried to the next meditation. Since v8 (#748) a change is
        /// addressed when the audit acted on it, not when its answer parsed.
        /// On the lines route a flagged note is addressed by its `UPDATE` or
        /// `REMOVE` (a dup among them), never its `KEEP`; an edited note by
        /// its `KEEP`, since an `UPDATE` or `REMOVE` over it is refused. On
        /// the tools route a flagged note is addressed when an audit patch
        /// supersedes, retires, resolves or parks it; an edited note unless a
        /// patch over it was refused. An unparseable answer addresses nothing.
        /// A note the operator both edited and flagged is never addressed by
        /// the model, by design: only the operator acts on the operator's
        /// text, so under `refuse` it holds until the operator refills anyway.
        unaddressed: Option<Vec<String>>,
        /// The newest turn's estimated tokens, when a tail was asked for
        /// (`tail_tokens` above 0) and kept no turn (v7, #693): what did not
        /// fit, for the operator's warning.
        newest_turn_tokens: Option<u64>,
        /// The operator refilled this meditation over the changes it was held for
        /// (v7, #150's gate): `true`, or absent.
        refilled_anyway: Option<bool>,
        /// It refilled from an empty working memory, carrying nothing (v23,
        /// #942, `meditation_empty = "refill"`): `true`, or absent.
        empty: Option<bool>,
        /// Nothing that came from an earlier session went along but working
        /// memory, and no later refill lists what was said before this one (v58,
        /// #1223): `true`, or absent. The operator asked for it when the server
        /// had answered nothing in this session and kept refusing.
        earlier_left_out: Option<bool>,
        /// The refilled trunk, exactly as sent, kept in the recording by its
        /// sha256 (v24, #948): what a session carried from it starts from.
        trunk_sha256: Option<String>,
        /// The working object's dump, kept in the recording by its sha256
        /// (v24, #948), when the session keeps working memory.
        object_sha256: Option<String>,
        /// The files a native refill embedded the content of (v24, #948), as
        /// the worktree joined them.
        restored_files: Option<Vec<String>>,
        /// The session's worktree as it stood at the refill, a manifest kept
        /// in the recording by its sha256 (v26, #948).
        worktree_sha256: Option<String>,
        /// What its refill carried (v16, #936): working memory's render, or
        /// a native summary; absent before v16, when it was always the
        /// render.
        carry: Option<MeditationCarry>,
        /// The native summary's estimated tokens, as its refill carried it
        /// (v16): under `native_summary` only.
        summary_tokens: Option<u64>,
        /// A `window` meditation under a running turn (v8, #813): its steps
        /// kept after its ask, and those compacted with the turns before
        /// it. `turn_steps_kept` and `turn_steps_compacted`, both or neither,
        /// and beside them `turn_steps_collapsed` (v51) when it is above 0.
        turn_steps: Option<TurnSteps>,
        /// Its audit fitted to the window (v8, #821): the trunk at the cut
        /// and every live note numbered would have passed the window's line,
        /// so the newest notes that fit were audited and the rest left as
        /// they were. `audit_notes`, `audit_notes_left` and
        /// `audit_window_line`, all or none.
        audit_notes: Option<AuditNotes>,
        /// The notes its audit asked over and never reached (v8): its answer
        /// was cut off by its output cap, so it folded nothing, and they
        /// stand as they were.
        audit_notes_unreached: Option<u64>,
    },
}

/// A meditation's audit fitted to the window (v8, #821).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuditNotes {
    /// The notes it audited: the newest that fit.
    pub audited: u64,
    /// The notes it left out, neither kept nor removed.
    pub left: u64,
    /// The window's line it was fitted to: the window less its reserve.
    pub line: u64,
}

/// The running turn a `window` meditation split (v8, #813).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TurnSteps {
    /// Its most recent whole steps, kept after its ask.
    pub kept: u64,
    /// Its earlier steps, compacted.
    pub compacted: u64,
    /// Of the kept, how many rode with their outputs collapsed (v51), the
    /// oldest of them; 0 when the line names none.
    pub collapsed: u64,
}

/// What fired a `window` meditation (v7, #617).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeditationFired {
    /// The next trunk request's prompt, in tokens, as serve sized it (#588).
    pub prompt_tokens: u64,
    /// The engine's context window, in tokens.
    pub window: u64,
    /// The native reserve its line was drawn at (v15, #931).
    pub native_reserve: Option<u64>,
    /// The room kept on top of it for an interview fork (v15, #931): its
    /// longest ask and its output cap; `None` with interview forks off.
    pub fork_room: Option<u64>,
}

/// A meditation's render budget and what it did (v7, #565): `render_budget_tokens`,
/// `render_over_budget`, `render_tokens` and `render_reduced`, together or
/// not at all; and `render_fits`, whether it fit. A v8 `render_window_line`
/// says the window set the budget (#814): the refill as sized would have
/// passed that many tokens -- the window less its reserve, #617's line --
/// so the oldest entries were elided to fit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderBudget {
    /// The estimated tokens the render could run to.
    pub tokens: u64,
    /// What it did past them: `tier` or `elide`.
    pub over: String,
    /// The estimated tokens it ran to.
    pub rendered: u64,
    /// How many entries it shortened or elided.
    pub reduced: u64,
    /// Whether it came in at or under `tokens` (`render_fits`): `false`
    /// when it did not with every reducible entry reduced. `None` on a log
    /// written before it was logged.
    pub fits: Option<bool>,
    /// The window's line, when it set the budget (v8, #814).
    pub window_line: Option<u64>,
}

/// What showed the entry a `supersede` voids wrong (v9, #878): how firmly it
/// was held then, why it is wrong, and where that was shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refuted {
    /// How firmly it was held then, not now: 1, absolute uncertainty, to 10,
    /// complete conviction.
    pub confidence: u64,
    /// What shows it wrong.
    pub because: String,
    /// Where that was shown: `call <id>`, or `log seq <n>`.
    pub pointer: String,
}

/// A patch's entry (v5, #374): its id, its text, and its category when the
/// fold names one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatchEntry {
    /// The entry's id.
    pub id: String,
    /// What it records.
    pub text: String,
    /// Its category, when named.
    pub category: Option<String>,
    /// Who vouches for it (v31, #1016): `observed`, a self-capture note
    /// whose evidence quote was found in what the model observed that turn,
    /// or `self-stated`, one whose was not or that gave none, written by
    /// contract set c3 alone; or `operator` (v32, #1021), the operator's
    /// keep -- a new entry, or their endorsement of one already held; or
    /// `user-stated` (v39, #1050), a note whose quote was found in the user's
    /// ask and not in the turn's tool output.
    pub authority: Option<String>,
    /// What the operator's keep kept from (v39, #1050): `ask`,
    /// `tool-result` or `answer` -- a trunk's or a fork's. Only on the keep's
    /// own patch line.
    pub kept_from: Option<String>,
    /// The entry this note checks against tool output (v42, #1050): c4's
    /// `confirms`, on an `observed` note's line.
    pub confirms: Option<String>,
    /// Whether it is the operator's pin (v52): `true`, or absent. Only on
    /// the operator's own `add` or `supersede`.
    pub pinned: Option<bool>,
}

/// A call's token counts as the server reported them in its `usage`
/// object, keys as the server names them (v2). Carried only for a dialect
/// whose server reports no `timings`: on llama.cpp they equal `timings`,
/// measured on #157, and carrying both would let them disagree.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Usage {
    /// Prompt tokens, cached or not.
    pub prompt_tokens: u64,
    /// Tokens generated.
    pub completion_tokens: u64,
    /// Prompt tokens reused from a cache, where the server reports them.
    pub cached_tokens: Option<u64>,
    /// Prompt tokens written to a hosted API's cache (v7, #555).
    pub cache_creation_tokens: Option<u64>,
    /// Of those, written for five minutes, where the API breaks them down
    /// (v7, #555): the billed lifetime, read from the response (#556).
    pub cache_creation_5m_tokens: Option<u64>,
    /// Of those, written for an hour (v7, #555).
    pub cache_creation_1h_tokens: Option<u64>,
}

/// Where a carried session started (v24, #948): what `serve --carry`
/// read, by digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CarriedFrom {
    /// The sha256 of the first session's log, as it stood at the start.
    pub log_sha256: String,
    /// The `seq` of the meditation it carried from.
    pub meditation_seq: u64,
    /// The sha256 of the refilled trunk it started from.
    pub trunk_sha256: String,
    /// The sha256 of the working object's dump it started from, when the
    /// first session kept working memory.
    pub object_sha256: Option<String>,
    /// The worktree snapshot it restored (v26), and where it came from:
    /// the meditation's own, or one given beside a log written before v26.
    pub worktree: Option<(String, WorktreeFrom)>,
    /// The trunk it was started from in place of the kept one (v27): a
    /// delivery variant of `trunk_sha256`, by its own sha256.
    pub variant_sha256: Option<String>,
    /// The carried text rerooted into this session's worktree (v28).
    pub rerooted: Option<Box<Rerooted>>,
    /// The sha256 of what stood beside the trunk (v58), kept in the recording:
    /// what the operator had said, and whether the server had answered the end
    /// of it (`drive::resume`).
    pub beside_sha256: Option<String>,
}

/// A carry's text rerooted (v28, #948): every occurrence of the first
/// session's worktree root replaced with the new session's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rerooted {
    /// How many occurrences were replaced, the trunk's (and what rode after
    /// it, #1151) and the object's.
    pub replaced: u64,
    /// The sha256 of the trunk as the session started from it.
    pub trunk_sha256: String,
    /// The sha256 of the working object's dump as loaded, when one crossed.
    pub object_sha256: Option<String>,
}

/// Where a session that goes on from another's end started (v55): what
/// `serve --resume` read, by digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumedFrom {
    /// The sha256 of the other session's log, as it stood when it was read.
    pub log_sha256: String,
    /// When that session opened, as its log says: what names it to a reader
    /// who has both logs.
    pub opened: u64,
    /// The `seq` of the last line that was read of it.
    pub last_seq: u64,
    /// How many turns the conversation had had. This log's go on from there.
    pub turns: u32,
    /// The sha256 of the conversation as this session started from it, kept
    /// in the recording.
    pub trunk_sha256: String,
    /// Whether a meditation's refill stands after that conversation's head.
    pub refilled: bool,
    /// The sha256 of the working object's dump it started from, when working
    /// memory held anything.
    pub object_sha256: Option<String>,
    /// The sha256 of what stood beside the two, kept in the recording: what
    /// the operator said, turn by turn, their changes to working memory that
    /// no meditation has addressed, and where an open tangent began
    /// (`drive::resume`).
    pub beside_sha256: String,
    /// The tangent that was open: its id, and how many of the conversation's
    /// messages stood where it began, which its close rolls back to.
    pub tangent: Option<(String, u64)>,
    /// How many tangents had been opened.
    pub tangents: u64,
}

/// Where a carried session's worktree came from (v26, #948).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorktreeFrom {
    /// The snapshot the carried log's meditation kept.
    Meditation,
    /// A snapshot supplied beside a log written before v26, verified
    /// against that log by whoever made it.
    Given,
}

impl WorktreeFrom {
    /// The tag the log writes.
    #[must_use]
    pub const fn tag(self) -> &'static str {
        match self {
            Self::Meditation => "meditation",
            Self::Given => "given",
        }
    }
}

/// Which repeat of which script a session is (v17, #910): what
/// `diet-drive scenario --repeat` and `pair` tell serve with `--run`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    /// The sha256 of the scenario file's bytes.
    pub script_sha256: String,
    /// Which repeat, from 1.
    pub repeat: u64,
    /// How many repeats were asked for.
    pub of: u64,
    /// A batch's arm and digest (#912, #932): the arm's name -- `a` and
    /// `b` for a pair -- and the digest of every arm's regimen digest, in
    /// name order. Both or neither.
    pub paired: Option<(String, String)>,
    /// The batch's id (v25, #932): drawn once per invocation of a repeating
    /// runner, 16 hex digits, and part of what the head nonce is drawn from.
    pub batch: Option<String>,
}

/// Whether `id` is a batch's id (v25, #932): 16 lowercase hex digits.
#[must_use]
pub fn is_a_batch_id(id: &str) -> bool {
    id.len() == 16
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Whether `name` names an arm (#932): a directory a batch keeps its runs
/// in, so lowercase letters, digits, `-` and `_`, from a letter or digit,
/// at most 32.
#[must_use]
pub fn is_an_arm(name: &str) -> bool {
    (1..=32).contains(&name.len())
        && name
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// What serves a session, as the client declares it (v2, #30 D7/N10).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Serving {
    /// The client's dialect, by its name.
    pub dialect: String,
    /// How many requests the server serves at once, when declared. Absent
    /// is undeclared, never one.
    pub concurrency: Option<u64>,
}

/// A call's timings as the server reported them: llama.cpp's `timings`
/// object, keys as the server names them (v1, D1). Each is absent when the
/// server did not send it -- never zero -- and nothing here is computed from
/// anything else.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Timings {
    /// Prompt tokens prefilled.
    pub prompt_n: Option<u64>,
    /// Prompt tokens reused from the slot's cache.
    pub cache_n: Option<u64>,
    /// How long the prefill took.
    pub prompt_ms: Option<Millis>,
    /// Tokens generated.
    pub predicted_n: Option<u64>,
    /// How long generating them took.
    pub predicted_ms: Option<Millis>,
    /// Tokens a speculative decoder drafted: in-band evidence of that
    /// regime (Q3, ruled). A missing key says nothing about speculation.
    pub draft_n: Option<u64>,
    /// How many of them were accepted.
    pub draft_n_accepted: Option<u64>,
}

/// A duration in milliseconds as the digits the server wrote: a
/// non-negative integer or exact decimal of the record's value space, never
/// a float (v1; #162, disclosure 9 ruled).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Millis(String);

impl Millis {
    /// The number written as `text`, or nothing when it is not a
    /// non-negative integer or exact decimal the record's grammar reads.
    #[must_use]
    pub fn new(text: &str) -> Option<Self> {
        let number = json::line(&format!("{{\"n\":{text}}}")).ok()?;
        match number.get("n")? {
            Value::Integer(n) if *n >= 0 => Some(Self(text.to_owned())),
            Value::Decimal(d) if !d.as_str().starts_with('-') && d.as_str() == text => {
                Some(Self(text.to_owned()))
            }
            _ => None,
        }
    }

    /// The digits, as written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// As the record's value space holds it.
    fn to_value(&self) -> Value {
        match json::line(&format!("{{\"n\":{}}}", self.0))
            .ok()
            .and_then(|mut object| object.remove("n"))
        {
            Some(value) => value,
            None => unreachable!("a Millis is only ever built from text the grammar reads"),
        }
    }
}

/// One line of a log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// Its position in the log: gapless, from 0.
    pub seq: u64,
    /// Milliseconds since the session opened.
    pub t: u64,
    /// What happened.
    pub event: Event,
}

/// Why a log was not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogError {
    /// The 1-based line it is about; 0 when it is about the whole text.
    pub line: usize,
    /// What is wrong.
    pub why: String,
}

impl fmt::Display for LogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line == 0 {
            write!(f, "{}", self.why)
        } else {
            write!(f, "line {}: {}", self.line, self.why)
        }
    }
}

impl std::error::Error for LogError {}

/// Read one line: what a reader that resumes mid-log reads. The rules that
/// span lines are [`parse`]'s.
///
/// # Errors
///
/// When the text is not one object line of the record's value space, or the
/// object is not a line of any version this reader reads.
pub fn line(text: &str) -> Result<Line, String> {
    let mut object = json::line(text).map_err(|err| err.to_string())?;
    match super::spelling::declared(&object) {
        // A session line declares its version, and is read in its spelling.
        Some(declared) => super::spelling::to_current(&mut object, declared)?,
        // Any other line, read alone, has nothing to declare its version
        // (#737): its words are read in either spelling, the gate being
        // [`parse`]'s, which knows the version.
        None => super::spelling::to_current_either(&mut object),
    }
    from_object(&object)
}

/// A `session.start`'s `run` (v17, #910) from its JSON text, as serve's
/// `--run` takes it: read by the reader that reads it on the line.
///
/// # Errors
///
/// When the text is not one JSON object of [`RUN`]'s keys, each as the
/// line's reader takes it.
pub fn run_of(text: &str) -> Result<Run, String> {
    let object = BTreeMap::from([(
        "run".to_owned(),
        Value::Object(json::line(text).map_err(|err| err.to_string())?),
    )]);
    Fields(&object).run("run")
}

/// The JSON text of `run`, as [`run_of`] reads it back.
#[must_use]
pub fn run_text(run: &Run) -> String {
    let mut out = String::new();
    json::render(&run_value(run), &mut out);
    out
}

/// `run` as `session.start` writes it (v17).
/// A `carried_from` as the log writes it (v24, #948).
fn carried_from_value(carried: &CarriedFrom) -> Value {
    let mut members = BTreeMap::from([
        (
            "log_sha256".to_owned(),
            Value::String(carried.log_sha256.clone()),
        ),
        (
            "meditation_seq".to_owned(),
            Value::Integer(i64::try_from(carried.meditation_seq).unwrap_or(i64::MAX)),
        ),
        (
            "trunk_sha256".to_owned(),
            Value::String(carried.trunk_sha256.clone()),
        ),
    ]);
    if let Some(object) = &carried.object_sha256 {
        members.insert("object_sha256".to_owned(), Value::String(object.clone()));
    }
    if let Some(variant) = &carried.variant_sha256 {
        members.insert("variant_sha256".to_owned(), Value::String(variant.clone()));
    }
    if let Some(rerooted) = &carried.rerooted {
        members.insert(
            "rerooted".to_owned(),
            Value::Integer(i64::try_from(rerooted.replaced).unwrap_or(i64::MAX)),
        );
        members.insert(
            "rerooted_trunk_sha256".to_owned(),
            Value::String(rerooted.trunk_sha256.clone()),
        );
        if let Some(object) = &rerooted.object_sha256 {
            members.insert(
                "rerooted_object_sha256".to_owned(),
                Value::String(object.clone()),
            );
        }
    }
    if let Some(beside) = &carried.beside_sha256 {
        members.insert("beside_sha256".to_owned(), Value::String(beside.clone()));
    }
    if let Some((sha256, from)) = &carried.worktree {
        members.insert("worktree_sha256".to_owned(), Value::String(sha256.clone()));
        members.insert(
            "worktree_from".to_owned(),
            Value::String(from.tag().to_owned()),
        );
    }
    Value::Object(members)
}

/// A `resumed_from` as the log writes it (v55).
fn resumed_from_value(from: &ResumedFrom) -> Value {
    let digest = |sha256: &str| Value::String(sha256.to_owned());
    let mut members = BTreeMap::from([
        ("log_sha256".to_owned(), digest(&from.log_sha256)),
        ("opened".to_owned(), count(from.opened)),
        ("last_seq".to_owned(), count(from.last_seq)),
        ("turns".to_owned(), count(u64::from(from.turns))),
        ("trunk_sha256".to_owned(), digest(&from.trunk_sha256)),
        ("beside_sha256".to_owned(), digest(&from.beside_sha256)),
    ]);
    if from.refilled {
        members.insert("refilled".to_owned(), Value::Boolean(true));
    }
    if let Some(object) = &from.object_sha256 {
        members.insert("object_sha256".to_owned(), digest(object));
    }
    if let Some((tangent, messages)) = &from.tangent {
        members.insert("tangent".to_owned(), Value::String(tangent.clone()));
        members.insert("tangent_messages".to_owned(), count(*messages));
    }
    if from.tangents > 0 {
        members.insert("tangents".to_owned(), count(from.tangents));
    }
    Value::Object(members)
}

fn run_value(run: &Run) -> Value {
    let mut object = BTreeMap::from([
        (
            "script_sha256".to_owned(),
            Value::String(run.script_sha256.clone()),
        ),
        ("repeat".to_owned(), count(run.repeat)),
        ("of".to_owned(), count(run.of)),
    ]);
    if let Some((arm, arms)) = &run.paired {
        object.insert("arm".to_owned(), Value::String(arm.clone()));
        object.insert("arms".to_owned(), Value::String(arms.clone()));
    }
    if let Some(batch) = &run.batch {
        object.insert("batch".to_owned(), Value::String(batch.clone()));
    }
    Value::Object(object)
}

/// [`line`], in a log declaring `declared`: its words respelled from the
/// declared version's spelling to the current one (#583).
fn line_of(text: &str, declared: i64) -> Result<Line, String> {
    let mut object = json::line(text).map_err(|err| err.to_string())?;
    let declared = super::spelling::declared(&object).unwrap_or(declared);
    super::spelling::to_current(&mut object, declared)?;
    from_object(&object)
}

/// A whole log as read: its complete events, and how many torn lines were
/// set aside after them -- 0, or 1 when the final line was cut short.
#[derive(Debug, Clone, PartialEq)]
pub struct Read {
    /// Every complete event, in file order.
    pub lines: Vec<Line>,
    /// Torn final lines set aside: 0 or 1.
    pub torn: usize,
}

/// How a scan of a value-space object stopped short of finishing it.
enum Stop {
    /// The text ran out with every byte so far a valid start.
    Ended,
    /// A byte no object of the value space has there.
    Invalid,
}

/// A scan of the record's value space (`diet/formats/record/grammar.pest`)
/// that reports WHERE it stopped, which a parse that fails cannot: pest names
/// the start of the failing token, not whether the text merely ran out.
struct Prefix<'a> {
    text: &'a str,
    at: usize,
}

impl Prefix<'_> {
    fn peek(&self) -> Result<u8, Stop> {
        self.text
            .as_bytes()
            .get(self.at)
            .copied()
            .ok_or(Stop::Ended)
    }

    fn eat(&mut self, byte: u8) -> Result<(), Stop> {
        if self.peek()? == byte {
            self.at += 1;
            Ok(())
        } else {
            Err(Stop::Invalid)
        }
    }

    fn space(&mut self) {
        while matches!(self.text.as_bytes().get(self.at), Some(b' ' | b'\t')) {
            self.at += 1;
        }
    }

    fn object(&mut self) -> Result<(), Stop> {
        self.eat(b'{')?;
        self.space();
        if self.peek()? == b'}' {
            self.at += 1;
            return Ok(());
        }
        loop {
            self.string()?;
            self.space();
            self.eat(b':')?;
            self.space();
            self.value()?;
            self.space();
            match self.peek()? {
                b',' => {
                    self.at += 1;
                    self.space();
                }
                b'}' => {
                    self.at += 1;
                    return Ok(());
                }
                _ => return Err(Stop::Invalid),
            }
        }
    }

    fn array(&mut self) -> Result<(), Stop> {
        self.eat(b'[')?;
        self.space();
        if self.peek()? == b']' {
            self.at += 1;
            return Ok(());
        }
        loop {
            self.value()?;
            self.space();
            match self.peek()? {
                b',' => {
                    self.at += 1;
                    self.space();
                }
                b']' => {
                    self.at += 1;
                    return Ok(());
                }
                _ => return Err(Stop::Invalid),
            }
        }
    }

    fn value(&mut self) -> Result<(), Stop> {
        match self.peek()? {
            b'{' => self.object(),
            b'[' => self.array(),
            b'"' => self.string(),
            b't' => self.word(b"true"),
            b'f' => self.word(b"false"),
            b'-' | b'0'..=b'9' => self.number(),
            _ => Err(Stop::Invalid),
        }
    }

    fn word(&mut self, word: &[u8]) -> Result<(), Stop> {
        word.iter().try_for_each(|byte| self.eat(*byte))
    }

    fn string(&mut self) -> Result<(), Stop> {
        self.eat(b'"')?;
        loop {
            match self.peek()? {
                b'"' => {
                    self.at += 1;
                    return Ok(());
                }
                b'\\' => {
                    self.at += 1;
                    match self.peek()? {
                        b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' => self.at += 1,
                        b'u' => {
                            self.at += 1;
                            for _ in 0..4 {
                                if !self.peek()?.is_ascii_hexdigit() {
                                    return Err(Stop::Invalid);
                                }
                                self.at += 1;
                            }
                        }
                        _ => return Err(Stop::Invalid),
                    }
                }
                0x00..=0x1f => return Err(Stop::Invalid),
                _ => self.at += 1,
            }
        }
    }

    /// A number is read whole, then judged: complete, by the grammar's own
    /// `integer` and `decimal`; cut off by the end of the text, by whether
    /// some number of the value space starts that way.
    fn number(&mut self) -> Result<(), Stop> {
        let start = self.at;
        while matches!(
            self.text.as_bytes().get(self.at),
            Some(b'-' | b'0'..=b'9' | b'.')
        ) {
            self.at += 1;
        }
        let token = &self.text[start..self.at];
        if self.at == self.text.len() {
            return Err(if starts_a_number(token) {
                Stop::Ended
            } else {
                Stop::Invalid
            });
        }
        let whole = |rule| {
            LogParser::parse(rule, token)
                .ok()
                .and_then(|mut pairs| pairs.next())
                .is_some_and(|pair| pair.as_span().end() == token.len())
        };
        if whole(Rule::integer) || whole(Rule::decimal) {
            Ok(())
        } else {
            Err(Stop::Invalid)
        }
    }
}

/// Whether some number of the value space starts with `token`: a sign, then
/// `0` or a nonzero digit and digits, then a point and digits.
fn starts_a_number(token: &str) -> bool {
    let unsigned = token.strip_prefix('-').unwrap_or(token);
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    let whole_ok = whole.is_empty() && !unsigned.contains('.')
        || whole == "0"
        || (whole.starts_with(|c: char| c.is_ascii_digit() && c != '0')
            && whole.bytes().all(|b| b.is_ascii_digit()));
    whole_ok && fraction.bytes().all(|b| b.is_ascii_digit())
}

/// Whether `text` is a STRICT PREFIX of an object the record's GRAMMAR
/// accepts: every byte a valid continuation, and the text ending before the
/// object does. Syntax only: a prefix the grammar could finish but the value
/// reader would then refuse (a duplicate key, a lone surrogate) is still
/// torn here, and none is what a writer of valid events leaves. That is what
/// a writer killed mid-write leaves, and nothing else is: a complete object,
/// an object with anything after it, and a byte no object has there are not
/// torn writes. Nor is text nested past the record's depth limit, which is
/// counted from the bytes first: the scan recurses, and past the limit it
/// would run out of stack.
fn is_a_torn_write(text: &str) -> bool {
    text.starts_with('{')
        && super::record::nesting_depth(text) <= super::record::MAX_DEPTH
        && matches!(Prefix { text, at: 0 }.object(), Err(Stop::Ended))
}

/// A log's text from its bytes. A writer killed mid-write can cut a
/// character as well as an event, so bytes that end inside a UTF-8 sequence
/// are read up to the cut -- but only when what is left of the final line is
/// a torn write ([`is_a_torn_write`]) that the cut character itself
/// continues -- that is, the cut is inside a string or a key; any other
/// invalid UTF-8 is refused as it is in every format.
///
/// # Errors
///
/// When the bytes are not UTF-8 and are not a log cut inside a character.
pub fn decode(bytes: &[u8]) -> Result<&str, std::str::Utf8Error> {
    let err = match std::str::from_utf8(bytes) {
        Ok(text) => return Ok(text),
        Err(err) => err,
    };
    if err.error_len().is_none()
        && let Ok(text) = std::str::from_utf8(&bytes[..err.valid_up_to()])
        // The cut character itself must continue the tail: a non-ASCII byte
        // stands only inside a string, so the tail with a whole character
        // where the cut one was must still be a torn write. Without this, a
        // partial byte after a number, a brace or a closing quote read as a
        // kill (#259's second review).
        && is_a_torn_write(&format!(
            "{}\u{e9}",
            &text[text.rfind('\n').map_or(0, |at| at + 1)..]
        ))
    {
        return Ok(text);
    }
    Err(err)
}

/// A TORN FINAL LINE (#230, amending ruling 4 for the final line only): the
/// tail after the last line break, when it is a strict prefix of an object
/// ([`is_a_torn_write`]). The file's truth ends at the last complete event
/// before it. Any other final line is read and checked like every line --
/// a complete event is an event, anything else is refused -- and a torn
/// line anywhere but last is followed by a line break and is refused where
/// it is.
fn set_aside_a_torn_tail(text: &str) -> (&str, usize) {
    let tail = &text[text.rfind('\n').map_or(0, |at| at + 1)..];
    if is_a_torn_write(tail) {
        (&text[..text.len() - tail.len()], 1)
    } else {
        (text, 0)
    }
}

/// Read a whole log, including the rules that span lines, setting aside a
/// torn final line and counting it.
///
/// # Errors
///
/// [`LogError`] naming the first line no version reads, or the first rule a
/// line breaks -- and when the only line is torn, since then no event is
/// complete.
pub fn read(text: &str) -> Result<Read, LogError> {
    let (complete, torn) = set_aside_a_torn_tail(text);
    if complete.is_empty() && torn == 1 {
        return Err(LogError {
            line: 1,
            why: "the only line is torn: no event in the log is complete".to_owned(),
        });
    }
    Ok(Read {
        lines: parse_complete(complete)?,
        torn,
    })
}

/// Read a whole log, including the rules that span lines: [`read`]'s
/// complete events, a torn final line set aside.
///
/// # Errors
///
/// As [`read`].
pub fn parse(text: &str) -> Result<Vec<Line>, LogError> {
    read(text).map(|read| read.lines)
}

fn parse_complete(text: &str) -> Result<Vec<Line>, LogError> {
    // Counted from the bytes, before the grammar: it recurses, and on a line
    // nested past the limit it would run out of stack.
    for (index, line) in text.split('\n').enumerate() {
        let depth = super::record::nesting_depth(line);
        if depth > super::record::MAX_DEPTH {
            return Err(LogError {
                line: index + 1,
                why: format!(
                    "nested {depth} deep, and the limit is {}",
                    super::record::MAX_DEPTH
                ),
            });
        }
    }
    let document = LogParser::parse(Rule::log_document, text).map_err(|err| {
        let line = match err.line_col {
            pest::error::LineColLocation::Pos((line, _))
            | pest::error::LineColLocation::Span((line, _), _) => line,
        };
        let written = text.split('\n').nth(line.saturating_sub(1)).unwrap_or("");
        let why = if written.is_empty() {
            "a blank line: one event per line and nothing between them"
        } else if written.starts_with([' ', '\t']) {
            "an indented line: each event starts its line"
        } else {
            "not one event per line"
        };
        LogError {
            line,
            why: why.to_owned(),
        }
    })?;
    let mut lines = Vec::new();
    let log_lines = document
        .flatten()
        .filter(|pair| pair.as_rule() == Rule::log_line);
    // The version the first line declares (#583): each line is read in its
    // spelling. A log whose first line declares none is refused by `check`.
    let mut declared = VERSION;
    for (index, pair) in log_lines.enumerate() {
        let object = pair
            .into_inner()
            .find(|inner| inner.as_rule() == Rule::object)
            .map_or("", |object| object.as_str());
        let read = line_of(object, declared).map_err(|why| LogError {
            line: index + 1,
            why,
        })?;
        if index == 0
            && let Event::SessionStart { version, .. } = &read.event
        {
            declared = *version;
        }
        lines.push(read);
    }
    check(&lines)?;
    Ok(lines)
}

/// The kind `line` is written as (#1037), without rendering it to text.
#[must_use]
pub fn kind_of(line: &Line) -> Option<String> {
    match to_value(line) {
        Value::Object(fields) => match fields.get("kind") {
            Some(Value::String(kind)) => Some(kind.clone()),
            _ => None,
        },
        _ => None,
    }
}

/// Write one line: sorted keys, no raw line break, so one event is one line.
#[must_use]
pub fn render(line: &Line) -> String {
    let mut out = String::new();
    json::render(&to_value(line), &mut out);
    out
}

/// Parse `source` and project it: every line, as it reads back. What
/// `diet check-log` prints and the conformance corpus pins.
///
/// # Errors
///
/// When `source` is not a log this reader reads.
pub fn project(source: &str) -> Result<Value, String> {
    read(source)
        .map(|read| {
            // In the spelling the log declared (#583).
            let declared = begins_with_the_session(&read.lines).unwrap_or(VERSION);
            let events = read.lines.iter().map(|line| match to_value(line) {
                Value::Object(mut object) => {
                    super::spelling::to_declared(&mut object, declared);
                    Value::Object(object)
                }
                other => other,
            });
            Value::Object(BTreeMap::from([
                ("events".to_owned(), Value::Array(events.collect())),
                (
                    "torn".to_owned(),
                    Value::Integer(i64::try_from(read.torn).unwrap_or(i64::MAX)),
                ),
            ]))
        })
        .map_err(|err| err.to_string())
}

// ---------------------------------------------------------------------------
// the rules that span lines
// ---------------------------------------------------------------------------

/// The first line is `session.start`: it carries the version, so a reader
/// knows what it is reading before it reads anything else. The version it
/// declares.
fn begins_with_the_session(lines: &[Line]) -> Result<i64, LogError> {
    if let Some(Event::SessionStart { version, .. }) = lines.first().map(|line| &line.event) {
        Ok(*version)
    } else {
        Err(LogError {
            line: 1,
            why: "the first line is not `session.start`".to_owned(),
        })
    }
}

/// Q4: an `idle.gap` is emitted once per gap, and references the
/// `turn.settled` that opened it -- the latest one.
fn gap_once(
    opened_by: u64,
    settlings: &BTreeSet<u64>,
    latest: Option<u64>,
    gapped: &mut BTreeSet<u64>,
) -> Result<(), String> {
    if !settlings.contains(&opened_by) {
        return Err(format!("seq {opened_by} is not an earlier `turn.settled`"));
    }
    if latest != Some(opened_by) {
        return Err(format!("seq {opened_by} is not the latest `turn.settled`"));
    }
    if !gapped.insert(opened_by) {
        return Err(format!("a second `idle.gap` opened by seq {opened_by}"));
    }
    Ok(())
}

/// A `meditation` (v6, #493): after the latest turn, settled, while the session
/// awaits and no fork is unsettled.
fn meditation_at(
    at_turn: u32,
    (reason, declared): (MeditationReason, i64),
    turns: u32,
    settled: &BTreeSet<u32>,
    state: State,
    forks: &Forks,
) -> Result<(), String> {
    if at_turn != turns {
        return Err(format!(
            "a meditation at turn {at_turn} where the latest is {turns}: a meditation follows the latest turn"
        ));
    }
    // The automatic meditation (v7, #617) is checked before every trunk request,
    // so it may refill under the turn whose next request it makes fit; that
    // turn's own exchange rides after the refill, as it rode after the trunk.
    if reason == MeditationReason::Window && state == State::Turn && !settled.contains(&turns) {
        return Ok(());
    }
    // A move the model accepted to meditate into (v47, N2): made at the
    // turn's next request boundary as a window refill is, so it refills under
    // the turn too, its exchange riding after the refill.
    if reason == MeditationReason::Phase
        && declared >= 47
        && state == State::Turn
        && !settled.contains(&turns)
    {
        return Ok(());
    }
    if turns > 0 && !settled.contains(&turns) {
        return Err(format!(
            "a meditation at turn {turns}, which has not settled: a meditation never refills under a turn"
        ));
    }
    if state != State::Awaiting {
        return Err(format!(
            "a meditation while the state is `{}`: a meditation is declared while the session awaits",
            state.tag()
        ));
    }
    if let Some(fork) = forks
        .of_turn
        .keys()
        .find(|fork| !forks.settled.contains_key(fork))
    {
        return Err(format!(
            "a meditation while fork {fork} is unsettled: the fork is cut from the trunk the meditation replaces"
        ));
    }
    Ok(())
}

/// The MCP servers that started, of a start's `mcp_servers`: none of them has
/// stopped yet.
fn started_servers(servers: Option<&[McpServer]>) -> impl Iterator<Item = (&str, bool)> {
    let started = servers.unwrap_or_default().iter();
    started
        .filter(|server| server.offers.is_ok())
        .map(|server| (server.name.as_str(), false))
}

/// What the whole-log rules of #374's forks (v5) carry from line to line.
/// The shadows' suggestions a log has answered (v34, #1031).
#[derive(Default)]
struct Suggestions {
    /// Each `fork.shadowed` line's `seq`, and the trunk request it is at.
    shadows: BTreeMap<u64, u64>,
    /// Each one a `suggestion` line answered.
    answered: BTreeSet<u64>,
    /// Each operator's fork's `seq`, and the trunk request it is at.
    operator_forks: BTreeMap<u64, u64>,
}

impl Suggestions {
    /// A `suggestion` line: it answers an earlier `fork.shadowed` line no
    /// other answered; accepted, it names an earlier operator's fork at the
    /// shadow's trunk request, and otherwise none.
    fn answer(
        &mut self,
        shadow: u64,
        outcome: SuggestionOutcome,
        fork: Option<u64>,
    ) -> Result<(), String> {
        let Some(&shadow_at) = self.shadows.get(&shadow) else {
            return Err(format!(
                "a suggestion answering seq {shadow}, which is no earlier `fork.shadowed` line"
            ));
        };
        if !self.answered.insert(shadow) {
            return Err(format!(
                "a second suggestion answering the shadow at seq {shadow}"
            ));
        }
        match (outcome, fork) {
            (SuggestionOutcome::Accepted, Some(fork)) => match self.operator_forks.get(&fork) {
                Some(&at) if at == shadow_at => Ok(()),
                Some(&at) => Err(format!(
                    "an accepted suggestion's fork at seq {at}, where its shadow is at {shadow_at}"
                )),
                None => Err(format!(
                    "an accepted suggestion naming seq {fork}, which is no earlier operator's fork"
                )),
            },
            (SuggestionOutcome::Accepted, None) => {
                Err("an accepted suggestion naming no fork".to_owned())
            }
            (_, Some(_)) => Err(format!(
                "a suggestion `{}` naming a fork: only an accepted one fired any",
                outcome.tag()
            )),
            (_, None) => Ok(()),
        }
    }
}

/// The corrections a log has answered (v41, #1050).
#[derive(Default)]
struct Corrections {
    /// Each `patch.refused` line's `seq`.
    refused: BTreeSet<u64>,
    /// Each one a `correction` line answered.
    answered: BTreeSet<u64>,
}

impl Corrections {
    /// A `correction` line: it answers an earlier `patch.refused` line no
    /// other answered; accepted, it names an entry, and otherwise none.
    fn answer(
        &mut self,
        refused: u64,
        outcome: SuggestionOutcome,
        entry: Option<&str>,
    ) -> Result<(), String> {
        if !self.refused.contains(&refused) {
            return Err(format!(
                "a correction answering seq {refused}, which is no earlier `patch.refused` line"
            ));
        }
        if !self.answered.insert(refused) {
            return Err(format!(
                "a second correction answering the refusal at seq {refused}"
            ));
        }
        match (outcome, entry) {
            (SuggestionOutcome::Accepted, None) => {
                Err("an accepted correction naming no entry".to_owned())
            }
            (SuggestionOutcome::Accepted, Some(_)) | (_, None) => Ok(()),
            (_, Some(_)) => Err(format!(
                "a correction `{}` naming an entry: only an accepted one changed any",
                outcome.tag()
            )),
        }
    }
}

#[derive(Default)]
struct Forks {
    /// The turns settled `final`.
    finals: BTreeSet<u32>,
    /// The trunk requests that have a `response`.
    answered: BTreeSet<u64>,
    /// Each fork's `seq`, to the turn it follows.
    of_turn: BTreeMap<u64, u32>,
    /// Each settled fork's `seq`, to how it ended.
    settled: BTreeMap<u64, ForkOutcome>,
    /// The turn the latest meditation followed (v6, #493): a fork of it, or of any
    /// turn before it, forks a warm tail the meditation replaced.
    meditated: Option<u32>,
    /// The latest meditation's `seq`: what an audit cut from its refill names
    /// (v7, `after_meditation`).
    last_meditation: Option<u64>,
    /// Each `tool_call` line's `seq`, to its turn: where a fork is cut
    /// during the turn (v8, #782).
    tool_calls: BTreeMap<u64, u32>,
    /// The forks cut during the turn (v8, #782): each runs beside the trunk
    /// and the others, never one after another.
    cut: BTreeSet<u64>,
    /// The chunks of a meditation's audit (v8): each may run beside the
    /// others.
    chunked: BTreeSet<u64>,
    /// Each turn's `ask`, by its `seq` (v10): where an arrival fork is cut.
    asks: BTreeMap<u32, u64>,
    /// The forks cut as the operator's message arrived (v10, #904): each
    /// before its turn's first trunk `request`, which waits for it.
    arrivals: BTreeSet<u64>,
    /// The fork line being checked, when it is cut on arrival.
    arrival: Option<u64>,
    /// Whether that line asks a model that the session changed from (v54).
    elsewhere: bool,
    /// The requests refused as longer than the window.
    overflowed: BTreeSet<u64>,
}

impl Forks {
    /// A `fork` (#374): on the `interview` lane, after the latest turn
    /// settled `final` and before the next `ask`, at that turn's answered
    /// trunk request, and the only fork in its gap -- or, carrying the
    /// `trigger` the interview cadence fired it on (v7, #564), one of the
    /// gap's forks, each opened after the one before it settled.
    ///
    /// A fork cut during the turn (v8, #782) is of the latest turn, settled
    /// or not, cut at a `tool_call` of that turn after the answered trunk
    /// `request` whose step it is, on `interview` with its `trigger`; it runs
    /// beside the trunk and the other forks, and the gap's own forks wait
    /// only for the gap's.
    fn fork(
        &mut self,
        seq: u64,
        (lane, of_turn, at, triggered): (Lane, u32, u64, bool),
        (after_meditation, cut, chunk): (Option<u64>, Option<u64>, Option<u64>),
        turns: u32,
        trunk: &BTreeMap<u32, u64>,
    ) -> Result<(), String> {
        if self.arrival.take() == Some(seq) {
            return self.arrival(
                seq,
                (lane, of_turn, at),
                (cut, after_meditation),
                (turns, trunk),
            );
        }
        if let Some(chunk) = chunk
            && lane != Lane::Audit
        {
            return Err(format!(
                "a fork on the `{}` lane naming chunk {chunk}: only a meditation's audit is \
                 asked in chunks",
                lane.tag()
            ));
        }
        if let Some(cut) = cut {
            if lane != Lane::Interview || !triggered || after_meditation.is_some() {
                return Err(format!(
                    "a fork cut at {cut} that is not an `interview` fork with its `trigger`: only \
                     a step's fork is cut during the turn"
                ));
            }
            if of_turn != turns || !self.answered.contains(&at) {
                return Err(format!(
                    "a fork of turn {of_turn} cut at {cut} from request {at}: a fork cut during \
                     the turn is of the latest turn (here {turns}), from its answered trunk \
                     `request`"
                ));
            }
            if self.tool_calls.get(&cut) != Some(&of_turn) || cut < at {
                return Err(format!(
                    "a fork cut at {cut}, which is not a `tool_call` of turn {of_turn} after \
                     request {at}"
                ));
            }
            self.cut.insert(seq);
            self.of_turn.insert(seq, of_turn);
            return Ok(());
        }
        if lane == Lane::Trunk {
            return Err(format!(
                "a fork on the `{}` lane: a fork's call is made on `interview`, or a meditation's \
                 audit on `audit`",
                lane.tag()
            ));
        }
        // A meditation's audit (v7, #504) follows whatever forks the gap ran, once
        // they settled: it is one more call in the gap, never a second
        // interview.
        let triggered = triggered || lane == Lane::Audit;
        // A meditation's audit after turns that failed (#729) is of the
        // latest turn that settled `final`, every later one settled otherwise.
        let latest_final =
            lane == Lane::Audit && of_turn < turns && self.finals.last() == Some(&of_turn);
        if (of_turn != turns && !latest_final) || !self.finals.contains(&of_turn) {
            return Err(format!(
                "a fork of turn {of_turn} outside its gap: a fork follows the latest turn \
                 (here {turns}) once it settled `final`, before the next `ask`"
            ));
        }
        if trunk.get(&of_turn) != Some(&at) || !self.answered.contains(&at) {
            return Err(format!(
                "a fork at seq {at}, which is not turn {of_turn}'s answered trunk `request`"
            ));
        }
        // A meditation's audit cut from the latest meditation's refill (v7): a meditation
        // declared again with no turn between, to reconcile the operator's
        // changes since that refill. It names that meditation.
        if let Some(meditation) = after_meditation {
            if lane != Lane::Audit || self.last_meditation != Some(meditation) {
                return Err(format!(
                    "a fork `after_meditation` {meditation}: only a meditation's audit is cut from a refill, \
                     and it names the latest meditation"
                ));
            }
        } else if self
            .last_meditation
            .is_some_and(|meditation| meditation > at)
        {
            // The latest meditation came after the request the fork is cut
            // from, so it replaced that trunk. One before it -- a window
            // meditation under the fork's own turn, before that turn's last
            // request (#728) -- did not.
            return Err(format!(
                "a fork of turn {of_turn} after a meditation that followed it: the meditation replaced the \
                 trunk the fork would be cut from"
            ));
        }
        self.in_its_gap(seq, (of_turn, triggered), chunk)
    }

    /// A fork cut as the operator's message arrived (v10, #904): the
    /// refutation interview's, on `interview`, of the latest turn, at its
    /// `ask`, before the turn's first trunk `request`.
    fn arrival(
        &mut self,
        seq: u64,
        (lane, of_turn, at): (Lane, u32, u64),
        (cut, after_meditation): (Option<u64>, Option<u64>),
        (turns, trunk): (u32, &BTreeMap<u32, u64>),
    ) -> Result<(), String> {
        if lane != Lane::Interview || cut.is_some() || after_meditation.is_some() {
            return Err(
                "an `arrival` fork that is not an `interview` fork at an `ask`: only the \
                 operator's refutation interview is cut as a message arrives"
                    .to_owned(),
            );
        }
        if of_turn != turns || self.asks.get(&of_turn) != Some(&at) {
            return Err(format!(
                "an `arrival` fork of turn {of_turn} at seq {at}, which is not the latest \
                 turn's (here {turns}) `ask`"
            ));
        }
        // The model before a change (v54, #1182) is also asked once the new
        // one has refused that request as longer than its window.
        let refused = |request: &u64| self.elsewhere && self.overflowed.contains(request);
        if trunk.get(&of_turn).is_some_and(|sent| !refused(sent)) {
            return Err(format!(
                "an `arrival` fork of turn {of_turn} after its trunk `request`: the turn's \
                 first request waits for it"
            ));
        }
        self.arrivals.insert(seq);
        self.of_turn.insert(seq, of_turn);
        Ok(())
    }

    /// A trunk `request` of `turn` (v10): never while the turn's arrival fork
    /// is unsettled, which it waits for.
    fn trunk_after_arrival(&self, turn: u32) -> Result<(), String> {
        match self
            .arrivals
            .iter()
            .find(|fork| self.of_turn.get(fork) == Some(&turn) && !self.settled.contains_key(fork))
        {
            Some(fork) => Err(format!(
                "a trunk request of turn {turn} while its `arrival` fork {fork} is unsettled: \
                 the turn's first request waits for it"
            )),
            None => Ok(()),
        }
    }

    /// The operator's fork (v32, #1021): on `interview`, following the
    /// latest turn `of_turn`, at an answered trunk `request` -- of that turn
    /// or an earlier one -- the latest meditation did not replace, cut, when
    /// it names one, at a `tool_call` at or after it. It answers to no gap:
    /// it is cut while the session awaits, whenever the operator asks.
    fn operator(
        &mut self,
        seq: u64,
        (lane, of_turn, at): (Lane, u32, u64),
        cut: Option<u64>,
    ) -> Result<(), String> {
        if lane != Lane::Interview {
            return Err(format!(
                "an operator's fork on the `{}` lane: it is asked on `interview`",
                lane.tag()
            ));
        }
        if !self.answered.contains(&at) {
            return Err(format!(
                "an operator's fork at seq {at}, which is not an answered trunk `request`"
            ));
        }
        if self
            .last_meditation
            .is_some_and(|meditation| meditation > at)
        {
            return Err(format!(
                "an operator's fork at seq {at}, before the latest meditation: it replaced the \
                 trunk the fork would be cut from"
            ));
        }
        if let Some(cut) = cut
            && (!self.tool_calls.contains_key(&cut) || cut < at)
        {
            return Err(format!(
                "an operator's fork cut at {cut}, which is not a `tool_call` at or after \
                 request {at}"
            ));
        }
        self.cut.insert(seq);
        self.of_turn.insert(seq, of_turn);
        Ok(())
    }

    /// A gap's fork after the gap's others: one alone, or each named by its
    /// `trigger`, each after the one before settled -- but a meditation's
    /// audit's chunk, which runs beside its audit's other chunks.
    fn in_its_gap(
        &mut self,
        seq: u64,
        (of_turn, triggered): (u32, bool),
        chunk: Option<u64>,
    ) -> Result<(), String> {
        let earlier: Vec<u64> = self
            .of_turn
            .iter()
            .filter(|(fork, turn)| **turn == of_turn && !self.cut.contains(fork))
            .map(|(fork, _)| *fork)
            .collect();
        if !earlier.is_empty() && !triggered {
            return Err(format!(
                "a second fork in the gap after turn {of_turn}: at most one fork per gap, \
                 unless each names the `trigger` the interview cadence fired it on"
            ));
        }
        if let Some(open) = earlier.iter().find(|fork| {
            !(self.settled.contains_key(fork) || chunk.is_some() && self.chunked.contains(fork))
        }) {
            return Err(match chunk {
                Some(chunk) => format!(
                    "chunk {chunk} of an audit while fork {open}, no audit's chunk, is \
                     unsettled: a chunk runs beside only its audit's other chunks"
                ),
                None => format!(
                    "a fork in the gap after turn {of_turn} while fork {open} is unsettled: a \
                     gap's forks run one after another, but for an audit's chunks"
                ),
            });
        }
        if chunk.is_some() {
            self.chunked.insert(seq);
        }
        self.of_turn.insert(seq, of_turn);
        Ok(())
    }

    /// A `request`'s `fork` (#374): an `interview` request names an earlier
    /// fork not yet settled; a trunk request names none, and a meditation's
    /// pre-warm none (v12, #555).
    fn request(&self, lane: Lane, fork: Option<u64>) -> Result<(), String> {
        let Some(fork) = fork else {
            if !matches!(lane, Lane::Trunk | Lane::Warm | Lane::Summary) {
                return Err(format!(
                    "a `{}` request carries no `fork`: it names the fork it is the call of",
                    lane.tag()
                ));
            }
            return Ok(());
        };
        if matches!(lane, Lane::Trunk | Lane::Warm | Lane::Summary) {
            return Err(format!(
                "a {} request carries `fork` {fork}: only an `interview` request is a fork's",
                lane.tag()
            ));
        }
        if !self.of_turn.contains_key(&fork) {
            return Err(format!("`fork` {fork} is not an earlier `fork`"));
        }
        if self.settled.contains_key(&fork) {
            return Err(format!("`fork` {fork} is already settled"));
        }
        Ok(())
    }

    /// A `fork.settled` (#374): once per fork, after it.
    fn settle(&mut self, fork: u64, outcome: ForkOutcome) -> Result<(), String> {
        if !self.of_turn.contains_key(&fork) {
            return Err(format!("`fork` {fork} is not an earlier `fork`"));
        }
        if self.settled.insert(fork, outcome).is_some() {
            return Err(format!("fork {fork} settled twice"));
        }
        Ok(())
    }

    /// A `patch` (#374): it cites a fork already settled `value`.
    fn patch(&self, fork: u64) -> Result<(), String> {
        match self.settled.get(&fork) {
            Some(outcome) if *outcome != ForkOutcome::Value => Err(format!(
                "a patch of fork {fork}, which settled `{}`: only a fork settled `value` patches",
                outcome.tag()
            )),
            Some(_) => Ok(()),
            None => Err(format!(
                "a patch of fork {fork}, which is not an earlier settled `fork`"
            )),
        }
    }
}

/// A request ends once: a `response`, a `cancelled` or a `request.failed`
/// (the module's own rule, "a cancelled call is `cancelled`, never a
/// `response`"; found by #137's review).
fn ends_once(event: &Event, request: u64, ended: &mut BTreeSet<u64>) -> Result<(), String> {
    if ended.insert(request) {
        return Ok(());
    }
    let kind = match event {
        Event::Response { .. } => Kind::Response,
        Event::Cancelled { .. } => Kind::Cancelled,
        _ => Kind::RequestFailed,
    };
    Err(format!(
        "a `{}` for request {request}, which has already ended",
        kind.tag()
    ))
}

/// A line about a call cites an earlier `request`. A `delta`, a
/// `progress` or a `request.retried` cites one still in flight; a
/// `response`, `cancelled` or `request.failed` ends it, once.
fn cites(event: &Event, requests: &BTreeSet<u64>, ended: &mut BTreeSet<u64>) -> Result<(), String> {
    let request = match event {
        Event::Delta { request, .. }
        | Event::Progress { request, .. }
        | Event::RequestRetried { request, .. }
        | Event::Cancelled { request, .. }
        | Event::RequestFailed { request, .. } => *request,
        Event::Response { to_request, .. } => *to_request,
        _ => return Ok(()),
    };
    if !requests.contains(&request) {
        return Err(format!("seq {request} is not an earlier `request`"));
    }
    match event {
        Event::Delta { .. } | Event::Progress { .. } | Event::RequestRetried { .. } => {
            if ended.contains(&request) {
                let kind = match event {
                    Event::Delta { .. } => Kind::Delta,
                    Event::Progress { .. } => Kind::Progress,
                    _ => Kind::RequestRetried,
                };
                return Err(format!(
                    "a `{}` for request {request}, which has already ended",
                    kind.tag()
                ));
            }
            Ok(())
        }
        _ => ends_once(event, request, ended),
    }
}

/// A `tool_call` cites an earlier `request`, as [`cites`] has it, but does
/// not end it: the call's line is written at its outcome, which can come
/// after its request's `response` (v3).
fn called_from(cited: u64, requests: &BTreeSet<u64>) -> Result<(), String> {
    if !requests.contains(&cited) {
        return Err(format!(
            "a `tool_call` cites seq {cited}, which is not an earlier `request`"
        ));
    }
    Ok(())
}

/// A `tool_call` names its request's turn, and a call -- its request and
/// its `id` -- leaves at most one line (v3, #297 Q1: every call the model
/// made leaves exactly one line; that each streamed call leaves one is the
/// writer's obligation, not read here).
fn called_once(
    request: u64,
    turn: u32,
    id: &str,
    request_turns: &BTreeMap<u64, u32>,
    calls: &mut BTreeSet<(u64, String)>,
) -> Result<(), String> {
    if let Some(&asked) = request_turns.get(&request)
        && asked != turn
    {
        return Err(format!(
            "a `tool_call` names turn {turn}, and its request {request} is turn {asked}"
        ));
    }
    if !calls.insert((request, id.to_owned())) {
        return Err(format!(
            "a second `tool_call` for call `{id}` of request {request}: a call leaves one line"
        ));
    }
    Ok(())
}

/// A served session -- its `session.start` carries the substrate claim --
/// records each call's confinement: `unrecorded` is a placed replay's word,
/// allowed only where the claim is absent, and `isolation` and `network` are
/// each checked on their own (#297, ruled at 5975651100).
fn confinement_recorded(
    claimed: bool,
    isolation: Option<Isolation>,
    network: Option<Network>,
) -> Result<(), String> {
    if claimed && isolation == Some(Isolation::Unrecorded) {
        return Err(
            "a `tool_call` whose `isolation` is `unrecorded`, in a session whose \
             `session.start` carries the substrate claim"
                .to_owned(),
        );
    }
    if claimed && network == Some(Network::Unrecorded) {
        return Err(
            "a `tool_call` whose `network` is `unrecorded`, in a session whose \
             `session.start` carries the substrate claim"
                .to_owned(),
        );
    }
    Ok(())
}

/// A turn settled `capped` stopped at its output cap: its trunk call's
/// `response` -- the turn's latest trunk `request`'s -- says so with
/// `capped: true` (v3, #290).
fn settled_capped(
    turn: u32,
    trunk: &BTreeMap<u32, u64>,
    capped: &BTreeSet<u64>,
) -> Result<(), String> {
    let response_capped = trunk
        .get(&turn)
        .is_some_and(|request| capped.contains(request));
    if !response_capped {
        return Err(format!(
            "turn {turn} settled `capped`, and its trunk `response` does not carry \
             `capped: true`"
        ));
    }
    Ok(())
}

/// `seq` counts from 0 without a gap, and `t` never goes back.
fn in_order(line: &Line, index: usize, last_t: u64) -> Result<(), String> {
    if line.seq != index as u64 {
        return Err(format!(
            "`seq` is {}, where the line's position is {index}",
            line.seq
        ));
    }
    if line.t < last_t {
        return Err(format!("`t` went back from {last_t} to {}", line.t));
    }
    Ok(())
}

/// A value -- not a key -- that arrived after its key did (#1050), with
/// the version it arrived in: a wrap that keeps nothing (v40), a note the
/// user's words vouch for (v39), and an operator's approval that says no why
/// ([`NO_WHY`]).
fn value_arrived(kind: Kind, object: &BTreeMap<String, Value>) -> Option<(i64, String)> {
    if matches!(kind, Kind::WrapAccepted | Kind::Wrapped) && !object.contains_key("entry") {
        return Some((40, format!("`{}` carries no `entry`", kind.tag())));
    }
    if kind == Kind::Patch
        && let Some(Value::Object(entry)) = object.get("entry")
        && entry.get("authority") == Some(&Value::String(USER_STATED.to_owned()))
    {
        return Some((
            39,
            "`patch`'s `entry.authority` is `user-stated`".to_owned(),
        ));
    }
    if kind == Kind::ToolCall
        && let Some(Value::Object(approval)) = object.get("approval")
        && approval.contains_key("decided_at")
        && !approval.contains_key("why")
    {
        let what = "`tool_call`'s `approval` carries no `why`".to_owned();
        return Some((NO_WHY, what));
    }
    None
}

/// What in `line` arrived after the version the log declares, if anything:
/// its kind, a key it carries, or a tag it holds -- each read off
/// [`introduced`], [`schema`]'s `since` and [`tag_introduced`], the one
/// declaration of what arrived when.
fn beyond(line: &Line, declared: i64) -> Option<String> {
    let Value::Object(object) = to_value(line) else {
        return None;
    };
    let kind = match object.get("kind") {
        Some(Value::String(tag)) => Kind::from_tag(tag)?,
        _ => return None,
    };
    let arrived = |since: i64, what: String| {
        (since > declared).then(|| {
            format!("{what}, which arrived in v{since}, and this log declares v{declared}")
        })
    };
    if let Some(why) = arrived(introduced(kind), format!("a `{}` line", kind.tag())) {
        return Some(why);
    }
    // A phase ruling's `keep` arrived in v8, for v7's `continue` (#788).
    if kind == Kind::PhaseRuled
        && object.get("choice") == Some(&Value::String("keep".to_owned()))
        && let Some(why) = arrived(8, "`phase.ruled`'s `choice` is `keep`".to_owned())
    {
        return Some(why);
    }
    if let Some((since, what)) = value_arrived(kind, &object)
        && let Some(why) = arrived(since, what)
    {
        return Some(why);
    }
    for field in schema(kind) {
        let Some(value) = object.get(field.key) else {
            continue;
        };
        if let Some(why) = arrived(
            field.since,
            format!("`{}` carries `{}`", kind.tag(), field.key),
        ) {
            return Some(why);
        }
        if let (Holds::Tag(tags), Value::String(tag)) = (field.holds, value)
            && let Some(why) = arrived(
                tag_introduced(tags, tag),
                format!("`{}`'s `{}` is `{tag}`", kind.tag(), field.key),
            )
        {
            return Some(why);
        }
        // A run's keys arrived after the run: `arms` in v22 (#932).
        if let (Holds::Run, Value::Object(inner)) = (field.holds, value) {
            for nested in RUN.iter().filter(|nested| inner.contains_key(nested.key)) {
                if let Some(why) = arrived(
                    nested.since,
                    format!(
                        "`{}`'s `{}` carries `{}`",
                        kind.tag(),
                        field.key,
                        nested.key
                    ),
                ) {
                    return Some(why);
                }
            }
        }
        // One object down: a tag that arrived after its object did (the
        // approval scope `off`, v7).
        if let (Some(inner_fields), Value::Object(inner)) = (object_fields(field.holds), value) {
            for nested in inner_fields {
                // A key that arrived after its object did (`carried_from`'s
                // worktree, v26): every nested key's `since` is read, not
                // only a run's.
                if inner.contains_key(nested.key)
                    && let Some(why) = arrived(
                        nested.since,
                        format!(
                            "`{}`'s `{}` carries `{}`",
                            kind.tag(),
                            field.key,
                            nested.key
                        ),
                    )
                {
                    return Some(why);
                }
                if let (Holds::Tag(tags), Some(Value::String(tag))) =
                    (nested.holds, inner.get(nested.key))
                    && let Some(why) = arrived(
                        tag_introduced(tags, tag),
                        format!(
                            "`{}`'s `{}.{}` is `{tag}`",
                            kind.tag(),
                            field.key,
                            nested.key
                        ),
                    )
                {
                    return Some(why);
                }
            }
        }
    }
    None
}

/// A fork's `timing` when it was cut as the operator's message arrived
/// (v10, #904): the session's `Timing::Arrival` word.
pub const ARRIVAL: &str = "arrival";

/// The lines of `lines` that hold (v59, #1180): each one but those that a
/// `turn.undone` line took back. Every reader of a log goes by these, so that a
/// turn that was taken back is to it as if it had never been. `seq` is not the
/// place of a line among them.
#[must_use]
pub fn holding(lines: &[Line]) -> Cow<'_, [Line]> {
    let undone = |line: &&Line| matches!(line.event, Event::TurnUndone { .. });
    if !lines.iter().any(|line| undone(&line)) {
        return Cow::Borrowed(lines);
    }
    let mut held: Vec<&Line> = Vec::with_capacity(lines.len());
    for line in lines {
        if let Event::TurnUndone { from, stays, .. } = &line.event {
            let since = held.split_off(held.partition_point(|line| line.seq < *from));
            let (stay, gone): (Vec<&Line>, Vec<&Line>) = since
                .into_iter()
                .partition(|line| stays.contains(&line.seq));
            let taken: Vec<u64> = gone.iter().filter_map(|line| took(&line.event)).collect();
            held.retain(|line| !taken.contains(&line.seq));
            held.extend(stay);
        }
        held.push(line);
    }
    Cow::Owned(held.into_iter().cloned().collect())
}

/// The `steer` line of the message that a turn took with a line like `event`: one
/// that the operator had sent while a turn ran. It was held before the turn, where
/// it began the turn. It leaves with the turn that took it, since its words go back
/// to the operator then.
#[must_use]
pub fn took(event: &Event) -> Option<u64> {
    match event {
        Event::Ask { steer, .. } => *steer,
        Event::Steered { steer, .. } => Some(*steer),
        _ => None,
    }
}

/// Whether a line like `event` can hold on when the turn that it came after is
/// taken back (v59, #1180): what the operator did with their own hand to working
/// memory and to an earlier output, the commands that they ran, the end of what
/// an earlier turn began, and the end of an MCP server, which nothing starts again.
#[must_use]
pub fn may_stay(event: &Event) -> bool {
    match event {
        Event::Patch { lane, .. } => lane.as_deref() == Some(crate::object::OPERATOR),
        Event::Flag { .. }
        | Event::WrapAccepted { .. }
        | Event::OperatorNote { .. }
        | Event::Shell { .. }
        | Event::ShellEnded { .. }
        | Event::BackgroundEnded { .. }
        | Event::McpEnded { .. }
        | Event::FilesChanged { .. } => true,
        _ => false,
    }
}

/// A `turn.undone` line (v59, #1180) after the lines `held`, the ones that held
/// until then: between turns, of the last turn, from its `ask`; and each line
/// that it says stays is one since that may.
fn taken_back(held: &[Line], (turn, from): (u32, u64), stays: &[u64]) -> Result<(), String> {
    let state = held.iter().rev().find_map(|line| match line.event {
        Event::Settlement { to, .. } => Some(to),
        _ => None,
    });
    if let Some(state) = state.filter(|state| *state != State::Awaiting) {
        return Err(format!("turn {turn} undone in the state `{}`", state.tag()));
    }
    let last = held.iter().rev().find_map(|line| match line.event {
        Event::Ask { turn, .. } => Some((turn, line.seq)),
        _ => None,
    });
    if last != Some((turn, from)) {
        return Err(format!(
            "turn {turn} undone from seq {from}, where {}",
            last.map_or_else(
                || "there is no turn".to_owned(),
                |(turn, from)| format!("the last one is turn {turn}, from seq {from}")
            )
        ));
    }
    let mut last = from;
    for seq in stays {
        let there = held.binary_search_by_key(seq, |line| line.seq);
        if *seq <= last || !there.is_ok_and(|at| may_stay(&held[at].event)) {
            return Err(format!(
                "seq {seq} stays, which is no line after seq {last} that can"
            ));
        }
        last = *seq;
    }
    Ok(())
}

/// Every rule that no single line can break alone. They are about the lines
/// that hold ([`holding`]): where an undo came, the ones that held until then;
/// and at the end, the ones that hold there.
fn check(lines: &[Line]) -> Result<(), LogError> {
    let declared = begins_with_the_session(lines)?;
    let mut last_t = 0_u64;
    for (index, line) in lines.iter().enumerate() {
        let at = |why| LogError {
            line: index + 1,
            why,
        };
        in_order(line, index, last_t).map_err(at)?;
        last_t = line.t;
        if let Event::TurnUndone {
            turn, from, stays, ..
        } = &line.event
        {
            let held = holding(&lines[..index]);
            check_held(&held, declared)?;
            taken_back(&held, (*turn, *from), stays).map_err(at)?;
        }
    }
    check_held(&holding(lines), declared)
}

/// [`check`], of the lines that hold, in a log that declares v`declared`.
#[allow(clippy::too_many_lines)]
fn check_held(lines: &[Line], declared: i64) -> Result<(), LogError> {
    let at = |index: usize, why: String| LogError {
        line: usize::try_from(lines[index].seq).map_or(0, |seq| seq + 1),
        why,
    };
    let mut state = State::Awaiting;
    // A session that goes on from another's end counts its turns on (v55):
    // the ones before are settled, whatever they came to there.
    let resumed = match &lines[0].event {
        Event::SessionStart {
            resumed_from: Some(from),
            ..
        } => Some(from.turns),
        _ => None,
    };
    // What came along from another session: what the operator said also where
    // this one was carried from the other's refill (v58).
    let carried = matches!(
        lines[0].event,
        Event::SessionStart {
            carried_from: Some(_),
            ..
        }
    );
    let came_along = |event: &Event| {
        let said = matches!(event, Event::AskReturned { .. });
        resumed.is_some() || (said && carried && declared >= BESIDE_A_CARRY)
    };
    let mut turns = resumed.unwrap_or(0);
    let mut settled: BTreeSet<u32> = resumed.into_iter().collect();
    let mut requests = BTreeSet::new();
    let mut settlings = BTreeSet::new();
    let mut ended = BTreeSet::new();
    let mut latest_settling = None;
    let mut gapped = BTreeSet::new();
    let mut trunk = BTreeMap::new();
    let mut capped = BTreeSet::new();
    let mut request_turns = BTreeMap::new();
    let mut calls = BTreeSet::new();
    let mut forks = Forks::default();
    // Background jobs (v7, #614): each started by one `tool_call`, ended once.
    let mut jobs: BTreeMap<String, bool> = BTreeMap::new();
    // Self-capture calls (v7, #609), by id: what a skipped fork cites (#611).
    let mut captured: BTreeSet<String> = BTreeSet::new();
    // The shadows' suggestions (v34, #1031): what each answers.
    let mut suggestions = Suggestions::default();
    let mut corrections = Corrections::default();
    // The operator's queued forks (v48, audit 7), by their line's `t`, not
    // yet named by the `fork` that fired: each with its question.
    let mut queued_forks: BTreeMap<u64, String> = BTreeMap::new();
    // What the operator said while a turn ran (v53).
    let mut steers = Steers::default();
    // Each command the operator ran, by its `shell` line's `seq`, and whether
    // it has ended.
    let mut shells: BTreeMap<u64, bool> = BTreeMap::new();
    // Each turn that told of one, with it.
    let mut shells_told: BTreeSet<(u32, u64)> = BTreeSet::new();
    // Each entry a patch wrote, and whether it is the operator's pin (v52).
    let mut pins: BTreeMap<&str, bool> = BTreeMap::new();
    // The models asked so far, the one in force last (v54, #1182).
    let mut models: Vec<&str> = Vec::new();
    // The levels of effort asked for (v57, #1182).
    let mut efforts = Efforts::default();
    // The turns whose files a line has named (v59).
    let mut named: BTreeSet<u32> = BTreeSet::new();
    // Each MCP server that started, and whether it has stopped.
    let mut servers: BTreeMap<&str, bool> = BTreeMap::new();
    let mut claimed = false;
    for (index, line) in lines.iter().enumerate() {
        if let Some(why) = beyond(line, declared) {
            return Err(at(index, why));
        }
        efforts.asked(line);
        match &line.event {
            Event::ForkQueued { question } => {
                queued_forks.insert(line.t, question.clone());
            }
            Event::Steer { turn, text, files } => {
                // Between a turn's end and the ask that a held message
                // becomes, another is held behind it.
                let runs = matches!(state, State::Turn | State::Capture)
                    || (state == State::Awaiting && !steers.held.is_empty());
                if !runs || *turn != turns {
                    return Err(at(
                        index,
                        format!(
                            "a message held at turn {turn}, where the latest is {turns} and the \
                             state is `{}`",
                            state.tag()
                        ),
                    ));
                }
                steers.held.push((line.seq, text, files.as_ref()));
            }
            Event::Steered { turn, steer } => {
                if state != State::Turn || *turn != turns {
                    return Err(at(
                        index,
                        format!("a message joined turn {turn}, which does not run"),
                    ));
                }
                steers
                    .joins(*turn, trunk.get(turn).copied())
                    .and_then(|()| steers.next(*steer))
                    .map_err(|why| at(index, why))?;
            }
            Event::SteerReturned { steer } => {
                steers.returned(*steer).map_err(|why| at(index, why))?;
            }
            // What came with the session this one goes on from stands before
            // the first ask (v55).
            Event::AskReturned { .. }
            | Event::Patch {
                carried: Some(_), ..
            } if !came_along(&line.event) || !forks.asks.is_empty() => {
                let why = if came_along(&line.event) {
                    "brought along from another session, after the first ask of this one".to_owned()
                } else if carried && matches!(line.event, Event::AskReturned { .. }) {
                    format!(
                        "a v{declared} log whose carried session gives words back, which \
                         arrived in v{BESIDE_A_CARRY}"
                    )
                } else {
                    "brought along from another session, and this one goes on from none".to_owned()
                };
                return Err(at(index, why));
            }
            Event::EarlierLeftOut {
                turn,
                outputs,
                said,
                ..
            } => {
                let faults = [
                    (resumed.is_none() && !carried, EARLIER_OF_NONE),
                    (
                        state != State::Turn || *turn != turns,
                        "left out of an earlier session, with a turn that does not run",
                    ),
                    (
                        *outputs == 0 && said.is_none(),
                        "left out of an earlier session, and it was nothing",
                    ),
                ];
                if let Some((_, why)) = faults.into_iter().find(|(is, _)| *is) {
                    return Err(at(index, why.to_owned()));
                }
            }
            Event::SessionStart { .. } if index > 0 => {
                return Err(at(index, "a second `session.start`".to_owned()));
            }
            Event::SessionStart {
                answer_tool_sha256: Some(_),
                ..
            } if declared >= 30 => {
                // v30 replaced the one answer tool's digest with the list (#971).
                return Err(at(
                    index,
                    format!(
                        "`session.start` carries `answer_tool_sha256`, which v30 replaced \
                         with `answer_tools_sha256`, and this log declares v{declared}"
                    ),
                ));
            }
            Event::SessionStart {
                claim,
                model,
                mcp_servers,
                ..
            } => {
                models.push(model);
                servers = started_servers(mcp_servers.as_deref()).collect();
                // v7 replaced the claim's two older keys with `served` (#509).
                if declared >= 7
                    && let Some(SubstrateClaim {
                        engine: ClaimedEngine::Checked { .. },
                        ..
                    }) = claim
                {
                    return Err(at(
                        index,
                        format!(
                            "`session.start` carries `engine_build` and `engine_identity`, \
                             which v7 replaced with `served`, and this log declares v{declared}"
                        ),
                    ));
                }
                claimed = claim.is_some();
            }
            Event::EffortChanged {
                from,
                to,
                request,
                said,
            } => {
                let between_turns = state == State::Awaiting && steers.held.is_empty();
                efforts
                    .changed(
                        (from.as_deref(), to.as_deref()),
                        (*request, said.is_some()),
                        between_turns,
                    )
                    .map_err(|why| at(index, why))?;
            }
            Event::ModelChanged { from, to, .. } => {
                if state != State::Awaiting || !steers.held.is_empty() {
                    return Err(at(
                        index,
                        "a change of model while a turn runs, or while a message waits".to_owned(),
                    ));
                }
                if models.last() != Some(&from.as_str()) {
                    return Err(at(
                        index,
                        format!(
                            "a change of model from `{from}` to `{to}`, where the model is `{}`",
                            models.last().unwrap_or(&"")
                        ),
                    ));
                }
                models.push(to);
            }
            Event::Settlement { from, to } => {
                if *from != state {
                    return Err(at(
                        index,
                        format!(
                            "a settlement from `{}` where the state is `{}`",
                            from.tag(),
                            state.tag()
                        ),
                    ));
                }
                state = *to;
                if state == State::Ended
                    && let Some((shell, _)) = shells.iter().find(|(_, ended)| !**ended)
                {
                    return Err(at(
                        index,
                        format!("the session ended with the command at seq {shell} still running"),
                    ));
                }
                if let (State::Ended, Some((held, ..))) = (state, steers.held.first()) {
                    return Err(at(
                        index,
                        format!(
                            "the session ended with the message at seq {held} neither sent nor \
                             returned"
                        ),
                    ));
                }
            }
            Event::Ask {
                turn,
                text,
                files,
                steer,
                ..
            } => {
                if *turn != turns + 1 {
                    return Err(at(index, format!("turn {turn} follows turn {turns}")));
                }
                // The oldest message still held, sent as the ask it is (v53),
                // which no other ask goes ahead of.
                if let (None, Some((held, ..))) = (steer, steers.held.first()) {
                    return Err(at(
                        index,
                        format!("an ask went ahead of the message held since seq {held}"),
                    ));
                }
                if let Some(steer) = steer {
                    let held = steers.next(*steer).map_err(|why| at(index, why))?;
                    if held != (text.as_str(), files.as_ref()) {
                        return Err(at(
                            index,
                            format!(
                                "an ask names the message at seq {steer}, and its words or its \
                                 files are not that message's"
                            ),
                        ));
                    }
                    steers.opened.insert(*turn);
                }
                turns = *turn;
                forks.asks.insert(*turn, line.seq);
            }
            // What the operator does before the first message is in no turn.
            Event::Flag { turn: 0, .. }
            | Event::TangentOpen { at_turn: 0, .. }
            | Event::TangentClose { at_turn: 0, .. }
                if turns > 0 =>
            {
                let kind = kind_of(line).unwrap_or_default();
                return Err(at(
                    index,
                    format!("a `{kind}` that counts no turn, where the latest is {turns}"),
                ));
            }
            Event::Request {
                turn, lane, fork, ..
            } => {
                // A meditation's audit runs when the meditation does, which
                // turns asked after it fired may precede (#945): its request
                // names the turn its own fork was cut at, never a later one.
                let late_audit = *lane == Lane::Audit
                    && *turn <= turns
                    && fork.is_some_and(|fork| forks.of_turn.get(&fork) == Some(turn));
                if *turn == 0 || (*turn != turns && !late_audit) {
                    return Err(at(
                        index,
                        format!("a request for turn {turn} where the latest is {turns}"),
                    ));
                }
                forks.request(*lane, *fork).map_err(|why| at(index, why))?;
                if *lane == Lane::Trunk {
                    forks
                        .trunk_after_arrival(*turn)
                        .map_err(|why| at(index, why))?;
                }
                requests.insert(line.seq);
                request_turns.insert(line.seq, *turn);
                if *lane == Lane::Trunk {
                    trunk.insert(*turn, line.seq);
                }
            }
            Event::StopAsked { turn } if *turn == 0 || *turn > turns => {
                return Err(at(index, format!("a stop for turn {turn}, never asked")));
            }
            Event::TurnSettled { turn, reason } => {
                if *turn == 0 || *turn > turns {
                    return Err(at(index, format!("turn {turn} settled, never asked")));
                }
                if !settled.insert(*turn) {
                    return Err(at(index, format!("turn {turn} settled twice")));
                }
                if *reason == SettleReason::Capped {
                    settled_capped(*turn, &trunk, &capped).map_err(|why| at(index, why))?;
                }
                if *reason == SettleReason::Final {
                    forks.finals.insert(*turn);
                }
                if !matches!(reason, SettleReason::Final | SettleReason::MaxSteps) {
                    let held = steers.held.iter().map(|(held, ..)| *held);
                    steers.cut_short.extend(held);
                }
                settlings.insert(line.seq);
                latest_settling = Some(line.seq);
            }
            Event::IdleGap { opened_by, .. } => {
                gap_once(*opened_by, &settlings, latest_settling, &mut gapped)
                    .map_err(|why| at(index, why))?;
            }
            event @ (Event::Delta { .. }
            | Event::Progress { .. }
            | Event::RequestRetried { .. }
            | Event::Response { .. }
            | Event::Cancelled { .. }
            | Event::RequestFailed { .. }) => {
                cites(event, &requests, &mut ended).map_err(|why| at(index, why))?;
                if let Event::RequestRetried {
                    status: status @ (429 | 529),
                    image_refused: Some(_),
                    ..
                } = event
                {
                    return Err(at(
                        index,
                        format!("an image refused with {status}, which only limits the rate"),
                    ));
                }
                if let Event::Delta {
                    request,
                    piece: Piece::ToolCall { index: call, .. },
                } = event
                {
                    steers.calls.entry(*request).or_default().0.insert(*call);
                }
                if let Event::RequestFailed {
                    request,
                    reason: FailReason::ContextOverflow,
                    ..
                } = event
                {
                    forks.overflowed.insert(*request);
                }
                if let Event::Response {
                    to_request,
                    capped: Some(true),
                    ..
                } = event
                {
                    capped.insert(*to_request);
                }
                if let Event::Response { to_request, .. } = event
                    && trunk.values().any(|request| request == to_request)
                {
                    forks.answered.insert(*to_request);
                }
            }
            Event::Fork {
                lane,
                of_turn,
                at: forked_at,
                why,
                trigger,
                after_meditation,
                cut,
                chunk,
                timing,
                queued_at,
                question,
                imperative,
                model,
                ..
            } => {
                // Asked of a model that the session changed from (v54, #1182).
                if let Some(asked) = model.as_deref()
                    && (models.last() == Some(&asked) || !models.contains(&asked))
                {
                    return Err(at(
                        index,
                        format!(
                            "a fork that asks `{asked}`, which is no model that the session \
                             changed from"
                        ),
                    ));
                }
                // Sent with an imperative before its question (v49, audit 9):
                // only the operator's fork is.
                if imperative.is_some() && *why != Warrant::Operator {
                    return Err(at(
                        index,
                        format!(
                            "a `{}` fork carries `imperative`: only an operator's fork is sent \
                             one before its question",
                            why.tag()
                        ),
                    ));
                }
                // Queued by the operator while a turn ran (v46, N4): posted
                // no later than it fired, and only the operator's.
                if let Some(posted) = queued_at {
                    if *why != Warrant::Operator {
                        return Err(at(
                            index,
                            format!(
                                "a `{}` fork carries `queued_at`: only an operator's fork waits \
                                 for the turn",
                                why.tag()
                            ),
                        ));
                    }
                    if *posted > line.t {
                        return Err(at(
                            index,
                            format!(
                                "a fork's `queued_at` is {posted}, after its line's `t` {}: a \
                                 fork fires after it is posted",
                                line.t
                            ),
                        ));
                    }
                    // Named by its `fork.queued` line from v48 (audit 7).
                    if declared >= 48 {
                        match queued_forks.remove(posted) {
                            Some(asked) if asked == *question => {}
                            Some(asked) => {
                                return Err(at(
                                    index,
                                    format!(
                                        "a fork queued at {posted} asks {question:?}, where its \
                                         `fork.queued` line asks {asked:?}"
                                    ),
                                ));
                            }
                            None => {
                                return Err(at(
                                    index,
                                    format!(
                                        "a fork's `queued_at` is {posted}, the `t` of no \
                                         `fork.queued` line not yet fired"
                                    ),
                                ));
                            }
                        }
                    }
                }
                // Cut as the operator's message arrives (v10, #904).
                if timing.as_deref() == Some(ARRIVAL) {
                    if declared < 10 {
                        return Err(at(
                            index,
                            format!(
                                "a fork `timing` `{ARRIVAL}`, which arrived in v10, in a log \
                                 that declares v{declared}"
                            ),
                        ));
                    }
                    forks.arrival = Some(line.seq);
                    forks.elsewhere = model.is_some();
                }
                let checked = if *why == Warrant::Operator {
                    suggestions.operator_forks.insert(line.seq, *forked_at);
                    forks.operator(line.seq, (*lane, *of_turn, *forked_at), *cut)
                } else {
                    forks.fork(
                        line.seq,
                        (*lane, *of_turn, *forked_at, trigger.is_some()),
                        (*after_meditation, *cut, *chunk),
                        turns,
                        &trunk,
                    )
                };
                checked.map_err(|why| at(index, why))?;
            }
            Event::ForkSettled {
                fork,
                outcome,
                passed_over,
                not_run,
                not_run_tools,
                ..
            } => {
                // v43 replaced the count with the tools it counted, and
                // requires the list (#1094).
                if declared >= 43 && not_run.is_some() {
                    return Err(at(
                        index,
                        format!(
                            "a `fork.settled` carries `not_run`, which v43 replaced with \
                             `not_run_tools`, and this log declares v{declared}"
                        ),
                    ));
                }
                if declared >= 43 && not_run_tools.is_none() {
                    return Err(at(
                        index,
                        format!(
                            "a `fork.settled` lacks `not_run_tools`, required from v43, and \
                             this log declares v{declared}"
                        ),
                    ));
                }
                // What the guard refused, recorded as written (v36, #1037).
                if declared < 36
                    && passed_over
                        .iter()
                        .any(|region| region.why == PASSED_OVER_GUARDED)
                {
                    return Err(at(
                        index,
                        format!(
                            "a `passed_over` region `{PASSED_OVER_GUARDED}`, which arrived in v36, \
                             in a log that declares v{declared}"
                        ),
                    ));
                }
                forks
                    .settle(*fork, *outcome)
                    .map_err(|why| at(index, why))?;
            }
            Event::Patch {
                fork,
                op,
                entry,
                supersedes,
                ..
            } => {
                // The trunk's own patch (#609) answers to no fork.
                if let Some(fork) = fork {
                    forks.patch(*fork).map_err(|why| at(index, why))?;
                }
                // An edit is a pin where what it edits is one (v52). A
                // carried session holds entries that this log did not write.
                let pinned = entry.pinned == Some(true);
                if let (true, Some(over)) = (pinned, supersedes) {
                    let carried = matches!(
                        lines[0].event,
                        Event::SessionStart {
                            carried_from: Some(_),
                            ..
                        }
                    );
                    if !pins.get(over.as_str()).copied().unwrap_or(carried) {
                        return Err(at(
                            index,
                            format!("an edit of `{over}` is `pinned`, and that entry is no pin"),
                        ));
                    }
                }
                if matches!(op, PatchOp::Add | PatchOp::Supersede) {
                    *pins.entry(&entry.id).or_default() |= pinned;
                }
            }
            Event::Meditation {
                at_turn,
                reason,
                earlier_left_out,
                ..
            } => {
                if earlier_left_out.is_some() && resumed.is_none() && !carried {
                    return Err(at(index, EARLIER_OF_NONE.to_owned()));
                }
                meditation_at(
                    *at_turn,
                    (*reason, declared),
                    turns,
                    &settled,
                    state,
                    &forks,
                )
                .map_err(|why| at(index, why))?;
                forks.meditated = Some(*at_turn);
                forks.last_meditation = Some(line.seq);
            }
            Event::Capture { call, .. } => {
                captured.insert(call.clone());
            }
            Event::ForkShadowed { at: shadow_at, .. } => {
                suggestions.shadows.insert(line.seq, *shadow_at);
            }
            Event::Suggestion {
                shadow,
                outcome,
                fork,
            } => {
                // A chip whose step left the trunk, withdrawn (v44).
                if declared < 44 && *outcome == SuggestionOutcome::Withdrawn {
                    return Err(at(
                        index,
                        format!(
                            "a suggestion `withdrawn`, which arrived in v44, and this log \
                             declares v{declared}"
                        ),
                    ));
                }
                suggestions
                    .answer(*shadow, *outcome, *fork)
                    .map_err(|why| at(index, why))?;
            }
            Event::PatchRefused { .. } => {
                corrections.refused.insert(line.seq);
            }
            Event::Correction {
                refused,
                outcome,
                entry,
            } => {
                if *outcome == SuggestionOutcome::Withdrawn {
                    return Err(at(
                        index,
                        "a correction `withdrawn`: only a suggestion is withdrawn".to_owned(),
                    ));
                }
                corrections
                    .answer(*refused, *outcome, entry.as_deref())
                    .map_err(|why| at(index, why))?;
            }
            Event::ForkSkipped {
                call: Some(call), ..
            } if !captured.contains(call) => {
                return Err(at(
                    index,
                    format!("`fork.skipped` cites `{call}`, which no earlier `capture` line names"),
                ));
            }
            Event::McpEnded { server, .. } => match servers.get_mut(server.as_str()) {
                None => {
                    return Err(at(
                        index,
                        format!("`mcp.ended` names `{server}`, which is no server that started"),
                    ));
                }
                Some(true) => {
                    return Err(at(index, format!("the MCP server `{server}` ended twice")));
                }
                Some(ended) => *ended = true,
            },
            Event::Shell { .. } if state == State::Ended => {
                return Err(at(
                    index,
                    "a `shell` line after the session ended".to_owned(),
                ));
            }
            Event::Shell { .. } => {
                shells.insert(line.seq, false);
            }
            Event::FilesChanged { turn, .. } if !settled.contains(turn) || !named.insert(*turn) => {
                return Err(at(
                    index,
                    format!(
                        "a `files.changed` line of turn {turn}, which has {}",
                        if named.contains(turn) {
                            "one already"
                        } else {
                            "not settled"
                        }
                    ),
                ));
            }
            Event::ShellEnded { shell, .. } => match shells.get_mut(shell) {
                None => {
                    return Err(at(
                        index,
                        format!("`shell.ended` names seq {shell}, which is no command"),
                    ));
                }
                Some(true) => {
                    return Err(at(index, format!("the command at seq {shell} ended twice")));
                }
                Some(ended) => *ended = true,
            },
            Event::Notice {
                shell: Some(shell), ..
            } if shells.get(shell) != Some(&true) => {
                return Err(at(
                    index,
                    format!("a `notice` tells of seq {shell}, which is no command that has ended"),
                ));
            }
            // A turn whose request never reached the model may be followed by
            // one that tells it again.
            Event::Notice {
                turn,
                shell: Some(shell),
                ..
            } if !shells_told.insert((*turn, *shell)) => {
                return Err(at(
                    index,
                    format!("turn {turn} tells of the command at seq {shell} twice"),
                ));
            }
            Event::BackgroundEnded { job, .. } => match jobs.get_mut(job) {
                None => {
                    return Err(at(
                        index,
                        format!("`background.ended` names `{job}`, which no earlier call started"),
                    ));
                }
                Some(true) => {
                    return Err(at(index, format!("background job `{job}` ended twice")));
                }
                Some(ended) => *ended = true,
            },
            Event::ToolCall {
                request,
                turn,
                id,
                isolation,
                network,
                argv,
                cwd,
                background,
                ..
            } => {
                if let Some(job) = background
                    && jobs.insert(job.clone(), false).is_some()
                {
                    return Err(at(
                        index,
                        format!("background job `{job}` was started by an earlier call"),
                    ));
                }
                confinement_recorded(claimed, *isolation, *network)
                    .map_err(|why| at(index, why))?;
                cwd_with_argv(declared, argv.is_some(), cwd.is_some())
                    .map_err(|why| at(index, why))?;
                called_from(*request, &requests).map_err(|why| at(index, why))?;
                called_once(*request, *turn, id, &request_turns, &mut calls)
                    .map_err(|why| at(index, why))?;
                forks.tool_calls.insert(line.seq, *turn);
                steers.calls.entry(*request).or_default().1 += 1;
            }
            _ => {}
        }
    }
    wraps(lines).map_err(|(index, why)| at(index, why))
}

/// The operator's messages sent while a turn ran (v53), and what each
/// step's calls have come to, so that none joins between a call and its
/// result.
#[derive(Default)]
struct Steers<'a> {
    /// Each message no line has resolved yet, in the order taken: its
    /// `steer` line's `seq`, its text and its files.
    held: Vec<(u64, &'a str, Option<&'a Vec<RecordedFile>>)>,
    /// The held messages whose turn was cut short: each is returned, and
    /// never joins the conversation.
    cut_short: BTreeSet<u64>,
    /// Each request's streamed calls, by index, and how many have a line.
    calls: BTreeMap<u64, (BTreeSet<u64>, usize)>,
    /// The turns whose ask was a held message: what was held with it joins
    /// before the turn's first request.
    opened: BTreeSet<u32>,
}

impl<'a> Steers<'a> {
    /// The oldest held message, which `named` must be: they join in the
    /// order they were taken.
    fn next(&mut self, named: u64) -> Result<(&'a str, Option<&'a Vec<RecordedFile>>), String> {
        if self.cut_short.contains(&named) {
            return Err(format!(
                "the message at seq {named} went on after its turn was cut short"
            ));
        }
        match self.held.first() {
            Some((oldest, text, files)) if *oldest == named => {
                let next = (*text, *files);
                self.held.remove(0);
                Ok(next)
            }
            Some((oldest, ..)) if self.held.iter().any(|(held, ..)| *held == named) => {
                Err(format!(
                    "the message at seq {named} taken by the conversation before the one at seq \
                 {oldest}, which was sent first"
                ))
            }
            _ => Err(format!(
                "no message held from a `steer` line at seq {named}"
            )),
        }
    }

    /// The message at `named` returned, unsent.
    fn returned(&mut self, named: u64) -> Result<(), String> {
        let Some(at) = self.held.iter().position(|(held, ..)| *held == named) else {
            return Err(format!(
                "no message held from a `steer` line at seq {named}"
            ));
        };
        self.held.remove(at);
        Ok(())
    }

    /// Whether a message may join turn `turn` now, whose latest trunk
    /// request is `latest`.
    fn joins(&self, turn: u32, latest: Option<u64>) -> Result<(), String> {
        let Some(latest) = latest else {
            return if self.opened.contains(&turn) {
                Ok(())
            } else {
                Err(format!(
                    "a message joined turn {turn} before its first request, and no held message \
                     began it"
                ))
            };
        };
        match self.calls.get(&latest) {
            Some((streamed, answered)) if *answered > 0 && *answered >= streamed.len() => Ok(()),
            _ => Err(format!(
                "a message joined turn {turn} while the step at seq {latest} had calls with no \
                 result, or none"
            )),
        }
    }
}

/// The operator's wraps (v35, #1030), each against what came before it. A
/// `wrap.accepted`: an earlier `tool_call` whose result the model was shown,
/// whatever became of the call, accepted once; a source that is that call or the answer to an operator's fork cut
/// at it; an earlier operator entry. A `wrapped`: the `wrap.accepted` of its
/// call, source and entry, applied once; its text in that source;
/// `bytes_before` the result's length as shown, and `bytes_after` the
/// text's. An accepted wrap that is never applied reads.
fn wraps(lines: &[Line]) -> Result<(), (usize, String)> {
    let mut wraps = Wraps::default();
    for (index, line) in lines.iter().enumerate() {
        wraps.line(line).map_err(|why| (index, why))?;
    }
    Ok(())
}

/// What [`wraps`] has read so far (v35, #1030).
#[derive(Default)]
struct Wraps<'a> {
    /// Each `tool_call` that was shown, by `seq`: what it showed.
    shown: BTreeMap<u64, &'a str>,
    /// Each operator's fork cut at a `tool_call`, by `seq`: that call.
    operator_cuts: BTreeMap<u64, u64>,
    /// Each fork's request, by `seq`: its fork.
    fork_requests: BTreeMap<u64, u64>,
    /// Each `response`, by `seq`: its request and its text.
    answers: BTreeMap<u64, (u64, &'a str)>,
    /// Each operator entry an operator patch wrote.
    entries: BTreeSet<&'a str>,
    /// Each call a wrap was accepted for: its source and entry.
    accepted: BTreeMap<u64, (u64, Option<&'a str>)>,
    /// Each call a wrap was applied to.
    wrapped: BTreeSet<u64>,
}

impl<'a> Wraps<'a> {
    fn line(&mut self, line: &'a Line) -> Result<(), String> {
        match &line.event {
            Event::ToolCall {
                shown: Some(text), ..
            } => {
                self.shown.insert(line.seq, text);
            }
            Event::Fork {
                why: Warrant::Operator,
                cut: Some(cut),
                ..
            } => {
                self.operator_cuts.insert(line.seq, *cut);
            }
            Event::Request {
                fork: Some(fork), ..
            } => {
                self.fork_requests.insert(line.seq, *fork);
            }
            Event::Response {
                to_request, text, ..
            } => {
                self.answers.insert(line.seq, (*to_request, text));
            }
            Event::Patch {
                fork: None,
                lane: Some(by),
                entry,
                ..
            } if by == crate::object::OPERATOR => {
                self.entries.insert(&entry.id);
            }
            Event::WrapAccepted { call, from, entry } => {
                self.accept(*call, *from, entry.as_deref())?;
            }
            Event::Wrapped {
                call,
                from,
                entry,
                text,
                bytes_before,
                bytes_after,
                ..
            } => self.apply(
                (*call, *from, entry.as_deref()),
                text,
                (*bytes_before, *bytes_after),
            )?,
            _ => {}
        }
        Ok(())
    }

    /// The text a wrap of `call` takes its span from, when `from` names it:
    /// the call's shown result, or the answer to an operator's fork cut at it.
    fn source(&self, call: u64, from: u64) -> Option<&'a str> {
        if from == call {
            return self.shown.get(&call).copied();
        }
        self.answers
            .get(&from)
            .filter(|(request, _)| {
                self.fork_requests
                    .get(request)
                    .and_then(|fork| self.operator_cuts.get(fork))
                    == Some(&call)
            })
            .map(|(_, answer)| *answer)
    }

    fn accept(&mut self, call: u64, from: u64, entry: Option<&'a str>) -> Result<(), String> {
        if !self.shown.contains_key(&call) {
            return Err(format!(
                "a wrap of seq {call}, which is no earlier `tool_call` that was shown"
            ));
        }
        if self.accepted.insert(call, (from, entry)).is_some() {
            return Err(format!("a second wrap of the result at seq {call}"));
        }
        if self.source(call, from).is_none() {
            return Err(format!(
                "a wrap's span from seq {from}, which is neither the call nor the answer to an \
                 operator's fork cut at it"
            ));
        }
        match entry {
            Some(entry) if !self.entries.contains(entry) => {
                return Err(format!(
                    "a wrap's entry `{entry}`, which no earlier operator patch wrote"
                ));
            }
            // A wrap that keeps nothing (v40, #1050) has no source but the call.
            None if from != call => {
                return Err(format!(
                    "a wrap with no entry, from seq {from} rather than its call's {call}"
                ));
            }
            _ => {}
        }
        Ok(())
    }

    fn apply(
        &mut self,
        (call, from, entry): (u64, u64, Option<&str>),
        text: &str,
        (before, after): (u64, u64),
    ) -> Result<(), String> {
        if self.accepted.get(&call) != Some(&(from, entry)) {
            return Err(format!(
                "a wrap applied to seq {call} with no `wrap.accepted` of its call, source and \
                 entry before it"
            ));
        }
        if !self.wrapped.insert(call) {
            return Err(format!("a second wrap of the result at seq {call}"));
        }
        let (Some(result), Some(source)) = (self.shown.get(&call), self.source(call, from)) else {
            unreachable!("an accepted wrap's call was shown and its source read");
        };
        // A wrap that keeps nothing carries Qwen Code's cleared stub (#1050).
        let stub = crate::dogma::compaction::QWEN_CODE_CLEARED;
        match entry {
            None if text != stub => {
                return Err(format!(
                    "a wrap with no entry carries `{text}`, not `{stub}`"
                ));
            }
            Some(_) if text.is_empty() || !source.contains(text) => {
                return Err(format!(
                    "a wrap's text is not in the line at seq {from} it came from"
                ));
            }
            _ => {}
        }
        if before != result.len() as u64 || after != text.len() as u64 {
            return Err("a wrap's bytes are not the result's and the text's lengths".to_owned());
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// one line, both ways
// ---------------------------------------------------------------------------

/// The keys every line carries.
const COMMON: &[&str] = &["seq", "t", "kind"];

/// A line from its object: every key it must have, none it may not.
///
/// One arm per kind, the mirror of [`to_value`]'s.
#[allow(clippy::too_many_lines)]
fn from_object(object: &BTreeMap<String, Value>) -> Result<Line, String> {
    let fields = Fields(object);
    let kind_tag = fields.string("kind")?;
    let kind = Kind::from_tag(&kind_tag).ok_or_else(|| format!("unknown kind `{kind_tag}`"))?;
    let (required, optional) = keys(kind);
    for key in object.keys() {
        let known = COMMON.contains(&key.as_str())
            || required.contains(&key.as_str())
            || optional.contains(&key.as_str());
        if !known {
            return Err(format!("`{kind_tag}` carries no `{key}`"));
        }
    }
    let together = all_or_none(kind);
    let carried: Vec<&str> = together
        .iter()
        .copied()
        .filter(|key| object.contains_key(*key))
        .collect();
    if !carried.is_empty() && carried.len() < together.len() {
        let missing: Vec<String> = together
            .iter()
            .filter(|key| !object.contains_key(**key))
            .map(|key| format!("`{key}`"))
            .collect();
        return Err(format!(
            "`{kind_tag}` carries `{}` without {}: its keys {} come together or not at all",
            carried[0],
            missing.join(" and "),
            together.join(", ")
        ));
    }
    let event = match kind {
        Kind::SessionStart => {
            let version = fields.integer("version")?;
            if !READS.contains(&version) {
                return Err(format!(
                    "version {version}, where this reader reads {READS:?}"
                ));
            }
            Event::SessionStart {
                version,
                opened: fields.count("opened")?,
                model: fields.string("model")?,
                head: fields.head("head")?,
                serving: match object.get("serving") {
                    None => None,
                    Some(_) => Some(fields.serving("serving")?),
                },
                // Built only when its two keys are carried ([`all_or_none`]),
                // with exactly one form of what it says of the engine.
                claim: fields
                    .claimed_engine(together.iter().all(|key| object.contains_key(*key)))?
                    .map(|engine| -> Result<SubstrateClaim, String> {
                        Ok(SubstrateClaim {
                            substrate: fields.string("substrate")?,
                            registry_sha256: fields.digest("registry_sha256")?,
                            engine,
                        })
                    })
                    .transpose()?,
                provenance: fields.optional_tag("provenance", Provenance::from_tag)?,
                tools: match fields.optional_strings("tools")? {
                    Some(tools) if tools.is_empty() => {
                        return Err(
                            "`tools` is empty: a session that declared no tool carries no \
                                    `tools`"
                                .to_owned(),
                        );
                    }
                    tools => tools,
                },
                template_kwargs: match object.get("template_kwargs") {
                    None => None,
                    Some(_) => Some(fields.template_kwargs("template_kwargs")?),
                },
                unsent: if object.contains_key("unsent") {
                    Some(fields.unsent("unsent")?)
                } else {
                    None
                },
                approvals_off: match fields.optional_flag("approvals_off")? {
                    Some(false) => {
                        return Err(
                            "`approvals_off` is `false`: only `true` is written, and absent is \
                             the gate"
                                .to_owned(),
                        );
                    }
                    off => off,
                },
                fork_delivery: fields.optional_tag("fork_delivery", ForkDelivery::from_tag)?,
                levers: fields.optional_words("levers")?,
                notes_in_the_ask: fields.optional_flag("notes_in_the_ask")?,
                compaction_persists: fields.optional_flag("compaction_persists")?,
                build_commit: build_of(&fields)?.0,
                build_dirty: build_of(&fields)?.1,
                fork_asks: match fields.optional_string("fork_asks")? {
                    None => None,
                    Some(name) => Some(ForkAsks {
                        name,
                        digest: fields.optional_string("fork_asks_digest")?,
                    }),
                },
                reasoning_effort_default: match object.get("reasoning_effort_default") {
                    None => None,
                    Some(_) => Some(fields.string("reasoning_effort_default")?),
                },
                instruction_files: fields.instruction_files("instruction_files")?,
                tool_output: tool_output(&fields)?,
                bash_timeout_ms: fields.optional_count("bash_timeout_ms")?,
                shown_roots: fields.optional_words("shown_roots")?,
                scenario_fixed: fields.optional_strings("scenario_fixed")?,
                api_unchecked: match fields.optional_strings("api_unchecked")? {
                    Some(keys) if keys.is_empty() => {
                        return Err(
                            "`api_unchecked` is empty: a session that checked every declaration \
                             carries none"
                                .to_owned(),
                        );
                    }
                    keys => keys,
                },
                sampler_pins: match fields.optional_string("sampler_pins")? {
                    Some(word) if word != "none" => {
                        return Err(format!(
                            "`sampler_pins` is \"{word}\": its one word is \"none\", a regimen \
                             that pinned no sampler setting"
                        ));
                    }
                    word => word,
                },
                max_api_requests: fields.optional_count("max_api_requests")?,
                api_retries: fields.optional_count("api_retries")?,
                api_retry_after_max_seconds: fields
                    .optional_count("api_retry_after_max_seconds")?,
                run: if object.contains_key("run") {
                    Some(fields.run("run")?)
                } else {
                    None
                },
                rehearsing_as: fields.optional_string("rehearsing_as")?,
                head_nonce: fields.optional_string("head_nonce")?,
                phase_tool_description_sha256: match object.get("phase_tool_description_sha256") {
                    None => None,
                    Some(_) => Some(fields.digest("phase_tool_description_sha256")?),
                },
                answer_tool_sha256: match object.get("answer_tool_sha256") {
                    None => None,
                    Some(_) => Some(fields.digest("answer_tool_sha256")?),
                },
                answer_tools_sha256: match fields.optional_strings("answer_tools_sha256")? {
                    Some(digests) if digests.is_empty() => {
                        return Err("`answer_tools_sha256` is an empty list".to_owned());
                    }
                    Some(digests) if !digests.iter().all(|digest| is_a_digest(digest)) => {
                        return Err(
                            "`answer_tools_sha256` holds an item that is not a sha256 of 64 \
                             lowercase hex digits"
                                .to_owned(),
                        );
                    }
                    digests => digests,
                },
                carried_from: if object.contains_key("carried_from") {
                    Some(Box::new(fields.carried_from("carried_from")?))
                } else {
                    None
                },
                carried_source: fields.optional_strings("carried_source")?,
                cwd: fields.optional_working_directory("cwd")?,
                mcp_results: match fields.optional_string("mcp_results")? {
                    Some(_) if !object.contains_key("mcp_servers") => {
                        return Err(
                            "`session.start` carries `mcp_results`, the folder for what \
                                    MCP servers return, and no `mcp_servers`"
                                .to_owned(),
                        );
                    }
                    folder => folder,
                },
                mcp_servers: fields.mcp_servers("mcp_servers")?,
                resumed_from: match object.get("resumed_from") {
                    None => None,
                    Some(_) if object.contains_key("carried_from") => {
                        return Err(
                            "`session.start` carries `carried_from` and `resumed_from`: a \
                             session starts from another's meditation or from its end, not both"
                                .to_owned(),
                        );
                    }
                    Some(_) => Some(Box::new(fields.resumed_from("resumed_from")?)),
                },
                worktree_start_sha256: match object.get("worktree_start_sha256") {
                    None => None,
                    Some(_) => Some(fields.digest("worktree_start_sha256")?),
                },
                phases: fields.optional_strings("phases")?,
                phase_transitions: match object.get("phase_transitions") {
                    None => None,
                    Some(Value::Array(moves)) => Some(
                        moves
                            .iter()
                            .enumerate()
                            .map(|(index, entry)| match entry {
                                Value::Object(entry) => Fields(entry)
                                    .phase_move_of()
                                    .map_err(|why| format!("`phase_transitions[{index}]`: {why}")),
                                _ => Err(format!("`phase_transitions[{index}]` is not an object")),
                            })
                            .collect::<Result<Vec<_>, _>>()?,
                    ),
                    Some(_) => return Err("`phase_transitions` is not a list".to_owned()),
                },
                opening_phase: match object.get("opening_phase") {
                    None => None,
                    Some(_) => Some(fields.string("opening_phase")?),
                },
                phase_document: fields.optional_phase_document("phase_document")?,
            }
        }
        Kind::Ask => Event::Ask {
            turn: fields.turn("turn")?,
            text: fields.string("text")?,
            scoping: match fields.optional_flag("scoping")? {
                Some(false) => {
                    return Err(
                        "`scoping` is `false`: only the operator's mark, `true`, is \
                                written (#374)"
                            .to_owned(),
                    );
                }
                scoping => scoping,
            },
            files: fields.optional_files("files")?,
            task: fields.optional_string("task")?,
            // Built only when its two keys are carried ([`all_or_none`]).
            resumed: match (
                fields.optional_count("resumed_meditation_seq")?,
                fields.optional_count("resumed_turn_steps_kept")?,
                object.contains_key("resumed_steps_sha256"),
            ) {
                (Some(meditation_seq), Some(turn_steps_kept), true) => Some(Resumed {
                    meditation_seq,
                    turn_steps_kept,
                    steps_sha256: fields.digest("resumed_steps_sha256")?,
                }),
                _ => None,
            },
            steer: fields.optional_count("steer")?,
        },
        Kind::Settlement => Event::Settlement {
            from: fields.tag("from", State::from_tag)?,
            to: fields.tag("to", State::from_tag)?,
        },
        Kind::Request => Event::Request {
            turn: fields.turn("turn")?,
            lane: fields.tag("lane", Lane::from_tag)?,
            head_sha256: fields.optional_digest("head_sha256")?,
            fork: fields.optional_count("fork")?,
            max_tokens: fields.optional_count("max_tokens")?,
            beside: fields.optional_count("beside")?,
            sized_tokens: fields.optional_count("sized_tokens")?,
        },
        Kind::Refused => Event::Refused {
            command: fields.tag("command", Command::from_tag)?,
            because: fields.tag("because", Refusal::from_tag)?,
            during: fields.tag("during", State::from_tag)?,
        },
        Kind::Delta => Event::Delta {
            request: fields.count("request")?,
            piece: {
                let pieces: Vec<&str> = exactly_one(kind)
                    .iter()
                    .copied()
                    .filter(|key| object.contains_key(*key))
                    .collect();
                match (
                    object.contains_key("text"),
                    object.contains_key("reasoning"),
                    object.contains_key("tool_call"),
                ) {
                    (true, false, false) => Piece::Text(fields.string("text")?),
                    (false, true, false) => Piece::Reasoning(fields.string("reasoning")?),
                    (false, false, true) => fields.tool_call_piece("tool_call")?,
                    (false, false, false) => {
                        return Err(
                            "a delta carries none of `text`, `reasoning` and `tool_call`"
                                .to_owned(),
                        );
                    }
                    _ => {
                        let named: Vec<String> =
                            pieces.iter().map(|key| format!("`{key}`")).collect();
                        return Err(format!(
                            "a delta carries {}: exactly one of `text`, `reasoning` and \
                             `tool_call`",
                            named.join(" and ")
                        ));
                    }
                }
            },
        },
        Kind::StopAsked => Event::StopAsked {
            turn: fields.turn("turn")?,
        },
        Kind::Response => Event::Response {
            to_request: fields.count("to_request")?,
            text: fields.string("text")?,
            finish_reason: fields.optional_string("finish_reason")?,
            reasoning: fields.optional_string("reasoning")?,
            timings: match object.get("timings") {
                None => None,
                Some(_) => Some(fields.timings("timings")?),
            },
            // Both when the server reported both (#645): the projection
            // counts by `timings` on a cited engine and by `usage` anywhere
            // else.
            usage: match object.get("usage") {
                None => None,
                Some(_) => Some(fields.usage("usage")?),
            },
            capped: fields.optional_flag("capped")?,
            reasoning_signature: fields.optional_string("reasoning_signature")?,
            redacted: fields.optional_strings("redacted")?,
        },
        Kind::Cancelled => Event::Cancelled {
            request: fields.count("request")?,
            partial: fields.string("partial")?,
            reasoning: fields.optional_string("reasoning")?,
        },
        Kind::RequestFailed => Event::RequestFailed {
            request: fields.count("request")?,
            reason: fields.tag("reason", FailReason::from_tag)?,
            message: fields.string("message")?,
            status: match object.get("status") {
                None => None,
                Some(_) => Some(
                    u16::try_from(fields.count("status")?)
                        .map_err(|_| "`status` is not an HTTP status".to_owned())?,
                ),
            },
            partial: fields.optional_string("partial")?,
            overflow: {
                let reason = fields.tag("reason", FailReason::from_tag)?;
                match (
                    fields.optional_count("prompt_tokens")?,
                    fields.optional_count("window")?,
                    fields.optional_flag("inferred")?,
                ) {
                    (None, None, None) => None,
                    (Some(prompt_tokens), Some(window), Some(inferred))
                        if reason == FailReason::ContextOverflow =>
                    {
                        Some(Overflow {
                            prompt_tokens,
                            window,
                            inferred,
                        })
                    }
                    (Some(_), Some(_), Some(_)) => {
                        return Err(format!(
                            "a `request.failed` whose reason is `{}` carries a context \
                             overflow's sizes",
                            reason.tag()
                        ));
                    }
                    _ => {
                        return Err("a `request.failed` carries `prompt_tokens`, `window` and \
                                    `inferred` together or none of them"
                            .to_owned());
                    }
                }
            },
        },
        Kind::TurnSettled => Event::TurnSettled {
            turn: fields.turn("turn")?,
            reason: fields.tag("reason", SettleReason::from_tag)?,
        },
        Kind::IdleGap => Event::IdleGap {
            opened_by: fields.count("opened_by")?,
            notice: fields.count("notice")?,
            read: fields.count("read")?,
            compose: fields.count("compose")?,
            away: fields.count("away")?,
            blocked: fields.count("blocked")?,
            ended_by: fields.tag("ended_by", GapEnd::from_tag)?,
        },
        Kind::Progress => Event::Progress {
            request: fields.count("request")?,
            total: fields.count("total")?,
            cache: fields.count("cache")?,
            processed: fields.count("processed")?,
            time_ms: fields.count("time_ms")?,
        },
        Kind::ToolCall => {
            let outcome = fields.tag("outcome", ToolOutcome::from_tag)?;
            let isolation = fields.optional_tag("isolation", Isolation::from_tag)?;
            let network = fields.optional_tag("network", Network::from_tag)?;
            let reason = fields.optional_tag("reason", ToolRefusal::from_tag)?;
            let unrecorded = isolation == Some(Isolation::Unrecorded);
            let profiled = matches!(isolation, Some(Isolation::Sandbox | Isolation::Vm));
            let name = fields.string("name")?;
            fits_its_outcome(object, &name, outcome, unrecorded, profiled)?;
            if name == "bash" {
                argv_if_it_parsed(object, reason)?;
            }
            let approval = fields.approval("approval")?;
            if let Some(approval) = &approval {
                decided_as_its_scope_says(approval, fields.count("t")?)?;
            }
            Event::ToolCall {
                request: fields.count("request")?,
                turn: fields.turn("turn")?,
                id: fields.string("id")?,
                name,
                arguments: fields.string("arguments")?,
                outcome,
                argv: fields.optional_strings("argv")?,
                cwd: fields.optional_working_directory("cwd")?,
                confined: fields.optional_strings("confined")?,
                isolation,
                network,
                exit: fields.optional_count("exit")?,
                reason,
                policy: fields.optional_digest("policy")?,
                stdout: fields.output("stdout", "stdout_bytes")?,
                stderr: fields.output("stderr", "stderr_bytes")?,
                approval,
                files: fields.optional_files("files")?,
                shown: fields.optional_string("shown")?,
                recovered_from: fields.optional_string("recovered_from")?,
                background: fields.optional_string("background")?,
                timeout_ms: fields.optional_count("timeout_ms")?,
            }
        }
        Kind::Fork => Event::Fork {
            lane: fields.tag("lane", Lane::from_tag)?,
            of_turn: fields.turn("of_turn")?,
            at: fields.count("at")?,
            why: fields.tag("why", Warrant::from_tag)?,
            question: fields.string("question")?,
            view: fields.optional_string("view")?,
            trigger: fields.optional_string("trigger")?,
            ask: fields.optional_string("ask")?,
            hazard: fields.optional_string("hazard")?,
            after_meditation: fields.optional_count("after_meditation")?,
            cut: fields.optional_count("cut")?,
            timing: fields.optional_string("timing")?,
            view_overridden: fields.optional_string("view_overridden")?,
            reserved: fields.optional_count("reserved")?,
            prefix_shared: fields.optional_flag("prefix_shared")?,
            chunk: fields.optional_count("chunk")?,
            offered: fields.optional_strings("offered")?,
            queued_at: fields.optional_count("queued_at")?,
            imperative: fields.optional_string("imperative")?,
            model: fields.optional_string("model")?,
        },
        Kind::ForkSettled => Event::ForkSettled {
            fork: fields.count("fork")?,
            outcome: fields.tag("outcome", ForkOutcome::from_tag)?,
            refused: {
                let outcome = fields.tag("outcome", ForkOutcome::from_tag)?;
                let refused = fields.optional_string("refused")?;
                if (outcome == ForkOutcome::Refused) != refused.is_some() {
                    return Err(format!(
                        "a fork settled `{}` {} `refused`: a fork names why it was never sent \
                         exactly when it settled `refused`",
                        outcome.tag(),
                        if refused.is_some() {
                            "carries"
                        } else {
                            "lacks"
                        }
                    ));
                }
                refused
            },
            trailer: fields.optional_string("trailer")?,
            // Built only when its four keys are carried ([`all_or_none`]).
            pool: match (
                fields.optional_count("window")?,
                fields.optional_count("trunk_tokens")?,
                fields.optional_count("beside_tokens")?,
                fields.optional_count("fork_tokens")?,
            ) {
                (Some(window), Some(trunk), Some(beside), Some(prompt)) => Some(PoolRoom {
                    window,
                    trunk,
                    beside,
                    prompt,
                }),
                _ => None,
            },
            not_run: fields.optional_count("not_run")?,
            not_run_tools: fields.optional_strings("not_run_tools")?,
            passed_over: match object.get("passed_over") {
                None => Vec::new(),
                Some(_) => fields.passed_over("passed_over")?,
            },
        },
        Kind::Patch => {
            let op = fields.tag("op", PatchOp::from_tag)?;
            let supersedes = fields.optional_string("supersedes")?;
            if (op == PatchOp::Supersede) != supersedes.is_some() {
                return Err(format!(
                    "a patch whose `op` is `{}` {} `supersedes`: a patch names the entry it \
                     replaces exactly when its `op` is `supersede`",
                    op.tag(),
                    if supersedes.is_some() {
                        "carries"
                    } else {
                        "lacks"
                    }
                ));
            }
            let fork = fields.optional_count("fork")?;
            let lane = fields.optional_string("lane")?;
            if fork.is_some() == lane.is_some() {
                return Err(format!(
                    "a patch {}: it names the fork that made it or, made on the trunk, \
                     its `lane`, and exactly one of them",
                    if fork.is_some() {
                        "names both a `fork` and a `lane`"
                    } else {
                        "names neither a `fork` nor a `lane`"
                    }
                ));
            }
            let reason = fields.optional_string("reason")?;
            if reason.is_some() && !matches!(op, PatchOp::Supersede | PatchOp::Retire) {
                return Err(format!(
                    "a patch whose `op` is `{}` carries a `reason`: only a `supersede` or a \
                     `retire` says why the entry it cited went",
                    op.tag()
                ));
            }
            let refuted = match fields.0.get("refuted") {
                None => None,
                Some(_) => Some(fields.refuted("refuted")?),
            };
            if refuted.is_some() && op != PatchOp::Supersede {
                return Err(format!(
                    "a patch whose `op` is `{}` carries `refuted`: only a `supersede` voids \
                     the claim it refutes",
                    op.tag()
                ));
            }
            let entry = fields.entry("entry")?;
            // The operator pins, and an edit of a pin is one (v52).
            if entry.pinned.is_some()
                && (lane.as_deref() != Some(crate::object::OPERATOR)
                    || !matches!(op, PatchOp::Add | PatchOp::Supersede))
            {
                return Err(format!(
                    "a patch whose `op` is `{}`, by {}, carries a `pinned` entry: only the \
                     operator's own `add` or `supersede` writes a pin",
                    op.tag(),
                    lane.as_deref()
                        .map_or_else(|| "a fork".to_owned(), |lane| format!("`{lane}`"))
                ));
            }
            let carried = fields.optional_flag("carried")?;
            // An entry that came with the session this one goes on from (v55).
            if carried.is_some() && (fork.is_some() || op != PatchOp::Add) {
                return Err(format!(
                    "a patch whose `op` is `{}`, by {}, is `carried`: only an `add` that names \
                     its `lane` brings an entry along",
                    op.tag(),
                    lane.as_deref()
                        .map_or_else(|| "a fork".to_owned(), |lane| format!("`{lane}`"))
                ));
            }
            Event::Patch {
                fork,
                lane,
                op,
                entry,
                supersedes,
                tangent: fields.optional_string("tangent")?,
                reason,
                refuted,
                carried,
            }
        }
        Kind::Capture => Event::Capture {
            request: fields.count("request")?,
            call: fields.string("call")?,
            tool: fields.string("tool")?,
            outcome: fields.string("outcome")?,
            entries: fields.optional_strings("entries")?.unwrap_or_default(),
            why: fields.optional_string("why")?,
            fork: fields.optional_count("fork")?,
            from: fields.optional_string("from")?,
            to: fields.optional_string("to")?,
        },
        Kind::ForkSkipped => {
            let reason = fields.optional_string("reason")?;
            let (call, field, cut) = (
                fields.optional_string("call")?,
                fields.optional_string("field")?,
                fields.optional_count("cut")?,
            );
            // #611's screen names the call and its field; a backlog drop
            // (#822) names the step it was cut at instead.
            let shaped = match reason.as_deref() {
                None => call.is_some() && field.is_some() && cut.is_none(),
                Some(SKIPPED_BACKLOG) => call.is_none() && field.is_none() && cut.is_some(),
                Some(_) => false,
            };
            if !shaped {
                return Err(format!(
                    "a `fork.skipped` names `call` and `field` (#611's screen), or `reason` \
                     `{SKIPPED_BACKLOG}` and `cut` (#822), and nothing else"
                ));
            }
            Event::ForkSkipped {
                of_turn: fields.turn("of_turn")?,
                trigger: fields.string("trigger")?,
                ask: fields.string("ask")?,
                call,
                field,
                reason,
                cut,
            }
        }
        Kind::ForkShadowed => Event::ForkShadowed {
            of_turn: fields.turn("of_turn")?,
            at: fields.count("at")?,
            why: fields.tag("why", Warrant::from_tag)?,
            trigger: fields.string("trigger")?,
            ask: fields.string("ask")?,
            question: fields.optional_string("question")?,
        },
        Kind::Suggestion => Event::Suggestion {
            shadow: fields.count("shadow")?,
            outcome: fields.tag("outcome", SuggestionOutcome::from_tag)?,
            fork: fields.optional_count("fork")?,
        },
        Kind::Correction => Event::Correction {
            refused: fields.count("refused")?,
            outcome: fields.tag("outcome", SuggestionOutcome::from_tag)?,
            entry: fields.optional_string("entry")?,
        },
        Kind::Reminded => Event::Reminded {
            turn: fields.turn("turn")?,
            text: fields.string("text")?,
        },
        Kind::PhaseNoted => Event::PhaseNoted {
            turn: fields.turn("turn")?,
            text: fields.string("text")?,
        },
        Kind::TangentOpen => Event::TangentOpen {
            id: fields.string("id")?,
            at_turn: fields.turns("at_turn")?,
            trunk_messages: fields.count("trunk_messages")?,
        },
        Kind::TangentClose => Event::TangentClose {
            id: fields.string("id")?,
            at_turn: fields.turns("at_turn")?,
            kept: fields.optional_strings("kept")?.unwrap_or_default(),
            dropped: fields.optional_strings("dropped")?.unwrap_or_default(),
            parked: fields.optional_strings("parked")?.unwrap_or_default(),
            prefix_intact: fields
                .optional_flag("prefix_intact")?
                .ok_or("a `tangent.close` carries no `prefix_intact`")?,
            rolled_back: fields.count("rolled_back")?,
        },
        Kind::BackgroundEnded => Event::BackgroundEnded {
            job: fields.string("job")?,
            status: fields.tag("status", BackgroundStatus::from_tag)?,
            exit: fields.optional_count("exit")?,
            files: fields.optional_files("files")?,
        },
        Kind::TimeoutNear => Event::TimeoutNear {
            request: fields.count("request")?,
            call: fields.string("call")?,
            timeout_ms: fields.count("timeout_ms")?,
        },
        Kind::Notice => Event::Notice {
            turn: fields.turn("turn")?,
            text: fields.string("text")?,
            shell: fields.optional_count("shell")?,
        },
        Kind::PhaseProposed => Event::PhaseProposed {
            by: match fields.string("by")?.as_str() {
                by @ ("model" | "operator") => by.to_owned(),
                other => {
                    return Err(format!(
                        "a phase proposal is `by` `model` or `operator`, not `{other}`"
                    ));
                }
            },
            call: fields.optional_string("call")?,
            from: fields.optional_string("from")?,
            to: fields.string("to")?,
            reason: fields.optional_string("reason")?,
            meditate: fields.optional_flag("meditate")?,
            evidence: PhaseEvidence {
                phase_steps: fields.count("phase_steps")?,
                phase_tokens: fields.count("phase_tokens")?,
                tokens_since_meditation: fields.count("tokens_since_meditation")?,
                meditated_by_hand: fields
                    .optional_flag("meditated_by_hand")?
                    .ok_or_else(|| "no `meditated_by_hand`".to_owned())?,
            },
        },
        Kind::PhaseAnswered => Event::PhaseAnswered {
            call: fields.string("call")?,
            accepted: fields
                .optional_flag("accepted")?
                .ok_or_else(|| "no `accepted`".to_owned())?,
            reason: fields.optional_string("reason")?,
        },
        Kind::PhaseStarted => Event::PhaseStarted {
            phase: fields.string("phase")?,
            phase_document: fields.optional_phase_document("phase_document")?,
        },
        Kind::TrunkClamped => Event::TrunkClamped {
            turn: fields.turn("turn")?,
            window_cap: fields.count("window_cap")?,
            cap: fields.count("cap")?,
            forks: fields
                .optional_strings("forks")?
                .ok_or_else(|| "no `forks`".to_owned())?,
        },
        Kind::RequestRetried => Event::RequestRetried {
            request: fields.count("request")?,
            status: u16::try_from(fields.count("status")?)
                .map_err(|_| "`status` is not an HTTP status".to_owned())?,
            retry_after: fields.optional_count("retry_after")?,
            attempt: fields.count("attempt")?,
            wait_ms: fields.count("wait_ms")?,
            image_refused: fields.optional_string("image_refused")?,
        },
        Kind::TrunkWaited => Event::TrunkWaited {
            turn: fields.turn("turn")?,
            forks: fields
                .optional_strings("forks")?
                .ok_or_else(|| "no `forks`".to_owned())?,
            wait_ms: fields.count("wait_ms")?,
            window_cap: fields.count("window_cap")?,
            cap: fields.count("cap")?,
        },
        Kind::PhaseRuled => Event::PhaseRuled {
            call: fields.optional_string("call")?,
            by: match fields.optional_string("by")?.as_deref() {
                None => None,
                Some(by @ ("model" | "operator")) => Some(by.to_owned()),
                Some(other) => {
                    return Err(format!(
                        "a phase ruling is `by` `model` or `operator`, not `{other}`"
                    ));
                }
            },
            choice: match fields.string("choice")?.as_str() {
                // `keep` from v8 (#788), v7's `continue` still read.
                choice @ ("meditation" | "keep" | "continue" | "stay") => choice.to_owned(),
                other => {
                    return Err(format!(
                        "a phase ruling's `choice` is `meditation`, `keep` or `stay`, not `{other}`"
                    ));
                }
            },
            from: fields.optional_string("from")?,
            to: fields.string("to")?,
            phase_document: fields.optional_phase_document("phase_document")?,
        },
        Kind::OperatorNote => Event::OperatorNote {
            command: fields.tag("command", Command::from_tag)?,
            note: fields.string("note")?,
        },
        Kind::ForkQueued => Event::ForkQueued {
            question: fields.string("question")?,
        },
        Kind::Steer => Event::Steer {
            turn: fields.turn("turn")?,
            text: fields.string("text")?,
            files: fields.optional_files("files")?,
        },
        Kind::Steered => Event::Steered {
            turn: fields.turn("turn")?,
            steer: fields.count("steer")?,
        },
        Kind::SteerReturned => Event::SteerReturned {
            steer: fields.count("steer")?,
        },
        Kind::ModelChanged => Event::ModelChanged {
            from: fields.string("from")?,
            to: fields.string("to")?,
            window: fields.count("window")?,
            window_by: fields.string("window_by")?,
        },
        Kind::EffortChanged => Event::EffortChanged {
            from: fields.optional_string("from")?,
            to: fields.optional_string("to")?,
            request: fields.optional_count("request")?,
            said: fields.optional_string("said")?,
        },
        Kind::AskReturned => Event::AskReturned {
            text: fields.string("text")?,
            files: fields.optional_files("files")?,
        },
        Kind::EarlierLeftOut => Event::EarlierLeftOut {
            turn: fields.turn("turn")?,
            outputs: fields.count("outputs")?,
            said: fields.optional_strings("said")?,
            files: fields.optional_files("files")?,
        },
        Kind::FilesAwaited => Event::FilesAwaited {
            request: fields.count("request")?,
            call: fields.string("call")?,
            wait_ms: fields.optional_count("wait_ms")?,
        },
        Kind::FilesChanged => Event::FilesChanged {
            turn: fields.turn("turn")?,
            changes: fields.changed_files("changes")?,
            more: fields.optional_count("more")?,
            lines_sha256: fields.optional_digest("lines_sha256")?,
        },
        Kind::TurnUndone => Event::TurnUndone {
            turn: fields.turn("turn")?,
            from: fields.count("from")?,
            stays: fields.optional_counts("stays")?.unwrap_or_default(),
            stopped: fields.optional_strings("stopped")?.unwrap_or_default(),
            files: Box::new(fields.undone_files()?),
        },
        Kind::Shell => Event::Shell {
            command: match fields.string("command")? {
                blank if blank.trim().is_empty() => {
                    return Err("a `shell` line runs no command".to_owned());
                }
                command => command,
            },
            cwd: fields
                .optional_working_directory("cwd")?
                .ok_or("a `shell` line carries no `cwd`")?,
            isolation: fields.tag("isolation", Isolation::from_tag)?,
            network: fields.tag("network", Network::from_tag)?,
        },
        Kind::ShellEnded => {
            let outcome = fields.tag("outcome", ShellOutcome::from_tag)?;
            for (key, only) in [
                ("exit", ShellOutcome::Exited),
                ("timeout_ms", ShellOutcome::TimedOut),
            ] {
                if object.contains_key(key) != (outcome == only) {
                    return Err(format!(
                        "a command that ended `{}`, where `{key}` is carried exactly by one that \
                         ended `{}`",
                        outcome.tag(),
                        only.tag()
                    ));
                }
            }
            Event::ShellEnded {
                shell: fields.count("shell")?,
                outcome,
                exit: fields.optional_count("exit")?,
                timeout_ms: fields.optional_count("timeout_ms")?,
                shown: fields.string("shown")?,
                files: fields.optional_files("files")?,
            }
        }
        Kind::McpEnded => Event::McpEnded {
            server: fields.string("server")?,
            exit: fields.optional_count("exit")?,
            said: fields.optional_string("said")?,
        },
        Kind::WrapAccepted => Event::WrapAccepted {
            call: fields.count("call")?,
            from: fields.count("from")?,
            entry: fields.optional_string("entry")?,
        },
        Kind::Wrapped => Event::Wrapped {
            turn: fields.turn("turn")?,
            call: fields.count("call")?,
            from: fields.count("from")?,
            entry: fields.optional_string("entry")?,
            text: fields.string("text")?,
            bytes_before: fields.count("bytes_before")?,
            bytes_after: fields.count("bytes_after")?,
            prefix_before: fields.digest("prefix_before")?,
            prefix_after: fields.digest("prefix_after")?,
            tail_tokens: fields.count("tail_tokens")?,
        },
        Kind::Flag => Event::Flag {
            turn: fields.turns("turn")?,
            entry: fields.string("entry")?,
            note: fields.string("note")?,
        },
        Kind::MeditationSkipped => Event::MeditationSkipped {
            at_turn: fields.turn("at_turn")?,
            reason: fields.tag("reason", MeditationReason::from_tag)?,
            to: fields.optional_string("to")?,
        },
        Kind::Grade => Event::Grade {
            turn: fields.turn("turn")?,
            task: fields.string("task")?,
            attempt: match fields.count("attempt")? {
                0 => return Err("`attempt` is 0: attempts count from 1".to_owned()),
                attempt if attempt > fields.count("attempts")? => {
                    return Err(format!(
                        "`attempt` {attempt} is past `attempts` {}",
                        fields.count("attempts")?
                    ));
                }
                attempt => attempt,
            },
            attempts: fields.count("attempts")?,
            right: fields
                .optional_flag("right")?
                .ok_or("a `grade` carries no `right`")?,
            timed_out: match fields.optional_flag("timed_out")? {
                Some(false) => {
                    return Err(
                        "`timed_out` is `false`: only `true` is written, and absent is in time"
                            .to_owned(),
                    );
                }
                timed_out => timed_out,
            },
            check_sha256: fields.digest("check_sha256")?,
        },
        Kind::MeditationHeld => Event::MeditationHeld {
            at_turn: fields.turn("at_turn")?,
            reason: fields.tag("reason", MeditationReason::from_tag)?,
            unaddressed: fields
                .optional_strings("unaddressed")?
                .filter(|left| !left.is_empty())
                .ok_or_else(|| {
                    "a `meditation.held` names the entries it was held over: a non-empty list"
                        .to_owned()
                })?,
        },
        Kind::PatchRefused => Event::PatchRefused {
            fork: fields.optional_count("fork")?,
            lane: fields.optional_string("lane")?,
            op: fields.tag("op", PatchOp::from_tag)?,
            entry: fields.string("entry")?,
            reason: fields.string("reason")?,
            text: fields.optional_string("text")?,
            why: fields.optional_string("why")?,
        },
        Kind::Recalled => Event::Recalled {
            turn: fields.turn("turn")?,
            recall: fields.tag("recall", RecallState::from_tag)?,
            text: fields.string("text")?,
            items: fields.recalled_items("items")?,
        },
        Kind::Delivered => Event::Delivered {
            turn: fields.turn("turn")?,
            framing: fields.tag("framing", Framing::from_tag)?,
            text: fields.string("text")?,
            lines: fields.delivered_lines("lines")?,
        },
        Kind::Meditation => Event::Meditation {
            at_turn: fields.turn("at_turn")?,
            reason: fields.tag("reason", MeditationReason::from_tag)?,
            prefix_hash_before: fields.digest("prefix_hash_before")?,
            prefix_hash_after: fields.digest("prefix_hash_after")?,
            frame: fields.string("frame")?,
            render: fields.string("render")?,
            carried_entries: fields.count("carried_entries")?,
            carried_turns: fields.count("carried_turns")?,
            tail_tokens: fields.optional_count("tail_tokens")?,
            carried_tokens: fields.optional_count("carried_tokens")?,
            phase: match object.get("phase") {
                None => None,
                Some(_) => Some(fields.phase_move("phase")?),
            },
            phase_document: fields.optional_phase_document("phase_document")?,
            tool_outputs: fields.optional_tag("tool_outputs", MeditationToolOutputs::from_tag)?,
            outputs: fields.optional_string("outputs")?,
            asks: fields.optional_string("asks")?,
            carried_outputs: fields.optional_count("carried_outputs")?,
            carried_output_bytes: fields.optional_count("carried_output_bytes")?,
            background: fields.optional_string("background")?,
            placement: fields.optional_tag("placement", RenderPlacement::from_tag)?,
            operator_changes: match object.get("operator_changes") {
                None => None,
                Some(_) => Some(fields.operator_changes("operator_changes")?),
            },
            unaddressed: fields.optional_strings("unaddressed")?,
            newest_turn_tokens: fields.optional_count("newest_turn_tokens")?,
            refilled_anyway: fields.optional_flag("refilled_anyway")?,
            empty: fields.optional_flag("empty")?,
            earlier_left_out: fields.optional_flag("earlier_left_out")?,
            trunk_sha256: match object.get("trunk_sha256") {
                None => None,
                Some(_) => Some(fields.digest("trunk_sha256")?),
            },
            object_sha256: match object.get("object_sha256") {
                None => None,
                Some(_) => Some(fields.digest("object_sha256")?),
            },
            restored_files: fields.optional_strings("restored_files")?,
            worktree_sha256: match object.get("worktree_sha256") {
                None => None,
                Some(_) => Some(fields.digest("worktree_sha256")?),
            },
            carry: fields.optional_tag("carry", MeditationCarry::from_tag)?,
            summary_tokens: fields.optional_count("summary_tokens")?,
            // Built only when its two keys are carried ([`all_or_none`]).
            turn_steps: {
                let kept = fields.optional_count("turn_steps_kept")?;
                let collapsed = collapsed_of(
                    kept.unwrap_or(0),
                    fields.optional_count("turn_steps_collapsed")?,
                )?;
                match (kept, fields.optional_count("turn_steps_compacted")?) {
                    (Some(kept), Some(compacted)) => Some(TurnSteps {
                        kept,
                        compacted,
                        collapsed,
                    }),
                    _ => None,
                }
            },
            audit_notes_unreached: fields.optional_count("audit_notes_unreached")?,
            audit_notes: match (
                fields.optional_count("audit_notes")?,
                fields.optional_count("audit_notes_left")?,
                fields.optional_count("audit_window_line")?,
            ) {
                (Some(audited), Some(left), Some(line)) => Some(AuditNotes {
                    audited,
                    left,
                    line,
                }),
                (None, None, None) => None,
                // `all_or_none` holds one group a kind, `turn_steps`' here.
                _ => {
                    return Err("a meditation's `audit_notes`, `audit_notes_left` and \
                         `audit_window_line` are carried all or none"
                        .to_owned());
                }
            },
            render_budget: match fields.optional_count("render_budget_tokens")? {
                None => None,
                Some(tokens) => Some(RenderBudget {
                    tokens,
                    over: fields.string("render_over_budget")?,
                    rendered: fields.count("render_tokens")?,
                    reduced: fields.count("render_reduced")?,
                    fits: fields.optional_flag("render_fits")?,
                    window_line: fields.optional_count("render_window_line")?,
                }),
            },
            warm: match object.get("warm") {
                None => None,
                Some(_) => Some(fields.timings("warm")?),
            },
            fired: {
                let reason = fields.tag("reason", MeditationReason::from_tag)?;
                match (
                    fields.optional_count("prompt_tokens")?,
                    fields.optional_count("window")?,
                ) {
                    (None, None)
                        if reason != MeditationReason::Window
                            && !object.contains_key("native_reserve")
                            && !object.contains_key("fork_room") =>
                    {
                        None
                    }
                    (Some(prompt_tokens), Some(window)) if reason == MeditationReason::Window => {
                        Some(MeditationFired {
                            prompt_tokens,
                            window,
                            native_reserve: fields.optional_count("native_reserve")?,
                            fork_room: fields.optional_count("fork_room")?,
                        })
                    }
                    (None, None) => {
                        return Err(format!(
                            "a meditation whose reason is `{}` carries its reserve: only a \
                             `window` meditation names `native_reserve` and `fork_room`",
                            reason.tag()
                        ));
                    }
                    _ => {
                        return Err(format!(
                            "a meditation whose reason is `{}` carries {}: a `window` meditation names the \
                             prompt that fired it and the window, both, and no other meditation does",
                            reason.tag(),
                            match (
                                object.contains_key("prompt_tokens"),
                                object.contains_key("window")
                            ) {
                                (true, true) => "`prompt_tokens` and `window`",
                                (true, false) => "`prompt_tokens` alone",
                                (false, true) => "`window` alone",
                                (false, false) => "neither `prompt_tokens` nor `window`",
                            }
                        ));
                    }
                }
            },
        },
    };
    Ok(Line {
        seq: fields.count("seq")?,
        t: fields.count("t")?,
        event,
    })
}

/// A `meditation`'s `turn_steps_collapsed` (v51), 0 when it carries none:
/// from 1 to one less than `kept`, its `turn_steps_kept`, since the turn's
/// last step rides whole.
fn collapsed_of(kept: u64, collapsed: Option<u64>) -> Result<u64, String> {
    match collapsed {
        None => Ok(0),
        Some(n) if n > 0 && n < kept => Ok(n),
        Some(n) => Err(format!(
            "`turn_steps_collapsed` is {n} where `turn_steps_kept` is {kept}: the turn's last \
             step rides whole, so it is from 1 to one less than the steps kept"
        )),
    }
}

/// Each output stream's text and the key that carries its length in bytes.
pub const STREAMS: &[(&str, &str)] = &[("stdout", "stdout_bytes"), ("stderr", "stderr_bytes")];

/// The keys that say what a command ran as and under what: only a `bash`
/// call carries them (#297, ruled from #300's build). Any other tool --
/// `read`, `edit` -- ran no command, and an argv for it would be invented.
/// `policy` is one of them (ruled at 5975957135): nothing but `bash` ran
/// under a profile, so nothing else has a profile to name.
pub const EXEC: &[&str] = &["argv", "confined", "isolation", "network", "policy"];

/// The keys a `tool_call` must carry, then the keys it may not, for each
/// outcome (v3, ruled on #297): what ran says what ran it and what it
/// printed; what failed under a policy names the policy; what was refused
/// says why and ran nothing; what was cancelled never finished. `exit` is
/// never required: a signal leaves none. The [`EXEC`] keys required here
/// (`policy` among them, under `command_failed`) are required of a `bash`
/// call only, and forbidden on any other (ruled at 5975957135); `policy` is
/// required, and allowed, only under an `isolation` that names a profile,
/// `sandbox` or `vm` (ruled at #299, 5976386318 point 6); the
/// [`STREAMS`] required here are required of a `bash` call only, and on any
/// other neither required nor refused (ruled at 5975651100): a
/// cancelled `bash` call always says its `isolation` and `network`, and its
/// `confined` only if the command had started. A refused `bash` call's
/// `argv` follows its reason ([`argv_if_it_parsed`]). `approval` (v4) is
/// optional under `ran`, `command_failed` and `cancelled`, on any name, and
/// forbidden under `refused`: a refused call ran under no decision (ruled at
/// 5981588394 (c)). `files` (v4) is optional under `ran` and
/// `command_failed`, on any name, and forbidden under `refused` and
/// `cancelled`: a call that never finished left nothing to record (ruled at
/// 5983588924).
#[must_use]
pub fn outcome_keys(outcome: ToolOutcome) -> (&'static [&'static str], &'static [&'static str]) {
    match outcome {
        ToolOutcome::Ran => (
            &[
                "argv",
                "isolation",
                "network",
                "confined",
                "stdout",
                "stdout_bytes",
                "stderr",
                "stderr_bytes",
            ],
            &["reason", "policy"],
        ),
        ToolOutcome::CommandFailed => (
            &[
                "argv",
                "isolation",
                "network",
                "confined",
                "stdout",
                "stdout_bytes",
                "stderr",
                "stderr_bytes",
                "policy",
            ],
            &["reason"],
        ),
        ToolOutcome::Refused => (
            &["reason"],
            &[
                "confined",
                "isolation",
                "network",
                "exit",
                "policy",
                "stdout",
                "stdout_bytes",
                "stderr",
                "stderr_bytes",
                "approval",
                "files",
            ],
        ),
        ToolOutcome::Cancelled => (
            &["isolation", "network"],
            &[
                "exit",
                "reason",
                "policy",
                "stdout",
                "stdout_bytes",
                "stderr",
                "stderr_bytes",
                "files",
            ],
        ),
    }
}

/// A refused `bash` call carries `argv` exactly when it parsed (#297): one
/// refused `not_allowed` or `max_steps` was read into an argv before it was
/// refused; one refused `unparsable` or `unknown_tool` never was, and an argv
/// for it would be invented. One refused `denylist` or `declined` (v4) was
/// read into an argv too: the denylist matches a parsed command, and the
/// operator was shown one (ratified on #388 at 5982002587).
fn argv_if_it_parsed(
    object: &BTreeMap<String, Value>,
    reason: Option<ToolRefusal>,
) -> Result<(), String> {
    let Some(reason) = reason else {
        return Ok(());
    };
    let parsed = matches!(
        reason,
        ToolRefusal::NotAllowed
            | ToolRefusal::MaxSteps
            | ToolRefusal::Denylist
            | ToolRefusal::Declined
    );
    let has_argv = object.contains_key("argv");
    if parsed && !has_argv {
        return Err(format!(
            "a `bash` call refused `{}` carries no `argv`: it parsed",
            reason.tag()
        ));
    }
    if !parsed && has_argv {
        return Err(format!(
            "a `bash` call refused `{}` carries `argv`: it never parsed",
            reason.tag()
        ));
    }
    Ok(())
}

/// An approval's `decided_at` and `why` fit its scope and its line (v4,
/// ruled at 5981588394 (b) and (d), and at 5982826236): a `once`, `session`
/// or `workspace` approval prompted and an operator decided it, so it says
/// when, and up to v60 it says why too ([`NO_WHY`]); no prompt decided a
/// `preseeded` one or one of a session that does not ask, so it says neither;
/// and a decision comes no later than the line written at the call's outcome.
fn decided_as_its_scope_says(approval: &Approval, t: u64) -> Result<(), String> {
    let scope = approval.scope.tag();
    // Neither a pre-seed nor approvals off was decided by a prompt.
    let preseeded = matches!(
        approval.scope,
        ApprovalScope::Preseeded | ApprovalScope::Off
    );
    if preseeded && approval.why.is_some() {
        return Err(format!(
            "a `{scope}` approval carries `why`: no prompt asked"
        ));
    }
    let Some(decided_at) = approval.decided_at else {
        if !preseeded {
            return Err(format!(
                "a `{scope}` approval carries no `decided_at`: an operator decided it"
            ));
        }
        return Ok(());
    };
    if preseeded {
        return Err(format!(
            "a `{scope}` approval carries `decided_at`: no prompt decided it"
        ));
    }
    if decided_at > t {
        return Err(format!(
            "an approval's `decided_at` is {decided_at}, after its line's `t` {t}: a call is \
             decided before its outcome is written"
        ));
    }
    Ok(())
}

/// The version a `tool_call`'s `cwd` arrived in, read off [`schema`].
fn cwd_since() -> i64 {
    schema(Kind::ToolCall)
        .iter()
        .find(|field| field.key == "cwd")
        .map_or(i64::MAX, |field| field.since)
}

/// In a log that declares the version `cwd` arrived in, a `tool_call` that
/// carries `argv` carries `cwd` (v4, ruled at 5982826236). The other
/// direction, no `cwd` without an `argv`, is every line's
/// ([`fits_its_outcome`]); this one is the whole log's, because a v3 line
/// carries an `argv` and could not carry a `cwd`.
fn cwd_with_argv(declared: i64, has_argv: bool, has_cwd: bool) -> Result<(), String> {
    if declared >= cwd_since() && has_argv && !has_cwd {
        return Err(format!(
            "a `tool_call` carries `argv` without `cwd`, in a log that declares v{declared}: \
             a command's argv and its working directory come together"
        ));
    }
    Ok(())
}

/// Whether `text` is a working directory as the runner passes one (v4,
/// ruled at 5982826236): absolute, or the home as a tilde, `~` or `~/...`,
/// never expanded and never another user's (`~user/...`).
fn is_a_working_directory(text: &str) -> bool {
    text.starts_with('/') || text == "~" || text.starts_with("~/")
}

/// Whether `text` is a recorded file's path as 5983588924 has it, relative
/// to the recording's directory: one or more non-empty components, none
/// `.` or `..`, joined by single `/` -- so not empty, not absolute, no
/// trailing `/` and no `//` -- with no `\\` anywhere; and a tilde never
/// expanded to a user, which this reader takes as no leading `~` at all, a
/// home not being the recording's directory (the spelling is this
/// reader's judgement call).
pub(crate) fn is_a_recorded_path(text: &str) -> bool {
    !text.starts_with('~')
        && !text.contains('\\')
        && text
            .split('/')
            .all(|component| !component.is_empty() && component != "." && component != "..")
}

/// Whether `text` is a media type as this reader spells one: `type/subtype`,
/// each side non-empty, one `/`, no whitespace.
pub(crate) fn is_a_media_type(text: &str) -> bool {
    text.split_once('/').is_some_and(|(kind, subtype)| {
        !kind.is_empty() && !subtype.is_empty() && !subtype.contains('/')
    }) && !text.chars().any(char::is_whitespace)
}

/// Whether `text` is one word of an approval's `why`: a lowercase letter,
/// then lowercase letters, digits and `_` (5982826236; the spelling is
/// this reader's choice).
fn is_a_reason_word(text: &str) -> bool {
    let mut chars = text.chars();
    chars.next().is_some_and(|first| first.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// A `tool_call`'s keys fit its outcome ([`outcome_keys`]), and each stream's
/// text and byte count come together or not at all ([`STREAMS`]). Only a
/// call named `bash` carries the [`EXEC`] keys, and only a `bash` call must
/// carry its streams. A call whose `isolation` is `unrecorded` carries no
/// `confined`, whatever its outcome requires (5974732908). `confined` is
/// keyed to `isolation` alone: `network` alone `unrecorded` leaves
/// `confined` as its outcome says (ruled at 5975827372). A `bash` call
/// carries `policy` only when `profiled`, its `isolation` `sandbox` or `vm`,
/// and a `command_failed` one must then (ruled at #299, 5976386318 point 6).
fn fits_its_outcome(
    object: &BTreeMap<String, Value>,
    name: &str,
    outcome: ToolOutcome,
    unrecorded: bool,
    profiled: bool,
) -> Result<(), String> {
    let bash = name == "bash";
    for (text_key, bytes_key) in STREAMS {
        let (has_text, has_bytes) = (
            object.contains_key(*text_key),
            object.contains_key(*bytes_key),
        );
        if has_text != has_bytes {
            let (carried, missing) = if has_text {
                (text_key, bytes_key)
            } else {
                (bytes_key, text_key)
            };
            return Err(format!(
                "a `tool_call` carries `{carried}` without `{missing}`: a stream's text and \
                 its byte count come together"
            ));
        }
    }
    if unrecorded && object.contains_key("confined") {
        return Err(
            "a `tool_call` whose `isolation` is `unrecorded` carries `confined`".to_owned(),
        );
    }
    let (required, forbidden) = outcome_keys(outcome);
    for needed in required {
        if unrecorded && *needed == "confined" {
            continue;
        }
        // `policy` names the profile that confined a command, so a call no
        // profile confined -- `isolation` `none` or `unrecorded` -- has none
        // to name (ruled at #299, 5976386318 point 6).
        if !profiled && *needed == "policy" {
            continue;
        }
        if !bash && EXEC.contains(needed) {
            continue;
        }
        if !bash
            && STREAMS
                .iter()
                .any(|(text, bytes)| needed == text || needed == bytes)
        {
            continue;
        }
        if !object.contains_key(*needed) {
            return Err(format!(
                "a `tool_call` whose outcome is `{}` carries no `{needed}`",
                outcome.tag()
            ));
        }
    }
    for barred in forbidden {
        if object.contains_key(*barred) {
            return Err(format!(
                "a `tool_call` whose outcome is `{}` carries `{barred}`",
                outcome.tag()
            ));
        }
    }
    if bash && !profiled && object.contains_key("policy") {
        return Err(format!(
            "a `bash` call whose outcome is `{}` carries `policy` under no profile: only \
             `isolation` `sandbox` or `vm` confines a command under one",
            outcome.tag()
        ));
    }
    for exec in EXEC {
        if !bash && object.contains_key(*exec) {
            return Err(format!(
                "a `tool_call` named `{name}` carries `{exec}`: only a `bash` call ran a command"
            ));
        }
    }
    // A timeout (v7, #613) ends a command: a `bash` call that ran.
    if object.contains_key("timeout_ms") && !(bash && outcome == ToolOutcome::Ran) {
        return Err(
            "a `tool_call` carries `timeout_ms` and is not a `bash` call that `ran`: only a \
             command times out"
                .to_owned(),
        );
    }
    // A background job (v7, #614) is a command's: a `bash` call that ran.
    if object.contains_key("background") && !(bash && outcome == ToolOutcome::Ran) {
        return Err(
            "a `tool_call` carries `background` and is not a `bash` call that `ran`: only a \
             command runs in the background"
                .to_owned(),
        );
    }
    // `cwd` follows `argv` (v4, ruled at 5982826236): forbidden wherever
    // `argv` is absent, so wherever `argv` is forbidden.
    if object.contains_key("cwd") && !object.contains_key("argv") {
        return Err(
            "a `tool_call` carries `cwd` without `argv`: a working directory is a command's"
                .to_owned(),
        );
    }
    Ok(())
}

/// The keys a kind must carry, then the keys it may: read off [`schema`],
/// the one place a kind's keys are declared.
fn keys(kind: Kind) -> (Vec<&'static str>, Vec<&'static str>) {
    let fields = schema(kind);
    (
        fields
            .iter()
            .filter(|f| f.required)
            .map(|f| f.key)
            .collect(),
        fields
            .iter()
            .filter(|f| !f.required)
            .map(|f| f.key)
            .collect(),
    )
}

// ---------------------------------------------------------------------------
// the schema, as data
// ---------------------------------------------------------------------------

/// A closed vocabulary a key holds one tag of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tags {
    /// [`State`].
    State,
    /// [`Lane`].
    Lane,
    /// [`Command`].
    Command,
    /// [`Refusal`].
    Refusal,
    /// [`FailReason`].
    FailReason,
    /// [`SettleReason`].
    SettleReason,
    /// [`GapEnd`].
    GapEnd,
    /// [`Role`].
    Role,
    /// [`ToolOutcome`] (v3).
    ToolOutcome,
    /// [`Isolation`] (v3).
    Isolation,
    /// [`Network`] (v3).
    Network,
    /// [`ToolRefusal`] (v3).
    ToolRefusal,
    /// [`EngineIdentity`] (v3).
    EngineIdentity,
    /// [`FieldProvenance`] (v7).
    FieldProvenance,
    /// [`Provenance`] (v3).
    Provenance,
    /// [`ApprovalScope`] (v4).
    ApprovalScope,
    /// [`Warrant`] (v5).
    Warrant,
    /// [`ForkOutcome`] (v5).
    ForkOutcome,
    /// [`PatchOp`] (v5).
    PatchOp,
    /// [`MeditationReason`] (v6).
    MeditationReason,
    /// [`RecallState`] (v7).
    RecallState,
    /// [`Framing`] (v7).
    Framing,
    /// [`ForkDelivery`] (v7).
    ForkDelivery,
    /// [`ToolOutputState`] (v7).
    ToolOutputState,
    /// [`MeditationToolOutputs`] (v7).
    MeditationToolOutputs,
    /// [`MeditationCarry`] (v16).
    MeditationCarry,
    /// [`RenderPlacement`] (v7).
    RenderPlacement,
    /// [`BackgroundStatus`] (v7).
    BackgroundStatus,
    /// [`ShellOutcome`].
    ShellOutcome,
    /// [`SuggestionOutcome`] (v34).
    SuggestionOutcome,
    /// [`FileChange`] (v59).
    FileChange,
    /// [`FileStays`] (v59).
    FileStays,
}

impl Tags {
    /// Every vocabulary a key can hold.
    pub const ALL: &'static [Self] = &[
        Self::State,
        Self::Lane,
        Self::Command,
        Self::Refusal,
        Self::FailReason,
        Self::SettleReason,
        Self::GapEnd,
        Self::Role,
        Self::ToolOutcome,
        Self::Isolation,
        Self::Network,
        Self::ToolRefusal,
        Self::EngineIdentity,
        Self::FieldProvenance,
        Self::Provenance,
        Self::ApprovalScope,
        Self::Warrant,
        Self::ForkOutcome,
        Self::PatchOp,
        Self::MeditationReason,
        Self::Framing,
        Self::RecallState,
        Self::ForkDelivery,
        Self::ToolOutputState,
        Self::MeditationToolOutputs,
        Self::MeditationCarry,
        Self::RenderPlacement,
        Self::BackgroundStatus,
        Self::ShellOutcome,
        Self::SuggestionOutcome,
        Self::FileChange,
        Self::FileStays,
    ];

    /// The Rust type's name, which the bindings name the union after.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::State => "State",
            Self::Lane => "Lane",
            Self::Command => "Command",
            Self::Refusal => "Refusal",
            Self::FailReason => "FailReason",
            Self::SettleReason => "SettleReason",
            Self::GapEnd => "GapEnd",
            Self::Role => "Role",
            Self::ToolOutcome => "ToolOutcome",
            Self::Isolation => "Isolation",
            Self::Network => "Network",
            Self::ToolRefusal => "ToolRefusal",
            Self::EngineIdentity => "EngineIdentity",
            Self::FieldProvenance => "FieldProvenance",
            Self::Provenance => "Provenance",
            Self::ApprovalScope => "ApprovalScope",
            Self::Warrant => "Warrant",
            Self::ForkOutcome => "ForkOutcome",
            Self::PatchOp => "PatchOp",
            Self::MeditationReason => "MeditationReason",
            Self::Framing => "Framing",
            Self::RecallState => "RecallState",
            Self::ForkDelivery => "ForkDelivery",
            Self::ToolOutputState => "ToolOutputState",
            Self::MeditationToolOutputs => "MeditationToolOutputs",
            Self::MeditationCarry => "MeditationCarry",
            Self::RenderPlacement => "RenderPlacement",
            Self::BackgroundStatus => "BackgroundStatus",
            Self::ShellOutcome => "ShellOutcome",
            Self::SuggestionOutcome => "SuggestionOutcome",
            Self::FileChange => "FileChange",
            Self::FileStays => "FileStays",
        }
    }

    /// Its tags, read off the vocabulary itself.
    #[must_use]
    pub fn tags(self) -> Vec<&'static str> {
        fn of<T: Copy>(all: &[T], tag: fn(T) -> &'static str) -> Vec<&'static str> {
            all.iter().map(|v| tag(*v)).collect()
        }
        match self {
            Self::State => of(State::ALL, State::tag),
            Self::Lane => of(Lane::ALL, Lane::tag),
            Self::Command => of(Command::ALL, Command::tag),
            Self::Refusal => of(Refusal::ALL, Refusal::tag),
            Self::FailReason => of(FailReason::ALL, FailReason::tag),
            Self::SettleReason => of(SettleReason::ALL, SettleReason::tag),
            Self::GapEnd => of(GapEnd::ALL, GapEnd::tag),
            Self::Role => of(Role::ALL, Role::tag),
            Self::ToolOutcome => of(ToolOutcome::ALL, ToolOutcome::tag),
            Self::Isolation => of(Isolation::ALL, Isolation::tag),
            Self::Network => of(Network::ALL, Network::tag),
            Self::ToolRefusal => of(ToolRefusal::ALL, ToolRefusal::tag),
            Self::EngineIdentity => of(EngineIdentity::ALL, EngineIdentity::tag),
            Self::FieldProvenance => of(FieldProvenance::ALL, FieldProvenance::tag),
            Self::Provenance => of(Provenance::ALL, Provenance::tag),
            Self::ApprovalScope => of(ApprovalScope::ALL, ApprovalScope::tag),
            Self::Warrant => of(Warrant::ALL, Warrant::tag),
            Self::ForkOutcome => of(ForkOutcome::ALL, ForkOutcome::tag),
            Self::PatchOp => of(PatchOp::ALL, PatchOp::tag),
            Self::MeditationReason => of(MeditationReason::ALL, MeditationReason::tag),
            Self::Framing => of(Framing::ALL, Framing::tag),
            Self::RecallState => of(RecallState::ALL, RecallState::tag),
            Self::ForkDelivery => of(ForkDelivery::ALL, ForkDelivery::tag),
            Self::ToolOutputState => of(ToolOutputState::ALL, ToolOutputState::tag),
            Self::MeditationToolOutputs => {
                of(MeditationToolOutputs::ALL, MeditationToolOutputs::tag)
            }
            Self::MeditationCarry => of(MeditationCarry::ALL, MeditationCarry::tag),
            Self::RenderPlacement => of(RenderPlacement::ALL, RenderPlacement::tag),
            Self::BackgroundStatus => of(BackgroundStatus::ALL, BackgroundStatus::tag),
            Self::ShellOutcome => of(ShellOutcome::ALL, ShellOutcome::tag),
            Self::SuggestionOutcome => of(SuggestionOutcome::ALL, SuggestionOutcome::tag),
            Self::FileChange => of(FileChange::ALL, FileChange::tag),
            Self::FileStays => of(FileStays::ALL, FileStays::tag),
        }
    }
}

/// What a key holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holds {
    /// A non-negative integer.
    Count,
    /// Text.
    Text,
    /// The format's version, which is [`VERSION`].
    Version,
    /// The session's head: a list of `{role, content}`.
    Head,
    /// One tag of a closed vocabulary.
    Tag(Tags),
    /// A non-negative number of milliseconds: an integer, or an exact
    /// decimal as written ([`Millis`]).
    Millis,
    /// A `response`'s [`Timings`]: an object of the keys [`TIMINGS`]
    /// declares, every one optional.
    Timings,
    /// A JSON boolean (v2).
    Flag,
    /// A sha256: 64 lowercase hex digits (v2).
    Digest,
    /// A `response`'s [`Usage`]: an object of the keys [`USAGE`] declares,
    /// its two counts required and its cache count optional (v2).
    Usage,
    /// A `session.start`'s [`TemplateKwargs`] (v7): an object of the keys
    /// [`TEMPLATE_KWARGS`] declares.
    TemplateKwargs,
    /// A `delivered` line's `lines` (v7): a non-empty list of objects of
    /// the keys [`DELIVERED_LINE`] declares.
    DeliveredLines,
    /// A `recalled` line's `items` (v7): a non-empty list of objects of the
    /// keys [`RECALLED_ITEM`] declares.
    RecalledItems,
    /// A `fork.settled` line's `passed_over` (v33, #1022): a non-empty list
    /// of objects of the keys [`PASSED_OVER`] declares.
    PassedOverRegions,
    /// A meditation's `operator_changes` (v7, #150): a non-empty list of objects
    /// of the keys [`OPERATOR_CHANGE`] declares.
    OperatorChanges,
    /// A meditation's `phase` (v7): an object of [`PHASE_MOVE`]'s keys.
    PhaseMove,
    /// A `session.start`'s `phase_transitions` (v7): a list of such objects.
    PhaseMoves,
    /// A phase document (v8, #787): an object of [`PHASE_DOCUMENT`]'s keys.
    PhaseDocument,
    /// A phase document's `transitions` (v8, #787): a list, possibly empty,
    /// of objects of [`PHASE_OPTION`]'s keys.
    PhaseOptions,
    /// A `session.start`'s `instruction_files` (v7): a non-empty list of
    /// objects of the keys [`INSTRUCTION_FILE`] declares.
    InstructionFiles,
    /// A `session.start`'s `mcp_servers`: a non-empty list of objects of the
    /// keys [`MCP_SERVER`] declares.
    McpServers,
    /// A `session.start`'s [`Unsent`] (v7): an object of the keys [`UNSENT`]
    /// declares.
    Unsent,
    /// A substrate claim's `served` (v7): a non-empty list of objects of
    /// the keys [`SERVED_FIELD`] declares.
    Served,
    /// A `session.start`'s [`Serving`]: an object of the keys [`SERVING`]
    /// declares (v2).
    Serving,
    /// A `session.start`'s [`Run`]: an object of the keys [`RUN`] declares
    /// (v17, #910).
    Run,
    /// A `session.start`'s [`CarriedFrom`]: an object of the keys
    /// [`CARRIED_FROM`] declares (v24, #948).
    CarriedFrom,
    /// A `session.start`'s [`ResumedFrom`]: an object of the keys
    /// [`RESUMED_FROM`] declares (v55).
    ResumedFrom,
    /// A list of text (v3).
    Strings,
    /// A `turn.undone` line's `stays`: a non-empty list of `seq`s (v59).
    Counts,
    /// A `files.changed` line's `changes`: a list, possibly empty, of objects
    /// of the keys [`CHANGED_FILE`] declares (v59).
    ChangedFiles,
    /// A `turn.undone` line's `left`: a non-empty list of objects of the keys
    /// [`LEFT_FILE`] declares (v59).
    LeftFiles,
    /// An object of names to words (v7, #573): a `session.start`'s
    /// `levers`, each lever's state in the program's words.
    Words,
    /// A `delta`'s tool-call fragment: an object of the keys
    /// [`TOOL_CALL_PIECE`] declares (v3).
    ToolCallPiece,
    /// A `tool_call`'s [`Approval`]: an object of the keys [`APPROVAL`]
    /// declares (v4).
    Approval,
    /// A working directory as [`is_a_working_directory`] has it: absolute,
    /// or the home as `~` or `~/...` (v4).
    WorkingDirectory,
    /// A `tool_call`'s files: a non-empty list of objects of the keys
    /// [`RECORDED_FILE`] declares (v4).
    Files,
    /// A `patch`'s [`PatchEntry`]: an object of the keys [`PATCH_ENTRY`]
    /// declares (v5).
    Entry,
    /// A `patch`'s [`Refuted`]: an object of the keys [`REFUTED`] declares
    /// (v9, #878).
    Refuted,
}

/// One key a kind carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Field {
    /// The key.
    pub key: &'static str,
    /// What it holds.
    pub holds: Holds,
    /// Whether every line of the kind carries it.
    pub required: bool,
    /// The version it arrived in.
    pub since: i64,
}

const fn must(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: true,
        since: 0,
    }
}

const fn may(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 0,
    }
}

/// An optional key that arrived in v1.
const fn may_v1(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 1,
    }
}

/// An optional key that arrived in v2.
const fn may_v2(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 2,
    }
}

/// A key that arrived in v2 and is required wherever its object is written.
const fn must_v2(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: true,
        since: 2,
    }
}

/// An optional key that arrived in v3.
const fn may_v3(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 3,
    }
}

/// A key that arrived in v3 and is required wherever its object is written.
const fn must_v3(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: true,
        since: 3,
    }
}

/// An optional key that arrived in v4.
const fn may_v4(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 4,
    }
}

/// A key that arrived in v4 and is required wherever its object is written.
const fn must_v4(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: true,
        since: 4,
    }
}

/// The keys a `tool_call`'s `approval` carries: its scope always, and when it
/// was decided, which [`decided_as_its_scope_says`] requires of an operator's
/// and refuses on any other; and, up to v60, why it prompted. Arrived in v4.
pub const APPROVAL: &[Field] = &[
    must_v4("scope", Holds::Tag(Tags::ApprovalScope)),
    may_v4("decided_at", Holds::Count),
    may_v4("why", Holds::Text),
];

/// The keys of each entry of a `tool_call`'s `files`: all four, always, and
/// nothing else -- a file is recorded by reference, never inlined (ruled at
/// 5983588924). Arrived in v4.
pub const RECORDED_FILE: &[Field] = &[
    must_v4("path", Holds::Text),
    must_v4("sha256", Holds::Digest),
    must_v4("media_type", Holds::Text),
    must_v4("bytes", Holds::Count),
];

/// The keys a `session.start`'s `template_kwargs` may carry, each as sent.
/// Arrived in v7.
pub const TEMPLATE_KWARGS: &[Field] = &[
    may_v7("enable_thinking", Holds::Flag),
    may_v7("reasoning_effort", Holds::Text),
    may_v7("preserve_thinking", Holds::Flag),
];

/// The keys of each of a meditation's `operator_changes`. Arrived in v7.
/// The keys of each of a `fork.settled` line's `passed_over` regions.
/// Arrived in v33.
pub const PASSED_OVER: &[Field] = &[
    must_v33("why", Holds::Text),
    may_v33("tag", Holds::Text),
    must_v33("text", Holds::Text),
];

pub const OPERATOR_CHANGE: &[Field] =
    &[must_v7("entry", Holds::Text), must_v7("kind", Holds::Text)];

/// The keys of each of a `recalled` line's `items`. Arrived in v7.
pub const RECALLED_ITEM: &[Field] = &[
    must_v7("key", Holds::Text),
    must_v7("sha256", Holds::Digest),
    must_v7("score", Holds::Count),
];

/// The keys of each of a `delivered` line's `lines`. Arrived in v7.
pub const DELIVERED_LINE: &[Field] = &[
    must_v7("entry", Holds::Text),
    must_v7("op", Holds::Tag(Tags::PatchOp)),
    must_v7("template", Holds::Text),
];

/// The keys of a phase move (v7, #563): both, always.
pub const PHASE_MOVE: &[Field] = &[must_v7("from", Holds::Text), must_v7("to", Holds::Text)];

/// The keys of a phase document (v8, #787): all, always.
pub const PHASE_DOCUMENT: &[Field] = &[
    must_v8("name", Holds::Text),
    must_v8("digest", Holds::Digest),
    must_v8("transitions", Holds::PhaseOptions),
    must_v8("ground_rules", Holds::Text),
];

/// The keys of each move a phase document lists (v8, #787).
pub const PHASE_OPTION: &[Field] = &[must_v8("to", Holds::Text), must_v8("kind", Holds::Text)];
/// The keys of each of a `session.start`'s `instruction_files`. Arrived in
/// v7.
pub const INSTRUCTION_FILE: &[Field] = &[
    must_v7("path", Holds::Text),
    must_v7("sha256", Holds::Digest),
];

/// The keys of each of a `session.start`'s `mcp_servers`.
pub const MCP_SERVER: &[Field] = &[
    must_mcp("name", Holds::Text),
    may_mcp("program", Holds::Text),
    may_mcp("program_version", Holds::Text),
    may_mcp("tools", Holds::Strings),
    may_mcp("titles", Holds::Strings),
    may_mcp("tools_sha256", Holds::Digest),
    may_mcp("tools_tokens", Holds::Count),
    may_mcp("failed", Holds::Text),
    may_mcp("said", Holds::Text),
];

/// The keys that say what a server offers, which one that did not start has
/// none of.
const MCP_OFFER: &[&str] = &["tools", "titles", "tools_sha256", "tools_tokens"];

/// The keys of a `session.start`'s `unsent`: what the regime declares and
/// no request carries. Arrived in v7.
pub const UNSENT: &[Field] = &[must_v7("budget_tokens", Holds::Count)];

/// The keys of each entry of a substrate claim's `served`: the field, its
/// declared value and its provenance always, and what the engine reported
/// under `corroborated` only. Arrived in v7.
pub const SERVED_FIELD: &[Field] = &[
    must_v7("field", Holds::Text),
    must_v7("value", Holds::Text),
    must_v7("provenance", Holds::Tag(Tags::FieldProvenance)),
    may_v7("reported", Holds::Text),
];

/// The keys of a `patch`'s entry: its id and text always, its category when
/// the fold names one. Arrived in v5.
/// The keys of a supersede's refutation (v9, #878): how firmly the claim it
/// voids was held then (an integer, 1 to 10), what shows it wrong, and where
/// that was shown.
pub const REFUTED: &[Field] = &[
    must_v9("confidence", Holds::Count),
    must_v9("because", Holds::Text),
    must_v9("pointer", Holds::Text),
];

pub const PATCH_ENTRY: &[Field] = &[
    must_v5("id", Holds::Text),
    must_v5("text", Holds::Text),
    may_v5("category", Holds::Text),
    may_v31("authority", Holds::Text),
    // What a keep kept from (#1050).
    Field {
        key: "kept_from",
        holds: Holds::Text,
        required: false,
        since: 39,
    },
    // The entry a note checks (#1050).
    Field {
        key: "confirms",
        holds: Holds::Text,
        required: false,
        since: 42,
    },
    // The operator's pin.
    Field {
        key: "pinned",
        holds: Holds::Flag,
        required: false,
        since: 52,
    },
];

/// What a `patch` entry's `authority` may say: a self-capture note's (v31,
/// #1016; `user-stated` from v39, #1050), or the operator's keep (v32,
/// #1021).
pub const AUTHORITIES: &[&str] = &["observed", "self-stated", OPERATOR_AUTHORITY, USER_STATED];

/// A self-capture note's `authority` when its quote was found in the user's
/// ask and not in the turn's tool output (v39, #1050).
pub const USER_STATED: &str = "user-stated";

/// What a `patch` entry's `kept_from` may say (v39, #1050).
pub const KEPT_FROM: &[&str] = &["ask", "tool-result", "answer"];

/// A `patch` entry's `authority` when the operator kept it (v32, #1021): a
/// new entry, or their endorsement of one the model or a fork wrote.
pub const OPERATOR_AUTHORITY: &str = "operator";

/// An optional key that arrived in v5.
const fn may_v5(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 5,
    }
}

/// A key that arrived in v5 and is required wherever its object is written.
const fn must_v5(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: true,
        since: 5,
    }
}

/// A key that arrived in v6 and is required wherever its object is written.
const fn may_v8(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 8,
    }
}

/// A key that arrived in v9 and is required wherever its object is written.
const fn must_v9(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: true,
        since: 9,
    }
}

const fn may_v9(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 9,
    }
}

/// A key that arrived in v36 with its object, which always writes it.
const fn must_v36(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: true,
        since: 36,
    }
}

/// A key that arrived in v35 with its object, which always writes it.
const fn must_v35(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: true,
        since: 35,
    }
}

/// A key that arrived in v34, optional wherever its object is written.
const fn may_v34(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 34,
    }
}

/// A key that arrived in v34 with its object, which always writes it.
const fn must_v34(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: true,
        since: 34,
    }
}

/// A key that arrived in v33, optional wherever its object is written.
const fn may_v33(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 33,
    }
}

/// A key that arrived in v33 with its object, which always writes it.
const fn must_v33(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: true,
        since: 33,
    }
}

/// A key that arrived in v32 with its object, which always writes it.
const fn must_v32(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: true,
        since: 32,
    }
}

/// A key that arrived in v8 and is required wherever its object is written.
const fn must_v8(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: true,
        since: 8,
    }
}

/// A key that arrived in v48 with its kind, which always writes it.
const fn must_v48(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: true,
        since: 48,
    }
}

/// A key that arrived in v53 and is required wherever its kind is written.
const fn must_v53(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: true,
        since: 53,
    }
}

/// The levels of effort that a session asked for (v57, #1182): none is the
/// server's own default.
#[derive(Default)]
struct Efforts<'a> {
    /// The one that the next request asks for.
    in_force: Option<&'a str>,
    /// What each request carried, by its `seq`, and whether it asked another
    /// model than the session's.
    carried: BTreeMap<u64, (Option<&'a str>, bool)>,
    /// The forks that ask another model.
    elsewhere: BTreeSet<u64>,
}

impl<'a> Efforts<'a> {
    /// What `line` asks for, when it is a request, and what decides it.
    fn asked(&mut self, line: &'a Line) {
        match &line.event {
            Event::SessionStart {
                template_kwargs: Some(kwargs),
                ..
            } => self.in_force = kwargs.reasoning_effort.as_deref(),
            Event::Fork { model: Some(_), .. } => {
                self.elsewhere.insert(line.seq);
            }
            Event::Request { fork, .. } => {
                let elsewhere = fork.is_some_and(|fork| self.elsewhere.contains(&fork));
                self.carried.insert(line.seq, (self.in_force, elsewhere));
            }
            _ => {}
        }
    }

    /// An `effort.changed` line: the operator's, between turns and from the
    /// level in force; or the server's refusal of what a request carried.
    fn changed(
        &mut self,
        (from, to): (Option<&'a str>, Option<&'a str>),
        (request, said): (Option<u64>, bool),
        between_turns: bool,
    ) -> Result<(), String> {
        let named = |level: Option<&str>| {
            level.map_or_else(
                || "the server's default".to_owned(),
                |level| format!("`{level}`"),
            )
        };
        if from == to {
            return Err(format!(
                "a change of effort from {} to the same",
                named(from)
            ));
        }
        let Some(request) = request else {
            if said {
                return Err("a change of effort that a server said, for no request".to_owned());
            }
            if !between_turns {
                return Err(
                    "a change of effort while a turn runs, or while a message waits".to_owned(),
                );
            }
            if from != self.in_force {
                return Err(format!(
                    "a change of effort from {}, where it is {}",
                    named(from),
                    named(self.in_force)
                ));
            }
            self.in_force = to;
            return Ok(());
        };
        match self.carried.get_mut(&request) {
            Some((carried, elsewhere)) if from.is_some() && from == *carried => {
                // It went again at the other, which can be refused too.
                *carried = to;
                // Another request can have met the same refusal first.
                if !*elsewhere && self.in_force == from {
                    self.in_force = to;
                }
                Ok(())
            }
            carried => Err(format!(
                "a refusal of the effort {} of request {request}, which carried {}",
                named(from),
                carried.map_or_else(|| "none".to_owned(), |(level, _)| named(*level))
            )),
        }
    }
}

/// The level of effort that the session of the log `lines` asks for where it
/// stops (#1182): none is the server's own default.
#[must_use]
pub fn effort_at_the_end(lines: &[Line]) -> Option<&str> {
    let mut efforts = Efforts::default();
    for line in lines {
        efforts.asked(line);
        if let Event::EffortChanged {
            from,
            to,
            request,
            said,
        } = &line.event
        {
            // A log that reads holds none that is refused.
            let _ = efforts.changed(
                (from.as_deref(), to.as_deref()),
                (*request, said.is_some()),
                true,
            );
        }
    }
    efforts.in_force
}

/// A key that arrived with a change of model, [`CHANGED_MODEL`].
const fn of_a_change(key: &'static str, holds: Holds, required: bool) -> Field {
    Field {
        key,
        holds,
        required,
        since: CHANGED_MODEL,
    }
}

/// A key that arrived with [`RESUMED_IN`] and is required wherever its
/// object is written.
const fn must_resumed(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: true,
        since: RESUMED_IN,
    }
}

/// An optional key that arrived with [`BESIDE_A_CARRY`].
const fn may_beside(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: BESIDE_A_CARRY,
    }
}

/// An optional key that arrived with [`RESUMED_IN`].
const fn may_resumed(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: RESUMED_IN,
    }
}

/// A key that arrived in [`UNDO`] and is required wherever its object is
/// written.
const fn must_undo(key: &'static str, holds: Holds) -> Field {
    Field {
        required: true,
        ..may_undo(key, holds)
    }
}

/// An optional key that arrived in [`UNDO`].
const fn may_undo(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: UNDO,
    }
}

/// The keys of each file that a `files.changed` line names (v59, #1180).
pub const CHANGED_FILE: &[Field] = &[
    must_undo("path", Holds::Text),
    may_undo("change", Holds::Tag(Tags::FileChange)),
    may_undo("added", Holds::Count),
    may_undo("removed", Holds::Count),
    may_undo("by_command", Holds::Flag),
];

/// The keys of each file that a `turn.undone` line leaves (v59, #1180).
pub const LEFT_FILE: &[Field] = &[
    must_undo("path", Holds::Text),
    may_undo("why", Holds::Tag(Tags::FileStays)),
];

/// A key that arrived in [`SHELL`] and is required wherever its kind is
/// written.
const fn must_shell(key: &'static str, holds: Holds) -> Field {
    Field {
        required: true,
        ..may_shell(key, holds)
    }
}

/// An optional key that arrived in [`SHELL`].
const fn may_shell(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: SHELL,
    }
}

/// A key that arrived in [`MCP`] and is required wherever its object is
/// written.
const fn must_mcp(key: &'static str, holds: Holds) -> Field {
    Field {
        required: true,
        ..may_mcp(key, holds)
    }
}

/// An optional key that arrived in [`MCP`].
const fn may_mcp(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: MCP,
    }
}

/// A key that arrived in v51, optional on its kind.
const fn may_v51(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 51,
    }
}

/// An optional key that arrived in v53.
const fn may_v53(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 53,
    }
}

/// A key that arrived in v46, optional wherever its object is written.
/// A key that arrived in v50, optional on its kind.
const fn may_v50(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 50,
    }
}

/// A key that arrived in v49, optional on its kind.
const fn may_v49(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 49,
    }
}

const fn may_v46(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 46,
    }
}

/// A key that arrived in v43, optional in the schema (#1094): a kind older
/// than its key cannot declare it required there, so a key the validator
/// requires from v43 is declared here.
const fn may_v43(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 43,
    }
}

/// A key that arrived in v45 (N3), optional wherever its line is written.
const fn may_v45(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 45,
    }
}

/// A key that arrived in v30, optional wherever its object is written.
const fn may_v30(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 30,
    }
}

/// A key that arrived in v31, optional wherever its object is written.
const fn may_v31(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 31,
    }
}

/// A key that arrived in v29, optional wherever its object is written.
const fn may_v29(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 29,
    }
}

/// A key that arrived in v28, optional wherever its object is written.
const fn may_v28(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 28,
    }
}

/// A key that arrived in v27, optional wherever its object is written.
const fn may_v27(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 27,
    }
}

/// A key that arrived in v26, optional wherever its object is written.
const fn may_v26(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 26,
    }
}

/// A key that arrived in v25, optional wherever its object is written.
const fn may_v25(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 25,
    }
}

/// A key that arrived in v24, optional wherever its object is written.
const fn may_v24(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 24,
    }
}

/// A key that arrived in v24 and is required wherever its object is written.
const fn must_v24(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: true,
        since: 24,
    }
}

/// A key that arrived in v23, optional wherever its object is written.
const fn may_v23(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 23,
    }
}

/// A key that arrived in v22, optional wherever its object is written.
const fn may_v22(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 22,
    }
}

/// A key that arrived in v21, optional wherever its object is written.
const fn may_v21(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 21,
    }
}

/// A key that arrived in v21 and is required wherever its object is written.
const fn must_v21(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: true,
        since: 21,
    }
}

/// A key that arrived in v20, optional wherever its object is written.
const fn may_v20(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 20,
    }
}

/// A key that arrived in v19, optional wherever its object is written.
const fn may_v19(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 19,
    }
}

/// A key that arrived in v18, optional wherever its object is written.
const fn may_v18(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 18,
    }
}

/// A key that arrived in v18 and is required wherever its object is written.
const fn must_v18(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: true,
        since: 18,
    }
}

/// A key that arrived in v17, optional wherever its object is written.
const fn may_v17(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 17,
    }
}

/// A key that arrived in v17 and is required wherever its object is written.
const fn must_v17(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: true,
        since: 17,
    }
}

/// A key that arrived in v16, optional wherever its object is written.
const fn may_v16(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 16,
    }
}

/// A key that arrived in v15, optional wherever its object is written.
const fn may_v15(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 15,
    }
}

/// A key that arrived in v14, optional wherever its object is written.
const fn may_v14(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 14,
    }
}

/// A key that arrived in v13, required wherever its object is written.
const fn must_v13(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: true,
        since: 13,
    }
}

/// A key that arrived in v13, optional wherever its object is written.
const fn may_v13(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 13,
    }
}

/// A key that arrived in v12, optional wherever its object is written.
const fn may_v12(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 12,
    }
}

/// A key that arrived in v11, optional wherever its object is written.
const fn may_v11(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 11,
    }
}

const fn may_v7(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: false,
        since: 7,
    }
}

/// A key that arrived in v7 and is required wherever its object is written.
const fn must_v7(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: true,
        since: 7,
    }
}

/// A key that arrived in v6 and is required wherever its object is written.
const fn must_v6(key: &'static str, holds: Holds) -> Field {
    Field {
        key,
        holds,
        required: true,
        since: 6,
    }
}

/// The keys a `delta`'s `tool_call` carries: the call's index always, its
/// id and name on its first fragment only, as the server sent them, and the
/// fragment of its arguments. Arrived in v3.
pub const TOOL_CALL_PIECE: &[Field] = &[
    must_v3("index", Holds::Count),
    may_v3("id", Holds::Text),
    may_v3("name", Holds::Text),
    must_v3("arguments", Holds::Text),
];

/// The keys a `response`'s `usage` carries, as the server names them
/// (`prompt_tokens_details.cached_tokens` flattened to `cached_tokens`).
/// A server that sends `usage` sends both counts; only the cache count is
/// optional. Arrived in v2.
pub const USAGE: &[Field] = &[
    must_v2("prompt_tokens", Holds::Count),
    must_v2("completion_tokens", Holds::Count),
    may_v2("cached_tokens", Holds::Count),
    may_v7("cache_creation_tokens", Holds::Count),
    may_v7("cache_creation_5m_tokens", Holds::Count),
    may_v7("cache_creation_1h_tokens", Holds::Count),
];

/// The keys a `session.start`'s `serving` carries: its dialect, always, and
/// its concurrency when declared. Arrived in v2.
pub const SERVING: &[Field] = &[
    must_v2("dialect", Holds::Text),
    may_v2("concurrency", Holds::Count),
];

/// The keys a `session.start`'s `run` carries (v17, #910): its script's
/// digest, its repeat and their count, and a batch's `arm` and its digest:
/// `arms` (v22, #932), or `pair`, as v17 to v21 wrote it.
/// A `session.start`'s `carried_from` (v24, #948).
pub const CARRIED_FROM: &[Field] = &[
    must_v24("log_sha256", Holds::Digest),
    must_v24("meditation_seq", Holds::Count),
    must_v24("trunk_sha256", Holds::Digest),
    may_v24("object_sha256", Holds::Digest),
    may_v26("worktree_sha256", Holds::Digest),
    may_v26("worktree_from", Holds::Text),
    may_v27("variant_sha256", Holds::Digest),
    may_v28("rerooted", Holds::Count),
    may_v28("rerooted_trunk_sha256", Holds::Digest),
    may_v28("rerooted_object_sha256", Holds::Digest),
    may_beside("beside_sha256", Holds::Digest),
];

/// The keys a `session.start`'s `resumed_from` carries (v55).
pub const RESUMED_FROM: &[Field] = &[
    must_resumed("log_sha256", Holds::Digest),
    must_resumed("opened", Holds::Count),
    must_resumed("last_seq", Holds::Count),
    must_resumed("turns", Holds::Count),
    must_resumed("trunk_sha256", Holds::Digest),
    may_resumed("refilled", Holds::Flag),
    may_resumed("object_sha256", Holds::Digest),
    must_resumed("beside_sha256", Holds::Digest),
    may_resumed("tangent", Holds::Text),
    may_resumed("tangent_messages", Holds::Count),
    may_resumed("tangents", Holds::Count),
];

pub const RUN: &[Field] = &[
    must_v17("script_sha256", Holds::Digest),
    must_v17("repeat", Holds::Count),
    must_v17("of", Holds::Count),
    may_v17("arm", Holds::Text),
    may_v17("pair", Holds::Digest),
    may_v22("arms", Holds::Digest),
    may_v25("batch", Holds::Text),
];

/// Keys this module reads and no longer writes, each with the version that
/// stopped writing it: a pair's `run.pair`, which v22 writes as `run.arms`
/// (#932). The schema test asks every other declared key to be written.
pub const READ_ONLY: &[(&str, &str, i64)] = &[("run", "pair", 22)];

/// Whether `text` is a sha256 as this format writes one.
/// A start's build (#757): `build_commit`, 40 lowercase hex digits, and
/// `build_dirty`, both or neither.
fn build_of(fields: &Fields<'_>) -> Result<(Option<String>, Option<bool>), String> {
    let commit = fields.optional_string("build_commit")?;
    let dirty = fields.optional_flag("build_dirty")?;
    if let Some(commit) = &commit
        && !is_a_commit(commit)
    {
        return Err(format!(
            "`build_commit` is `{commit}`, and a commit is 40 lowercase hex digits"
        ));
    }
    if commit.is_some() != dirty.is_some() {
        return Err("`build_commit` and `build_dirty` name one build: both or neither".to_owned());
    }
    Ok((commit, dirty))
}

/// A git commit's full id: 40 lowercase hex digits (#757).
fn is_a_commit(text: &str) -> bool {
    text.len() == 40
        && text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_a_digest(text: &str) -> bool {
    text.len() == 64
        && text
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

/// The keys of the object a key holds, for the holders that are objects, or
/// of each entry, for [`Holds::Files`], a list of them.
#[must_use]
pub fn object_fields(holds: Holds) -> Option<&'static [Field]> {
    match holds {
        Holds::Timings => Some(TIMINGS),
        Holds::Usage => Some(USAGE),
        Holds::Serving => Some(SERVING),
        Holds::Run => Some(RUN),
        Holds::CarriedFrom => Some(CARRIED_FROM),
        Holds::ResumedFrom => Some(RESUMED_FROM),
        Holds::TemplateKwargs => Some(TEMPLATE_KWARGS),
        Holds::Unsent => Some(UNSENT),
        Holds::PhaseMove | Holds::PhaseMoves => Some(PHASE_MOVE),
        Holds::PhaseDocument => Some(PHASE_DOCUMENT),
        Holds::PhaseOptions => Some(PHASE_OPTION),
        Holds::InstructionFiles => Some(INSTRUCTION_FILE),
        Holds::McpServers => Some(MCP_SERVER),
        Holds::DeliveredLines => Some(DELIVERED_LINE),
        Holds::RecalledItems => Some(RECALLED_ITEM),
        Holds::OperatorChanges => Some(OPERATOR_CHANGE),
        Holds::PassedOverRegions => Some(PASSED_OVER),
        Holds::ChangedFiles => Some(CHANGED_FILE),
        Holds::LeftFiles => Some(LEFT_FILE),
        Holds::ToolCallPiece => Some(TOOL_CALL_PIECE),
        Holds::Approval => Some(APPROVAL),
        Holds::Files => Some(RECORDED_FILE),
        Holds::Served => Some(SERVED_FIELD),
        Holds::Entry => Some(PATCH_ENTRY),
        Holds::Refuted => Some(REFUTED),
        _ => None,
    }
}

/// Whether `event` says that the server would not take what a request held,
/// and so would not take it in a later one either: it was longer than the
/// context window, the model declined it, or a filter, a gateway or the
/// server refused it by its status. A gateway that moderates answers `403`.
/// An overflow that serve only inferred, from the size of a prompt that
/// failed in any way, says nothing of the kind.
#[must_use]
pub fn not_taken(event: &Event) -> bool {
    let Event::RequestFailed {
        reason,
        status,
        overflow,
        ..
    } = event
    else {
        return false;
    };
    let inferred = overflow.is_some_and(|overflow| overflow.inferred);
    match reason {
        FailReason::Refusal => true,
        FailReason::ContextOverflow if !inferred => true,
        _ => matches!(status, Some(400 | 403 | 413 | 422)),
    }
}

/// The version a kind arrived in.
#[must_use]
pub fn introduced(kind: Kind) -> i64 {
    match kind {
        Kind::Progress => 1,
        Kind::ToolCall => 3,
        Kind::Fork | Kind::ForkSettled | Kind::Patch => 5,
        Kind::Meditation => 6,
        Kind::Delivered
        | Kind::Recalled
        | Kind::Flag
        | Kind::MeditationHeld
        | Kind::PatchRefused
        | Kind::PhaseRuled
        | Kind::TangentOpen
        | Kind::TangentClose
        | Kind::Capture
        | Kind::Reminded
        | Kind::BackgroundEnded
        | Kind::Notice
        | Kind::TimeoutNear
        | Kind::ForkSkipped => 7,
        Kind::PhaseNoted
        | Kind::PhaseProposed
        | Kind::PhaseAnswered
        | Kind::PhaseStarted
        | Kind::TrunkClamped
        | Kind::TrunkWaited => 8,
        Kind::RequestRetried => 13,
        Kind::Grade => 18,
        Kind::MeditationSkipped => 21,
        Kind::ForkShadowed => 32,
        Kind::Suggestion => 34,
        Kind::Wrapped | Kind::WrapAccepted => 35,
        Kind::OperatorNote => 36,
        Kind::Correction => 41,
        Kind::ForkQueued => 48,
        Kind::Steer | Kind::Steered | Kind::SteerReturned => 53,
        Kind::ModelChanged => CHANGED_MODEL,
        Kind::EffortChanged => CHANGED_EFFORT,
        Kind::AskReturned => RESUMED_IN,
        Kind::EarlierLeftOut => BESIDE_A_CARRY,
        Kind::Shell | Kind::ShellEnded => SHELL,
        Kind::FilesAwaited | Kind::FilesChanged | Kind::TurnUndone => UNDO,
        Kind::McpEnded => MCP,
        _ => 0,
    }
}

/// Whether `tag` is one of #788's refusals or commands, which arrived in v8.
fn two_keys(tags: Tags, tag: &str) -> bool {
    (tags == Tags::Refusal
        && Refusal::from_tag(tag).is_some_and(|refusal| {
            matches!(
                refusal,
                Refusal::NotUnilateral | Refusal::AlreadyAsked | Refusal::ProposalPending
            )
        }))
        || (tags == Tags::Command
            && Command::from_tag(tag).is_some_and(|command| {
                matches!(
                    command,
                    Command::StartPhase | Command::ProposePhase | Command::MovePhase
                )
            }))
}

/// The version a tag of `tags` arrived in. A vocabulary that arrived with
/// its key is scoped by the key's `since`.
#[must_use]
#[allow(clippy::too_many_lines)] // one table of arrivals, written out
pub fn tag_introduced(tags: Tags, tag: &str) -> i64 {
    let api_cap = (tags == Tags::Lane && Lane::from_tag(tag) == Some(Lane::Warm))
        || (tags == Tags::FailReason && FailReason::from_tag(tag) == Some(FailReason::ApiCap))
        || (tags == Tags::SettleReason
            && SettleReason::from_tag(tag) == Some(SettleReason::ApiCap))
        || (tags == Tags::Refusal && Refusal::from_tag(tag) == Some(Refusal::ApiCap));
    if api_cap {
        return 12;
    }
    if (tags == Tags::Lane && Lane::from_tag(tag) == Some(Lane::Summary))
        || (tags == Tags::SettleReason
            && SettleReason::from_tag(tag) == Some(SettleReason::SummaryFailed))
    {
        return 16;
    }
    // A session's stop (#1151).
    if tags == Tags::SettleReason && SettleReason::from_tag(tag) == Some(SettleReason::Stopped) {
        return 50;
    }
    if tags == Tags::Warrant && Warrant::from_tag(tag) == Some(Warrant::Refutation) {
        return 9;
    }
    if tags == Tags::Command && Command::from_tag(tag) == Some(Command::Grade) {
        return 18;
    }
    // The operator's gestures (#1021).
    let gesture = (tags == Tags::Command
        && matches!(Command::from_tag(tag), Some(Command::Keep | Command::Fork)))
        || (tags == Tags::Warrant && Warrant::from_tag(tag) == Some(Warrant::Operator))
        || (tags == Tags::Refusal
            && Refusal::from_tag(tag).is_some_and(|refusal| {
                matches!(
                    refusal,
                    Refusal::NotASource
                        | Refusal::NotInSource
                        | Refusal::NoWorkingMemory
                        | Refusal::NotOnTheTrunk
                        | Refusal::NotAPinnedAsk
                )
            }));
    if gesture {
        return 32;
    }
    // The operator's pin.
    if tags == Tags::Command && Command::from_tag(tag) == Some(Command::Pin) {
        return 52;
    }
    // What the operator says while a turn runs.
    if tags == Tags::Command
        && matches!(
            Command::from_tag(tag),
            Some(Command::Steer | Command::TakeBack)
        )
    {
        return 53;
    }
    // The operator's undo (#1180).
    if (tags == Tags::Command && Command::from_tag(tag) == Some(Command::Undo))
        || (tags == Tags::Refusal
            && matches!(
                Refusal::from_tag(tag),
                Some(Refusal::NothingToUndo | Refusal::NotRebuilt | Refusal::AsksFirst)
            ))
    {
        return UNDO;
    }
    // The operator's change of effort (#1182).
    if (tags == Tags::Command && Command::from_tag(tag) == Some(Command::ChangeEffort))
        || (tags == Tags::Refusal && Refusal::from_tag(tag) == Some(Refusal::EffortFixed))
    {
        return CHANGED_EFFORT;
    }
    // The operator's change of model (#1182).
    if (tags == Tags::Command && Command::from_tag(tag) == Some(Command::ChangeModel))
        || (tags == Tags::Refusal
            && matches!(
                Refusal::from_tag(tag),
                Some(Refusal::ModelFixed | Refusal::NoSuchModel | Refusal::TooLong)
            ))
    {
        return CHANGED_MODEL;
    }
    // The operator's own commands.
    if (tags == Tags::Command
        && matches!(
            Command::from_tag(tag),
            Some(Command::Shell | Command::StopShell)
        ))
        || (tags == Tags::Refusal && Refusal::from_tag(tag) == Some(Refusal::NoCommands))
    {
        return SHELL;
    }
    // A call to an MCP server that has stopped (#1184).
    if tags == Tags::ToolRefusal && ToolRefusal::from_tag(tag) == Some(ToolRefusal::ServerGone) {
        return MCP;
    }
    // The operator's keep by anchors (#1038).
    if tags == Tags::Refusal && Refusal::from_tag(tag) == Some(Refusal::AnchorNotUnique) {
        return 37;
    }
    // The operator's wrap (#1030).
    if (tags == Tags::Command && Command::from_tag(tag) == Some(Command::Wrap))
        || (tags == Tags::Refusal && Refusal::from_tag(tag) == Some(Refusal::WrappedAlready))
    {
        return 35;
    }
    // The operator's corrections and retires (#1050).
    if (tags == Tags::Command
        && matches!(
            Command::from_tag(tag),
            Some(Command::Correction | Command::RetireEntry)
        ))
        || (tags == Tags::Refusal && Refusal::from_tag(tag) == Some(Refusal::NotTheOperators))
    {
        return 41;
    }
    // The shadows' suggestions (#1031).
    if (tags == Tags::Command && Command::from_tag(tag) == Some(Command::Suggestion))
        || (tags == Tags::Refusal
            && matches!(
                Refusal::from_tag(tag),
                Some(Refusal::NotASuggestion | Refusal::AnsweredAlready)
            ))
    {
        return 34;
    }
    if tags == Tags::Refusal
        && matches!(
            Refusal::from_tag(tag),
            Some(Refusal::Restates | Refusal::NoVision)
        )
    {
        return 8;
    }
    if tags == Tags::Warrant
        && Warrant::from_tag(tag).is_some_and(|warrant| {
            [Warrant::Evidence, Warrant::Trouble, Warrant::Open].contains(&warrant)
        })
    {
        return 8;
    }
    if two_keys(tags, tag) {
        return 8;
    }
    let refused_in_v4 = tags == Tags::ToolRefusal
        && ToolRefusal::from_tag(tag)
            .is_some_and(|reason| [ToolRefusal::Denylist, ToolRefusal::Declined].contains(&reason));
    if refused_in_v4 {
        return 4;
    }
    if tags == Tags::Lane && Lane::from_tag(tag) == Some(Lane::Interview) {
        return 5;
    }
    if (tags == Tags::Lane && Lane::from_tag(tag) == Some(Lane::Audit))
        || (tags == Tags::Warrant && Warrant::from_tag(tag) == Some(Warrant::Meditation))
    {
        return 7;
    }
    if tags == Tags::ForkOutcome && ForkOutcome::from_tag(tag) == Some(ForkOutcome::Refused) {
        return 7;
    }
    if tags == Tags::Refusal && Refusal::from_tag(tag) == Some(Refusal::NothingToMeditate) {
        return 6;
    }
    if tags == Tags::MeditationReason
        && MeditationReason::from_tag(tag) == Some(MeditationReason::Window)
    {
        return 7;
    }
    let phase_refusal = tags == Tags::Refusal
        && Refusal::from_tag(tag).is_some_and(|refusal| {
            matches!(
                refusal,
                Refusal::NoPhaseGraph
                    | Refusal::NotAPhase
                    | Refusal::AlreadyInPhase
                    | Refusal::NoPhaseEdge
            )
        });
    if phase_refusal {
        return 7;
    }
    let tangent_refusal = tags == Tags::Refusal
        && Refusal::from_tag(tag).is_some_and(|refusal| {
            matches!(
                refusal,
                Refusal::TangentOpen
                    | Refusal::NoTangent
                    | Refusal::BadTangent
                    | Refusal::NotTheScope
                    | Refusal::NoProposal
                    | Refusal::UnknownEntry
                    | Refusal::NotLive
                    | Refusal::Empty
                    | Refusal::MeditationHeld
                    | Refusal::NothingHeld
            )
        });
    let tangent_command = tags == Tags::Command
        && Command::from_tag(tag).is_some_and(|command| {
            matches!(
                command,
                Command::OpenTangent
                    | Command::CloseTangent
                    | Command::RatifyPhase
                    | Command::EditEntry
                    | Command::FlagEntry
                    | Command::RefillAnyway
            )
        });
    if tangent_refusal || tangent_command {
        return 7;
    }
    if tags == Tags::FailReason && FailReason::from_tag(tag) == Some(FailReason::Refusal) {
        return 7;
    }
    if tags == Tags::ApprovalScope && ApprovalScope::from_tag(tag) == Some(ApprovalScope::Off) {
        return 7;
    }
    let capped =
        tags == Tags::SettleReason && SettleReason::from_tag(tag) == Some(SettleReason::Capped);
    if capped {
        return 3;
    }
    let context_overflow =
        tags == Tags::FailReason && FailReason::from_tag(tag) == Some(FailReason::ContextOverflow);
    i64::from(context_overflow)
}

/// The keys a `response`'s `timings` may carry, as the server names them
/// (D1, and Q3 for the draft pair). Every one is optional and arrived in v1.
pub const TIMINGS: &[Field] = &[
    may_v1("prompt_n", Holds::Count),
    may_v1("cache_n", Holds::Count),
    may_v1("prompt_ms", Holds::Millis),
    may_v1("predicted_n", Holds::Count),
    may_v1("predicted_ms", Holds::Millis),
    may_v1("draft_n", Holds::Count),
    may_v1("draft_n_accepted", Holds::Count),
];

/// Every key a kind carries beyond `seq`, `t` and `kind`, and what each
/// holds. THE ONE DECLARATION: the reader's key check ([`keys`]), the
/// TypeScript bindings ([`typescript`]) and the test that pins this table
/// against what [`render`] actually writes all read it.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn schema(kind: Kind) -> &'static [Field] {
    use Holds::{Count, Head, Tag, Text, Timings, Version};
    match kind {
        Kind::SessionStart => {
            const F: &[Field] = &[
                must("version", Version),
                must("opened", Count),
                must("model", Text),
                must("head", Head),
                may_v2("serving", Holds::Serving),
                may_v3("substrate", Text),
                may_v3("registry_sha256", Holds::Digest),
                may_v3("engine_build", Text),
                may_v3("engine_identity", Tag(Tags::EngineIdentity)),
                may_v7("served", Holds::Served),
                may_v3("provenance", Tag(Tags::Provenance)),
                may_v5("tools", Holds::Strings),
                may_v7("template_kwargs", Holds::TemplateKwargs),
                may_v7("unsent", Holds::Unsent),
                may_v7("approvals_off", Holds::Flag),
                may_v7("fork_delivery", Tag(Tags::ForkDelivery)),
                may_v7("levers", Holds::Words),
                may_v7("notes_in_the_ask", Holds::Flag),
                may_v8("compaction_persists", Holds::Flag),
                may_v8("build_commit", Holds::Text),
                may_v8("build_dirty", Holds::Flag),
                may_v7("fork_asks", Text),
                may_v7("fork_asks_digest", Text),
                may_v7("reasoning_effort_default", Text),
                may_v7("phases", Holds::Strings),
                may_v7("phase_transitions", Holds::PhaseMoves),
                may_v8("phase_document", Holds::PhaseDocument),
                may_v7("opening_phase", Text),
                may_v7("instruction_files", Holds::InstructionFiles),
                may_v7("tool_output", Tag(Tags::ToolOutputState)),
                may_v7("tool_output_max_lines", Holds::Count),
                may_v7("tool_output_max_bytes", Holds::Count),
                may_v7("bash_timeout_ms", Holds::Count),
                may_v8("shown_roots", Holds::Words),
                may_v8("scenario_fixed", Holds::Strings),
                may_v11("api_unchecked", Holds::Strings),
                may_v11("sampler_pins", Text),
                may_v12("max_api_requests", Count),
                may_v13("api_retries", Count),
                may_v13("api_retry_after_max_seconds", Count),
                may_v17("run", Holds::Run),
                may_v19("rehearsing_as", Text),
                may_v20("head_nonce", Text),
                may_v27("phase_tool_description_sha256", Holds::Digest),
                may_v29("answer_tool_sha256", Holds::Digest),
                may_v30("answer_tools_sha256", Holds::Strings),
                may_v24("carried_from", Holds::CarriedFrom),
                may_v24("carried_source", Holds::Strings),
                may_resumed("cwd", Holds::WorkingDirectory),
                may_resumed("resumed_from", Holds::ResumedFrom),
                may_resumed("worktree_start_sha256", Holds::Digest),
                may_mcp("mcp_servers", Holds::McpServers),
                may_mcp("mcp_results", Holds::Text),
            ];
            F
        }
        Kind::Ask => {
            const F: &[Field] = &[
                must("turn", Count),
                must("text", Text),
                may_v5("scoping", Holds::Flag),
                may_v5("files", Holds::Files),
                may_v18("task", Text),
                may_v50("resumed_meditation_seq", Count),
                may_v50("resumed_turn_steps_kept", Count),
                may_v50("resumed_steps_sha256", Holds::Digest),
                may_v53("steer", Count),
            ];
            F
        }
        Kind::Settlement => {
            const F: &[Field] = &[must("from", Tag(Tags::State)), must("to", Tag(Tags::State))];
            F
        }
        Kind::Request => {
            const F: &[Field] = &[
                must("turn", Count),
                must("lane", Tag(Tags::Lane)),
                may_v2("head_sha256", Holds::Digest),
                may_v5("fork", Count),
                may_v7("max_tokens", Count),
                may_v8("beside", Count),
                may_v14("sized_tokens", Count),
            ];
            F
        }
        Kind::Refused => {
            const F: &[Field] = &[
                must("command", Tag(Tags::Command)),
                must("because", Tag(Tags::Refusal)),
                must("during", Tag(Tags::State)),
            ];
            F
        }
        Kind::Delta => {
            const F: &[Field] = &[
                must("request", Count),
                may("text", Text),
                may("reasoning", Text),
                may_v3("tool_call", Holds::ToolCallPiece),
            ];
            F
        }
        Kind::StopAsked => {
            const F: &[Field] = &[must("turn", Count)];
            F
        }
        Kind::Response => {
            const F: &[Field] = &[
                must("to_request", Count),
                must("text", Text),
                may("finish_reason", Text),
                may_v1("reasoning", Text),
                may_v1("timings", Timings),
                may_v2("usage", Holds::Usage),
                may_v2("capped", Holds::Flag),
                may_v7("reasoning_signature", Text),
                may_v7("redacted", Holds::Strings),
            ];
            F
        }
        Kind::Cancelled => {
            const F: &[Field] = &[
                must("request", Count),
                must("partial", Text),
                may_v3("reasoning", Text),
            ];
            F
        }
        Kind::RequestFailed => {
            const F: &[Field] = &[
                must("request", Count),
                must("reason", Tag(Tags::FailReason)),
                must("message", Text),
                may("status", Count),
                may("partial", Text),
                may_v7("prompt_tokens", Count),
                may_v7("window", Count),
                may_v7("inferred", Holds::Flag),
            ];
            F
        }
        Kind::TurnSettled => {
            const F: &[Field] = &[must("turn", Count), must("reason", Tag(Tags::SettleReason))];
            F
        }
        Kind::IdleGap => {
            const F: &[Field] = &[
                must("opened_by", Count),
                must("notice", Count),
                must("read", Count),
                must("compose", Count),
                must("away", Count),
                must("blocked", Count),
                must("ended_by", Tag(Tags::GapEnd)),
            ];
            F
        }
        Kind::Progress => {
            const F: &[Field] = &[
                must("request", Count),
                must("total", Count),
                must("cache", Count),
                must("processed", Count),
                must("time_ms", Count),
            ];
            F
        }
        Kind::ToolCall => {
            const F: &[Field] = &[
                must_v3("request", Count),
                must_v3("turn", Count),
                must_v3("id", Text),
                must_v3("name", Text),
                must_v3("arguments", Text),
                must_v3("outcome", Tag(Tags::ToolOutcome)),
                may_v3("argv", Holds::Strings),
                may_v4("cwd", Holds::WorkingDirectory),
                may_v3("confined", Holds::Strings),
                may_v3("isolation", Tag(Tags::Isolation)),
                may_v3("network", Tag(Tags::Network)),
                may_v3("exit", Count),
                may_v3("reason", Tag(Tags::ToolRefusal)),
                may_v3("policy", Holds::Digest),
                may_v3("stdout", Text),
                may_v3("stdout_bytes", Count),
                may_v3("stderr", Text),
                may_v3("stderr_bytes", Count),
                may_v4("approval", Holds::Approval),
                may_v4("files", Holds::Files),
                may_v5("shown", Text),
                may_v7("recovered_from", Text),
                may_v7("background", Text),
                may_v7("timeout_ms", Count),
            ];
            F
        }
        Kind::Fork => {
            const F: &[Field] = &[
                must_v5("lane", Tag(Tags::Lane)),
                must_v5("of_turn", Count),
                must_v5("at", Count),
                must_v5("why", Tag(Tags::Warrant)),
                must_v5("question", Text),
                may_v7("view", Text),
                may_v7("trigger", Text),
                may_v7("ask", Text),
                may_v7("hazard", Text),
                may_v7("after_meditation", Count),
                may_v8("cut", Count),
                may_v8("timing", Text),
                may_v8("view_overridden", Text),
                may_v8("reserved", Count),
                may_v8("prefix_shared", Holds::Flag),
                may_v8("chunk", Count),
                may_v9("offered", Holds::Strings),
                may_v46("queued_at", Count),
                may_v49("imperative", Text),
                of_a_change("model", Text, false),
            ];
            F
        }
        Kind::ForkSettled => {
            const F: &[Field] = &[
                must_v5("fork", Count),
                must_v5("outcome", Tag(Tags::ForkOutcome)),
                may_v7("refused", Text),
                may_v7("trailer", Text),
                may_v8("window", Count),
                may_v8("trunk_tokens", Count),
                may_v8("beside_tokens", Count),
                may_v8("fork_tokens", Count),
                may_v8("not_run", Count),
                may_v43("not_run_tools", Holds::Strings),
                may_v33("passed_over", Holds::PassedOverRegions),
            ];
            F
        }
        Kind::Patch => {
            const F: &[Field] = &[
                // Every patch before v7 was a fork's; from v7 the trunk's
                // own carry `lane` instead (#609), exactly one of the two.
                may_v5("fork", Count),
                may_v7("lane", Text),
                must_v5("op", Tag(Tags::PatchOp)),
                must_v5("entry", Holds::Entry),
                may_v5("supersedes", Text),
                may_v7("tangent", Text),
                may_v8("reason", Text),
                may_v9("refuted", Holds::Refuted),
                may_resumed("carried", Holds::Flag),
            ];
            F
        }
        Kind::Capture => {
            const F: &[Field] = &[
                must_v7("request", Count),
                must_v7("call", Text),
                must_v7("tool", Text),
                must_v7("outcome", Text),
                must_v7("entries", Holds::Strings),
                may_v7("why", Text),
                may_v7("fork", Count),
                may_v7("from", Text),
                may_v7("to", Text),
            ];
            F
        }
        // A note after an ask: the self-capture reminder (#609), background
        // commands' notices (#614).
        Kind::ForkSkipped => {
            const F: &[Field] = &[
                must_v7("of_turn", Count),
                must_v7("trigger", Text),
                must_v7("ask", Text),
                // Required on #611's screen, absent on a backlog drop: the
                // reader checks which (#822).
                may_v7("call", Text),
                may_v7("field", Text),
                may_v8("reason", Text),
                may_v8("cut", Count),
            ];
            F
        }
        Kind::ForkShadowed => {
            const F: &[Field] = &[
                must_v32("of_turn", Count),
                must_v32("at", Count),
                must_v32("why", Tag(Tags::Warrant)),
                must_v32("trigger", Text),
                must_v32("ask", Text),
                may_v34("question", Text),
            ];
            F
        }
        Kind::OperatorNote => {
            const F: &[Field] = &[
                must_v36("command", Tag(Tags::Command)),
                must_v36("note", Text),
            ];
            F
        }
        Kind::ForkQueued => {
            const F: &[Field] = &[must_v48("question", Text)];
            F
        }
        Kind::Steer => {
            const F: &[Field] = &[
                must_v53("turn", Count),
                must_v53("text", Text),
                may_v53("files", Holds::Files),
            ];
            F
        }
        Kind::Steered => {
            const F: &[Field] = &[must_v53("turn", Count), must_v53("steer", Count)];
            F
        }
        Kind::SteerReturned => {
            const F: &[Field] = &[must_v53("steer", Count)];
            F
        }
        Kind::ModelChanged => {
            const F: &[Field] = &[
                of_a_change("from", Text, true),
                of_a_change("to", Text, true),
                of_a_change("window", Count, true),
                of_a_change("window_by", Text, true),
            ];
            F
        }
        Kind::EffortChanged => {
            const fn may(key: &'static str, holds: Holds) -> Field {
                Field {
                    key,
                    holds,
                    required: false,
                    since: CHANGED_EFFORT,
                }
            }
            const F: &[Field] = &[
                may("from", Text),
                may("to", Text),
                may("request", Count),
                may("said", Text),
            ];
            F
        }
        Kind::AskReturned => {
            const F: &[Field] = &[
                must_resumed("text", Text),
                may_resumed("files", Holds::Files),
            ];
            F
        }
        Kind::EarlierLeftOut => {
            const F: &[Field] = &[
                must("turn", Count),
                must("outputs", Count),
                may("said", Holds::Strings),
                may("files", Holds::Files),
            ];
            F
        }
        Kind::FilesAwaited => {
            const F: &[Field] = &[
                must_undo("request", Count),
                must_undo("call", Text),
                may_undo("wait_ms", Count),
            ];
            F
        }
        Kind::FilesChanged => {
            const F: &[Field] = &[
                must_undo("turn", Count),
                must_undo("changes", Holds::ChangedFiles),
                may_undo("more", Count),
                may_undo("lines_sha256", Holds::Digest),
            ];
            F
        }
        Kind::TurnUndone => {
            const F: &[Field] = &[
                must_undo("turn", Count),
                must_undo("from", Count),
                may_undo("stays", Holds::Counts),
                may_undo("stopped", Holds::Strings),
                may_undo("back", Holds::Strings),
                may_undo("back_more", Count),
                may_undo("left", Holds::LeftFiles),
                may_undo("left_more", Count),
                may_undo("commit", Text),
                may_undo("kept_in", Text),
                may_undo("all_stay", Text),
            ];
            F
        }
        Kind::Shell => {
            const F: &[Field] = &[
                must_shell("command", Text),
                must_shell("cwd", Holds::WorkingDirectory),
                must_shell("isolation", Tag(Tags::Isolation)),
                must_shell("network", Tag(Tags::Network)),
            ];
            F
        }
        Kind::ShellEnded => {
            const F: &[Field] = &[
                must_shell("shell", Count),
                must_shell("outcome", Tag(Tags::ShellOutcome)),
                may_shell("exit", Count),
                may_shell("timeout_ms", Count),
                must_shell("shown", Text),
                may_shell("files", Holds::Files),
            ];
            F
        }
        Kind::McpEnded => {
            const F: &[Field] = &[
                must_mcp("server", Text),
                may_mcp("exit", Count),
                may_mcp("said", Text),
            ];
            F
        }
        Kind::WrapAccepted => {
            const F: &[Field] = &[
                must_v35("call", Count),
                must_v35("from", Count),
                // Absent from v40 (#1050): a wrap with no span.
                Field {
                    key: "entry",
                    holds: Text,
                    required: false,
                    since: 35,
                },
            ];
            F
        }
        Kind::Wrapped => {
            const F: &[Field] = &[
                must_v35("turn", Count),
                must_v35("call", Count),
                must_v35("from", Count),
                // Absent from v40 (#1050): a wrap with no span.
                Field {
                    key: "entry",
                    holds: Text,
                    required: false,
                    since: 35,
                },
                must_v35("text", Text),
                must_v35("bytes_before", Count),
                must_v35("bytes_after", Count),
                must_v35("prefix_before", Holds::Digest),
                must_v35("prefix_after", Holds::Digest),
                must_v35("tail_tokens", Count),
            ];
            F
        }
        Kind::Suggestion => {
            const F: &[Field] = &[
                must_v34("shadow", Count),
                must_v34("outcome", Tag(Tags::SuggestionOutcome)),
                may_v34("fork", Count),
            ];
            F
        }
        Kind::Correction => {
            const F: &[Field] = &[
                Field {
                    key: "refused",
                    holds: Count,
                    required: true,
                    since: 41,
                },
                Field {
                    key: "outcome",
                    holds: Tag(Tags::SuggestionOutcome),
                    required: true,
                    since: 41,
                },
                Field {
                    key: "entry",
                    holds: Text,
                    required: false,
                    since: 41,
                },
            ];
            F
        }
        Kind::Reminded => {
            const F: &[Field] = &[must_v7("turn", Count), must_v7("text", Text)];
            F
        }
        Kind::Notice => {
            const F: &[Field] = &[
                must_v7("turn", Count),
                must_v7("text", Text),
                may_shell("shell", Count),
            ];
            F
        }
        Kind::PhaseNoted => {
            const F: &[Field] = &[must_v8("turn", Count), must_v8("text", Text)];
            F
        }
        Kind::TangentOpen => {
            const F: &[Field] = &[
                must_v7("id", Text),
                must_v7("at_turn", Count),
                must_v7("trunk_messages", Count),
            ];
            F
        }
        Kind::TangentClose => {
            const F: &[Field] = &[
                must_v7("id", Text),
                must_v7("at_turn", Count),
                must_v7("kept", Holds::Strings),
                must_v7("dropped", Holds::Strings),
                must_v7("parked", Holds::Strings),
                must_v7("prefix_intact", Holds::Flag),
                must_v7("rolled_back", Count),
            ];
            F
        }
        Kind::Meditation => {
            const F: &[Field] = &[
                must_v6("at_turn", Count),
                must_v6("reason", Tag(Tags::MeditationReason)),
                must_v6("prefix_hash_before", Holds::Digest),
                must_v6("prefix_hash_after", Holds::Digest),
                must_v6("frame", Text),
                must_v6("render", Text),
                must_v6("carried_entries", Count),
                must_v6("carried_turns", Count),
                may_v7("tail_tokens", Count),
                may_v7("carried_tokens", Count),
                may_v7("phase", Holds::PhaseMove),
                may_v8("phase_document", Holds::PhaseDocument),
                may_v7("tool_outputs", Tag(Tags::MeditationToolOutputs)),
                may_v7("outputs", Text),
                may_v45("asks", Text),
                may_v7("carried_outputs", Count),
                may_v7("carried_output_bytes", Count),
                may_v7("background", Text),
                may_v7("placement", Tag(Tags::RenderPlacement)),
                may_v7("render_budget_tokens", Count),
                may_v7("render_over_budget", Text),
                may_v7("render_tokens", Count),
                may_v7("render_reduced", Count),
                may_v7("render_fits", Holds::Flag),
                may_v8("render_window_line", Count),
                may_v7("prompt_tokens", Count),
                may_v7("window", Count),
                may_v15("native_reserve", Count),
                may_v15("fork_room", Count),
                may_v7("operator_changes", Holds::OperatorChanges),
                may_v7("unaddressed", Holds::Strings),
                may_v7("newest_turn_tokens", Count),
                may_v7("refilled_anyway", Holds::Flag),
                may_v23("empty", Holds::Flag),
                may_beside("earlier_left_out", Holds::Flag),
                may_v24("trunk_sha256", Holds::Digest),
                may_v24("object_sha256", Holds::Digest),
                may_v24("restored_files", Holds::Strings),
                may_v26("worktree_sha256", Holds::Digest),
                may_v16("carry", Tag(Tags::MeditationCarry)),
                may_v16("summary_tokens", Count),
                may_v7("warm", Holds::Timings),
                may_v8("turn_steps_kept", Count),
                may_v8("audit_notes", Count),
                may_v8("audit_notes_left", Count),
                may_v8("audit_notes_unreached", Count),
                may_v8("audit_window_line", Count),
                may_v8("turn_steps_compacted", Count),
                may_v51("turn_steps_collapsed", Count),
            ];
            F
        }
        Kind::PhaseProposed => {
            const F: &[Field] = &[
                must_v8("by", Text),
                may_v8("call", Text),
                may_v8("from", Text),
                must_v8("to", Text),
                may_v8("reason", Text),
                may_v8("meditate", Holds::Flag),
                must_v8("phase_steps", Count),
                must_v8("phase_tokens", Count),
                must_v8("tokens_since_meditation", Count),
                must_v8("meditated_by_hand", Holds::Flag),
            ];
            F
        }
        Kind::PhaseAnswered => {
            const F: &[Field] = &[
                must_v8("call", Text),
                must_v8("accepted", Holds::Flag),
                may_v8("reason", Text),
            ];
            F
        }
        Kind::PhaseStarted => {
            const F: &[Field] = &[
                must_v8("phase", Text),
                may_v8("phase_document", Holds::PhaseDocument),
            ];
            F
        }
        Kind::TrunkClamped => {
            const F: &[Field] = &[
                must_v8("turn", Count),
                must_v8("window_cap", Count),
                must_v8("cap", Count),
                must_v8("forks", Holds::Strings),
            ];
            F
        }
        Kind::RequestRetried => {
            const F: &[Field] = &[
                must_v13("request", Count),
                must_v13("status", Count),
                may_v13("retry_after", Count),
                must_v13("attempt", Count),
                must_v13("wait_ms", Count),
                Field {
                    key: "image_refused",
                    holds: Text,
                    required: false,
                    since: IMAGE_REFUSED,
                },
            ];
            F
        }
        Kind::TrunkWaited => {
            const F: &[Field] = &[
                must_v8("turn", Count),
                must_v8("forks", Holds::Strings),
                must_v8("wait_ms", Count),
                must_v8("window_cap", Count),
                must_v8("cap", Count),
            ];
            F
        }
        Kind::PhaseRuled => {
            const F: &[Field] = &[
                // Required until v8, which leaves it off the operator's move
                // alone (#788).
                may_v7("call", Text),
                may_v8("by", Text),
                must_v7("choice", Text),
                may_v7("from", Text),
                must_v7("to", Text),
                may_v8("phase_document", Holds::PhaseDocument),
            ];
            F
        }
        Kind::TimeoutNear => {
            const F: &[Field] = &[
                must_v7("request", Count),
                must_v7("call", Text),
                must_v7("timeout_ms", Count),
            ];
            F
        }
        Kind::BackgroundEnded => {
            const F: &[Field] = &[
                must_v7("job", Text),
                must_v7("status", Tag(Tags::BackgroundStatus)),
                may_v7("exit", Count),
                may_v7("files", Holds::Files),
            ];
            F
        }
        Kind::Flag => {
            const F: &[Field] = &[
                must_v7("turn", Count),
                must_v7("entry", Text),
                must_v7("note", Text),
            ];
            F
        }
        Kind::MeditationSkipped => {
            const F: &[Field] = &[
                must_v21("at_turn", Count),
                must_v21("reason", Tag(Tags::MeditationReason)),
                may_v21("to", Text),
            ];
            F
        }
        Kind::Grade => {
            const F: &[Field] = &[
                must_v18("turn", Count),
                must_v18("task", Text),
                must_v18("attempt", Count),
                must_v18("attempts", Count),
                must_v18("right", Holds::Flag),
                may_v18("timed_out", Holds::Flag),
                must_v18("check_sha256", Holds::Digest),
            ];
            F
        }
        Kind::MeditationHeld => {
            const F: &[Field] = &[
                must_v7("at_turn", Count),
                must_v7("reason", Tag(Tags::MeditationReason)),
                must_v7("unaddressed", Holds::Strings),
            ];
            F
        }
        Kind::PatchRefused => {
            const F: &[Field] = &[
                may_v7("fork", Count),
                may_v7("lane", Text),
                must_v7("op", Tag(Tags::PatchOp)),
                must_v7("entry", Text),
                must_v7("reason", Text),
                // What its chip shows (#1050).
                Field {
                    key: "text",
                    holds: Text,
                    required: false,
                    since: 41,
                },
                Field {
                    key: "why",
                    holds: Text,
                    required: false,
                    since: 41,
                },
            ];
            F
        }
        Kind::Recalled => {
            const F: &[Field] = &[
                must_v7("turn", Count),
                must_v7("recall", Tag(Tags::RecallState)),
                must_v7("text", Text),
                must_v7("items", Holds::RecalledItems),
            ];
            F
        }
        Kind::Delivered => {
            const F: &[Field] = &[
                must_v7("turn", Count),
                must_v7("framing", Tag(Tags::Framing)),
                must_v7("text", Text),
                must_v7("lines", Holds::DeliveredLines),
            ];
            F
        }
    }
}

/// Optional keys of which a line of `kind` carries exactly one.
#[must_use]
pub fn exactly_one(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Delta => &["text", "reasoning", "tool_call"],
        // A fork's patch names its fork; the trunk's own its lane (#609).
        Kind::Patch => &["fork", "lane"],
        _ => &[],
    }
}

/// Optional keys a line of `kind` carries all of or none of: a
/// `session.start`'s substrate claim (v3, #292). A session started without
/// a regimen carries none of them.
#[must_use]
pub fn all_or_none(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::SessionStart => &["substrate", "registry_sha256"],
        // A context overflow's sizes (v7, #616).
        Kind::RequestFailed => &["prompt_tokens", "window", "inferred"],
        // The running turn a window meditation split (v8, #813).
        Kind::Meditation => &["turn_steps_kept", "turn_steps_compacted"],
        // Where a resumed turn came from (v50, #1151).
        Kind::Ask => &[
            "resumed_meditation_seq",
            "resumed_turn_steps_kept",
            "resumed_steps_sha256",
        ],
        // What a fork refused for the pool did not fit beside (v8, #782).
        Kind::ForkSettled => &["window", "trunk_tokens", "beside_tokens", "fork_tokens"],
        _ => &[],
    }
}

/// Optional keys of which a line of `kind` carries at most one. A
/// `response`'s `usage` is carried only for a server that reports no
/// `timings` (#157): on llama.cpp the two are equal, and a line carrying
/// both would let them disagree.
#[must_use]
pub fn at_most_one(kind: Kind) -> &'static [&'static str] {
    // A response's `timings` and `usage` were here until #645.
    let _ = kind;
    &[]
}

// ---------------------------------------------------------------------------
// TypeScript bindings (#31: the SPA reads a log through types generated from
// this file, never through a hand-kept mirror of it)
// ---------------------------------------------------------------------------

/// A `fork.skipped`'s `reason` (v8, #822): a fork cut during the turn and
/// dropped from its queue unsent -- the queue past its bound, or a declared
/// meditation that waits only for the forks in flight.
pub const SKIPPED_BACKLOG: &str = "backlog";

/// The checked-in bindings' path, relative to the crate root.
pub const BINDINGS: &str = "formats/log/log.ts";

fn ts_holds(holds: Holds) -> String {
    match holds {
        Holds::Count | Holds::Millis => "number".to_owned(),
        Holds::Text | Holds::Digest | Holds::WorkingDirectory => "string".to_owned(),
        Holds::Version => READS
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(" | "),
        Holds::Timings => "Timings".to_owned(),
        Holds::Flag => "boolean".to_owned(),
        Holds::Usage => "Usage".to_owned(),
        Holds::Serving => "Serving".to_owned(),
        Holds::Run => "Run".to_owned(),
        Holds::CarriedFrom => "CarriedFrom".to_owned(),
        Holds::ResumedFrom => "ResumedFrom".to_owned(),
        Holds::TemplateKwargs => "TemplateKwargs".to_owned(),
        Holds::Unsent => "Unsent".to_owned(),
        Holds::PhaseMove => "PhaseMove".to_owned(),
        Holds::PhaseMoves => "PhaseMove[]".to_owned(),
        Holds::PhaseDocument => "PhaseDocument".to_owned(),
        Holds::PhaseOptions => "PhaseOption[]".to_owned(),
        Holds::InstructionFiles => "InstructionFile[]".to_owned(),
        Holds::McpServers => "McpServer[]".to_owned(),
        Holds::DeliveredLines => "NoteLine[]".to_owned(),
        Holds::RecalledItems => "RecalledItem[]".to_owned(),
        Holds::OperatorChanges => "OperatorChange[]".to_owned(),
        Holds::PassedOverRegions => "PassedOverRegion[]".to_owned(),
        Holds::ChangedFiles => "ChangedFile[]".to_owned(),
        Holds::LeftFiles => "LeftFile[]".to_owned(),
        Holds::Counts => "number[]".to_owned(),
        Holds::Strings => "string[]".to_owned(),
        Holds::Words => "Record<string, string>".to_owned(),
        Holds::ToolCallPiece => "ToolCallPiece".to_owned(),
        Holds::Approval => "Approval".to_owned(),
        Holds::Entry => "PatchEntry".to_owned(),
        Holds::Refuted => "Refuted".to_owned(),
        Holds::Files => "RecordedFile[]".to_owned(),
        Holds::Served => "ServedField[]".to_owned(),
        Holds::Head => "HeadMessage[]".to_owned(),
        Holds::Tag(tags) => tags.name().to_owned(),
    }
}

fn ts_name(kind: Kind) -> String {
    kind.tag()
        .split(['.', '_'])
        .map(|part| {
            let mut chars = part.chars();
            chars.next().map_or_else(String::new, |first| {
                first.to_uppercase().chain(chars).collect()
            })
        })
        .chain(std::iter::once("Line".to_owned()))
        .collect()
}

/// The bindings' half of [`all_or_none`]: the keys together, or none of them.
fn ts_all_or_none(out: &mut String, kind: Kind, all: &[&str]) {
    use std::fmt::Write as _;
    if all.is_empty() {
        return;
    }
    let typed: Vec<String> = all
        .iter()
        .map(|key| {
            let holds = schema(kind)
                .iter()
                .find(|f| f.key == *key)
                .map(|f| f.holds)
                .expect("`all_or_none` names only keys the schema declares");
            format!("{key}: {}", ts_holds(holds))
        })
        .collect();
    let never: Vec<String> = all.iter().map(|key| format!("{key}?: never")).collect();
    let _ = write!(
        out,
        " & ({{ {} }} | {{ {} }})",
        typed.join("; "),
        never.join("; ")
    );
}

/// The TypeScript bindings for this format, generated from [`schema`] and
/// the vocabularies. Deterministic, and independent of where it is run from:
/// it reads nothing but this module.
///
/// # Panics
///
/// If [`exactly_one`], [`at_most_one`] or [`all_or_none`] names a key
/// [`schema`] does not declare for the same kind -- a table defect, and one
/// the schema's own test refuses first.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn typescript() -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    out.push_str(
        "// GENERATED from diet/src/formats/log.rs -- do not edit by hand.\n\
         // Regenerate: cargo test -p discipline-diet --lib \
         formats::log::tests::write_the_bindings -- --ignored\n\
         // A count here is an integer in the log; the reader refuses one past\n\
         // i64, and a JavaScript number is exact only to 2^53. A `timings`\n\
         // millisecond may carry a fraction, written as the server wrote it.\n\n",
    );
    let _ = writeln!(out, "export const VERSION = {VERSION};");
    let reads: Vec<String> = READS.iter().map(ToString::to_string).collect();
    let _ = writeln!(out, "export const READS = [{}] as const;", reads.join(", "));
    let _ = write!(
        out,
        "export const PRESENCE_WINDOW_MS = {PRESENCE_WINDOW_MS};\n\
         export const OUTPUT_FILE_MOST = {OUTPUT_FILE_MOST};\n\
         export const BACKGROUND_OUTPUT_MOST = {BACKGROUND_OUTPUT_MOST};\n\n"
    );
    // The sets a reader must cover, as values too (the app audit): a test
    // over them fails when the format gains a member its reader does not
    // handle, where a type alone is checked only against what the reader
    // already names.
    let listed = |name: &str, tags: &[&str]| {
        let quoted: Vec<String> = tags.iter().map(|tag| format!("\"{tag}\"")).collect();
        format!("export const {name} = [{}] as const;\n", quoted.join(", "))
    };
    let kinds: Vec<&str> = Kind::ALL.iter().map(|kind| kind.tag()).collect();
    out.push_str(&listed("KINDS", &kinds));
    out.push_str(&listed("REFUSALS", &Tags::Refusal.tags()));
    out.push_str(&listed("AUTHORITIES", AUTHORITIES));
    out.push_str(&listed("KEPT_FROM", KEPT_FROM));
    out.push_str(
        "export type Authority = (typeof AUTHORITIES)[number];\n\
         export type KeptFrom = (typeof KEPT_FROM)[number];\n\n",
    );
    out.push_str("export type Kind =\n");
    for kind in Kind::ALL {
        let _ = writeln!(out, "  | \"{}\"", kind.tag());
    }
    out.push_str(";\n\n");
    for tags in Tags::ALL {
        let _ = writeln!(out, "export type {} =", tags.name());
        for tag in tags.tags() {
            let _ = writeln!(out, "  | \"{tag}\"");
        }
        out.push_str(";\n\n");
    }
    out.push_str("export interface HeadMessage {\n  role: Role;\n  content: string;\n}\n\n");
    for (name, fields) in [
        ("Timings", TIMINGS),
        ("Usage", USAGE),
        ("Serving", SERVING),
        ("Run", RUN),
        ("CarriedFrom", CARRIED_FROM),
        ("ResumedFrom", RESUMED_FROM),
        ("TemplateKwargs", TEMPLATE_KWARGS),
        ("Unsent", UNSENT),
        ("PhaseMove", PHASE_MOVE),
        ("PhaseDocument", PHASE_DOCUMENT),
        ("PhaseOption", PHASE_OPTION),
        ("InstructionFile", INSTRUCTION_FILE),
        ("McpServer", MCP_SERVER),
        ("NoteLine", DELIVERED_LINE),
        ("RecalledItem", RECALLED_ITEM),
        ("OperatorChange", OPERATOR_CHANGE),
        ("PassedOverRegion", PASSED_OVER),
        ("ChangedFile", CHANGED_FILE),
        ("LeftFile", LEFT_FILE),
        ("ToolCallPiece", TOOL_CALL_PIECE),
        ("Approval", APPROVAL),
        ("RecordedFile", RECORDED_FILE),
        ("ServedField", SERVED_FIELD),
        ("PatchEntry", PATCH_ENTRY),
        ("Refuted", REFUTED),
    ] {
        let _ = writeln!(out, "export interface {name} {{");
        for field in fields {
            let optional = if field.required { "" } else { "?" };
            let _ = writeln!(out, "  {}{optional}: {};", field.key, ts_holds(field.holds));
        }
        out.push_str("}\n\n");
    }
    for kind in Kind::ALL {
        let name = ts_name(*kind);
        let one = exactly_one(*kind);
        let some = at_most_one(*kind);
        let all = all_or_none(*kind);
        let _ = writeln!(out, "export type {name} = {{");
        out.push_str("  seq: number;\n  t: number;\n");
        let _ = writeln!(out, "  kind: \"{}\";", kind.tag());
        for field in schema(*kind) {
            if one.contains(&field.key) || some.contains(&field.key) || all.contains(&field.key) {
                continue;
            }
            let optional = if field.required { "" } else { "?" };
            let _ = writeln!(out, "  {}{optional}: {};", field.key, ts_holds(field.holds));
        }
        out.push('}');
        if !one.is_empty() {
            out.push_str(" & (");
            for (index, key) in one.iter().enumerate() {
                if index > 0 {
                    out.push_str(" | ");
                }
                let holds = schema(*kind)
                    .iter()
                    .find(|f| f.key == *key)
                    .map(|f| f.holds)
                    .expect("`exactly_one` names only keys the schema declares");
                let _ = write!(out, "{{ {key}: {}", ts_holds(holds));
                for other in one.iter().filter(|o| *o != key) {
                    let _ = write!(out, "; {other}?: never");
                }
                out.push_str(" }");
            }
            out.push(')');
        }
        if !some.is_empty() {
            out.push_str(" & (");
            for (index, key) in some.iter().enumerate() {
                if index > 0 {
                    out.push_str(" | ");
                }
                let holds = schema(*kind)
                    .iter()
                    .find(|f| f.key == *key)
                    .map(|f| f.holds)
                    .expect("`at_most_one` names only keys the schema declares");
                let _ = write!(out, "{{ {key}?: {}", ts_holds(holds));
                for other in some.iter().filter(|o| *o != key) {
                    let _ = write!(out, "; {other}?: never");
                }
                out.push_str(" }");
            }
            out.push(')');
        }
        ts_all_or_none(&mut out, *kind, all);
        out.push_str(";\n\n");
    }
    out.push_str("export type LogLine =\n");
    for kind in Kind::ALL {
        let _ = writeln!(out, "  | {}", ts_name(*kind));
    }
    out.push_str(";\n");
    out
}

/// A line as the record's value space holds it.
///
/// One arm per kind, each the mirror of its arm in [`from_object`]: split
/// apart, the two directions of a kind would sit in different places.
#[allow(clippy::too_many_lines)]
fn to_value(line: &Line) -> Value {
    let mut object = BTreeMap::new();
    let mut put = |key: &str, value: Value| {
        object.insert(key.to_owned(), value);
    };
    put("seq", count(line.seq));
    put("t", count(line.t));
    let kind = match &line.event {
        Event::SessionStart {
            version,
            opened,
            model,
            head,
            serving,
            claim,
            provenance,
            tools,
            template_kwargs,
            unsent,
            approvals_off,
            fork_delivery,
            levers,
            notes_in_the_ask,
            compaction_persists,
            build_commit,
            build_dirty,
            fork_asks,
            reasoning_effort_default,
            tool_output,
            bash_timeout_ms,
            shown_roots,
            scenario_fixed,
            api_unchecked,
            sampler_pins,
            max_api_requests,
            api_retries,
            api_retry_after_max_seconds,
            run,
            rehearsing_as,
            head_nonce,
            phase_tool_description_sha256,
            answer_tool_sha256,
            answer_tools_sha256,
            carried_from,
            carried_source,
            cwd,
            resumed_from,
            worktree_start_sha256,
            mcp_servers,
            mcp_results,
            phases,
            phase_transitions,
            opening_phase,
            phase_document,
            instruction_files,
        } => {
            put("version", Value::Integer(*version));
            if let Some(phases) = phases {
                put(
                    "phases",
                    Value::Array(phases.iter().map(|name| text(name)).collect()),
                );
            }
            if let Some(moves) = phase_transitions {
                put(
                    "phase_transitions",
                    Value::Array(moves.iter().map(phase_move_value).collect()),
                );
            }
            if let Some(phase) = opening_phase {
                put("opening_phase", text(phase));
            }
            if let Some(document) = phase_document {
                put("phase_document", phase_document_value(document));
            }
            if let Some(asks) = fork_asks {
                put("fork_asks", text(&asks.name));
                if let Some(digest) = &asks.digest {
                    put("fork_asks_digest", text(digest));
                }
            }
            if let Some(effort) = reasoning_effort_default {
                put("reasoning_effort_default", text(effort));
            }
            if let Some(files) = instruction_files {
                put(
                    "instruction_files",
                    Value::Array(
                        files
                            .iter()
                            .map(|file| {
                                Value::Object(BTreeMap::from([
                                    ("path".to_owned(), text(&file.path)),
                                    ("sha256".to_owned(), text(&file.sha256)),
                                ]))
                            })
                            .collect(),
                    ),
                );
            }
            if let Some(in_the_ask) = notes_in_the_ask {
                put("notes_in_the_ask", Value::Boolean(*in_the_ask));
            }
            if let Some(persists) = compaction_persists {
                put("compaction_persists", Value::Boolean(*persists));
            }
            if let Some(commit) = build_commit {
                put("build_commit", text(commit));
            }
            if let Some(dirty) = build_dirty {
                put("build_dirty", Value::Boolean(*dirty));
            }
            if let Some(levers) = levers {
                put(
                    "levers",
                    Value::Object(
                        levers
                            .iter()
                            .map(|(lever, state)| (lever.clone(), text(state)))
                            .collect(),
                    ),
                );
            }
            if let Some(delivery) = fork_delivery {
                put("fork_delivery", text(delivery.tag()));
            }
            if let Some(ms) = bash_timeout_ms {
                put("bash_timeout_ms", count(*ms));
            }
            if let Some(fixed) = scenario_fixed {
                put(
                    "scenario_fixed",
                    Value::Array(fixed.iter().map(|word| text(word)).collect()),
                );
            }
            if let Some(word) = sampler_pins {
                put("sampler_pins", text(word));
            }
            if let Some(cap) = max_api_requests {
                put("max_api_requests", count(*cap));
            }
            if let Some(retries) = api_retries {
                put("api_retries", count(*retries));
            }
            if let Some(seconds) = api_retry_after_max_seconds {
                put("api_retry_after_max_seconds", count(*seconds));
            }
            if let Some(run) = run {
                put("run", run_value(run));
            }
            if let Some(rung) = rehearsing_as {
                put("rehearsing_as", text(rung));
            }
            if let Some(nonce) = head_nonce {
                put("head_nonce", text(nonce));
            }
            if let Some(description) = phase_tool_description_sha256 {
                put("phase_tool_description_sha256", text(description));
            }
            if let Some(answer) = answer_tool_sha256 {
                put("answer_tool_sha256", text(answer));
            }
            if let Some(answers) = answer_tools_sha256 {
                put(
                    "answer_tools_sha256",
                    Value::Array(answers.iter().map(|digest| text(digest)).collect()),
                );
            }
            if let Some(carried) = carried_from {
                put("carried_from", carried_from_value(carried));
            }
            if let Some(paths) = carried_source {
                put(
                    "carried_source",
                    Value::Array(paths.iter().map(|path| text(path)).collect()),
                );
            }
            if let Some(cwd) = cwd {
                put("cwd", text(cwd));
            }
            if let Some(from) = resumed_from {
                put("resumed_from", resumed_from_value(from));
            }
            if let Some(files) = worktree_start_sha256 {
                put("worktree_start_sha256", text(files));
            }
            if let Some(servers) = mcp_servers {
                put(
                    "mcp_servers",
                    Value::Array(servers.iter().map(mcp_server_value).collect()),
                );
            }
            if let Some(folder) = mcp_results {
                put("mcp_results", text(folder));
            }
            if let Some(keys) = api_unchecked {
                put(
                    "api_unchecked",
                    Value::Array(keys.iter().map(|key| text(key)).collect()),
                );
            }
            if let Some(roots) = shown_roots {
                put(
                    "shown_roots",
                    Value::Object(
                        roots
                            .iter()
                            .map(|(shown, real)| (shown.clone(), text(real)))
                            .collect(),
                    ),
                );
            }
            if let Some(cap) = tool_output {
                put("tool_output", text(cap.state.tag()));
                if let Some(lines) = cap.max_lines {
                    put("tool_output_max_lines", count(lines));
                }
                if let Some(bytes) = cap.max_bytes {
                    put("tool_output_max_bytes", count(bytes));
                }
            }
            if let Some(off) = approvals_off {
                put("approvals_off", Value::Boolean(*off));
            }
            put("opened", count(*opened));
            put("model", text(model));
            put(
                "head",
                Value::Array(
                    head.iter()
                        .map(|message| {
                            Value::Object(BTreeMap::from([
                                ("role".to_owned(), text(message.role.tag())),
                                ("content".to_owned(), text(&message.content)),
                            ]))
                        })
                        .collect(),
                ),
            );
            if let Some(serving) = serving {
                let mut object = BTreeMap::from([("dialect".to_owned(), text(&serving.dialect))]);
                if let Some(concurrency) = serving.concurrency {
                    object.insert("concurrency".to_owned(), count(concurrency));
                }
                put("serving", Value::Object(object));
            }
            if let Some(claim) = claim {
                put("substrate", text(&claim.substrate));
                put("registry_sha256", text(&claim.registry_sha256));
                match &claim.engine {
                    ClaimedEngine::Checked { build, identity } => {
                        put("engine_build", text(build));
                        put("engine_identity", text(identity.tag()));
                    }
                    ClaimedEngine::Served(served) => put("served", served_value(served)),
                }
            }
            if let Some(provenance) = provenance {
                put("provenance", text(provenance.tag()));
            }
            if let Some(tools) = tools {
                put(
                    "tools",
                    Value::Array(tools.iter().map(|tool| text(tool)).collect()),
                );
            }
            if let Some(kwargs) = template_kwargs {
                let mut object = BTreeMap::new();
                if let Some(thinking) = kwargs.enable_thinking {
                    object.insert("enable_thinking".to_owned(), Value::Boolean(thinking));
                }
                if let Some(effort) = &kwargs.reasoning_effort {
                    object.insert("reasoning_effort".to_owned(), text(effort));
                }
                if let Some(preserve) = kwargs.preserve_thinking {
                    object.insert("preserve_thinking".to_owned(), Value::Boolean(preserve));
                }
                put("template_kwargs", Value::Object(object));
            }
            if let Some(unsent) = unsent {
                put(
                    "unsent",
                    Value::Object(BTreeMap::from([(
                        "budget_tokens".to_owned(),
                        count(unsent.budget_tokens),
                    )])),
                );
            }
            Kind::SessionStart
        }
        Event::Ask {
            turn,
            text: asked,
            scoping,
            files,
            task,
            resumed,
            steer,
        } => {
            if let Some(steer) = steer {
                put("steer", count(*steer));
            }
            if let Some(resumed) = resumed {
                put("resumed_meditation_seq", count(resumed.meditation_seq));
                put("resumed_turn_steps_kept", count(resumed.turn_steps_kept));
                put("resumed_steps_sha256", text(&resumed.steps_sha256));
            }
            put("turn", count(u64::from(*turn)));
            put("text", text(asked));
            if let Some(task) = task {
                put("task", text(task));
            }
            if let Some(scoping) = scoping {
                put("scoping", Value::Boolean(*scoping));
            }
            if let Some(files) = files {
                put("files", files_value(files));
            }
            Kind::Ask
        }
        Event::Settlement { from, to } => {
            put("from", text(from.tag()));
            put("to", text(to.tag()));
            Kind::Settlement
        }
        Event::Request {
            turn,
            lane,
            head_sha256,
            fork,
            max_tokens,
            beside,
            sized_tokens,
        } => {
            put("turn", count(u64::from(*turn)));
            if let Some(beside) = beside {
                put("beside", count(*beside));
            }
            if let Some(sized) = sized_tokens {
                put("sized_tokens", count(*sized));
            }
            put("lane", text(lane.tag()));
            if let Some(digest) = head_sha256 {
                put("head_sha256", text(digest));
            }
            if let Some(fork) = fork {
                put("fork", count(*fork));
            }
            if let Some(max_tokens) = max_tokens {
                put("max_tokens", count(*max_tokens));
            }
            Kind::Request
        }
        Event::Refused {
            command,
            because,
            during,
        } => {
            put("command", text(command.tag()));
            put("because", text(because.tag()));
            put("during", text(during.tag()));
            Kind::Refused
        }
        Event::Delta { request, piece } => {
            put("request", count(*request));
            match piece {
                Piece::Text(piece) => put("text", text(piece)),
                Piece::Reasoning(piece) => put("reasoning", text(piece)),
                Piece::ToolCall {
                    index,
                    id,
                    name,
                    arguments,
                } => {
                    let mut object = BTreeMap::from([
                        ("index".to_owned(), count(*index)),
                        ("arguments".to_owned(), text(arguments)),
                    ]);
                    for (key, value) in [("id", id), ("name", name)] {
                        if let Some(value) = value {
                            object.insert(key.to_owned(), text(value));
                        }
                    }
                    put("tool_call", Value::Object(object));
                }
            }
            Kind::Delta
        }
        Event::StopAsked { turn } => {
            put("turn", count(u64::from(*turn)));
            Kind::StopAsked
        }
        Event::Response {
            to_request,
            text: answer,
            finish_reason,
            reasoning,
            timings,
            usage,
            capped,
            reasoning_signature,
            redacted,
        } => {
            put("to_request", count(*to_request));
            put("text", text(answer));
            if let Some(reason) = finish_reason {
                put("finish_reason", text(reason));
            }
            if let Some(reasoning) = reasoning {
                put("reasoning", text(reasoning));
            }
            if let Some(timings) = timings {
                put("timings", timings_value(timings));
            }
            if let Some(usage) = usage {
                let object = [
                    ("prompt_tokens", Some(usage.prompt_tokens)),
                    ("completion_tokens", Some(usage.completion_tokens)),
                    ("cached_tokens", usage.cached_tokens),
                    ("cache_creation_tokens", usage.cache_creation_tokens),
                    ("cache_creation_5m_tokens", usage.cache_creation_5m_tokens),
                    ("cache_creation_1h_tokens", usage.cache_creation_1h_tokens),
                ]
                .into_iter()
                .filter_map(|(key, value)| value.map(|value| (key.to_owned(), count(value))))
                .collect();
                put("usage", Value::Object(object));
            }
            if let Some(capped) = capped {
                put("capped", Value::Boolean(*capped));
            }
            if let Some(signature) = reasoning_signature {
                put("reasoning_signature", text(signature));
            }
            if let Some(redacted) = redacted {
                put(
                    "redacted",
                    Value::Array(redacted.iter().map(|data| text(data)).collect()),
                );
            }
            Kind::Response
        }
        Event::Cancelled {
            request,
            partial,
            reasoning,
        } => {
            put("request", count(*request));
            put("partial", text(partial));
            if let Some(reasoning) = reasoning {
                put("reasoning", text(reasoning));
            }
            Kind::Cancelled
        }
        Event::RequestFailed {
            request,
            reason,
            message,
            status,
            partial,
            overflow,
        } => {
            put("request", count(*request));
            put("reason", text(reason.tag()));
            if let Some(overflow) = overflow {
                put("prompt_tokens", count(overflow.prompt_tokens));
                put("window", count(overflow.window));
                put("inferred", Value::Boolean(overflow.inferred));
            }
            put("message", text(message));
            if let Some(status) = status {
                put("status", count(u64::from(*status)));
            }
            if let Some(partial) = partial {
                put("partial", text(partial));
            }
            Kind::RequestFailed
        }
        Event::TurnSettled { turn, reason } => {
            put("turn", count(u64::from(*turn)));
            put("reason", text(reason.tag()));
            Kind::TurnSettled
        }
        Event::IdleGap {
            opened_by,
            notice,
            read,
            compose,
            away,
            blocked,
            ended_by,
        } => {
            put("opened_by", count(*opened_by));
            put("notice", count(*notice));
            put("read", count(*read));
            put("compose", count(*compose));
            put("away", count(*away));
            put("blocked", count(*blocked));
            put("ended_by", text(ended_by.tag()));
            Kind::IdleGap
        }
        Event::Progress {
            request,
            total,
            cache,
            processed,
            time_ms,
        } => {
            put("request", count(*request));
            put("total", count(*total));
            put("cache", count(*cache));
            put("processed", count(*processed));
            put("time_ms", count(*time_ms));
            Kind::Progress
        }
        Event::ToolCall {
            request,
            turn,
            id,
            name,
            arguments,
            outcome,
            argv,
            cwd,
            confined,
            isolation,
            network,
            exit,
            reason,
            policy,
            stdout,
            stderr,
            approval,
            files,
            shown,
            recovered_from,
            background,
            timeout_ms,
        } => {
            put("request", count(*request));
            put("turn", count(u64::from(*turn)));
            put("id", text(id));
            put("name", text(name));
            put("arguments", text(arguments));
            put("outcome", text(outcome.tag()));
            for (key, list) in [("argv", argv), ("confined", confined)] {
                if let Some(list) = list {
                    put(
                        key,
                        Value::Array(list.iter().map(|item| text(item)).collect()),
                    );
                }
            }
            if let Some(cwd) = cwd {
                put("cwd", text(cwd));
            }
            if let Some(isolation) = isolation {
                put("isolation", text(isolation.tag()));
            }
            if let Some(network) = network {
                put("network", text(network.tag()));
            }
            if let Some(exit) = exit {
                put("exit", count(*exit));
            }
            if let Some(reason) = reason {
                put("reason", text(reason.tag()));
            }
            if let Some(policy) = policy {
                put("policy", text(policy));
            }
            for ((text_key, bytes_key), output) in STREAMS.iter().zip([stdout, stderr]) {
                if let Some(output) = output {
                    put(text_key, text(&output.text));
                    put(bytes_key, count(output.bytes));
                }
            }
            if let Some(approval) = approval {
                let mut object = BTreeMap::from([("scope".to_owned(), text(approval.scope.tag()))]);
                if let Some(decided_at) = approval.decided_at {
                    object.insert("decided_at".to_owned(), count(decided_at));
                }
                if let Some(why) = &approval.why {
                    object.insert("why".to_owned(), text(why));
                }
                put("approval", Value::Object(object));
            }
            if let Some(files) = files {
                put("files", files_value(files));
            }
            if let Some(shown) = shown {
                put("shown", text(shown));
            }
            if let Some(source) = recovered_from {
                put("recovered_from", text(source));
            }
            if let Some(job) = background {
                put("background", text(job));
            }
            if let Some(ms) = timeout_ms {
                put("timeout_ms", count(*ms));
            }
            Kind::ToolCall
        }
        Event::Fork {
            lane,
            of_turn,
            at,
            why,
            question,
            view,
            trigger,
            ask,
            hazard,
            after_meditation,
            cut,
            timing,
            view_overridden,
            reserved,
            prefix_shared,
            chunk,
            offered,
            queued_at,
            imperative,
            model,
        } => {
            put("lane", text(lane.tag()));
            put("of_turn", count(u64::from(*of_turn)));
            put("at", count(*at));
            put("why", text(why.tag()));
            put("question", text(question));
            if let Some(view) = view {
                put("view", text(view));
            }
            if let Some(trigger) = trigger {
                put("trigger", text(trigger));
            }
            if let Some(ask) = ask {
                put("ask", text(ask));
            }
            if let Some(hazard) = hazard {
                put("hazard", text(hazard));
            }
            if let Some(meditation) = after_meditation {
                put("after_meditation", count(*meditation));
            }
            if let Some(cut) = cut {
                put("cut", count(*cut));
            }
            if let Some(timing) = timing {
                put("timing", text(timing));
            }
            if let Some(view) = view_overridden {
                put("view_overridden", text(view));
            }
            if let Some(reserved) = reserved {
                put("reserved", count(*reserved));
            }
            if let Some(shared) = prefix_shared {
                put("prefix_shared", Value::Boolean(*shared));
            }
            if let Some(chunk) = chunk {
                put("chunk", count(*chunk));
            }
            if let Some(offered) = offered {
                put(
                    "offered",
                    Value::Array(offered.iter().map(|id| text(id)).collect()),
                );
            }
            if let Some(line) = imperative {
                put("imperative", text(line));
            }
            if let Some(posted) = queued_at {
                put("queued_at", count(*posted));
            }
            if let Some(model) = model {
                put("model", text(model));
            }
            Kind::Fork
        }
        Event::ForkSettled {
            fork,
            outcome,
            refused,
            trailer,
            pool,
            not_run,
            not_run_tools,
            passed_over,
        } => {
            put("fork", count(*fork));
            if !passed_over.is_empty() {
                put(
                    "passed_over",
                    Value::Array(
                        passed_over
                            .iter()
                            .map(|region| {
                                let mut object = BTreeMap::from([
                                    ("why".to_owned(), text(&region.why)),
                                    ("text".to_owned(), text(&region.text)),
                                ]);
                                if let Some(tag) = &region.tag {
                                    object.insert("tag".to_owned(), text(tag));
                                }
                                Value::Object(object)
                            })
                            .collect(),
                    ),
                );
            }
            if let Some(calls) = not_run {
                put("not_run", count(*calls));
            }
            if let Some(tools) = not_run_tools {
                put(
                    "not_run_tools",
                    Value::Array(tools.iter().map(|tool| text(tool)).collect()),
                );
            }
            if let Some(room) = pool {
                put("window", count(room.window));
                put("trunk_tokens", count(room.trunk));
                put("beside_tokens", count(room.beside));
                put("fork_tokens", count(room.prompt));
            }
            put("outcome", text(outcome.tag()));
            if let Some(why) = refused {
                put("refused", text(why));
            }
            if let Some(trailer) = trailer {
                put("trailer", text(trailer));
            }
            Kind::ForkSettled
        }
        Event::Patch {
            fork,
            lane,
            op,
            entry,
            supersedes,
            tangent,
            reason,
            refuted,
            carried,
        } => {
            if let Some(carried) = carried {
                put("carried", Value::Boolean(*carried));
            }
            if let Some(reason) = reason {
                put("reason", text(reason));
            }
            if let Some(Refuted {
                confidence,
                because,
                pointer,
            }) = refuted
            {
                put(
                    "refuted",
                    Value::Object(BTreeMap::from([
                        ("confidence".to_owned(), count(*confidence)),
                        ("because".to_owned(), text(because)),
                        ("pointer".to_owned(), text(pointer)),
                    ])),
                );
            }
            if let Some(fork) = fork {
                put("fork", count(*fork));
            }
            if let Some(lane) = lane {
                put("lane", text(lane));
            }
            put("op", text(op.tag()));
            let mut object = BTreeMap::from([
                ("id".to_owned(), text(&entry.id)),
                ("text".to_owned(), text(&entry.text)),
            ]);
            if let Some(category) = &entry.category {
                object.insert("category".to_owned(), text(category));
            }
            if let Some(authority) = &entry.authority {
                object.insert("authority".to_owned(), text(authority));
            }
            if let Some(kept_from) = &entry.kept_from {
                object.insert("kept_from".to_owned(), text(kept_from));
            }
            if let Some(confirms) = &entry.confirms {
                object.insert("confirms".to_owned(), text(confirms));
            }
            if let Some(pinned) = entry.pinned {
                object.insert("pinned".to_owned(), Value::Boolean(pinned));
            }
            put("entry", Value::Object(object));
            if let Some(replaced) = supersedes {
                put("supersedes", text(replaced));
            }
            if let Some(tangent) = tangent {
                put("tangent", text(tangent));
            }
            Kind::Patch
        }
        Event::Capture {
            request,
            call,
            tool,
            outcome,
            entries,
            why,
            fork,
            from,
            to,
        } => {
            put("request", count(*request));
            put("call", text(call));
            put("tool", text(tool));
            put("outcome", text(outcome));
            put(
                "entries",
                Value::Array(entries.iter().map(|id| text(id)).collect()),
            );
            if let Some(why) = why {
                put("why", text(why));
            }
            if let Some(fork) = fork {
                put("fork", count(*fork));
            }
            if let Some(from) = from {
                put("from", text(from));
            }
            if let Some(to) = to {
                put("to", text(to));
            }
            Kind::Capture
        }
        Event::ForkSkipped {
            of_turn,
            trigger,
            ask,
            call,
            field,
            reason,
            cut,
        } => {
            put("of_turn", count(u64::from(*of_turn)));
            put("trigger", text(trigger));
            put("ask", text(ask));
            if let Some(call) = call {
                put("call", text(call));
            }
            if let Some(field) = field {
                put("field", text(field));
            }
            if let Some(reason) = reason {
                put("reason", text(reason));
            }
            if let Some(cut) = cut {
                put("cut", count(*cut));
            }
            Kind::ForkSkipped
        }
        Event::ForkShadowed {
            of_turn,
            at,
            why,
            trigger,
            ask,
            question,
        } => {
            put("of_turn", count(u64::from(*of_turn)));
            put("at", count(*at));
            put("why", text(why.tag()));
            put("trigger", text(trigger));
            put("ask", text(ask));
            if let Some(question) = question {
                put("question", text(question));
            }
            Kind::ForkShadowed
        }
        Event::OperatorNote { command, note } => {
            put("command", text(command.tag()));
            put("note", text(note));
            Kind::OperatorNote
        }
        Event::ForkQueued { question } => {
            put("question", text(question));
            Kind::ForkQueued
        }
        Event::Steer {
            turn,
            text: said,
            files,
        } => {
            put("turn", count(u64::from(*turn)));
            put("text", text(said));
            if let Some(files) = files {
                put("files", files_value(files));
            }
            Kind::Steer
        }
        Event::Steered { turn, steer } => {
            put("turn", count(u64::from(*turn)));
            put("steer", count(*steer));
            Kind::Steered
        }
        Event::SteerReturned { steer } => {
            put("steer", count(*steer));
            Kind::SteerReturned
        }
        Event::ModelChanged {
            from,
            to,
            window,
            window_by,
        } => {
            put("from", text(from));
            put("to", text(to));
            put("window", count(*window));
            put("window_by", text(window_by));
            Kind::ModelChanged
        }
        Event::EffortChanged {
            from,
            to,
            request,
            said,
        } => {
            for (key, level) in [("from", from), ("to", to), ("said", said)] {
                if let Some(level) = level {
                    put(key, text(level));
                }
            }
            if let Some(request) = request {
                put("request", count(*request));
            }
            Kind::EffortChanged
        }
        Event::AskReturned { text: said, files } => {
            put("text", text(said));
            if let Some(files) = files {
                put("files", files_value(files));
            }
            Kind::AskReturned
        }
        Event::EarlierLeftOut {
            turn,
            outputs,
            said,
            files,
        } => {
            put("turn", count(u64::from(*turn)));
            put("outputs", count(*outputs));
            if let Some(said) = said {
                put(
                    "said",
                    Value::Array(said.iter().map(|one| text(one)).collect()),
                );
            }
            if let Some(files) = files {
                put("files", files_value(files));
            }
            Kind::EarlierLeftOut
        }
        Event::FilesAwaited {
            request,
            call,
            wait_ms,
        } => {
            put("request", count(*request));
            put("call", text(call));
            if let Some(ms) = wait_ms {
                put("wait_ms", count(*ms));
            }
            Kind::FilesAwaited
        }
        Event::FilesChanged {
            turn,
            changes,
            more,
            lines_sha256,
        } => {
            put("turn", count(u64::from(*turn)));
            put("changes", changed_files_value(changes));
            if let Some(more) = more {
                put("more", count(*more));
            }
            if let Some(sha256) = lines_sha256 {
                put("lines_sha256", text(sha256));
            }
            Kind::FilesChanged
        }
        Event::TurnUndone {
            turn,
            from,
            stays,
            stopped,
            files,
        } => {
            put("turn", count(u64::from(*turn)));
            put("from", count(*from));
            if !stays.is_empty() {
                let stays = stays.iter().map(|seq| count(*seq));
                put("stays", Value::Array(stays.collect()));
            }
            if !stopped.is_empty() {
                let stopped = stopped.iter().map(|command| text(command));
                put("stopped", Value::Array(stopped.collect()));
            }
            for (key, value) in undone_files_value(files) {
                put(key, value);
            }
            Kind::TurnUndone
        }
        Event::Shell {
            command,
            cwd,
            isolation,
            network,
        } => {
            put("command", text(command));
            put("cwd", text(cwd));
            put("isolation", text(isolation.tag()));
            put("network", text(network.tag()));
            Kind::Shell
        }
        Event::ShellEnded {
            shell,
            outcome,
            exit,
            timeout_ms,
            shown,
            files,
        } => {
            put("shell", count(*shell));
            put("outcome", text(outcome.tag()));
            if let Some(exit) = exit {
                put("exit", count(*exit));
            }
            if let Some(ms) = timeout_ms {
                put("timeout_ms", count(*ms));
            }
            put("shown", text(shown));
            if let Some(files) = files {
                put("files", files_value(files));
            }
            Kind::ShellEnded
        }
        Event::McpEnded { server, exit, said } => {
            put("server", text(server));
            if let Some(exit) = exit {
                put("exit", count(*exit));
            }
            if let Some(said) = said {
                put("said", text(said));
            }
            Kind::McpEnded
        }
        Event::WrapAccepted { call, from, entry } => {
            put("call", count(*call));
            put("from", count(*from));
            if let Some(entry) = entry {
                put("entry", text(entry));
            }
            Kind::WrapAccepted
        }
        Event::Wrapped {
            turn,
            call,
            from,
            entry,
            text: carried,
            bytes_before,
            bytes_after,
            prefix_before,
            prefix_after,
            tail_tokens,
        } => {
            put("turn", count(u64::from(*turn)));
            put("call", count(*call));
            put("from", count(*from));
            if let Some(entry) = entry {
                put("entry", text(entry));
            }
            put("text", text(carried));
            put("bytes_before", count(*bytes_before));
            put("bytes_after", count(*bytes_after));
            put("prefix_before", text(prefix_before));
            put("prefix_after", text(prefix_after));
            put("tail_tokens", count(*tail_tokens));
            Kind::Wrapped
        }
        Event::Suggestion {
            shadow,
            outcome,
            fork,
        } => {
            put("shadow", count(*shadow));
            put("outcome", text(outcome.tag()));
            if let Some(fork) = fork {
                put("fork", count(*fork));
            }
            Kind::Suggestion
        }
        Event::Reminded { turn, text: note } => {
            put("turn", count(u64::from(*turn)));
            put("text", text(note));
            Kind::Reminded
        }
        Event::PhaseNoted { turn, text: note } => {
            put("turn", count(u64::from(*turn)));
            put("text", text(note));
            Kind::PhaseNoted
        }
        Event::TangentOpen {
            id,
            at_turn,
            trunk_messages,
        } => {
            put("id", text(id));
            put("at_turn", count(u64::from(*at_turn)));
            put("trunk_messages", count(*trunk_messages));
            Kind::TangentOpen
        }
        Event::TangentClose {
            id,
            at_turn,
            kept,
            dropped,
            parked,
            prefix_intact,
            rolled_back,
        } => {
            let list = |ids: &[String]| Value::Array(ids.iter().map(|id| text(id)).collect());
            put("id", text(id));
            put("at_turn", count(u64::from(*at_turn)));
            put("kept", list(kept));
            put("dropped", list(dropped));
            put("parked", list(parked));
            put("prefix_intact", Value::Boolean(*prefix_intact));
            put("rolled_back", count(*rolled_back));
            Kind::TangentClose
        }
        Event::Meditation {
            at_turn,
            reason,
            prefix_hash_before,
            prefix_hash_after,
            frame,
            render,
            carried_entries,
            carried_turns,
            tail_tokens,
            carried_tokens,
            phase,
            phase_document,
            tool_outputs,
            outputs,
            asks,
            carried_outputs,
            carried_output_bytes,
            background,
            placement,
            render_budget,
            fired,
            operator_changes,
            unaddressed,
            newest_turn_tokens,
            refilled_anyway,
            empty,
            earlier_left_out,
            trunk_sha256,
            object_sha256,
            restored_files,
            worktree_sha256,
            carry,
            summary_tokens,
            warm,
            turn_steps,
            audit_notes,
            audit_notes_unreached,
        } => {
            put("at_turn", count(u64::from(*at_turn)));
            if let Some(unreached) = audit_notes_unreached {
                put("audit_notes_unreached", count(*unreached));
            }
            if let Some(steps) = turn_steps {
                put("turn_steps_kept", count(steps.kept));
                put("turn_steps_compacted", count(steps.compacted));
                if steps.collapsed > 0 {
                    put("turn_steps_collapsed", count(steps.collapsed));
                }
            }
            if let Some(notes) = audit_notes {
                put("audit_notes", count(notes.audited));
                put("audit_notes_left", count(notes.left));
                put("audit_window_line", count(notes.line));
            }
            if let Some(warm) = warm {
                put("warm", timings_value(warm));
            }
            if let Some(fired) = fired {
                put("prompt_tokens", count(fired.prompt_tokens));
                put("window", count(fired.window));
                if let Some(native) = fired.native_reserve {
                    put("native_reserve", count(native));
                }
                if let Some(room) = fired.fork_room {
                    put("fork_room", count(room));
                }
            }
            if let Some(moved) = phase {
                put("phase", phase_move_value(moved));
            }
            if let Some(document) = phase_document {
                put("phase_document", phase_document_value(document));
            }
            put("reason", text(reason.tag()));
            put("prefix_hash_before", text(prefix_hash_before));
            put("prefix_hash_after", text(prefix_hash_after));
            put("frame", text(frame));
            put("render", text(render));
            put("carried_entries", count(*carried_entries));
            put("carried_turns", count(*carried_turns));
            if let Some(tokens) = tail_tokens {
                put("tail_tokens", count(*tokens));
            }
            if let Some(tokens) = carried_tokens {
                put("carried_tokens", count(*tokens));
            }
            if let Some(state) = tool_outputs {
                put("tool_outputs", text(state.tag()));
            }
            if let Some(section) = outputs {
                put("outputs", text(section));
            }
            if let Some(section) = asks {
                put("asks", text(section));
            }
            if let Some(n) = carried_outputs {
                put("carried_outputs", count(*n));
            }
            if let Some(n) = carried_output_bytes {
                put("carried_output_bytes", count(*n));
            }
            if let Some(section) = background {
                put("background", text(section));
            }
            if let Some(placement) = placement {
                put("placement", text(placement.tag()));
            }
            if let Some(budget) = render_budget {
                put("render_budget_tokens", count(budget.tokens));
                put("render_over_budget", text(&budget.over));
                put("render_tokens", count(budget.rendered));
                put("render_reduced", count(budget.reduced));
                if let Some(fits) = budget.fits {
                    put("render_fits", Value::Boolean(fits));
                }
                if let Some(line) = budget.window_line {
                    put("render_window_line", count(line));
                }
            }
            if let Some(changes) = operator_changes {
                put(
                    "operator_changes",
                    Value::Array(
                        changes
                            .iter()
                            .map(|change| {
                                Value::Object(BTreeMap::from([
                                    ("entry".to_owned(), text(&change.entry)),
                                    ("kind".to_owned(), text(&change.kind)),
                                ]))
                            })
                            .collect(),
                    ),
                );
            }
            if let Some(entries) = unaddressed {
                put(
                    "unaddressed",
                    Value::Array(entries.iter().map(|entry| text(entry)).collect()),
                );
            }
            if let Some(tokens) = newest_turn_tokens {
                put("newest_turn_tokens", count(*tokens));
            }
            if let Some(empty) = empty {
                put("empty", Value::Boolean(*empty));
            }
            if let Some(trunk) = trunk_sha256 {
                put("trunk_sha256", text(trunk));
            }
            if let Some(object) = object_sha256 {
                put("object_sha256", text(object));
            }
            if let Some(files) = restored_files {
                put(
                    "restored_files",
                    Value::Array(files.iter().map(|file| text(file)).collect()),
                );
            }
            if let Some(worktree) = worktree_sha256 {
                put("worktree_sha256", text(worktree));
            }
            if let Some(anyway) = refilled_anyway {
                put("refilled_anyway", Value::Boolean(*anyway));
            }
            if let Some(left_out) = earlier_left_out {
                put("earlier_left_out", Value::Boolean(*left_out));
            }
            if let Some(carry) = carry {
                put("carry", text(carry.tag()));
            }
            if let Some(tokens) = summary_tokens {
                put("summary_tokens", count(*tokens));
            }
            Kind::Meditation
        }
        Event::Delivered {
            turn,
            framing,
            text: note,
            lines,
        } => {
            put("turn", count(u64::from(*turn)));
            put("framing", text(framing.tag()));
            put("text", text(note));
            put(
                "lines",
                Value::Array(
                    lines
                        .iter()
                        .map(|line| {
                            Value::Object(BTreeMap::from([
                                ("entry".to_owned(), text(&line.entry)),
                                ("op".to_owned(), text(line.op.tag())),
                                ("template".to_owned(), text(&line.template)),
                            ]))
                        })
                        .collect(),
                ),
            );
            Kind::Delivered
        }
        Event::BackgroundEnded {
            job,
            status,
            exit,
            files,
        } => {
            put("job", text(job));
            put("status", text(status.tag()));
            if let Some(exit) = exit {
                put("exit", count(*exit));
            }
            if let Some(files) = files {
                put("files", files_value(files));
            }
            Kind::BackgroundEnded
        }
        Event::TimeoutNear {
            request,
            call,
            timeout_ms,
        } => {
            put("request", count(*request));
            put("call", text(call));
            put("timeout_ms", count(*timeout_ms));
            Kind::TimeoutNear
        }
        Event::Notice {
            turn,
            text: note,
            shell,
        } => {
            put("turn", count(u64::from(*turn)));
            put("text", text(note));
            if let Some(shell) = shell {
                put("shell", count(*shell));
            }
            Kind::Notice
        }
        Event::Recalled {
            turn,
            recall,
            text: note,
            items,
        } => {
            put("turn", count(u64::from(*turn)));
            put("recall", text(recall.tag()));
            put("text", text(note));
            put(
                "items",
                Value::Array(
                    items
                        .iter()
                        .map(|item| {
                            Value::Object(BTreeMap::from([
                                ("key".to_owned(), text(&item.key)),
                                ("sha256".to_owned(), text(&item.sha256)),
                                ("score".to_owned(), count(item.score)),
                            ]))
                        })
                        .collect(),
                ),
            );
            Kind::Recalled
        }
        Event::Flag { turn, entry, note } => {
            put("turn", count(u64::from(*turn)));
            put("entry", text(entry));
            put("note", text(note));
            Kind::Flag
        }
        Event::MeditationSkipped {
            at_turn,
            reason,
            to,
        } => {
            put("at_turn", count(u64::from(*at_turn)));
            put("reason", text(reason.tag()));
            if let Some(to) = to {
                put("to", text(to));
            }
            Kind::MeditationSkipped
        }
        Event::Grade {
            turn,
            task,
            attempt,
            attempts,
            right,
            timed_out,
            check_sha256,
        } => {
            put("turn", count(u64::from(*turn)));
            put("task", text(task));
            put("attempt", count(*attempt));
            put("attempts", count(*attempts));
            put("right", Value::Boolean(*right));
            if let Some(timed_out) = timed_out {
                put("timed_out", Value::Boolean(*timed_out));
            }
            put("check_sha256", text(check_sha256));
            Kind::Grade
        }
        Event::MeditationHeld {
            at_turn,
            reason,
            unaddressed,
        } => {
            put("at_turn", count(u64::from(*at_turn)));
            put("reason", text(reason.tag()));
            put(
                "unaddressed",
                Value::Array(unaddressed.iter().map(|entry| text(entry)).collect()),
            );
            Kind::MeditationHeld
        }
        Event::PatchRefused {
            fork,
            lane,
            op,
            entry,
            reason,
            text: changed,
            why,
        } => {
            if let Some(fork) = fork {
                put("fork", count(*fork));
            }
            if let Some(lane) = lane {
                put("lane", text(lane));
            }
            put("op", text(op.tag()));
            put("entry", text(entry));
            put("reason", text(reason));
            if let Some(changed) = changed {
                put("text", text(changed));
            }
            if let Some(why) = why {
                put("why", text(why));
            }
            Kind::PatchRefused
        }
        Event::Correction {
            refused,
            outcome,
            entry,
        } => {
            put("refused", count(*refused));
            put("outcome", text(outcome.tag()));
            if let Some(entry) = entry {
                put("entry", text(entry));
            }
            Kind::Correction
        }
        Event::PhaseProposed {
            by,
            call,
            from,
            to,
            reason,
            meditate,
            evidence,
        } => {
            put("by", text(by));
            if let Some(call) = call {
                put("call", text(call));
            }
            if let Some(from) = from {
                put("from", text(from));
            }
            put("to", text(to));
            if let Some(reason) = reason {
                put("reason", text(reason));
            }
            if let Some(meditate) = meditate {
                put("meditate", Value::Boolean(*meditate));
            }
            put("phase_steps", count(evidence.phase_steps));
            put("phase_tokens", count(evidence.phase_tokens));
            put(
                "tokens_since_meditation",
                count(evidence.tokens_since_meditation),
            );
            put(
                "meditated_by_hand",
                Value::Boolean(evidence.meditated_by_hand),
            );
            Kind::PhaseProposed
        }
        Event::PhaseAnswered {
            call,
            accepted,
            reason,
        } => {
            put("call", text(call));
            put("accepted", Value::Boolean(*accepted));
            if let Some(reason) = reason {
                put("reason", text(reason));
            }
            Kind::PhaseAnswered
        }
        Event::PhaseStarted {
            phase,
            phase_document,
        } => {
            put("phase", text(phase));
            if let Some(document) = phase_document {
                put("phase_document", phase_document_value(document));
            }
            Kind::PhaseStarted
        }
        Event::TrunkClamped {
            turn,
            window_cap,
            cap,
            forks,
        } => {
            put("turn", count(u64::from(*turn)));
            put("window_cap", count(*window_cap));
            put("cap", count(*cap));
            put(
                "forks",
                Value::Array(forks.iter().map(|fork| text(fork)).collect()),
            );
            Kind::TrunkClamped
        }
        Event::RequestRetried {
            request,
            status,
            retry_after,
            attempt,
            wait_ms,
            image_refused,
        } => {
            put("request", count(*request));
            put("status", count(u64::from(*status)));
            if let Some(seconds) = retry_after {
                put("retry_after", count(*seconds));
            }
            put("attempt", count(*attempt));
            put("wait_ms", count(*wait_ms));
            if let Some(said) = image_refused {
                put("image_refused", text(said));
            }
            Kind::RequestRetried
        }
        Event::TrunkWaited {
            turn,
            forks,
            wait_ms,
            window_cap,
            cap,
        } => {
            put("turn", count(u64::from(*turn)));
            put(
                "forks",
                Value::Array(forks.iter().map(|fork| text(fork)).collect()),
            );
            put("wait_ms", count(*wait_ms));
            put("window_cap", count(*window_cap));
            put("cap", count(*cap));
            Kind::TrunkWaited
        }
        Event::PhaseRuled {
            call,
            by,
            choice,
            from,
            to,
            phase_document,
        } => {
            if let Some(document) = phase_document {
                put("phase_document", phase_document_value(document));
            }
            if let Some(call) = call {
                put("call", text(call));
            }
            if let Some(by) = by {
                put("by", text(by));
            }
            put("choice", text(choice));
            if let Some(from) = from {
                put("from", text(from));
            }
            put("to", text(to));
            Kind::PhaseRuled
        }
    };
    put("kind", text(kind.tag()));
    Value::Object(object)
}

/// A phase document as the log writes it (v8, #787).
fn phase_document_value(document: &PhaseDocument) -> Value {
    let text = |text: &str| Value::String(text.to_owned());
    Value::Object(BTreeMap::from([
        ("name".to_owned(), text(&document.name)),
        ("digest".to_owned(), text(&document.digest)),
        (
            "transitions".to_owned(),
            Value::Array(
                document
                    .transitions
                    .iter()
                    .map(|option| {
                        Value::Object(BTreeMap::from([
                            ("to".to_owned(), text(&option.to)),
                            ("kind".to_owned(), text(&option.kind)),
                        ]))
                    })
                    .collect(),
            ),
        ),
        ("ground_rules".to_owned(), text(&document.ground_rules)),
    ]))
}

/// A phase move as the log writes it.
fn phase_move_value(moved: &PhaseMove) -> Value {
    Value::Object(BTreeMap::from([
        ("from".to_owned(), Value::String(moved.from.clone())),
        ("to".to_owned(), Value::String(moved.to.clone())),
    ]))
}

/// An MCP server as the start's `mcp_servers` writes it.
#[must_use]
pub fn mcp_server_value(server: &McpServer) -> Value {
    let text = |value: &str| Value::String(value.to_owned());
    let mut entry = BTreeMap::from([("name".to_owned(), text(&server.name))]);
    let said = [
        ("program", server.program.as_ref()),
        ("program_version", server.program_version.as_ref()),
        ("failed", server.offers.as_ref().err()),
        ("said", server.said.as_ref()),
    ];
    for (key, value) in said {
        if let Some(value) = value {
            entry.insert(key.to_owned(), text(value));
        }
    }
    if let Ok(tools) = &server.offers {
        let list = |texts: &[String]| Value::Array(texts.iter().map(|it| text(it)).collect());
        entry.insert("tools".to_owned(), list(&tools.names));
        entry.insert("titles".to_owned(), list(&tools.titles));
        entry.insert("tools_sha256".to_owned(), text(&tools.sha256));
        entry.insert(
            "tools_tokens".to_owned(),
            Value::Integer(i64::try_from(tools.tokens).unwrap_or(i64::MAX)),
        );
    }
    Value::Object(entry)
}

/// A claim's `served` as the log writes it: each [`SERVED_FIELD`] key, and
/// `reported` only where the engine reported.
fn served_value(served: &[ServedField]) -> Value {
    Value::Array(
        served
            .iter()
            .map(|field| {
                let mut entry = BTreeMap::from([
                    ("field".to_owned(), Value::String(field.field.clone())),
                    ("value".to_owned(), Value::String(field.value.clone())),
                    (
                        "provenance".to_owned(),
                        Value::String(field.provenance.tag().to_owned()),
                    ),
                ]);
                if let Some(reported) = &field.reported {
                    entry.insert("reported".to_owned(), Value::String(reported.clone()));
                }
                Value::Object(entry)
            })
            .collect(),
    )
}

/// A line's `files` as the log writes them: each [`RECORDED_FILE`] key, and
/// nothing inlined.
fn changed_files_value(changes: &[ChangedFile]) -> Value {
    let changes = changes.iter().map(|file| {
        let mut entry = BTreeMap::from([("path".to_owned(), text(&file.path))]);
        if let Some(change) = file.change {
            entry.insert("change".to_owned(), text(change.tag()));
        }
        for (key, lines) in [("added", file.added), ("removed", file.removed)] {
            if let Some(lines) = lines {
                entry.insert(key.to_owned(), count(lines));
            }
        }
        if let Some(by_command) = file.by_command {
            entry.insert("by_command".to_owned(), Value::Boolean(by_command));
        }
        Value::Object(entry)
    });
    Value::Array(changes.collect())
}

/// The keys of a `turn.undone` line that say what became of the files.
fn undone_files_value(files: &UndoneFiles) -> Vec<(&'static str, Value)> {
    let mut out = Vec::new();
    if !files.back.is_empty() {
        let back = files.back.iter().map(|path| text(path));
        out.push(("back", Value::Array(back.collect())));
    }
    if !files.left.is_empty() {
        let left = files.left.iter().map(|file| {
            let why = file.why.map(|why| ("why".to_owned(), text(why.tag())));
            let path = ("path".to_owned(), text(&file.path));
            Value::Object([path].into_iter().chain(why).collect())
        });
        out.push(("left", Value::Array(left.collect())));
    }
    for (key, more) in [
        ("back_more", files.back_more),
        ("left_more", files.left_more),
    ] {
        out.extend(more.map(|more| (key, count(more))));
    }
    for (key, said) in [
        ("commit", &files.commit),
        ("kept_in", &files.kept_in),
        ("all_stay", &files.all_stay),
    ] {
        out.extend(said.as_deref().map(|said| (key, text(said))));
    }
    out
}

fn files_value(files: &[RecordedFile]) -> Value {
    Value::Array(
        files
            .iter()
            .map(|file| {
                Value::Object(BTreeMap::from([
                    ("path".to_owned(), Value::String(file.path.clone())),
                    ("sha256".to_owned(), Value::String(file.sha256.clone())),
                    (
                        "media_type".to_owned(),
                        Value::String(file.media_type.clone()),
                    ),
                    ("bytes".to_owned(), count(file.bytes)),
                ]))
            })
            .collect(),
    )
}

/// A [`Timings`] as the record's value space holds it: only the keys the
/// server sent.
fn timings_value(timings: &Timings) -> Value {
    let mut object = BTreeMap::new();
    let counts = [
        ("prompt_n", timings.prompt_n),
        ("cache_n", timings.cache_n),
        ("predicted_n", timings.predicted_n),
        ("draft_n", timings.draft_n),
        ("draft_n_accepted", timings.draft_n_accepted),
    ];
    for (key, value) in counts {
        if let Some(value) = value {
            object.insert(key.to_owned(), count(value));
        }
    }
    for (key, value) in [
        ("prompt_ms", &timings.prompt_ms),
        ("predicted_ms", &timings.predicted_ms),
    ] {
        if let Some(value) = value {
            object.insert(key.to_owned(), value.to_value());
        }
    }
    Value::Object(object)
}

fn count(number: u64) -> Value {
    Value::Integer(i64::try_from(number).unwrap_or(i64::MAX))
}

fn text(value: &str) -> Value {
    Value::String(value.to_owned())
}

/// A line's object, read field by field with the field's name in every
/// error.
struct Fields<'a>(&'a BTreeMap<String, Value>);

impl Fields<'_> {
    fn get(&self, key: &str) -> Result<&Value, String> {
        self.0.get(key).ok_or_else(|| format!("no `{key}`"))
    }

    fn string(&self, key: &str) -> Result<String, String> {
        match self.get(key)? {
            Value::String(text) => Ok(text.clone()),
            _ => Err(format!("`{key}` is not a string")),
        }
    }

    fn optional_string(&self, key: &str) -> Result<Option<String>, String> {
        match self.0.get(key) {
            None => Ok(None),
            Some(_) => self.string(key).map(Some),
        }
    }

    fn integer(&self, key: &str) -> Result<i64, String> {
        match self.get(key)? {
            Value::Integer(number) => Ok(*number),
            _ => Err(format!("`{key}` is not an integer")),
        }
    }

    fn count(&self, key: &str) -> Result<u64, String> {
        u64::try_from(self.integer(key)?).map_err(|_| format!("`{key}` is negative"))
    }

    fn turn(&self, key: &str) -> Result<u32, String> {
        u32::try_from(self.count(key)?)
            .ok()
            .filter(|turn| *turn > 0)
            .ok_or_else(|| format!("`{key}` is not a turn (1 or more)"))
    }

    /// How many turns there had been: 0 before the first message.
    fn turns(&self, key: &str) -> Result<u32, String> {
        u32::try_from(self.count(key)?).map_err(|_| format!("`{key}` is past the last turn"))
    }

    fn tag<T>(&self, key: &str, from_tag: fn(&str) -> Option<T>) -> Result<T, String> {
        let tag = self.string(key)?;
        from_tag(&tag).ok_or_else(|| format!("`{key}` is `{tag}`, which no version names"))
    }

    /// A `response`'s `timings`: an object of [`TIMINGS`]' keys, each a
    /// count or a non-negative number of milliseconds.
    fn timings(&self, key: &str) -> Result<Timings, String> {
        let Value::Object(object) = self.get(key)? else {
            return Err(format!("`{key}` is not an object"));
        };
        if let Some(unknown) = object
            .keys()
            .find(|field| !TIMINGS.iter().any(|f| f.key == field.as_str()))
        {
            return Err(format!("`{key}` carries no `{unknown}`"));
        }
        let count = |field: &str| match object.get(field) {
            None => Ok(None),
            Some(Value::Integer(n)) => u64::try_from(*n)
                .map(Some)
                .map_err(|_| format!("`{key}.{field}` is negative")),
            Some(_) => Err(format!("`{key}.{field}` is not a count")),
        };
        let millis = |field: &str| match object.get(field) {
            None => Ok(None),
            Some(Value::Integer(n)) if *n < 0 => {
                Err(format!("`{key}.{field}` is a negative whole number"))
            }
            Some(Value::Decimal(d)) if d.as_str().starts_with('-') => {
                Err(format!("`{key}.{field}` is negative"))
            }
            Some(Value::Integer(n)) => Ok(Millis::new(&n.to_string())),
            Some(Value::Decimal(d)) => Ok(Millis::new(d.as_str())),
            Some(_) => Err(format!("`{key}.{field}` is not a number")),
        };
        Ok(Timings {
            prompt_n: count("prompt_n")?,
            cache_n: count("cache_n")?,
            prompt_ms: millis("prompt_ms")?,
            predicted_n: count("predicted_n")?,
            predicted_ms: millis("predicted_ms")?,
            draft_n: count("draft_n")?,
            draft_n_accepted: count("draft_n_accepted")?,
        })
    }

    fn optional_digest(&self, key: &str) -> Result<Option<String>, String> {
        match self.0.get(key) {
            None => Ok(None),
            Some(Value::String(digest)) if is_a_digest(digest) => Ok(Some(digest.clone())),
            Some(_) => Err(format!(
                "`{key}` is not a sha256 of 64 lowercase hex digits"
            )),
        }
    }

    fn digest(&self, key: &str) -> Result<String, String> {
        self.optional_digest(key)?
            .ok_or_else(|| format!("no `{key}`"))
    }

    fn optional_count(&self, key: &str) -> Result<Option<u64>, String> {
        match self.0.get(key) {
            None => Ok(None),
            Some(_) => self.count(key).map(Some),
        }
    }

    fn optional_tag<T>(
        &self,
        key: &str,
        from_tag: fn(&str) -> Option<T>,
    ) -> Result<Option<T>, String> {
        match self.0.get(key) {
            None => Ok(None),
            Some(_) => self.tag(key, from_tag).map(Some),
        }
    }

    /// A list of text, when carried (v3).
    /// An object of names to words, when carried (v7, #573).
    fn optional_words(&self, key: &str) -> Result<Option<BTreeMap<String, String>>, String> {
        match self.0.get(key) {
            None => Ok(None),
            Some(Value::Object(words)) => words
                .iter()
                .map(|(name, word)| match word {
                    Value::String(word) => Ok((name.clone(), word.clone())),
                    _ => Err(format!("`{key}`'s `{name}` is not a word")),
                })
                .collect::<Result<BTreeMap<_, _>, _>>()
                .map(Some),
            Some(_) => Err(format!("`{key}` is not an object")),
        }
    }

    fn optional_strings(&self, key: &str) -> Result<Option<Vec<String>>, String> {
        match self.0.get(key) {
            None => Ok(None),
            Some(Value::Array(items)) => items
                .iter()
                .map(|item| match item {
                    Value::String(text) => Ok(text.clone()),
                    _ => Err(format!("`{key}` holds an item that is not a string")),
                })
                .collect::<Result<Vec<_>, _>>()
                .map(Some),
            Some(_) => Err(format!("`{key}` is not a list")),
        }
    }

    /// A list of counts, when carried (v59): none is left out.
    fn optional_counts(&self, key: &str) -> Result<Option<Vec<u64>>, String> {
        let Some(value) = self.0.get(key) else {
            return Ok(None);
        };
        let not = || format!("`{key}` is not a list of counts, one or more");
        let Value::Array(items) = value else {
            return Err(not());
        };
        let counts = items.iter().map(|item| match item {
            Value::Integer(n) => u64::try_from(*n).ok(),
            _ => None,
        });
        let counts: Option<Vec<u64>> = counts.collect();
        let counts = counts.filter(|counts| !counts.is_empty());
        counts.map(Some).ok_or_else(not)
    }

    /// Each object of the list at `key`, its keys all `declared`.
    fn objects(&self, key: &str, declared: &[Field]) -> Result<Vec<Fields<'_>>, String> {
        let Value::Array(entries) = self.get(key)? else {
            return Err(format!("`{key}` is not a list"));
        };
        let mut objects = Vec::with_capacity(entries.len());
        for (index, entry) in entries.iter().enumerate() {
            let Value::Object(entry) = entry else {
                return Err(format!("`{key}[{index}]` is not an object"));
            };
            if let Some(extra) = entry
                .keys()
                .find(|field| !declared.iter().any(|f| f.key == field.as_str()))
            {
                return Err(format!("`{key}[{index}]` carries `{extra}`"));
            }
            objects.push(Fields(entry));
        }
        Ok(objects)
    }

    /// A `files.changed` line's files (v59, #1180).
    fn changed_files(&self, key: &str) -> Result<Vec<ChangedFile>, String> {
        let files = self.objects(key, CHANGED_FILE)?.into_iter();
        files
            .map(|file| {
                Ok(ChangedFile {
                    path: file.string("path")?,
                    change: file.optional_tag("change", FileChange::from_tag)?,
                    added: file.optional_count("added")?,
                    removed: file.optional_count("removed")?,
                    by_command: file.optional_flag("by_command")?,
                })
            })
            .collect()
    }

    /// What a `turn.undone` line says became of the files (v59, #1180).
    fn undone_files(&self) -> Result<UndoneFiles, String> {
        let left = if self.0.contains_key("left") {
            let files = self.objects("left", LEFT_FILE)?.into_iter();
            files
                .map(|file| {
                    Ok(LeftFile {
                        path: file.string("path")?,
                        why: file.optional_tag("why", FileStays::from_tag)?,
                    })
                })
                .collect::<Result<_, String>>()?
        } else {
            Vec::new()
        };
        let files = UndoneFiles {
            back: self.optional_strings("back")?.unwrap_or_default(),
            back_more: self.optional_count("back_more")?,
            left,
            left_more: self.optional_count("left_more")?,
            commit: self.optional_string("commit")?,
            kept_in: self.optional_string("kept_in")?,
            all_stay: self.optional_string("all_stay")?,
        };
        for (key, empty) in [
            ("back", files.back.is_empty()),
            ("left", files.left.is_empty()),
        ] {
            if empty && self.0.contains_key(key) {
                return Err(format!(
                    "`{key}` is empty: it is absent when there are none"
                ));
            }
        }
        Ok(files)
    }

    /// An output stream: its text and its byte count, when both are carried.
    /// That they come together is [`fits_its_outcome`]'s rule, not this
    /// reader's. The count is `0` exactly when the text is empty, in both
    /// directions, and is not compared with the text's length otherwise:
    /// output that is not UTF-8 is written as lossy text ([`Output`]).
    fn output(&self, text_key: &str, bytes_key: &str) -> Result<Option<Output>, String> {
        match (
            self.optional_string(text_key)?,
            self.optional_count(bytes_key)?,
        ) {
            (Some(text), Some(bytes)) => {
                if text.is_empty() && bytes != 0 {
                    return Err(format!(
                        "`{text_key}` is empty and `{bytes_key}` is {bytes}: no text decodes \
                         from a non-zero count"
                    ));
                }
                if !text.is_empty() && bytes == 0 {
                    return Err(format!(
                        "`{text_key}` carries text and `{bytes_key}` is 0: zero bytes decode to \
                         nothing"
                    ));
                }
                Ok(Some(Output { text, bytes }))
            }
            _ => Ok(None),
        }
    }

    /// A `delta`'s `tool_call`: an object of [`TOOL_CALL_PIECE`]'s keys.
    fn tool_call_piece(&self, key: &str) -> Result<Piece, String> {
        let inner = Fields(self.object(key, TOOL_CALL_PIECE)?);
        let within = |why: String| format!("`{key}`: {why}");
        Ok(Piece::ToolCall {
            index: inner.count("index").map_err(within)?,
            id: inner.optional_string("id").map_err(within)?,
            name: inner.optional_string("name").map_err(within)?,
            arguments: inner.string("arguments").map_err(within)?,
        })
    }

    /// A `tool_call`'s `approval`, when carried: an object of [`APPROVAL`]'s
    /// keys (v4). That its `decided_at` fits its scope and its line is
    /// [`decided_as_its_scope_says`]'s rule, not this reader's.
    fn approval(&self, key: &str) -> Result<Option<Approval>, String> {
        if !self.0.contains_key(key) {
            return Ok(None);
        }
        let inner = Fields(self.object(key, APPROVAL)?);
        let within = |why: String| format!("`{key}`: {why}");
        Ok(Some(Approval {
            scope: inner
                .tag("scope", ApprovalScope::from_tag)
                .map_err(within)?,
            decided_at: inner.optional_count("decided_at").map_err(within)?,
            why: match inner.optional_string("why").map_err(within)? {
                Some(why) if !is_a_reason_word(&why) => {
                    return Err(format!(
                        "`{key}`: `why` is `{why}`, which is not one word: a lowercase letter, \
                         then lowercase letters, digits and `_`"
                    ));
                }
                why => why,
            },
        }))
    }

    /// What a `session.start`'s substrate claim says of the engine, when it
    /// is `claimed`: `served` (v7), or `engine_build` with `engine_identity`
    /// (v3 to v6), exactly one form. Unclaimed, it carries none of them.
    fn claimed_engine(&self, claimed: bool) -> Result<Option<ClaimedEngine>, String> {
        let carries = |key: &str| self.0.contains_key(key);
        let older = carries("engine_build") || carries("engine_identity");
        if !claimed {
            return match ["engine_build", "engine_identity", "served"]
                .into_iter()
                .find(|key| carries(key))
            {
                Some(key) => Err(format!(
                    "`session.start` carries `{key}` without `substrate` and `registry_sha256`: \
                     it is part of the substrate claim"
                )),
                None => Ok(None),
            };
        }
        match (carries("served"), older) {
            (true, true) => Err(
                "`session.start`'s substrate claim carries `served` beside `engine_build` or \
                 `engine_identity`: v7's `served` replaces them"
                    .to_owned(),
            ),
            (true, false) => Ok(Some(ClaimedEngine::Served(self.served("served")?))),
            (false, true) => Ok(Some(ClaimedEngine::Checked {
                build: self.string("engine_build")?,
                identity: self.tag("engine_identity", EngineIdentity::from_tag)?,
            })),
            (false, false) => Err(
                "`session.start`'s substrate claim says nothing of the engine: it carries \
                 `served`, or `engine_build` and `engine_identity`"
                    .to_owned(),
            ),
        }
    }

    /// A `delivered` line's `lines` (v7): a non-empty list, each entry the
    /// keys of [`DELIVERED_LINE`] and nothing else.
    fn recalled_items(&self, key: &str) -> Result<Vec<RecalledItem>, String> {
        let Value::Array(entries) = self.get(key)? else {
            return Err(format!("`{key}` is not a list"));
        };
        if entries.is_empty() {
            return Err(format!(
                "`{key}` is empty: a recall carries at least one item"
            ));
        }
        let mut items = Vec::with_capacity(entries.len());
        for (index, entry) in entries.iter().enumerate() {
            let at = |why: String| format!("`{key}[{index}]`: {why}");
            let Value::Object(entry) = entry else {
                return Err(at("is not an object".to_owned()));
            };
            if let Some(extra) = entry
                .keys()
                .find(|field| !RECALLED_ITEM.iter().any(|f| f.key == field.as_str()))
            {
                return Err(at(format!("carries `{extra}`")));
            }
            let inner = Fields(entry);
            items.push(RecalledItem {
                key: inner.string("key").map_err(at)?,
                sha256: inner.digest("sha256").map_err(at)?,
                score: inner.count("score").map_err(at)?,
            });
        }
        Ok(items)
    }

    /// A `fork.settled` line's `passed_over` (v33, #1022): a non-empty list,
    /// each region the keys of [`PASSED_OVER`] and nothing else, its `why`
    /// one of [`PASSED_OVER_WHYS`].
    fn passed_over(&self, key: &str) -> Result<Vec<PassedOver>, String> {
        let Value::Array(entries) = self.get(key)? else {
            return Err(format!("`{key}` is not a list"));
        };
        if entries.is_empty() {
            return Err(format!(
                "`{key}` is empty: it is absent when there are none"
            ));
        }
        let mut regions = Vec::with_capacity(entries.len());
        for (index, entry) in entries.iter().enumerate() {
            let at = |why: String| format!("`{key}[{index}]`: {why}");
            let Value::Object(entry) = entry else {
                return Err(at("is not an object".to_owned()));
            };
            if let Some(extra) = entry
                .keys()
                .find(|field| !PASSED_OVER.iter().any(|f| f.key == field.as_str()))
            {
                return Err(at(format!("carries `{extra}`")));
            }
            let inner = Fields(entry);
            let why = inner.string("why").map_err(at)?;
            if !PASSED_OVER_WHYS.contains(&why.as_str()) {
                return Err(at(format!(
                    "`why` is `{why}`, not one of {PASSED_OVER_WHYS:?}"
                )));
            }
            regions.push(PassedOver {
                why,
                tag: inner.optional_string("tag").map_err(at)?,
                text: inner.string("text").map_err(at)?,
            });
        }
        Ok(regions)
    }

    fn operator_changes(&self, key: &str) -> Result<Vec<OperatorChange>, String> {
        let Value::Array(entries) = self.get(key)? else {
            return Err(format!("`{key}` is not a list"));
        };
        if entries.is_empty() {
            return Err(format!(
                "`{key}` is empty: it is absent when there are none"
            ));
        }
        let mut changes = Vec::with_capacity(entries.len());
        for (index, entry) in entries.iter().enumerate() {
            let at = |why: String| format!("`{key}[{index}]`: {why}");
            let Value::Object(entry) = entry else {
                return Err(at("is not an object".to_owned()));
            };
            if let Some(extra) = entry
                .keys()
                .find(|field| !OPERATOR_CHANGE.iter().any(|f| f.key == field.as_str()))
            {
                return Err(at(format!("carries `{extra}`")));
            }
            let inner = Fields(entry);
            changes.push(OperatorChange {
                entry: inner.string("entry").map_err(at)?,
                kind: inner.string("kind").map_err(at)?,
            });
        }
        Ok(changes)
    }

    fn delivered_lines(&self, key: &str) -> Result<Vec<NoteLine>, String> {
        let Value::Array(entries) = self.get(key)? else {
            return Err(format!("`{key}` is not a list"));
        };
        if entries.is_empty() {
            return Err(format!(
                "`{key}` is empty: a note delivers at least one line"
            ));
        }
        let mut lines = Vec::with_capacity(entries.len());
        for (index, entry) in entries.iter().enumerate() {
            let at = |why: String| format!("`{key}[{index}]`: {why}");
            let Value::Object(entry) = entry else {
                return Err(at("is not an object".to_owned()));
            };
            if let Some(extra) = entry
                .keys()
                .find(|field| !DELIVERED_LINE.iter().any(|f| f.key == field.as_str()))
            {
                return Err(at(format!("carries `{extra}`")));
            }
            let inner = Fields(entry);
            lines.push(NoteLine {
                entry: inner.string("entry").map_err(at)?,
                op: inner.tag("op", PatchOp::from_tag).map_err(at)?,
                template: inner.string("template").map_err(at)?,
            });
        }
        Ok(lines)
    }

    /// A claim's `served` (v7): a non-empty list, each entry the keys of
    /// [`SERVED_FIELD`] and nothing else, `reported` under `corroborated`
    /// only, and no field named twice.
    fn served(&self, key: &str) -> Result<Vec<ServedField>, String> {
        let Value::Array(entries) = self.get(key)? else {
            return Err(format!("`{key}` is not a list"));
        };
        if entries.is_empty() {
            return Err(format!(
                "`{key}` is empty: a claim names at least one field"
            ));
        }
        let mut served: Vec<ServedField> = Vec::with_capacity(entries.len());
        for (index, entry) in entries.iter().enumerate() {
            let at = |why: String| format!("`{key}[{index}]`: {why}");
            let Value::Object(entry) = entry else {
                return Err(at("is not an object".to_owned()));
            };
            if let Some(extra) = entry
                .keys()
                .find(|field| !SERVED_FIELD.iter().any(|f| f.key == field.as_str()))
            {
                return Err(at(format!("carries `{extra}`")));
            }
            let inner = Fields(entry);
            let field = inner.string("field").map_err(at)?;
            if served.iter().any(|seen| seen.field == field) {
                return Err(at(format!("names `{field}` a second time")));
            }
            let provenance = inner
                .tag("provenance", FieldProvenance::from_tag)
                .map_err(at)?;
            let reported = match entry.get("reported") {
                None => None,
                Some(_) => Some(inner.string("reported").map_err(at)?),
            };
            match (provenance, &reported) {
                (FieldProvenance::Corroborated, None) => {
                    return Err(at(
                        "is `corroborated` and carries no `reported`: what the engine said"
                            .to_owned(),
                    ));
                }
                (FieldProvenance::Declared, Some(_)) => {
                    return Err(at(
                        "is `declared` and carries `reported`: a declared field is one the \
                         engine did not report"
                            .to_owned(),
                    ));
                }
                _ => {}
            }
            served.push(ServedField {
                field,
                value: inner.string("value").map_err(at)?,
                provenance,
                reported,
            });
        }
        Ok(served)
    }

    /// A `tool_call`'s `files`, when carried (v4, ruled at 5983588924): a
    /// non-empty list, each entry all four of [`RECORDED_FILE`]'s keys and
    /// nothing else -- no `content`, `data` or any other inlining of the file.
    fn optional_files(&self, key: &str) -> Result<Option<Vec<RecordedFile>>, String> {
        let Some(value) = self.0.get(key) else {
            return Ok(None);
        };
        let Value::Array(entries) = value else {
            return Err(format!("`{key}` is not a list"));
        };
        if entries.is_empty() {
            return Err(format!(
                "`{key}` is empty: a call that left no file carries no `{key}`"
            ));
        }
        let mut files = Vec::with_capacity(entries.len());
        for (index, entry) in entries.iter().enumerate() {
            let at = |why: String| format!("`{key}[{index}]`: {why}");
            let Value::Object(entry) = entry else {
                return Err(at("is not an object".to_owned()));
            };
            if let Some(extra) = entry
                .keys()
                .find(|field| !RECORDED_FILE.iter().any(|f| f.key == field.as_str()))
            {
                return Err(at(format!(
                    "carries `{extra}`: a file is recorded by reference, never inlined"
                )));
            }
            let inner = Fields(entry);
            let path = inner.string("path").map_err(at)?;
            if !is_a_recorded_path(&path) {
                return Err(at(format!(
                    "`path` is `{path}`, which is not relative to the recording's directory: \
                     one or more components joined by single `/`, none empty, `.` or `..`, no \
                     `\\` and no leading `~`"
                )));
            }
            let media_type = inner.string("media_type").map_err(at)?;
            if !is_a_media_type(&media_type) {
                return Err(at(format!(
                    "`media_type` is `{media_type}`, which is not a `type/subtype`"
                )));
            }
            files.push(RecordedFile {
                path,
                sha256: inner.digest("sha256").map_err(at)?,
                media_type,
                bytes: inner.count("bytes").map_err(at)?,
            });
        }
        Ok(Some(files))
    }

    /// A `tool_call`'s `cwd`, when carried: a working directory as
    /// [`is_a_working_directory`] has it (v4).
    fn optional_working_directory(&self, key: &str) -> Result<Option<String>, String> {
        match self.optional_string(key)? {
            Some(cwd) if !is_a_working_directory(&cwd) => Err(format!(
                "`{key}` is `{cwd}`, which is not a working directory: absolute (`/...`), or \
                 the home as `~` or `~/...`, never relative and never another user's"
            )),
            cwd => Ok(cwd),
        }
    }

    /// A `patch`'s `entry`: an object of [`PATCH_ENTRY`]'s keys (v5).
    /// A `patch`'s `refuted`: an object of [`REFUTED`]'s keys (v9), its
    /// `confidence` 1 to 10.
    fn refuted(&self, key: &str) -> Result<Refuted, String> {
        let inner = Fields(self.object(key, REFUTED)?);
        let within = |why: String| format!("`{key}`: {why}");
        let confidence = inner.count("confidence").map_err(within)?;
        if !(1..=10).contains(&confidence) {
            return Err(format!(
                "`{key}`: `confidence` is {confidence}, not an integer from 1 to 10"
            ));
        }
        Ok(Refuted {
            confidence,
            because: inner.string("because").map_err(within)?,
            pointer: inner.string("pointer").map_err(within)?,
        })
    }

    fn entry(&self, key: &str) -> Result<PatchEntry, String> {
        let inner = Fields(self.object(key, PATCH_ENTRY)?);
        let within = |why: String| format!("`{key}`: {why}");
        Ok(PatchEntry {
            id: inner.string("id").map_err(within)?,
            text: inner.string("text").map_err(within)?,
            category: inner.optional_string("category").map_err(within)?,
            authority: match inner.optional_string("authority").map_err(within)? {
                Some(said) if !AUTHORITIES.contains(&said.as_str()) => {
                    return Err(within(format!(
                        "`authority` is `{said}`, not one of {AUTHORITIES:?}"
                    )));
                }
                said => said,
            },
            kept_from: match inner.optional_string("kept_from").map_err(within)? {
                Some(said) if !KEPT_FROM.contains(&said.as_str()) => {
                    return Err(within(format!(
                        "`kept_from` is `{said}`, not one of {KEPT_FROM:?}"
                    )));
                }
                said => said,
            },
            confirms: inner.optional_string("confirms").map_err(within)?,
            pinned: match inner.optional_flag("pinned").map_err(within)? {
                Some(false) => {
                    return Err(within(
                        "`pinned` is `false`: an entry that is no pin carries none".to_owned(),
                    ));
                }
                pinned => pinned,
            },
        })
    }

    fn optional_flag(&self, key: &str) -> Result<Option<bool>, String> {
        match self.0.get(key) {
            None => Ok(None),
            Some(Value::Boolean(flag)) => Ok(Some(*flag)),
            Some(_) => Err(format!("`{key}` is not a boolean")),
        }
    }

    /// The object at `key`, refusing a key `declared` does not name.
    fn object(&self, key: &str, declared: &[Field]) -> Result<&BTreeMap<String, Value>, String> {
        let Value::Object(object) = self.get(key)? else {
            return Err(format!("`{key}` is not an object"));
        };
        if let Some(unknown) = object
            .keys()
            .find(|field| !declared.iter().any(|f| f.key == field.as_str()))
        {
            return Err(format!("`{key}` carries no `{unknown}`"));
        }
        Ok(object)
    }

    /// A `response`'s `usage`: an object of [`USAGE`]' keys, each a count.
    fn usage(&self, key: &str) -> Result<Usage, String> {
        let inner = Fields(self.object(key, USAGE)?);
        let count = |field: &str| inner.count(field).map_err(|why| format!("`{key}`: {why}"));
        Ok(Usage {
            prompt_tokens: count("prompt_tokens")?,
            completion_tokens: count("completion_tokens")?,
            cached_tokens: match inner.0.get("cached_tokens") {
                None => None,
                Some(_) => Some(count("cached_tokens")?),
            },
            cache_creation_tokens: inner
                .optional_count("cache_creation_tokens")
                .map_err(|why| format!("`{key}`: {why}"))?,
            cache_creation_5m_tokens: inner
                .optional_count("cache_creation_5m_tokens")
                .map_err(|why| format!("`{key}`: {why}"))?,
            cache_creation_1h_tokens: inner
                .optional_count("cache_creation_1h_tokens")
                .map_err(|why| format!("`{key}`: {why}"))?,
        })
    }

    /// A `session.start`'s `template_kwargs` (v7, R1): an object of
    /// [`TEMPLATE_KWARGS`]'s keys, at least one.
    fn template_kwargs(&self, key: &str) -> Result<TemplateKwargs, String> {
        let inner = Fields(self.object(key, TEMPLATE_KWARGS)?);
        let at = |why: String| format!("`{key}`: {why}");
        let kwargs = TemplateKwargs {
            enable_thinking: inner.optional_flag("enable_thinking").map_err(at)?,
            reasoning_effort: match inner.0.get("reasoning_effort") {
                None => None,
                Some(_) => Some(inner.string("reasoning_effort").map_err(at)?),
            },
            preserve_thinking: inner.optional_flag("preserve_thinking").map_err(at)?,
        };
        if kwargs == TemplateKwargs::default() {
            return Err(format!(
                "`{key}` is empty: a session that sends none carries no `{key}`"
            ));
        }
        Ok(kwargs)
    }

    /// A phase document (v8, #787), when carried: every key, a digest that
    /// is one, and each listed move `suggested` or `allowed`.
    fn optional_phase_document(&self, key: &str) -> Result<Option<PhaseDocument>, String> {
        if !self.0.contains_key(key) {
            return Ok(None);
        }
        let inner = Fields(self.object(key, PHASE_DOCUMENT)?);
        let at = |why: String| format!("`{key}`: {why}");
        let Some(Value::Array(entries)) = inner.0.get("transitions") else {
            return Err(at("`transitions` is not a list".to_owned()));
        };
        let mut transitions = Vec::new();
        for (index, entry) in entries.iter().enumerate() {
            let at = |why: String| format!("`{key}.transitions[{index}]`: {why}");
            let Value::Object(entry) = entry else {
                return Err(at("is not an object".to_owned()));
            };
            let entry = Fields(entry);
            if let Some(extra) = entry
                .0
                .keys()
                .find(|k| !PHASE_OPTION.iter().any(|f| f.key == k.as_str()))
            {
                return Err(at(format!("carries `{extra}`")));
            }
            let kind = entry.string("kind").map_err(at)?;
            if !matches!(kind.as_str(), "suggested" | "allowed") {
                return Err(at(format!(
                    "`kind` is `{kind}`, and a move is `suggested` or `allowed`"
                )));
            }
            transitions.push(PhaseOption {
                to: entry.string("to").map_err(at)?,
                kind,
            });
        }
        Ok(Some(PhaseDocument {
            name: inner.string("name").map_err(at)?,
            digest: inner.digest("digest").map_err(at)?,
            transitions,
            ground_rules: inner.string("ground_rules").map_err(at)?,
        }))
    }

    /// A meditation's `phase` (v7, #563).
    fn phase_move(&self, key: &str) -> Result<PhaseMove, String> {
        Fields(self.object(key, PHASE_MOVE)?)
            .phase_move_of()
            .map_err(|why| format!("`{key}`: {why}"))
    }

    /// These fields as a phase move: `from` and `to`, nothing else.
    fn phase_move_of(&self) -> Result<PhaseMove, String> {
        if let Some(extra) = self
            .0
            .keys()
            .find(|key| !PHASE_MOVE.iter().any(|f| f.key == key.as_str()))
        {
            return Err(format!("carries `{extra}`"));
        }
        Ok(PhaseMove {
            from: self.string("from")?,
            to: self.string("to")?,
        })
    }

    /// A `session.start`'s `instruction_files` (v7, #559), when carried: a
    /// non-empty list of `{path, sha256}`, each path relative -- never
    /// absolute, never a home's.
    fn instruction_files(&self, key: &str) -> Result<Option<Vec<InstructionFile>>, String> {
        let Some(value) = self.0.get(key) else {
            return Ok(None);
        };
        let Value::Array(entries) = value else {
            return Err(format!("`{key}` is not a list"));
        };
        if entries.is_empty() {
            return Err(format!(
                "`{key}` is empty: a session that injected none carries no `{key}`"
            ));
        }
        let mut files = Vec::with_capacity(entries.len());
        for (index, entry) in entries.iter().enumerate() {
            let at = |why: String| format!("`{key}[{index}]`: {why}");
            let Value::Object(entry) = entry else {
                return Err(at("is not an object".to_owned()));
            };
            if let Some(extra) = entry
                .keys()
                .find(|field| !INSTRUCTION_FILE.iter().any(|f| f.key == field.as_str()))
            {
                return Err(at(format!("carries `{extra}`")));
            }
            let inner = Fields(entry);
            let path = inner.string("path").map_err(at)?;
            if path.starts_with('/') || path.starts_with('~') || path.contains('\\') {
                return Err(at(format!(
                    "`path` is `{path}`: relative to the worktree, never absolute or a home's"
                )));
            }
            files.push(InstructionFile {
                path,
                sha256: inner.digest("sha256").map_err(at)?,
            });
        }
        Ok(Some(files))
    }

    /// A `session.start`'s `mcp_servers` (#1184), when carried: a non-empty
    /// list of the servers, each named once. One says what it offers or why it
    /// did not start, and what it offers stands in the start's `tools`.
    fn mcp_servers(&self, key: &str) -> Result<Option<Vec<McpServer>>, String> {
        let Some(value) = self.0.get(key) else {
            return Ok(None);
        };
        let Value::Array(entries) = value else {
            return Err(format!("`{key}` is not a list"));
        };
        if entries.is_empty() {
            return Err(format!(
                "`{key}` is empty: a session that was started with none carries no `{key}`"
            ));
        }
        let declared = self.optional_strings("tools")?.unwrap_or_default();
        let mut servers: Vec<McpServer> = Vec::with_capacity(entries.len());
        for (index, entry) in entries.iter().enumerate() {
            let at = |why: String| format!("`{key}[{index}]`: {why}");
            let Value::Object(entry) = entry else {
                return Err(at("is not an object".to_owned()));
            };
            if let Some(extra) = entry
                .keys()
                .find(|field| !MCP_SERVER.iter().any(|f| f.key == field.as_str()))
            {
                return Err(at(format!("carries `{extra}`")));
            }
            let inner = Fields(entry);
            let name = inner.string("name").map_err(at)?;
            if servers.iter().any(|server| server.name == name) {
                return Err(at(format!("a second server named `{name}`")));
            }
            let offers = match inner.optional_string("failed").map_err(at)? {
                Some(_) if MCP_OFFER.iter().any(|key| entry.contains_key(*key)) => {
                    return Err(at("`failed`, and what it offers".to_owned()));
                }
                Some(why) => Err(why),
                None => {
                    let names = inner.optional_strings("tools").map_err(at)?;
                    let names =
                        names.ok_or_else(|| at("neither `tools` nor `failed`".to_owned()))?;
                    if let Some(name) = names.iter().find(|name| !declared.contains(name)) {
                        return Err(at(format!("`{name}` is not among the session's `tools`")));
                    }
                    let titles = inner.optional_strings("titles").map_err(at)?;
                    let titles = titles
                        .filter(|titles| titles.len() == names.len())
                        .ok_or_else(|| at("not one of `titles` for each of `tools`".to_owned()))?;
                    Ok(McpTools {
                        names,
                        titles,
                        sha256: inner.digest("tools_sha256").map_err(at)?,
                        tokens: inner.count("tools_tokens").map_err(at)?,
                    })
                }
            };
            servers.push(McpServer {
                name,
                program: inner.optional_string("program").map_err(at)?,
                program_version: inner.optional_string("program_version").map_err(at)?,
                offers,
                said: inner.optional_string("said").map_err(at)?,
            });
        }
        Ok(Some(servers))
    }

    /// A `session.start`'s `unsent` (v7, R1): an object of [`UNSENT`]'s keys.
    fn unsent(&self, key: &str) -> Result<Unsent, String> {
        let inner = Fields(self.object(key, UNSENT)?);
        Ok(Unsent {
            budget_tokens: inner
                .count("budget_tokens")
                .map_err(|why| format!("`{key}`: {why}"))?,
        })
    }

    /// A `session.start`'s `run` (v17, #910): its script, repeat and count,
    /// and a pair's arm and digest, both or neither.
    /// A `session.start`'s `carried_from` (v24, #948).
    fn carried_from(&self, key: &str) -> Result<CarriedFrom, String> {
        let inner = Fields(self.object(key, CARRIED_FROM)?);
        let within = |why: String| format!("`{key}`: {why}");
        Ok(CarriedFrom {
            log_sha256: inner.digest("log_sha256").map_err(within)?,
            meditation_seq: inner.count("meditation_seq").map_err(within)?,
            trunk_sha256: inner.digest("trunk_sha256").map_err(within)?,
            object_sha256: match inner.0.get("object_sha256") {
                None => None,
                Some(_) => Some(inner.digest("object_sha256").map_err(within)?),
            },
            variant_sha256: match inner.0.get("variant_sha256") {
                None => None,
                Some(_) => Some(inner.digest("variant_sha256").map_err(within)?),
            },
            beside_sha256: match inner.0.get("beside_sha256") {
                None => None,
                Some(_) => Some(inner.digest("beside_sha256").map_err(within)?),
            },
            rerooted: match (
                inner.0.get("rerooted"),
                inner.0.get("rerooted_trunk_sha256"),
                inner.0.get("rerooted_object_sha256"),
            ) {
                (None, None, None) => None,
                (Some(_), Some(_), object) => Some(Box::new(Rerooted {
                    replaced: inner.count("rerooted").map_err(within)?,
                    trunk_sha256: inner.digest("rerooted_trunk_sha256").map_err(within)?,
                    object_sha256: match object {
                        None => None,
                        Some(_) => Some(inner.digest("rerooted_object_sha256").map_err(within)?),
                    },
                })),
                _ => {
                    return Err(within(
                        "`rerooted` and `rerooted_trunk_sha256` name one rerooting: both or neither, and `rerooted_object_sha256` only with them"
                            .to_owned(),
                    ));
                }
            },
            worktree: match (inner.0.get("worktree_sha256"), inner.0.get("worktree_from")) {
                (None, None) => None,
                (Some(_), Some(_)) => {
                    let from = match inner.string("worktree_from").map_err(within)?.as_str() {
                        "meditation" => WorktreeFrom::Meditation,
                        "given" => WorktreeFrom::Given,
                        other => {
                            return Err(within(format!(
                                "`worktree_from` is `{other}`: it is `meditation` or `given`"
                            )));
                        }
                    };
                    Some((inner.digest("worktree_sha256").map_err(within)?, from))
                }
                _ => {
                    return Err(within(
                        "`worktree_sha256` and `worktree_from` name one worktree: both or neither"
                            .to_owned(),
                    ));
                }
            },
        })
    }

    /// A `session.start`'s `resumed_from` (v55).
    fn resumed_from(&self, key: &str) -> Result<ResumedFrom, String> {
        let inner = Fields(self.object(key, RESUMED_FROM)?);
        let read = || {
            Ok(ResumedFrom {
                log_sha256: inner.digest("log_sha256")?,
                opened: inner.count("opened")?,
                last_seq: inner.count("last_seq")?,
                turns: u32::try_from(inner.count("turns")?)
                    .map_err(|_| "`turns` is past any count of turns".to_owned())?,
                trunk_sha256: inner.digest("trunk_sha256")?,
                refilled: inner.optional_flag("refilled")?.unwrap_or(false),
                object_sha256: match inner.0.get("object_sha256") {
                    None => None,
                    Some(_) => Some(inner.digest("object_sha256")?),
                },
                beside_sha256: inner.digest("beside_sha256")?,
                tangent: match (
                    inner.optional_string("tangent")?,
                    inner.optional_count("tangent_messages")?,
                ) {
                    (None, None) => None,
                    (Some(tangent), Some(messages)) => Some((tangent, messages)),
                    _ => {
                        return Err(
                            "`tangent` and `tangent_messages` name one tangent: both or neither"
                                .to_owned(),
                        );
                    }
                },
                tangents: inner.optional_count("tangents")?.unwrap_or(0),
            })
        };
        read().map_err(|why: String| format!("`{key}`: {why}"))
    }

    fn run(&self, key: &str) -> Result<Run, String> {
        let inner = Fields(self.object(key, RUN)?);
        let within = |why: String| format!("`{key}`: {why}");
        let repeat = inner.count("repeat").map_err(within)?;
        let of = inner.count("of").map_err(within)?;
        if repeat == 0 || repeat > of {
            return Err(format!(
                "`{key}`: repeat {repeat} of {of}, and a repeat counts from 1 to its `of`"
            ));
        }
        let arm = inner.optional_string("arm").map_err(within)?;
        if let Some(arm) = &arm
            && !is_an_arm(arm)
        {
            return Err(format!(
                "`{key}`: `arm` is `{arm}`, and an arm's name is lowercase letters, digits, `-` and `_`"
            ));
        }
        let digest = |field: &str| match inner.0.get(field) {
            None => Ok(None),
            Some(_) => inner.digest(field).map(Some).map_err(within),
        };
        let batch = match (digest("arms")?, digest("pair")?) {
            (Some(_), Some(_)) => {
                return Err(format!(
                    "`{key}`: `arms` and `pair` name one batch's digest: one or the other"
                ));
            }
            (arms, pair) => arms.or(pair),
        };
        let paired = match (arm, batch) {
            (Some(arm), Some(batch)) => Some((arm, batch)),
            (None, None) => None,
            _ => {
                return Err(format!(
                    "`{key}`: `arm` and its batch's digest name one arm of one batch: both or neither"
                ));
            }
        };
        let batch = inner.optional_string("batch").map_err(within)?;
        if let Some(batch) = &batch
            && !is_a_batch_id(batch)
        {
            return Err(format!(
                "`{key}`: `batch` is `{batch}`, and a batch's id is 16 lowercase hex digits"
            ));
        }
        Ok(Run {
            script_sha256: inner.digest("script_sha256").map_err(within)?,
            repeat,
            of,
            paired,
            batch,
        })
    }

    /// A `session.start`'s `serving`: its dialect, and its concurrency when
    /// declared.
    fn serving(&self, key: &str) -> Result<Serving, String> {
        let inner = Fields(self.object(key, SERVING)?);
        Ok(Serving {
            dialect: inner
                .string("dialect")
                .map_err(|why| format!("`{key}`: {why}"))?,
            concurrency: match inner.0.get("concurrency") {
                None => None,
                Some(_) => Some(
                    inner
                        .count("concurrency")
                        .map_err(|why| format!("`{key}`: {why}"))?,
                ),
            },
        })
    }

    fn head(&self, key: &str) -> Result<Vec<HeadMessage>, String> {
        let Value::Array(messages) = self.get(key)? else {
            return Err(format!("`{key}` is not a list"));
        };
        messages
            .iter()
            .map(|message| {
                let Value::Object(message) = message else {
                    return Err(format!("a `{key}` message is not an object"));
                };
                if message
                    .keys()
                    .any(|field| field != "role" && field != "content")
                {
                    return Err(format!(
                        "a `{key}` message carries more than `role` and `content`"
                    ));
                }
                let fields = Fields(message);
                Ok(HeadMessage {
                    role: fields.tag("role", Role::from_tag)?,
                    content: fields.string("content")?,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A committed v7 fixture, read from disk as it was written.
    fn v7_fixture(name: &str) -> String {
        std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("formats/log/fixtures/valid")
                .join(name),
        )
        .expect("the fixture")
    }

    /// The level that a session asks for where its log stops (#1182): the
    /// start's, then each that the operator changed to, and after one that the
    /// server refused the one that was taken.
    #[test]
    fn the_effort_at_the_end_is_the_last_one_that_was_taken() {
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("formats/log/fixtures/valid/a-change-of-effort-and-a-refused-one.jsonl");
        let lines = parse(&std::fs::read_to_string(fixture).expect("the fixture")).expect("a log");
        let mut levels = vec![super::effort_at_the_end(&lines[..1])];
        for (at, line) in lines.iter().enumerate() {
            if matches!(line.event, Event::EffortChanged { .. }) {
                levels.push(super::effort_at_the_end(&lines[..=at]));
            }
        }
        assert_eq!(
            levels,
            [Some("low"), Some("high"), Some("low"), None, Some("medium")]
        );
    }

    /// #1200: what the server refused is told from what it was too busy for,
    /// wanted a key for or never saw, where serve inferred an overflow too.
    #[test]
    fn what_was_refused_by_the_server_is_told_from_what_failed() {
        for (reason, status, inferred, refused) in [
            (FailReason::Refusal, Some(200), None, true),
            (FailReason::ContextOverflow, Some(200), None, true),
            (FailReason::ContextOverflow, Some(200), Some(false), true),
            (FailReason::ContextOverflow, Some(400), Some(true), true),
            (FailReason::ContextOverflow, Some(503), Some(true), false),
            (FailReason::ContextOverflow, None, Some(true), false),
            (FailReason::Server, Some(403), None, true),
            (FailReason::Server, Some(429), None, false),
            (FailReason::Transport, None, None, false),
        ] {
            let failed = Event::RequestFailed {
                request: 3,
                reason,
                message: String::new(),
                status,
                partial: None,
                overflow: inferred.map(|inferred| Overflow {
                    prompt_tokens: 24_000,
                    window: 32_768,
                    inferred,
                }),
            };
            assert_eq!(not_taken(&failed), refused, "{failed:?}");
        }
    }

    /// #583: a log declaring v7 or earlier spells the boundary `seam`, and
    /// one spelling it `meditation` -- v8's word -- is refused, naming both.
    #[test]
    fn a_v7_log_in_v8_spellings_is_refused() {
        let v7 = v7_fixture("a-v7-seam-that-kept-a-tail.jsonl");
        assert!(super::parse(&v7).is_ok(), "the v7 fixture reads as written");
        let respelled = v7.replace(r#""kind":"seam""#, r#""kind":"meditation""#);
        assert_ne!(respelled, v7);
        let refused = super::parse(&respelled).expect_err("v8's spelling in a v7 log");
        assert!(
            refused.why.contains("`meditation`") && refused.why.contains("`seam`"),
            "{refused}"
        );
        let gap = v7_fixture("a-v6-seam-the-operator-declared.jsonl");
        if gap.contains(r#""ended_by":"seam""#) {
            let respelled = gap.replace(r#""ended_by":"seam""#, r#""ended_by":"meditation""#);
            assert!(
                super::parse(&respelled).is_err(),
                "a v6 gap ended by `meditation`"
            );
        }
    }

    /// #583: a fork's `after_seam` (#705) is a v7 key; v8 names it
    /// `after_meditation`, and each version refuses the other's name.
    #[test]
    fn a_forks_after_seam_key_is_v7s_and_after_meditation_v8s() {
        let v7 = v7_fixture("a-v7-seam-right-after-a-seam-audits-its-refill.jsonl");
        assert!(v7.contains(r#""after_seam":"#));
        let read = super::parse(&v7).expect("the v7 fixture reads as written");
        assert!(read.iter().any(|line| matches!(
            line.event,
            Event::Fork {
                after_meditation: Some(_),
                ..
            }
        )));
        let renamed = v7.replace(r#""after_seam":"#, r#""after_meditation":"#);
        let refused = super::parse(&renamed).expect_err("v8's key in a v7 log");
        assert!(refused.why.contains("`after_meditation`"), "{refused}");
        let v8_old = v7.replacen(r#""version":7"#, r#""version":8"#, 1);
        let refused = super::parse(&v8_old).expect_err("v7's words in a v8 log");
        assert!(
            refused.why.contains("`seam`") || refused.why.contains("`after_seam`"),
            "{refused}"
        );
    }

    /// #737: a line read alone has no session line to declare its version,
    /// so [`super::line`] reads a v7 line's words as v8's -- a `fork` whose
    /// `why` is `seam` reads as one whose `why` is `meditation` -- rather than
    /// refusing it; the version gate is [`super::parse`]'s, which knows the
    /// version.
    #[test]
    fn a_line_read_alone_reads_v7_words_as_v8s() {
        let v7 = r#"{"at":3,"kind":"fork","lane":"interview","of_turn":1,"question":"q","seq":7,"t":35,"why":"seam"}"#;
        let read = super::line(v7).expect("a v7 fork reads alone");
        assert!(matches!(
            read.event,
            Event::Fork {
                why: Warrant::Meditation,
                ..
            }
        ));
        let v8 = v7.replace(r#""why":"seam""#, r#""why":"meditation""#);
        assert_eq!(super::line(&v8), Ok(read));
        let kind = r#"{"kind":"seam.held","at_turn":1,"reason":"operator","seq":16,"t":80,"unaddressed":["d2"]}"#;
        assert!(super::line(kind).is_ok(), "an old kind reads alone too");
    }

    /// #583: a log declaring v8 spells it `meditation`, and one spelling it
    /// `seam` is refused, naming both.
    #[test]
    fn a_v8_log_in_v7_spellings_is_refused() {
        let v7 = v7_fixture("a-v7-seam-that-kept-a-tail.jsonl");
        let v8_old = v7.replacen(r#""version":7"#, r#""version":8"#, 1);
        assert_ne!(v8_old, v7);
        let refused = super::parse(&v8_old).expect_err("v7's spelling in a v8 log");
        assert!(
            refused.why.contains("`seam`") && refused.why.contains("`meditation`"),
            "{refused}"
        );
        let v8 = v8_old.replace(r#""kind":"seam""#, r#""kind":"meditation""#);
        assert!(super::parse(&v8).is_ok(), "v8 in its own spelling reads");
    }

    /// #583: a v7 log projects in the spelling it was written in, so a
    /// committed log's projection is the one it always had.
    #[test]
    fn a_v7_log_projects_in_its_own_spelling() {
        let v7 = v7_fixture("a-v7-seam-that-kept-a-tail.jsonl");
        let projected = super::project(&v7).expect("it projects");
        let mut text = String::new();
        crate::formats::record::json::render(&projected, &mut text);
        assert!(text.contains(r#""kind":"seam""#), "{text}");
        assert!(!text.contains(r#""kind":"meditation""#), "{text}");
    }

    /// #757: a v8 `session.start` names the build serve ran -- the commit
    /// it was built from and whether that tree was dirty -- the two together
    /// or neither; a log before v8 names none.
    #[test]
    fn a_v8_start_names_its_build_and_an_earlier_one_does_not() {
        let start = r#"{"head":[{"content":"you are the trunk","role":"system"}],"kind":"session.start","model":"a-model","opened":1790000000000,"seq":0,"t":0,"version":8}"#;
        let commit = "0123456789abcdef0123456789abcdef01234567";
        let built = start.replace(
            r#""version":8}"#,
            &format!(r#""version":8,"build_commit":"{commit}","build_dirty":false}}"#),
        );
        let read = super::line(&built).expect("a start naming its build");
        let Event::SessionStart {
            build_commit,
            build_dirty,
            ..
        } = &read.event
        else {
            panic!("a start");
        };
        assert_eq!(build_commit.as_deref(), Some(commit));
        assert_eq!(*build_dirty, Some(false));
        assert_eq!(super::line(&super::render(&read)), Ok(read.clone()));
        let half = start.replace(
            r#""version":8}"#,
            &format!(r#""version":8,"build_commit":"{commit}"}}"#),
        );
        assert!(
            super::line(&half).is_err(),
            "a commit without its dirty flag"
        );
        let not_a_commit = built.replace(commit, "develop");
        assert!(
            super::line(&not_a_commit).is_err(),
            "a commit is 40 hex digits"
        );
        let v7 = built.replace(r#""version":8"#, r#""version":7"#);
        let refused = super::parse(&format!("{v7}\n")).expect_err("a v7 log naming a build");
        assert!(refused.why.contains("v8"), "{refused}");
    }

    /// The v36 fixture with its one `fork.settled` replaced by `settled`,
    /// declaring `version` (#1094).
    fn fork_settled_at(version: i64, settled: &str) -> String {
        const V36: &str =
            include_str!("../../formats/log/fixtures/valid/a-v36-operator-note-and-guarded.jsonl");
        const SETTLED: &str = r#"{"fork":17,"kind":"fork.settled","outcome":"value","passed_over":[{"tag":"DECISION:","text":"one table","why":"guarded"}],"seq":21,"t":18}"#;
        assert!(V36.contains(SETTLED), "the fixture's fork.settled moved");
        V36.replace(r#""version":36"#, &format!(r#""version":{version}"#))
            .replace(SETTLED, settled)
    }

    /// The one `fork.settled` of `lines`, as the writer writes it.
    fn settled_as_written(lines: &[Line]) -> String {
        lines
            .iter()
            .find(|line| matches!(line.event, Event::ForkSettled { .. }))
            .map(super::render)
            .expect("a fork.settled")
    }

    /// #1094: a v43 `fork.settled` names the tool of each call that ran
    /// nothing, in call order, and is written back as read.
    #[test]
    fn a_v43_fork_settled_names_the_tools_of_its_calls_that_ran_nothing() {
        const SETTLED: &str = r#"{"fork":17,"kind":"fork.settled","not_run_tools":["bash","read_file"],"outcome":"value","seq":21,"t":18}"#;
        let lines = super::parse(&fork_settled_at(43, SETTLED)).expect("a v43 log");
        assert_eq!(settled_as_written(&lines), SETTLED);
    }

    /// v51: a meditation's collapsed steps are from 1 to one less than the
    /// steps it kept. None is the key's absence, and the turn's last step
    /// rides whole.
    #[test]
    fn a_meditations_collapsed_steps_are_from_1_to_one_less_than_those_it_kept() {
        const LOG: &str = include_str!(
            "../../formats/log/fixtures/valid/a-v51-refill-that-keeps-a-step-collapsed.jsonl"
        );
        const NAMED: &str =
            r#""turn_steps_collapsed":1,"turn_steps_compacted":1,"turn_steps_kept":2"#;
        assert_eq!(LOG.matches(NAMED).count(), 1);
        let read = |named: &str| super::parse(&LOG.replace(NAMED, named)).map(|_| ());
        assert_eq!(read(NAMED), Ok(()));
        assert_eq!(
            read(r#""turn_steps_compacted":1,"turn_steps_kept":2"#),
            Ok(())
        );
        for refused in [
            r#""turn_steps_collapsed":0,"turn_steps_compacted":1,"turn_steps_kept":2"#,
            r#""turn_steps_collapsed":2,"turn_steps_compacted":1,"turn_steps_kept":2"#,
            r#""turn_steps_collapsed":1"#,
        ] {
            let why = read(refused).expect_err(refused).why;
            assert!(why.starts_with("`turn_steps_collapsed` is "), "{why}");
        }
    }

    /// #1094: a v43 `fork.settled` whose every call ran writes the list
    /// empty: the key is required from v43, so `[]` and "unknown" differ.
    #[test]
    fn a_v43_fork_settled_whose_calls_all_ran_writes_an_empty_list() {
        const SETTLED: &str = r#"{"fork":17,"kind":"fork.settled","not_run_tools":[],"outcome":"value","seq":21,"t":18}"#;
        let lines = super::parse(&fork_settled_at(43, SETTLED)).expect("a v43 log");
        assert_eq!(settled_as_written(&lines), SETTLED);
    }

    /// #1094: v43 replaced the count with the list, so a v43 line carrying
    /// `not_run` is refused.
    #[test]
    fn a_v43_fork_settled_carrying_not_run_is_refused() {
        let refused = super::parse(&fork_settled_at(
            43,
            r#"{"fork":17,"kind":"fork.settled","not_run":1,"not_run_tools":["bash"],"outcome":"value","seq":21,"t":18}"#,
        ))
        .expect_err("v42's count in a v43 log");
        assert!(
            refused
                .why
                .contains("`not_run`, which v43 replaced with `not_run_tools`"),
            "{refused}"
        );
    }

    /// #1094: `not_run_tools` is required from v43; a v43 line without it
    /// is refused.
    #[test]
    fn a_v43_fork_settled_without_not_run_tools_is_refused() {
        let refused = super::parse(&fork_settled_at(
            43,
            r#"{"fork":17,"kind":"fork.settled","outcome":"value","seq":21,"t":18}"#,
        ))
        .expect_err("a v43 fork.settled with no list");
        assert!(
            refused.why.contains("`not_run_tools`, required from v43"),
            "{refused}"
        );
    }

    /// #1094: a v42 `fork.settled` counting its calls that ran nothing still
    /// reads, the count as written and no list beside it.
    #[test]
    fn a_v42_fork_settled_counting_its_calls_that_ran_nothing_still_reads() {
        const SETTLED: &str =
            r#"{"fork":17,"kind":"fork.settled","not_run":2,"outcome":"value","seq":21,"t":18}"#;
        let lines = super::parse(&fork_settled_at(42, SETTLED)).expect("a v42 log");
        assert_eq!(settled_as_written(&lines), SETTLED);
    }

    /// #583, #878, #904, #555, #931, #936, #910, #942, #926, #932, #948, #971, #1016, #1021,
    /// #1022, #1031, #1030, #1037, #1038, #1050, #1094, the withdrawn chip,
    /// N3's asks, the queued fork (N4), the move at the boundary (N2), and
    /// the queued fork's own line (audit 7), the operator fork's imperative
    /// (audit 9), the session's stop (#1151), the operator's pins, what they
    /// say while a turn runs, a change of model or of effort (#1182), a session
    /// that goes on from another's end, the commands they run, what stood
    /// beside a carried conversation (#1209), a turn that is taken back (#1180),
    /// the tools of MCP servers (#1184), and what the operator said yes to
    /// (#1251): this module writes v61.
    #[test]
    fn this_module_writes_v61_and_reads_every_version_before_it() {
        assert_eq!(super::VERSION, 61);
        assert_eq!(
            super::READS,
            &[
                0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22,
                23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43,
                44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61
            ]
        );
    }

    fn start() -> Line {
        Line {
            seq: 0,
            t: 0,
            event: Event::SessionStart {
                bash_timeout_ms: None,
                shown_roots: Some(BTreeMap::from([(
                    "/scenario/worktree".to_owned(),
                    "/tmp/a-run/wt".to_owned(),
                )])),
                scenario_fixed: Some(vec!["job_ids".to_owned(), "pids".to_owned()]),
                api_unchecked: Some(vec!["efforts".to_owned()]),
                sampler_pins: Some("none".to_owned()),
                max_api_requests: Some(40),
                api_retries: Some(2),
                api_retry_after_max_seconds: Some(60),
                rehearsing_as: Some("a-hosted-rung".to_owned()),
                head_nonce: Some("0123456789abcdef".to_owned()),
                phase_tool_description_sha256: Some("e".repeat(64)),
                answer_tool_sha256: None,
                answer_tools_sha256: Some(vec!["f".repeat(64), "e".repeat(64)]),
                run: Some(Run {
                    script_sha256: "a".repeat(64),
                    repeat: 2,
                    of: 4,
                    paired: Some(("golden".to_owned(), "b".repeat(64))),
                    batch: Some("fedcba9876543210".to_owned()),
                }),
                version: VERSION,
                opened: 1_790_000_000_000,
                model: "a-model".to_owned(),
                serving: None,
                claim: None,
                provenance: None,
                head: vec![HeadMessage {
                    role: Role::System,
                    content: "you are the trunk".to_owned(),
                }],
                tools: None,
                template_kwargs: None,
                unsent: None,
                approvals_off: None,
                fork_delivery: None,
                reasoning_effort_default: None,
                instruction_files: None,
                levers: Some(BTreeMap::from([
                    ("fork-asks".to_owned(), "v3".to_owned()),
                    ("tangent-closure".to_owned(), "off".to_owned()),
                ])),
                tool_output: Some(ToolOutput {
                    state: ToolOutputState::Capped,
                    max_lines: Some(2000),
                    max_bytes: Some(51_200),
                }),
                phases: None,
                phase_transitions: None,
                opening_phase: None,
                phase_document: None,
                fork_asks: Some(ForkAsks {
                    name: "v4".to_owned(),
                    digest: Some("0123456789abcdef".to_owned()),
                }),
                notes_in_the_ask: Some(true),
                compaction_persists: Some(true),
                build_commit: Some("a".repeat(40)),
                build_dirty: Some(false),
                carried_from: None,
                carried_source: None,
                cwd: None,
                resumed_from: None,
                worktree_start_sha256: None,
                mcp_servers: None,
                mcp_results: None,
            },
        }
    }

    /// One of every event, in an order the rules that span lines accept.
    #[allow(clippy::too_many_lines)]
    fn every_event() -> Vec<Line> {
        let mut begun = start().event;
        if let Event::SessionStart {
            tools,
            mcp_servers,
            mcp_results,
            ..
        } = &mut begun
        {
            *tools = Some(vec!["mcp__notes__find".to_owned()]);
            *mcp_results = Some("/sessions/one/files".to_owned());
            *mcp_servers = Some(vec![McpServer {
                name: "notes".to_owned(),
                program: Some("notes-mcp".to_owned()),
                program_version: Some("1.2.3".to_owned()),
                offers: Ok(McpTools {
                    names: vec!["mcp__notes__find".to_owned()],
                    titles: vec!["Find a note".to_owned()],
                    sha256: "a".repeat(64),
                    tokens: 412,
                }),
                said: None,
            }]);
        }
        let mut events = vec![
            begun,
            Event::Ask {
                turn: 1,
                text: "say hi".to_owned(),
                scoping: None,
                files: None,
                task: Some("t1".to_owned()),
                resumed: None,
                steer: None,
            },
            Event::Settlement {
                from: State::Awaiting,
                to: State::Turn,
            },
            Event::Request {
                turn: 1,
                lane: Lane::Trunk,
                head_sha256: None,
                fork: None,
                max_tokens: None,
                beside: None,
                sized_tokens: Some(812),
            },
            Event::Delta {
                request: 3,
                piece: Piece::Reasoning("thinking\nabout it".to_owned()),
            },
            Event::Delta {
                request: 3,
                piece: Piece::Text("Hi".to_owned()),
            },
            Event::Refused {
                command: Command::Ask,
                because: Refusal::InFlight,
                during: State::Turn,
            },
            Event::StopAsked { turn: 1 },
            Event::Cancelled {
                request: 3,
                partial: "Hi".to_owned(),
                reasoning: None,
            },
            Event::TurnSettled {
                turn: 1,
                reason: SettleReason::Cancelled,
            },
            Event::Settlement {
                from: State::Turn,
                to: State::Awaiting,
            },
            Event::Ask {
                turn: 2,
                text: "again".to_owned(),
                scoping: None,
                files: None,
                task: None,
                resumed: None,
                steer: None,
            },
            Event::Settlement {
                from: State::Awaiting,
                to: State::Turn,
            },
            Event::Request {
                turn: 2,
                lane: Lane::Trunk,
                head_sha256: None,
                fork: None,
                max_tokens: None,
                beside: None,
                sized_tokens: None,
            },
            Event::RequestFailed {
                request: 13,
                reason: FailReason::Server,
                message: "busy".to_owned(),
                status: Some(503),
                partial: Some(String::new()),
                overflow: None,
            },
            Event::TurnSettled {
                turn: 2,
                reason: SettleReason::Failed,
            },
            Event::Settlement {
                from: State::Turn,
                to: State::Awaiting,
            },
            Event::IdleGap {
                opened_by: 15,
                notice: 120,
                read: 2_400,
                compose: 3_100,
                away: 0,
                blocked: 0,
                ended_by: GapEnd::Ask,
            },
            Event::Ask {
                turn: 3,
                text: "once more".to_owned(),
                scoping: None,
                files: None,
                task: None,
                resumed: None,
                steer: None,
            },
            Event::Settlement {
                from: State::Awaiting,
                to: State::Turn,
            },
            Event::Request {
                turn: 3,
                lane: Lane::Trunk,
                head_sha256: None,
                fork: None,
                max_tokens: None,
                beside: None,
                sized_tokens: None,
            },
            Event::Progress {
                request: 20,
                total: 9276,
                cache: 0,
                processed: 0,
                time_ms: 0,
            },
            Event::Progress {
                request: 20,
                total: 9276,
                cache: 0,
                processed: 9276,
                time_ms: 6086,
            },
            Event::Delta {
                request: 20,
                piece: Piece::Reasoning("weighing it\n".to_owned()),
            },
            Event::Response {
                reasoning_signature: None,
                redacted: None,
                to_request: 20,
                text: "Done.".to_owned(),
                finish_reason: Some("stop".to_owned()),
                reasoning: Some("weighing it\n".to_owned()),
                usage: None,
                capped: None,
                timings: Some(Timings {
                    prompt_n: Some(89),
                    cache_n: Some(0),
                    prompt_ms: Millis::new("297.198"),
                    predicted_n: Some(312),
                    predicted_ms: Millis::new("2591"),
                    draft_n: Some(312),
                    draft_n_accepted: Some(207),
                }),
            },
            Event::TurnSettled {
                turn: 3,
                reason: SettleReason::Final,
            },
            Event::Settlement {
                from: State::Turn,
                to: State::Awaiting,
            },
            Event::Ask {
                turn: 4,
                text: "a very long one".to_owned(),
                scoping: None,
                files: None,
                task: None,
                resumed: None,
                steer: None,
            },
            Event::Settlement {
                from: State::Awaiting,
                to: State::Turn,
            },
            Event::Request {
                turn: 4,
                lane: Lane::Trunk,
                head_sha256: None,
                fork: None,
                max_tokens: None,
                beside: None,
                sized_tokens: None,
            },
            Event::RequestFailed {
                request: 29,
                reason: FailReason::ContextOverflow,
                message: "request (262149 tokens) exceeds the available context size".to_owned(),
                status: Some(400),
                partial: None,
                overflow: Some(Overflow {
                    prompt_tokens: 161_840,
                    window: 163_840,
                    inferred: true,
                }),
            },
            Event::TurnSettled {
                turn: 4,
                reason: SettleReason::Failed,
            },
            Event::Settlement {
                from: State::Turn,
                to: State::Awaiting,
            },
            // v3: a call whose outcome never arrived, written after its
            // request ended -- a `tool_call` cites a request, never ends one.
            // v4: it ran under a session-scoped approval, decided before the
            // line (its `t` is 165).
            Event::ToolCall {
                request: 29,
                turn: 4,
                id: "call-0".to_owned(),
                name: "bash".to_owned(),
                arguments: "{\"command\":\"ls\"}".to_owned(),
                outcome: ToolOutcome::Cancelled,
                argv: None,
                cwd: None,
                confined: None,
                isolation: Some(Isolation::Sandbox),
                network: Some(Network::None),
                exit: None,
                reason: None,
                policy: None,
                stdout: None,
                stderr: None,
                approval: Some(Approval {
                    scope: ApprovalScope::Session,
                    decided_at: Some(160),
                    why: None,
                }),
                files: None,
                shown: None,
                recovered_from: None,
                background: None,
                timeout_ms: None,
            },
        ];
        // v5 (#374): a scoping turn answered and settled `final`, then the
        // one fork of its gap, its interview call, its settling `value`, and
        // the two patches it folded into.
        let asked = events.len() as u64;
        let (request, fork) = (asked + 2, asked + 6);
        events.extend(vec![
            Event::Ask {
                turn: 5,
                text: "what are we building".to_owned(),
                scoping: Some(true),
                // #372: the operator attached a screenshot to the ask.
                files: Some(vec![RecordedFile {
                    path: "files/sketch.png".to_owned(),
                    sha256: "3f1a8e0c5b2d4f6a7e9c1b3d5f7a9c2e4b6d8f0a1c3e5b7d9f1a3c5e7b9d2f4a"
                        .to_owned(),
                    media_type: "image/png".to_owned(),
                    bytes: 48_213,
                }]),
                task: None,
                resumed: None,
                steer: None,
            },
            Event::Settlement {
                from: State::Awaiting,
                to: State::Turn,
            },
            Event::Request {
                turn: 5,
                lane: Lane::Trunk,
                head_sha256: None,
                fork: None,
                max_tokens: None,
                beside: None,
                sized_tokens: None,
            },
            Event::Response {
                reasoning_signature: None,
                redacted: None,
                to_request: request,
                text: "a tracker".to_owned(),
                finish_reason: None,
                reasoning: None,
                timings: None,
                usage: None,
                capped: None,
            },
            Event::TurnSettled {
                turn: 5,
                reason: SettleReason::Final,
            },
            Event::Settlement {
                from: State::Turn,
                to: State::Awaiting,
            },
            Event::Fork {
                after_meditation: None,
                lane: Lane::Interview,
                of_turn: 5,
                at: request,
                why: Warrant::Scoping,
                question: "what did the operator decide".to_owned(),
                view: Some("last:2".to_owned()),
                trigger: Some("turn_end".to_owned()),
                ask: Some("judgment".to_owned()),
                hazard: None,
                cut: None,
                timing: None,
                view_overridden: None,
                prefix_shared: Some(true),
                reserved: Some(212),
                chunk: None,
                // A refutation fork's offered notes (v9, #878).
                offered: Some(vec!["e1".to_owned(), "e2".to_owned()]),
                queued_at: None,
                imperative: None,
                model: None,
            },
            Event::Request {
                turn: 5,
                lane: Lane::Interview,
                head_sha256: None,
                fork: Some(fork),
                max_tokens: Some(4000),
                beside: None,
                sized_tokens: None,
            },
            Event::Response {
                reasoning_signature: None,
                redacted: None,
                to_request: fork + 1,
                text: "{\"decisions\":[]}".to_owned(),
                finish_reason: None,
                reasoning: None,
                timings: None,
                usage: None,
                capped: None,
            },
            Event::ForkSkipped {
                of_turn: 5,
                trigger: "call:document-read:call-9".to_owned(),
                ask: "finding".to_owned(),
                call: None,
                field: None,
                reason: Some(SKIPPED_BACKLOG.to_owned()),
                cut: Some(request),
            },
            Event::ForkShadowed {
                of_turn: 5,
                at: request,
                why: Warrant::Trouble,
                trigger: format!("trouble:{request}"),
                ask: "gotchas".to_owned(),
                question: Some("What went wrong?".to_owned()),
            },
            Event::ForkSettled {
                trailer: None,
                fork,
                outcome: ForkOutcome::Value,
                refused: None,
                pool: None,
                not_run: None,
                not_run_tools: Some(vec!["bash".to_owned()]),
                passed_over: vec![
                    PassedOver {
                        why: "untagged".to_owned(),
                        tag: None,
                        text: "DECISION (confirmed): two tables".to_owned(),
                    },
                    // v36 (#1037): a field the operator-entry guard refused.
                    PassedOver {
                        why: PASSED_OVER_GUARDED.to_owned(),
                        tag: Some("DECISION:".to_owned()),
                        text: "one table".to_owned(),
                    },
                ],
            },
            Event::Patch {
                fork: Some(fork),
                lane: None,
                op: PatchOp::Add,
                entry: PatchEntry {
                    id: "d1".to_owned(),
                    text: "a tracker".to_owned(),
                    category: None,
                    authority: None,
                    kept_from: None,
                    confirms: None,
                    pinned: None,
                },
                supersedes: None,
                tangent: Some("t/1".to_owned()),
                reason: None,
                refuted: None,
                carried: None,
            },
            // The trunk's own (#609): named by its lane, not a fork.
            Event::Patch {
                fork: None,
                lane: Some("self-capture".to_owned()),
                op: PatchOp::Supersede,
                entry: PatchEntry {
                    id: "d2".to_owned(),
                    text: "a tracker for one team".to_owned(),
                    category: Some("scope".to_owned()),
                    authority: Some("observed".to_owned()),
                    kept_from: None,
                    confirms: None,
                    pinned: None,
                },
                supersedes: Some("d1".to_owned()),
                tangent: None,
                reason: Some("the scope narrowed to one team".to_owned()),
                // What showed the claim it voids wrong (v9, #878).
                refuted: Some(Refuted {
                    confidence: 6,
                    because: "the operator said the tracker is the team's".to_owned(),
                    pointer: "log seq 1".to_owned(),
                }),
                carried: None,
            },
            Event::TangentOpen {
                id: "t/1".to_owned(),
                at_turn: 5,
                trunk_messages: 11,
            },
            Event::TangentClose {
                id: "t/1".to_owned(),
                at_turn: 5,
                kept: vec!["d2".to_owned()],
                dropped: Vec::new(),
                parked: Vec::new(),
                prefix_intact: true,
                rolled_back: 0,
            },
            Event::Capture {
                request: 3,
                call: "call-c".to_owned(),
                tool: "update_record".to_owned(),
                outcome: "recorded".to_owned(),
                entries: vec!["r3/call-c".to_owned()],
                why: None,
                fork: None,
                to: None,
                from: None,
            },
            Event::Capture {
                request: 3,
                call: "call-d".to_owned(),
                tool: "update_record".to_owned(),
                outcome: "dropped".to_owned(),
                entries: Vec::new(),
                why: Some("the groundedness gate kept nothing of it".to_owned()),
                fork: Some(7),
                to: None,
                from: None,
            },
            Event::Capture {
                request: 3,
                call: "call-p".to_owned(),
                tool: "propose_phase_transition".to_owned(),
                outcome: "proposed".to_owned(),
                entries: Vec::new(),
                why: None,
                fork: None,
                from: Some("plan".to_owned()),
                to: Some("build".to_owned()),
            },
            Event::PhaseRuled {
                call: Some("call-p".to_owned()),
                choice: "meditation".to_owned(),
                from: Some("plan".to_owned()),
                to: "build".to_owned(),
                phase_document: Some(PhaseDocument {
                    name: "build".to_owned(),
                    digest: "b".repeat(64),
                    transitions: vec![PhaseOption {
                        to: "test".to_owned(),
                        kind: "suggested".to_owned(),
                    }],
                    ground_rules: "Make the change.".to_owned(),
                }),
                by: None,
            },
            // The operator's move alone (#788): no call, `by` operator.
            Event::PhaseRuled {
                call: None,
                by: Some("operator".to_owned()),
                choice: "keep".to_owned(),
                from: Some("build".to_owned()),
                to: "test".to_owned(),
                phase_document: None,
            },
            Event::PhaseProposed {
                by: "model".to_owned(),
                call: Some("call-r".to_owned()),
                from: Some("build".to_owned()),
                to: "test".to_owned(),
                reason: Some("the change is made".to_owned()),
                meditate: None,
                evidence: PhaseEvidence {
                    phase_steps: 12,
                    phase_tokens: 30_000,
                    tokens_since_meditation: 41_000,
                    meditated_by_hand: false,
                },
            },
            Event::PhaseProposed {
                by: "operator".to_owned(),
                call: None,
                from: None,
                to: "test".to_owned(),
                reason: None,
                meditate: Some(true),
                evidence: PhaseEvidence {
                    phase_steps: 0,
                    phase_tokens: 0,
                    tokens_since_meditation: 0,
                    meditated_by_hand: true,
                },
            },
            Event::PhaseAnswered {
                call: "call-s".to_owned(),
                accepted: false,
                reason: Some("the tests do not pass yet".to_owned()),
            },
            Event::PhaseAnswered {
                call: "call-t".to_owned(),
                accepted: true,
                reason: None,
            },
            Event::PhaseStarted {
                phase: "plan".to_owned(),
                phase_document: None,
            },
            Event::TrunkClamped {
                turn: 5,
                window_cap: 23_781,
                cap: 6_144,
                forks: vec!["f/12".to_owned()],
            },
            Event::TrunkWaited {
                turn: 5,
                forks: vec!["f/12".to_owned()],
                wait_ms: 41_200,
                window_cap: 13_480,
                cap: 13_480,
            },
            Event::PhaseStarted {
                phase: "build".to_owned(),
                phase_document: Some(PhaseDocument {
                    name: "build".to_owned(),
                    digest: "b".repeat(64),
                    transitions: Vec::new(),
                    ground_rules: "Make the change.".to_owned(),
                }),
            },
            Event::PhaseRuled {
                call: Some("call-q".to_owned()),
                choice: "stay".to_owned(),
                from: None,
                to: "plan".to_owned(),
                phase_document: None,
                by: None,
            },
            Event::Reminded {
                turn: 5,
                text: "Anything you meant to record?".to_owned(),
            },
            Event::PhaseNoted {
                turn: 5,
                text: "The session is now in the build phase.".to_owned(),
            },
        ]);
        // A request in flight, retried three times (v13, #555): with a
        // `retry-after`, without, and without its images (v60).
        let warm = events.len() as u64;
        events.push(Event::Request {
            turn: 5,
            lane: Lane::Warm,
            head_sha256: None,
            fork: None,
            max_tokens: Some(1),
            beside: None,
            sized_tokens: None,
        });
        events.push(Event::RequestRetried {
            request: warm,
            status: 529,
            retry_after: Some(7),
            attempt: 1,
            wait_ms: 7_000,
            image_refused: None,
        });
        events.push(Event::RequestRetried {
            request: warm,
            status: 429,
            retry_after: None,
            attempt: 2,
            wait_ms: 4_000,
            image_refused: None,
        });
        events.push(Event::RequestRetried {
            request: warm,
            status: 400,
            retry_after: None,
            attempt: 3,
            wait_ms: 0,
            image_refused: Some("a-model is not a multimodal model".to_owned()),
        });
        events.push(Event::MeditationSkipped {
            at_turn: 5,
            reason: MeditationReason::Operator,
            to: Some("build".to_owned()),
        });
        events.push(Event::Grade {
            turn: 5,
            task: "t1".to_owned(),
            attempt: 2,
            attempts: 3,
            right: false,
            timed_out: Some(true),
            check_sha256: "c".repeat(64),
        });
        // v34 (#1031): the shadow's suggestion, rejected; a second shadow at
        // the latest answered trunk request, accepted as the operator's fork.
        let shadow = events
            .iter()
            .position(|event| matches!(event, Event::ForkShadowed { .. }))
            .expect("a shadow") as u64;
        events.push(Event::Suggestion {
            shadow,
            outcome: SuggestionOutcome::Rejected,
            fork: None,
        });
        let answered = events
            .iter()
            .filter_map(|event| match event {
                Event::Response { to_request, .. } => Some(*to_request),
                _ => None,
            })
            .filter(|request| {
                matches!(
                    usize::try_from(*request)
                        .ok()
                        .and_then(|request| events.get(request)),
                    Some(Event::Request {
                        lane: Lane::Trunk,
                        ..
                    })
                )
            })
            .max()
            .expect("an answered trunk request");
        let accepted = events.len() as u64;
        events.extend([
            Event::ForkShadowed {
                of_turn: 5,
                at: answered,
                why: Warrant::Read,
                trigger: "call:document-read:call-9".to_owned(),
                ask: "finding".to_owned(),
                question: Some("What did the read find?".to_owned()),
            },
            Event::Fork {
                after_meditation: None,
                lane: Lane::Interview,
                of_turn: 5,
                at: answered,
                why: Warrant::Operator,
                question: "what did the read find".to_owned(),
                view: None,
                trigger: Some("operator".to_owned()),
                ask: Some("finding".to_owned()),
                hazard: None,
                cut: None,
                timing: None,
                view_overridden: None,
                prefix_shared: None,
                reserved: None,
                chunk: None,
                offered: None,
                queued_at: None,
                imperative: None,
                model: None,
            },
            Event::ForkSettled {
                trailer: None,
                fork: accepted + 1,
                outcome: ForkOutcome::Decline,
                refused: None,
                pool: None,
                not_run: None,
                not_run_tools: Some(Vec::new()),
                passed_over: Vec::new(),
            },
            Event::Suggestion {
                shadow: accepted,
                outcome: SuggestionOutcome::Accepted,
                fork: Some(accepted + 1),
            },
        ]);
        // v35 (#1030): a call that ran, kept from as the operator's entry,
        // and wrapped with that span.
        let ran = events.len() as u64;
        let call = events
            .iter()
            .find_map(|event| match event {
                Event::ToolCall { .. } => Some(event.clone()),
                _ => None,
            })
            .expect("a call");
        let Event::ToolCall {
            request,
            turn,
            name,
            arguments,
            argv,
            cwd,
            confined,
            isolation,
            network,
            approval,
            ..
        } = call
        else {
            unreachable!("a call");
        };
        events.extend([
            Event::ToolCall {
                request,
                turn,
                id: "call-w".to_owned(),
                name,
                arguments,
                outcome: ToolOutcome::Ran,
                argv: argv
                    .or_else(|| Some(vec!["bash".to_owned(), "-c".to_owned(), "ls".to_owned()])),
                cwd: cwd.or_else(|| Some("~/git/x".to_owned())),
                confined: confined
                    .or_else(|| Some(vec!["bash".to_owned(), "-c".to_owned(), "ls".to_owned()])),
                isolation,
                network,
                exit: Some(0),
                reason: None,
                policy: None,
                stdout: Some(Output {
                    text: "port 5182 is free\nand more\n".to_owned(),
                    bytes: 27,
                }),
                stderr: Some(Output {
                    text: String::new(),
                    bytes: 0,
                }),
                approval,
                files: None,
                shown: Some("port 5182 is free\nand more\n".to_owned()),
                recovered_from: None,
                background: None,
                timeout_ms: None,
            },
            Event::Patch {
                fork: None,
                lane: Some(crate::object::OPERATOR.to_owned()),
                op: PatchOp::Add,
                entry: PatchEntry {
                    id: "operator-w".to_owned(),
                    text: "port 5182 is free".to_owned(),
                    category: None,
                    authority: Some(OPERATOR_AUTHORITY.to_owned()),
                    kept_from: None,
                    confirms: None,
                    pinned: None,
                },
                supersedes: None,
                tangent: None,
                reason: None,
                refuted: None,
                carried: None,
            },
            // v36 (#1037): the operator's reason for the wrap, before it.
            Event::OperatorNote {
                command: Command::Wrap,
                note: "the full listing is noise".to_owned(),
            },
            Event::WrapAccepted {
                call: ran,
                from: ran,
                entry: Some("operator-w".to_owned()),
            },
            Event::Wrapped {
                turn,
                call: ran,
                from: ran,
                entry: Some("operator-w".to_owned()),
                text: "port 5182 is free".to_owned(),
                bytes_before: 27,
                bytes_after: 17,
                prefix_before: "a".repeat(64),
                prefix_after: "b".repeat(64),
                tail_tokens: 9,
            },
        ]);
        // v40 (#1050): another call that ran, wrapped with no span: nothing
        // kept, Qwen Code's cleared stub in its place.
        let cleared = events.len() as u64;
        let mut again = events[usize::try_from(ran).expect("an index")].clone();
        if let Event::ToolCall { id, .. } = &mut again {
            "call-c".clone_into(id);
        }
        events.extend([
            again,
            Event::WrapAccepted {
                call: cleared,
                from: cleared,
                entry: None,
            },
            Event::Wrapped {
                turn,
                call: cleared,
                from: cleared,
                entry: None,
                text: crate::dogma::compaction::QWEN_CODE_CLEARED.to_owned(),
                bytes_before: 27,
                bytes_after: 33,
                prefix_before: "c".repeat(64),
                prefix_after: "d".repeat(64),
                tail_tokens: 9,
            },
        ]);
        // v48 (audit 7): the operator's fork, queued while a turn ran.
        events.push(Event::ForkQueued {
            question: "why 5182?".to_owned(),
        });
        // v52: the operator's pin.
        events.push(Event::Patch {
            fork: None,
            lane: Some(crate::object::OPERATOR.to_owned()),
            op: PatchOp::Add,
            entry: PatchEntry {
                id: "user-pin-7".to_owned(),
                text: "The port is 5182.\nNever 5173.".to_owned(),
                category: None,
                authority: Some(OPERATOR_AUTHORITY.to_owned()),
                kept_from: None,
                confirms: None,
                pinned: Some(true),
            },
            supersedes: None,
            tangent: None,
            reason: None,
            refuted: None,
            carried: None,
        });
        // v54 (#1182): another model, and a fork that the one before it
        // answers. v57: another effort, which turn 6's request is refused.
        let settled = usize::try_from(accepted).expect("an index") + 1;
        let [mut fork, mut settled] = [settled, settled + 1].map(|at| events[at].clone());
        if let (Event::Fork { model, .. }, Event::ForkSettled { fork: of, .. }) =
            (&mut fork, &mut settled)
        {
            *model = Some("a-model".to_owned());
            *of = events.len() as u64 + 2;
        }
        events.extend([
            Event::ModelChanged {
                from: "a-model".to_owned(),
                to: "another-model".to_owned(),
                window: 32_768,
                window_by: "reported".to_owned(),
            },
            Event::EffortChanged {
                from: None,
                to: Some("high".to_owned()),
                request: None,
                said: None,
            },
            fork,
            settled,
        ]);
        // v53: what the operator said while turn 6 ran, the second message
        // taken back: the first is turn 7's ask, and the third joins it.
        let asked = events.len() as u64;
        let ask = |turn, text: &str, steer| Event::Ask {
            turn,
            text: text.to_owned(),
            scoping: None,
            files: None,
            task: None,
            resumed: None,
            steer,
        };
        let steer = |text: &str, files| Event::Steer {
            turn: 6,
            text: text.to_owned(),
            files,
        };
        let sketch = RecordedFile {
            path: "files/sketch.png".to_owned(),
            sha256: "e".repeat(64),
            media_type: "image/png".to_owned(),
            bytes: 48_213,
        };
        events.extend(vec![
            ask(6, "start it", None),
            Event::Settlement {
                from: State::Awaiting,
                to: State::Turn,
            },
            Event::Request {
                turn: 6,
                lane: Lane::Trunk,
                head_sha256: None,
                fork: None,
                max_tokens: None,
                beside: None,
                sized_tokens: None,
            },
            steer("use pnpm", None),
            steer("never mind", None),
            steer("as drawn here", Some(vec![sketch])),
            Event::SteerReturned { steer: asked + 4 },
            Event::Response {
                reasoning_signature: None,
                redacted: None,
                to_request: asked + 2,
                text: "started".to_owned(),
                finish_reason: None,
                reasoning: None,
                timings: None,
                usage: None,
                capped: None,
            },
            Event::TurnSettled {
                turn: 6,
                reason: SettleReason::Final,
            },
            Event::Settlement {
                from: State::Turn,
                to: State::Awaiting,
            },
            ask(7, "use pnpm", Some(asked + 3)),
            Event::Settlement {
                from: State::Awaiting,
                to: State::Turn,
            },
            Event::Steered {
                turn: 7,
                steer: asked + 5,
            },
        ]);
        events.push(Event::EffortChanged {
            from: Some("high".to_owned()),
            to: None,
            request: Some(asked + 2),
            said: Some("Unexpected reasoning effort high.".to_owned()),
        });
        // Three commands of the operator's, one that exited, one that
        // ran for too long, and one they stopped, and the note that tells of
        // the first.
        let ran = events.len() as u64;
        let shell = |command: &str| Event::Shell {
            command: command.to_owned(),
            cwd: "~/projects/my-app".to_owned(),
            isolation: Isolation::Sandbox,
            network: Network::None,
        };
        let ended = |shell, outcome, exit, timeout_ms, files| Event::ShellEnded {
            shell,
            outcome,
            exit,
            timeout_ms,
            shown: "3 failed\n".to_owned(),
            files,
        };
        let whole = RecordedFile {
            path: "files/output.txt".to_owned(),
            sha256: "f".repeat(64),
            media_type: "text/plain".to_owned(),
            bytes: 90_112,
        };
        events.extend([
            shell("npm test"),
            shell("npm run dev"),
            shell("sleep 60"),
            ended(ran, ShellOutcome::Exited, Some(1), None, Some(vec![whole])),
            ended(ran + 1, ShellOutcome::TimedOut, None, Some(120_000), None),
            ended(ran + 2, ShellOutcome::Stopped, None, None, None),
            Event::Notice {
                turn: 7,
                text: "The user ran `npm test`.".to_owned(),
                shell: Some(ran),
            },
            Event::McpEnded {
                server: "notes".to_owned(),
                exit: Some(3),
                said: Some("The disk is full.".to_owned()),
            },
        ]);
        // v59 (#1180): a call that waited for the files; the ones that turn 6
        // changed; and turn 7 stopped, then taken back, but for the commands and the
        // end of the server.
        events.extend([
            Event::FilesAwaited {
                request: asked + 11,
                call: "call-7".to_owned(),
                wait_ms: Some(4_012),
            },
            Event::FilesChanged {
                turn: 6,
                changes: vec![ChangedFile {
                    path: "docs/page.md".to_owned(),
                    change: Some(FileChange::New),
                    added: Some(61),
                    removed: Some(0),
                    by_command: Some(true),
                }],
                more: Some(12),
                lines_sha256: Some("a".repeat(64)),
            },
            Event::TurnSettled {
                turn: 7,
                reason: SettleReason::Cancelled,
            },
            Event::Settlement {
                from: State::Turn,
                to: State::Awaiting,
            },
            Event::TurnUndone {
                turn: 7,
                from: asked + 10,
                stays: (ran..ran + 6).chain([ran + 7, ran + 9]).collect(),
                stopped: vec!["npm run dev".to_owned()],
                files: Box::new(UndoneFiles {
                    back: vec!["docs/page.md".to_owned()],
                    back_more: Some(11),
                    left: vec![LeftFile {
                        path: "src/page.ts".to_owned(),
                        why: Some(FileStays::ChangedSince),
                    }],
                    left_more: Some(1),
                    commit: Some("b".repeat(40)),
                    kept_in: Some("~/recording/undone-1-2".to_owned()),
                    all_stay: None,
                }),
            },
        ]);
        events
            .into_iter()
            .enumerate()
            .map(|(seq, event)| Line {
                seq: seq as u64,
                t: seq as u64 * 5,
                event,
            })
            .collect()
    }

    /// Whether `value` is what `holds` says a key holds.
    fn written_as(holds: Holds, value: &Value) -> bool {
        match (holds, value) {
            (Holds::Count | Holds::Millis, Value::Integer(n)) => *n >= 0,
            (Holds::Version, Value::Integer(n)) => READS.contains(n),
            (Holds::Millis, Value::Decimal(d)) => !d.as_str().starts_with('-'),
            (
                Holds::Timings
                | Holds::Usage
                | Holds::Serving
                | Holds::Run
                | Holds::CarriedFrom
                | Holds::ResumedFrom
                | Holds::TemplateKwargs
                | Holds::Unsent
                | Holds::PhaseMove
                | Holds::PhaseDocument
                | Holds::ToolCallPiece
                | Holds::Approval
                | Holds::Entry
                | Holds::Refuted,
                Value::Object(object),
            ) => {
                let declared = object_fields(holds).expect("an object holder");
                object.iter().all(|(key, value)| {
                    declared
                        .iter()
                        .find(|f| f.key == key)
                        .is_some_and(|f| written_as(f.holds, value))
                }) && declared
                    .iter()
                    .all(|f| !f.required || object.contains_key(f.key))
            }
            (Holds::Text, Value::String(_)) | (Holds::Flag, Value::Boolean(_)) => true,
            // A phase with no moves lists none: the one list that may be
            // empty.
            (Holds::PhaseOptions, Value::Array(entries)) => {
                entries.iter().all(|entry| match entry {
                    Value::Object(entry) => {
                        entry
                            .keys()
                            .all(|key| PHASE_OPTION.iter().any(|f| f.key == key))
                            && PHASE_OPTION.iter().all(|f| entry.contains_key(f.key))
                            && entry
                                .values()
                                .all(|value| matches!(value, Value::String(_)))
                    }
                    _ => false,
                })
            }
            (Holds::Digest, Value::String(digest)) => is_a_digest(digest),
            (Holds::WorkingDirectory, Value::String(cwd)) => is_a_working_directory(cwd),
            (Holds::Counts, Value::Array(counts)) => {
                !counts.is_empty() && counts.iter().all(|n| written_as(Holds::Count, n))
            }
            (
                Holds::Files
                | Holds::ChangedFiles
                | Holds::LeftFiles
                | Holds::Served
                | Holds::DeliveredLines
                | Holds::RecalledItems
                | Holds::OperatorChanges
                | Holds::PassedOverRegions
                | Holds::PhaseMoves
                | Holds::InstructionFiles
                | Holds::McpServers,
                Value::Array(entries),
            ) => {
                let declared = object_fields(holds).expect("a list of objects");
                // A turn can have changed no file.
                (!entries.is_empty() || holds == Holds::ChangedFiles)
                    && entries.iter().all(|entry| match entry {
                        Value::Object(entry) => {
                            entry.iter().all(|(key, value)| {
                                declared
                                    .iter()
                                    .find(|f| f.key == key)
                                    .is_some_and(|f| written_as(f.holds, value))
                            }) && declared
                                .iter()
                                .all(|f| !f.required || entry.contains_key(f.key))
                        }
                        _ => false,
                    })
            }
            (Holds::Strings, Value::Array(items)) => {
                items.iter().all(|item| matches!(item, Value::String(_)))
            }
            (Holds::Words, Value::Object(words)) => {
                words.values().all(|word| matches!(word, Value::String(_)))
            }
            (Holds::Tag(tags), Value::String(tag)) => tags.tags().contains(&tag.as_str()),
            (Holds::Head, Value::Array(messages)) => messages.iter().all(|m| match m {
                Value::Object(message) => {
                    message.len() == 2
                        && matches!(message.get("content"), Some(Value::String(_)))
                        && message
                            .get("role")
                            .is_some_and(|r| written_as(Holds::Tag(Tags::Role), r))
                }
                _ => false,
            }),
            _ => false,
        }
    }

    /// Every line the schema is pinned against: [`every_event`], and every
    /// valid fixture -- which is where the optional keys go missing.
    fn corpus() -> Vec<Line> {
        let mut lines = every_event();
        let valid =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("formats/log/fixtures/valid");
        let mut files: Vec<_> = std::fs::read_dir(&valid)
            .expect("the valid fixtures")
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|e| e == "jsonl"))
            .collect();
        files.sort();
        assert!(
            !files.is_empty(),
            "no valid fixture to pin the schema against"
        );
        for file in files {
            let text = std::fs::read_to_string(&file).expect("a fixture reads");
            lines.extend(parse(&text).unwrap_or_else(|e| panic!("{}: {e}", file.display())));
        }
        lines
    }

    /// THE SCHEMA IS WHAT THE WRITER WRITES, BOTH WAYS. [`schema`] is read by
    /// the reader's key check and by the TypeScript bindings, so a wrong row is
    /// a reader that accepts a key nothing writes, or an SPA typed against a
    /// shape no log has. Pinned against [`to_value`] over [`corpus`]:
    ///
    /// * the keys written for a kind are exactly the keys declared for it --
    ///   a declared key nothing writes is a key the reader would accept;
    /// * a required key is always written, and an optional one is left out
    ///   somewhere -- or the bindings mark it optional for nothing;
    /// * each value is the type declared, and a tag key's vocabulary is the
    ///   one the READER reads it with: every tag of the declared vocabulary
    ///   parses in its place, and a tag only another vocabulary has does not
    ///   (vocabularies share tags, so membership alone cannot tell them apart;
    ///   found by #144's review).
    #[test]
    fn the_schema_is_what_every_kind_writes() {
        let mut written: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
        let mut omitted: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        let (mut nested_written, mut nested_omitted) = (BTreeSet::new(), BTreeSet::new());
        for line in corpus() {
            let Value::Object(object) = to_value(&line) else {
                panic!("a line is an object");
            };
            let kind = Kind::from_tag(match object.get("kind") {
                Some(Value::String(k)) => k,
                _ => panic!("a line names its kind"),
            })
            .expect("a known kind");
            let fields = schema(kind);
            for (key, value) in &object {
                if COMMON.contains(&key.as_str()) {
                    continue;
                }
                let field = fields.iter().find(|f| f.key == key).unwrap_or_else(|| {
                    panic!(
                        "`{}` writes `{key}`, which its schema does not declare",
                        kind.tag()
                    )
                });
                assert!(
                    written_as(field.holds, value),
                    "`{}`'s `{key}` is written as {value:?}, which is not {:?}",
                    kind.tag(),
                    field.holds
                );
                if let Holds::Tag(tags) = field.holds {
                    the_reader_reads_it_as(&object, key, tags);
                }
                // Into a nested object: its keys, one level down, get the
                // same written-somewhere, omitted-somewhere pin.
                // A list of objects (`files`, v4) gets the same pin, entry by
                // entry.
                let inners = objects_in(value);
                if let Some(inner_fields) = object_fields(field.holds) {
                    for inner in inners {
                        for nested in inner_fields {
                            if inner.contains_key(nested.key) {
                                nested_written.insert((field.key, nested.key));
                            } else {
                                nested_omitted.insert((field.key, nested.key));
                            }
                        }
                    }
                }
                written.entry(kind.tag()).or_default().insert(key.clone());
            }
            for field in fields {
                if !object.contains_key(field.key) {
                    assert!(
                        !field.required,
                        "`{}` declares `{}` required and did not write it",
                        kind.tag(),
                        field.key
                    );
                    omitted.entry(kind.tag()).or_default().insert(field.key);
                }
            }
        }
        for kind in Kind::ALL {
            let declared: BTreeSet<String> =
                schema(*kind).iter().map(|f| f.key.to_owned()).collect();
            assert_eq!(
                written.get(kind.tag()).cloned().unwrap_or_default(),
                declared,
                "`{}`: the keys written are not the keys declared",
                kind.tag()
            );
            for field in schema(*kind).iter().filter(|f| !f.required) {
                assert!(
                    omitted
                        .get(kind.tag())
                        .is_some_and(|o| o.contains(field.key)),
                    "`{}` declares `{}` optional and every line writes it",
                    kind.tag(),
                    field.key
                );
            }
            for key in exactly_one(*kind) {
                assert!(
                    schema(*kind).iter().any(|f| f.key == *key && !f.required),
                    "`{}`: `exactly_one` names `{key}`, which is not an optional key",
                    kind.tag()
                );
            }
            for key in at_most_one(*kind) {
                assert!(
                    schema(*kind).iter().any(|f| f.key == *key && !f.required),
                    "`{}`: `at_most_one` names `{key}`, which is not an optional key",
                    kind.tag()
                );
            }
            for key in all_or_none(*kind) {
                assert!(
                    schema(*kind).iter().any(|f| f.key == *key && !f.required),
                    "`{}`: `all_or_none` names `{key}`, which is not an optional key",
                    kind.tag()
                );
            }
        }
        every_nested_key_is_written_and_omitted_as_declared(&nested_written, &nested_omitted);
    }

    /// The objects a value holds: itself, if it is one; each entry, if it is
    /// a list of them (`files`, v4); none otherwise.
    fn objects_in(value: &Value) -> Vec<&BTreeMap<String, Value>> {
        match value {
            Value::Object(inner) => vec![inner],
            Value::Array(items) => items
                .iter()
                .filter_map(|item| match item {
                    Value::Object(inner) => Some(inner),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The nested half of [`the_schema_is_what_every_kind_writes`]: every key
    /// of every object holder is written somewhere, and is left out
    /// somewhere exactly when it is optional.
    fn every_nested_key_is_written_and_omitted_as_declared(
        nested_written: &BTreeSet<(&str, &str)>,
        nested_omitted: &BTreeSet<(&str, &str)>,
    ) {
        for (outer, inner_fields) in [
            ("timings", TIMINGS),
            ("usage", USAGE),
            ("serving", SERVING),
            ("run", RUN),
            ("carried_from", CARRIED_FROM),
            ("resumed_from", RESUMED_FROM),
            ("template_kwargs", TEMPLATE_KWARGS),
            ("unsent", UNSENT),
            ("phase", PHASE_MOVE),
            ("phase_transitions", PHASE_MOVE),
            ("phase_document", PHASE_DOCUMENT),
            ("instruction_files", INSTRUCTION_FILE),
            ("mcp_servers", MCP_SERVER),
            ("lines", DELIVERED_LINE),
            ("items", RECALLED_ITEM),
            ("operator_changes", OPERATOR_CHANGE),
            ("tool_call", TOOL_CALL_PIECE),
            ("approval", APPROVAL),
            ("files", RECORDED_FILE),
            ("changes", CHANGED_FILE),
            ("left", LEFT_FILE),
            ("served", SERVED_FIELD),
        ] {
            for inner in inner_fields {
                let read_only = READ_ONLY
                    .iter()
                    .any(|(holder, key, _)| *holder == outer && *key == inner.key);
                assert!(
                    nested_written.contains(&(outer, inner.key)) != read_only,
                    "`{outer}.{}` is {}",
                    inner.key,
                    if read_only {
                        "read-only and a line writes it"
                    } else {
                        "declared and no line writes it"
                    }
                );
                assert_eq!(
                    nested_omitted.contains(&(outer, inner.key)),
                    !inner.required,
                    "`{outer}.{}`: declared {}, and {}",
                    inner.key,
                    if inner.required {
                        "required"
                    } else {
                        "optional"
                    },
                    if inner.required {
                        "a line leaves it out"
                    } else {
                        "every line writes it"
                    }
                );
            }
        }
    }

    /// A line nested far past the depth limit is refused by its depth, with
    /// or without a line break after it and whether or not it is closed. It
    /// reaches neither recursive reader, where it would run out of stack.
    #[test]
    fn a_line_nested_past_the_depth_limit_is_refused_by_its_depth() {
        let open = format!("{{\"a\":{}", "[".repeat(100_000));
        let closed = format!("{open}{}}}", "]".repeat(100_000));
        for text in [open.clone(), format!("{open}\n"), format!("{closed}\n")] {
            let refused = read(&text).expect_err("too deep");
            assert_eq!(refused.line, 1);
            assert!(refused.why.contains("100001 deep"), "{}", refused.why);
        }
        let mut cut = open.into_bytes();
        cut.push(0xC3);
        assert!(decode(&cut).is_err());
    }

    /// A LOG CUT INSIDE A CHARACTER (#230): the bytes of a torn write that
    /// ends mid-sequence read up to the cut, and the tail is set aside; the
    /// same partial byte after a COMPLETE event is not a torn write and stays
    /// a refusal, as does invalid UTF-8 anywhere else.
    #[test]
    fn a_log_cut_inside_a_character_is_a_torn_write_and_nothing_else_is() {
        let head = "{\"head\":[{\"content\":\"x\",\"role\":\"system\"}],\"kind\":\"session.start\",\"model\":\"m\",\"opened\":1,\"seq\":0,\"t\":0,\"version\":0}\n";
        let mut cut = head.as_bytes().to_vec();
        cut.extend_from_slice(b"{\"kind\":\"ask\",\"seq\":1,\"t\":5,\"text\":\"caf\xc3");
        let text = decode(&cut).expect("a write cut inside a character decodes to the cut");
        let read = read(text).expect("and reads through its last complete event");
        assert_eq!((read.lines.len(), read.torn), (1, 1));

        let mut after_an_event = head.as_bytes().to_vec();
        after_an_event.push(0xc3);
        assert!(
            decode(&after_an_event).is_err(),
            "a partial byte after a complete event"
        );

        // A partial byte where no text can stand -- after a number, a brace,
        // a closing quote, an escape's backslash, inside `\u`, or inside
        // `true` -- is no torn write, whatever the bytes before it.
        for after in [
            &b"{\"kind\":\"ask\",\"seq\":9,\"t\":4"[..],
            b"{\"kind\":\"ask\",\"seq\":9,\"t\":",
            b"{",
            b"{\"kind\":\"ask\",\"x\":tr",
            b"{\"kind\":\"ask\",\"text\":\"caf\"",
            b"{\"kind\":\"ask\",\"text\":\"\\",
            b"{\"kind\":\"ask\",\"text\":\"\\u00",
        ] {
            let mut bytes = head.as_bytes().to_vec();
            bytes.extend_from_slice(after);
            bytes.push(0xc3);
            assert!(
                decode(&bytes).is_err(),
                "a cut character after {:?}",
                String::from_utf8_lossy(after)
            );
        }
        // And inside a key, or two bytes of three, it is one.
        for inside in [&b"{\"te\xc3"[..], b"{\"kind\":\"ask\",\"text\":\"\xe6\x97"] {
            let mut bytes = head.as_bytes().to_vec();
            bytes.extend_from_slice(inside);
            assert!(
                decode(&bytes).is_ok(),
                "a cut inside {:?}",
                String::from_utf8_lossy(inside)
            );
        }

        let mut in_the_middle = head.as_bytes().to_vec();
        in_the_middle.extend_from_slice(b"{\"kind\":\"ask\",\"text\":\"\xc3\n");
        assert!(
            decode(&in_the_middle).is_err(),
            "invalid UTF-8 before the last line break"
        );
    }

    /// `exactly_one` IS WHAT THE READER ENFORCES: for every line that writes
    /// one optional text key of its kind, adding another is refused exactly
    /// when the two are declared exclusive. An exclusivity the bindings drop
    /// is a union that admits a line the reader refuses.
    #[test]
    fn exclusive_keys_are_the_ones_the_reader_refuses_together() {
        let mut probed = 0;
        for line in corpus() {
            let Value::Object(object) = to_value(&line) else {
                panic!("a line is an object");
            };
            let Some(Value::String(tag)) = object.get("kind") else {
                panic!("a line names its kind");
            };
            let kind = Kind::from_tag(tag).expect("a known kind");
            let optional_text: Vec<&str> = schema(kind)
                .iter()
                .filter(|f| !f.required && f.holds == Holds::Text)
                .map(|f| f.key)
                .collect();
            for present in optional_text.iter().filter(|k| object.contains_key(**k)) {
                for absent in optional_text.iter().filter(|k| !object.contains_key(**k)) {
                    // A claim's two forms are the reader's other refusal
                    // ([`Fields::claimed_engine`], v7): `served` or the older
                    // keys, never both.
                    // Without a claim, `engine_build` alone is part of a claim
                    // that is not there; beside `served` it is the other form.
                    if ["engine_build"].contains(absent) {
                        continue;
                    }
                    // A key of an all-or-none set, added alone, is the
                    // reader's `all_or_none` refusal, not an exclusivity.
                    if all_or_none(kind).contains(absent) {
                        continue;
                    }
                    // A patch names the entry it replaces exactly when its
                    // `op` is `supersede`: the reader's op rule, not the key
                    // beside it.
                    if kind == Kind::Patch && *absent == "supersedes" {
                        continue;
                    }
                    // A patch says why only on a `supersede` or a `retire`
                    // (v8, #812): the reader's op rule again.
                    if kind == Kind::Patch && *absent == "reason" {
                        continue;
                    }
                    // A fork names why it was never sent exactly when it
                    // settled `refused` (v7, #406): the reader's outcome
                    // rule, not the key beside it.
                    if kind == Kind::ForkSettled && *absent == "refused" {
                        continue;
                    }
                    // A background job is a `bash` call's that `ran` (v7,
                    // #614): the reader's name and outcome rule.
                    if kind == Kind::ToolCall && *absent == "background" {
                        continue;
                    }
                    // A skipped fork names `call` and `field`, or `reason`
                    // and `cut` (v8, #822): the reader's shape rule.
                    if kind == Kind::ForkSkipped
                        && ["call", "field", "reason", "cut"].contains(absent)
                    {
                        continue;
                    }
                    // A phase ruling's `by` is `model` or `operator` (v8,
                    // #788): the reader's value rule.
                    if kind == Kind::PhaseRuled && *absent == "by" {
                        continue;
                    }
                    // A start row's `sampler_pins` is `none` (v11, #555): the
                    // reader's value rule.
                    if kind == Kind::SessionStart && *absent == "sampler_pins" {
                        continue;
                    }
                    // The folder for what the tools of MCP servers returned
                    // comes with the servers (v60, #1184): the reader's
                    // pairing again.
                    if kind == Kind::SessionStart && *absent == "mcp_results" {
                        continue;
                    }
                    // A stream's text comes with its byte count: added alone,
                    // it is that pairing's refusal, not an exclusivity -- met
                    // by a call that ran no command (the standard tools),
                    // which writes `shown` and no stream.
                    if kind == Kind::ToolCall && ["stdout", "stderr"].contains(absent) {
                        continue;
                    }
                    // A key of an exactly-one set beside a line that already
                    // carries another of it is that rule's refusal, whatever
                    // key `present` is.
                    if exactly_one(kind).contains(absent) && !exactly_one(kind).contains(present) {
                        continue;
                    }
                    // A build's commit is 40 hex digits with its dirty flag
                    // beside it (#757): that rule's refusal, not an
                    // exclusivity.
                    if kind == Kind::SessionStart && *absent == "build_commit" {
                        continue;
                    }
                    let mut both = object.clone();
                    both.insert((*absent).to_owned(), Value::String("x".to_owned()));
                    // Probed in this version's spelling (#583).
                    if both.contains_key("version") {
                        both.insert("version".to_owned(), Value::Integer(VERSION));
                    }
                    let mut rendered = String::new();
                    json::render(&Value::Object(both), &mut rendered);
                    let refused = self::line(&rendered).is_err();
                    let exclusive =
                        exactly_one(kind).contains(present) && exactly_one(kind).contains(absent);
                    assert_eq!(
                        refused,
                        exclusive,
                        "`{}` with both `{present}` and `{absent}`: the reader {} it, and \
                         `exactly_one` says they are{} exclusive",
                        kind.tag(),
                        if refused { "refuses" } else { "accepts" },
                        if exclusive { "" } else { " not" }
                    );
                    probed += 1;
                }
            }
        }
        assert!(probed > 0, "no pair of optional keys was probed");
    }

    /// `key` in `object` is read with `tags`: each of its tags parses there,
    /// and a tag only another vocabulary carries does not.
    ///
    /// A `tool_call`'s `outcome` decides which other keys the line carries
    /// ([`outcome_keys`]), so no one line accepts all four outcomes: there, a
    /// tag counts as read when the refusal is the outcome's keys rule, which
    /// runs only once the tag has parsed as a [`ToolOutcome`] (v3). Likewise
    /// `unrecorded` in `isolation` beside a `confined` is refused by the
    /// confinement rule, which runs only once the tag has parsed; so is a
    /// `policy` beside an `isolation` that names no profile, or none beside
    /// one that does (ruled at #299, 5976386318 point 6); and a
    /// `bash` refusal's `reason` decides its `argv`
    /// ([`argv_if_it_parsed`]), which runs only once the reason has parsed;
    /// a `request.failed` carries a context overflow's sizes only under that
    /// reason (v7, #616); and a `shell.ended`'s `outcome` decides whether it
    /// carries an `exit` or a `timeout_ms`.
    fn the_reader_reads_it_as(object: &BTreeMap<String, Value>, key: &str, tags: Tags) {
        let with = |tag: &str| {
            let mut changed = object.clone();
            changed.insert(key.to_owned(), Value::String(tag.to_owned()));
            // A tag is probed in this version's spelling (#583): a start
            // line taken from an older fixture is read as this version's.
            if changed.contains_key("version") {
                changed.insert("version".to_owned(), Value::Integer(VERSION));
            }
            let mut rendered = String::new();
            json::render(&Value::Object(changed), &mut rendered);
            line(&rendered).map_or_else(
                |why| {
                    (tags == Tags::ToolOutcome && why.contains("whose outcome is"))
                        || (tags == Tags::Isolation
                            && (why.contains("`isolation` is `unrecorded` carries `confined`")
                                || why.contains("carries no `confined`")
                                || why.contains("carries `policy` under no profile")
                                || why.contains("carries no `policy`")))
                        || (tags == Tags::ToolRefusal && why.contains("a `bash` call refused"))
                        || (tags == Tags::PatchOp
                            && (why.contains("`supersedes`")
                                || why.contains("a `pinned` entry")
                                || why.contains("is `carried`")))
                        || (tags == Tags::ForkOutcome
                            && why.contains("exactly when it settled `refused`"))
                        || (tags == Tags::MeditationReason
                            && why.contains("a `window` meditation names"))
                        || (tags == Tags::FailReason
                            && why.contains("carries a context overflow's sizes"))
                        || (tags == Tags::ToolOutputState
                            && why.contains("`tool_output` is `keep` and carries a limit"))
                        || (tags == Tags::ShellOutcome
                            && why.contains("is carried exactly by one that ended"))
                },
                |_| true,
            )
        };
        let own = tags.tags();
        for tag in &own {
            assert!(
                with(tag),
                "`{key}` declared {} and `{tag}` is refused there",
                tags.name()
            );
        }
        for other in Tags::ALL.iter().filter(|t| **t != tags) {
            for tag in other.tags().into_iter().filter(|t| !own.contains(t)) {
                assert!(
                    !with(tag),
                    "`{key}` declared {} and accepts `{tag}`, which only {} has",
                    tags.name(),
                    other.name()
                );
            }
        }
    }

    /// `request.failed.message` IS PROSE (ruled on #140): the typed `reason`
    /// is the vocabulary, the message is diagnostic text, and nothing here
    /// reads it as anything else. Two fixtures identical but for the message
    /// -- empty, and a paragraph -- parse to the same lines and project to the
    /// same value, `message` aside.
    #[test]
    fn a_failures_message_is_read_as_nothing_but_prose() {
        let valid =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("formats/log/fixtures/valid");
        let read = |name: &str| {
            std::fs::read_to_string(valid.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
        };
        let empty = read("a-failure-whose-message-is-empty.jsonl");
        let paragraph = read("a-failure-whose-message-is-a-paragraph.jsonl");

        let without_message = |text: &str| -> Vec<Line> {
            parse(text)
                .expect("a valid fixture")
                .into_iter()
                .map(|mut line| {
                    if let Event::RequestFailed { message, .. } = &mut line.event {
                        message.clear();
                    }
                    line
                })
                .collect()
        };
        let (a, b) = (without_message(&empty), without_message(&paragraph));
        assert!(
            a.iter()
                .any(|l| matches!(l.event, Event::RequestFailed { .. })),
            "the fixtures carry a `request.failed`, or this proves nothing"
        );
        assert_eq!(a, b, "the two logs differ in more than a failure's message");
        // The MESSAGES differ, one of them empty -- not merely the files: two
        // files differing in whitespace would let a projection that reads the
        // message pass unseen (#147's review).
        let messages = |text: &str| -> Vec<String> {
            parse(text)
                .expect("a valid fixture")
                .into_iter()
                .filter_map(|line| match line.event {
                    Event::RequestFailed { message, .. } => Some(message),
                    _ => None,
                })
                .collect()
        };
        let (quiet, spoken) = (messages(&empty), messages(&paragraph));
        assert!(
            quiet.iter().all(String::is_empty) && spoken.iter().all(|m| !m.is_empty()),
            "one fixture's messages are empty and the other's are prose: {quiet:?} / {spoken:?}"
        );

        let projected_without_message = |text: &str| -> Value {
            let Value::Object(mut read) = project(text).expect("a valid fixture projects") else {
                panic!("a log projects to an object");
            };
            let Some(Value::Array(lines)) = read.remove("events") else {
                panic!("a log's projection carries its events");
            };
            Value::Array(
                lines
                    .into_iter()
                    .map(|line| match line {
                        Value::Object(mut object) => {
                            if matches!(object.get("kind"), Some(Value::String(k)) if k == "request.failed") {
                                object.remove("message");
                            }
                            Value::Object(object)
                        }
                        other => other,
                    })
                    .collect(),
            )
        };
        assert_eq!(
            projected_without_message(&empty),
            projected_without_message(&paragraph),
            "the projection reads a failure's message as more than prose"
        );
    }

    fn bindings_path() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(BINDINGS)
    }

    /// THE CHECKED-IN BINDINGS ARE WHAT THIS FILE GENERATES. The SPA reads
    /// `formats/log/log.ts`; a change here that is not regenerated there is a
    /// SPA reading a format that no longer exists, found only when it misreads
    /// a live log. Located from `CARGO_MANIFEST_DIR`, not the working
    /// directory, so the answer does not depend on where cargo was started.
    #[test]
    fn the_checked_in_bindings_are_current() {
        let checked_in = std::fs::read_to_string(bindings_path())
            .unwrap_or_else(|e| panic!("{BINDINGS} could not be read: {e}"));
        assert!(
            checked_in == typescript(),
            "{BINDINGS} is stale against log.rs; regenerate it: cargo test -p \
             discipline-diet --lib formats::log::tests::write_the_bindings -- --ignored"
        );
    }

    /// Writes the bindings. Ignored: a test run never writes the tree.
    #[test]
    #[ignore = "writes formats/log/log.ts; run it to regenerate the bindings"]
    fn write_the_bindings() {
        std::fs::write(bindings_path(), typescript()).expect("the bindings are written");
    }

    #[test]
    fn every_event_renders_to_one_line_that_reads_back_as_itself() {
        let lines = every_event();
        let mut document = String::new();
        for line in &lines {
            let rendered = render(line);
            assert!(
                !rendered.contains('\n'),
                "a rendered line broke: {rendered}"
            );
            assert_eq!(super::line(&rendered).as_ref(), Ok(line), "{rendered}");
            document.push_str(&rendered);
            document.push('\n');
        }
        assert_eq!(parse(&document), Ok(lines));
    }

    /// A `session.start`'s cap (#554): `capped` with both limits, `keep`
    /// with neither; anything else refused.
    #[test]
    fn a_tool_output_cap_carries_its_limits_exactly_when_capped() {
        let start = |extra: &str| {
            format!(
                r#"{{"head":[],"kind":"session.start","model":"m","opened":1,"seq":0,"t":0,"version":7{extra}}}"#
            )
        };
        assert!(
            line(&start(
                r#","tool_output":"capped","tool_output_max_bytes":10,"tool_output_max_lines":2"#
            ))
            .is_ok()
        );
        assert!(line(&start(r#","tool_output":"keep""#)).is_ok());
        for (extra, says) in [
            (
                r#","tool_output":"capped","tool_output_max_lines":2"#,
                "without both",
            ),
            (
                r#","tool_output":"keep","tool_output_max_lines":2"#,
                "carries a limit",
            ),
            (r#","tool_output_max_bytes":10"#, "without `tool_output`"),
        ] {
            let refused = line(&start(extra)).expect_err(extra);
            assert!(refused.contains(says), "{extra}: {refused}");
        }
    }

    #[test]
    fn a_v0_log_carrying_what_arrived_in_v1_is_refused_and_line_reads_it() {
        // The whole-log reader scopes by the version `session.start` states;
        // the per-line reader, which a resuming reader uses, reads the union.
        let mut lines = every_event();
        let Event::SessionStart {
            version,
            tool_output,
            levers,
            fork_asks,
            notes_in_the_ask,
            compaction_persists,
            build_commit,
            build_dirty,
            shown_roots,
            scenario_fixed,
            api_unchecked,
            sampler_pins,
            max_api_requests,
            api_retries,
            api_retry_after_max_seconds,
            run,
            rehearsing_as,
            head_nonce,
            phase_tool_description_sha256,
            answer_tools_sha256,
            tools,
            mcp_servers,
            mcp_results,
            ..
        } = &mut lines[0].event
        else {
            panic!("the first line opens the session");
        };
        *version = 0;
        *tools = None;
        *mcp_servers = None;
        *mcp_results = None;
        *run = None;
        *rehearsing_as = None;
        *head_nonce = None;
        *phase_tool_description_sha256 = None;
        *answer_tools_sha256 = None;
        // A v7 key on the first line would be the one named; the check is of
        // what arrived in v1, further down.
        *tool_output = None;
        *levers = None;
        *fork_asks = None;
        *notes_in_the_ask = None;
        *compaction_persists = None;
        *build_commit = None;
        *build_dirty = None;
        *shown_roots = None;
        *scenario_fixed = None;
        *api_unchecked = None;
        *sampler_pins = None;
        *max_api_requests = None;
        *api_retries = None;
        *api_retry_after_max_seconds = None;
        // Written as a v0 log spells it (#583).
        let document: String = lines
            .iter()
            .map(|line| {
                let Value::Object(mut object) = to_value(line) else {
                    unreachable!("a line is an object");
                };
                crate::formats::spelling::to_declared(&mut object, 0);
                let mut out = String::new();
                json::render(&Value::Object(object), &mut out);
                out + "\n"
            })
            .collect();
        let refused = parse(&document).expect_err("v1 content was read as v0");
        assert!(refused.why.contains("arrived in v1"), "{refused}");
        for line in &lines {
            assert_eq!(super::line(&render(line)).as_ref(), Ok(line));
        }
    }

    /// #729: `restates`, the refusal v8 adds, is refused in a log that
    /// declares v7, and read in one that declares v8.
    #[test]
    fn a_v7_log_carrying_restates_is_refused_and_a_v8_log_reads_it() {
        let log = |version: u32| {
            format!(
                concat!(
                    r#"{{"head":[{{"content":"you are the trunk","role":"system"}}],"kind":"session.start","model":"a-model","opened":1,"seq":0,"t":0,"version":{version}}}"#,
                    "\n",
                    r#"{{"because":"restates","command":"edit-entry","during":"awaiting","kind":"refused","seq":1,"t":5}}"#,
                    "\n"
                ),
                version = version
            )
        };
        let refused = parse(&log(7)).expect_err("`restates` was read as v7");
        assert!(
            refused
                .why
                .contains("which arrived in v8, and this log declares v7"),
            "{refused}"
        );
        parse(&log(8)).expect("`restates` reads in v8");
    }

    /// #788: a phase ruling writes `keep` from v8, for the move without a
    /// meditation that v7 wrote `continue`; v8 still reads `continue`, and a
    /// v7 log carrying `keep` is refused.
    #[test]
    fn a_phase_rulings_keep_is_v8s_and_continue_still_reads() {
        let fixture =
            include_str!("../../formats/log/fixtures/valid/a-v8-session-in-a-phase-library.jsonl");
        assert!(fixture.contains(r#""choice":"continue""#));
        parse(fixture).expect("`continue` reads in v8");
        parse(&fixture.replace(r#""choice":"continue""#, r#""choice":"keep""#))
            .expect("`keep` reads in v8");
        let v7 = concat!(
            r#"{"head":[{"content":"you are the trunk","role":"system"}],"kind":"session.start","model":"a-model","opened":1,"seq":0,"t":0,"version":7}"#,
            "\n",
            r#"{"call":"call-p","choice":"keep","from":"plan","kind":"phase.ruled","seq":1,"t":5,"to":"build"}"#,
            "\n"
        );
        let refused = parse(v7).expect_err("`keep` was read as v7");
        assert!(
            refused
                .why
                .contains("which arrived in v8, and this log declares v7"),
            "{refused}"
        );
    }

    /// WHAT ARRIVED IN v4 IS REFUSED IN A LOG THAT DECLARES v3 (#388, ruled
    /// at 5981588394 (a), 5982826236 and 5983588924): an `approval`, a `cwd`,
    /// `files`, and each of
    /// the two refusals v4 adds, `denylist` and `declined`, each named in the
    /// refusal. As v4, each line reads once its `argv` carries its `cwd`.
    #[test]
    fn a_v3_log_carrying_what_arrived_in_v4_is_refused() {
        let call = |rest: &str| {
            format!(
                concat!(
                    r#"{{"head":[{{"content":"you are the trunk","role":"system"}}],"kind":"session.start","model":"a-model","opened":1,"seq":0,"t":0,"version":3}}"#,
                    "\n",
                    r#"{{"kind":"ask","seq":1,"t":5,"text":"x","turn":1}}"#,
                    "\n",
                    r#"{{"from":"awaiting","kind":"settlement","seq":2,"t":10,"to":"turn"}}"#,
                    "\n",
                    r#"{{"kind":"request","lane":"trunk","seq":3,"t":15,"turn":1}}"#,
                    "\n",
                    r#"{{{rest}"arguments":"{{}}","id":"c","kind":"tool_call","name":"bash","request":3,"seq":4,"t":20,"turn":1}}"#,
                    "\n"
                ),
                rest = rest
            )
        };
        for (what, rest) in [
            (
                "`tool_call` carries `approval`",
                r#""approval":{"scope":"preseeded"},"argv":["true"],"isolation":"none","network":"host","outcome":"cancelled","#,
            ),
            (
                "`tool_call` carries `files`",
                r#""argv":["true"],"confined":["true"],"exit":0,"files":[{"bytes":1,"media_type":"text/plain","path":"a.txt","sha256":"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"}],"isolation":"none","network":"none","outcome":"ran","stderr":"","stderr_bytes":0,"stdout":"","stdout_bytes":0,"#,
            ),
            (
                "`tool_call` carries `cwd`",
                r#""argv":["true"],"cwd":"/work/tree","isolation":"none","network":"host","outcome":"cancelled","#,
            ),
            (
                "`tool_call`'s `reason` is `denylist`",
                r#""argv":["true"],"outcome":"refused","reason":"denylist","#,
            ),
            (
                "`tool_call`'s `reason` is `declined`",
                r#""argv":["true"],"outcome":"refused","reason":"declined","#,
            ),
        ] {
            let document = call(rest);
            let refused = parse(&document).expect_err(&format!("{what} was read as v3"));
            assert!(
                refused.why.contains(&format!(
                    "{what}, which arrived in v4, and this log declares v3"
                )),
                "{refused}"
            );
            let mut as_v4 = document.replace(r#""version":3"#, r#""version":4"#);
            if !as_v4.contains(r#""cwd""#) {
                as_v4 = as_v4.replace(
                    r#""argv":["true"],"#,
                    r#""argv":["true"],"cwd":"/work/tree","#,
                );
            }
            parse(&as_v4).unwrap_or_else(|why| panic!("{what}, as v4: {why}"));
        }
    }

    /// AN APPROVAL'S `decided_at` AND `why` FIT ITS SCOPE AND ITS LINE (#388,
    /// ruled at 5981588394 (b) and (d), and at 5982826236): `decided_at` is
    /// required of `once`, `session` and `workspace`, `why` may stand there,
    /// and both are refused on `preseeded`; `decided_at` never after the
    /// line's `t` -- equal to it reads, one past it does not; `why` one word
    /// as [`is_a_reason_word`] spells it -- under every outcome that admits an
    /// approval: `ran`, `command_failed` and `cancelled`.
    #[test]
    fn an_approvals_decided_at_fits_its_scope_and_its_line() {
        for (outcome, rest) in [
            ("ran", ""),
            ("command_failed", r#""exit":1,"#),
            ("cancelled", ""),
        ] {
            the_scope_rule_holds_under(outcome, rest);
        }
    }

    fn the_scope_rule_holds_under(outcome: &str, rest: &str) {
        let call = |approval: &str| {
            format!(
                concat!(
                    r#"{{"approval":{approval},"arguments":"{{}}",{rest}"id":"c","kind":"tool_call","#,
                    r#""name":"read","outcome":"{outcome}","request":3,"seq":9,"t":45,"turn":1}}"#
                ),
                approval = approval,
                rest = rest,
                outcome = outcome
            )
        };
        let refused_naming = |approval: String, needle: &str, what: &str| {
            let why = line(&call(&approval)).expect_err(&format!("{what} under {outcome}"));
            assert!(why.contains(needle), "{what} under {outcome}: {why}");
        };
        for scope in ApprovalScope::ALL {
            let tag = scope.tag();
            if matches!(scope, ApprovalScope::Preseeded | ApprovalScope::Off) {
                line(&call(&format!(r#"{{"scope":"{tag}"}}"#))).unwrap_or_else(|why| {
                    panic!("{tag} under {outcome}, without `decided_at` and `why`: {why}")
                });
                for decided_at in [0, 45, 46] {
                    refused_naming(
                        format!(r#"{{"decided_at":{decided_at},"scope":"{tag}"}}"#),
                        &format!("a `{tag}` approval carries `decided_at`"),
                        "a preseeded approval with `decided_at`",
                    );
                }
                refused_naming(
                    format!(r#"{{"scope":"{tag}","why":"not_approved"}}"#),
                    &format!("a `{tag}` approval carries `why`"),
                    "a preseeded approval with `why`",
                );
                continue;
            }
            let prompted =
                |decided_at: &str, why: &str| format!(r#"{{{decided_at}"scope":"{tag}"{why}}}"#);
            let why_held = r#","why":"not_approved""#;
            refused_naming(
                prompted("", why_held),
                &format!("a `{tag}` approval carries no `decided_at`"),
                &format!("{tag} without `decided_at`"),
            );
            line(&call(&prompted(r#""decided_at":45,"#, "")))
                .unwrap_or_else(|why| panic!("{tag} under {outcome}, without `why`: {why}"));
            for decided_at in [0, 45] {
                line(&call(&prompted(
                    &format!(r#""decided_at":{decided_at},"#),
                    why_held,
                )))
                .unwrap_or_else(|why| {
                    panic!("{tag} under {outcome}, decided at {decided_at}: {why}")
                });
            }
            refused_naming(
                prompted(r#""decided_at":46,"#, why_held),
                "`decided_at` is 46, after its line's `t` 45",
                &format!("{tag} decided after its line"),
            );
            // `why` is one word of an open set, spelled as this reader
            // declares (5982826236; the spelling is a judgement call).
            for word in ["a", "network", "writes_outside_2"] {
                line(&call(&prompted(
                    r#""decided_at":45,"#,
                    &format!(r#","why":"{word}""#),
                )))
                .unwrap_or_else(|why| panic!("{tag} under {outcome}, why `{word}`: {why}"));
            }
            for word in ["", "Network", "netWork", "two words", "1st", "_x", "a-b"] {
                refused_naming(
                    prompted(r#""decided_at":45,"#, &format!(r#","why":"{word}""#)),
                    &format!("`why` is `{word}`, which is not one word"),
                    &format!("{tag} why `{word}`"),
                );
            }
        }
    }

    /// A BASH CALL IN A v4 LOG SAYS WHERE IT RAN (#388, ruled at 5982826236):
    /// a `tool_call` that carries `argv` carries `cwd` in a log that declares
    /// v4 -- the whole log's rule, since a v3 line carries `argv` and no
    /// `cwd` -- and every line refuses a `cwd` without an `argv`. A `cwd` is
    /// absolute or a tilde form never expanded to a user; a relative path,
    /// an empty one and another user's home are refused.
    #[test]
    fn a_bash_call_in_a_v4_log_says_where_it_ran() {
        let log = |version: i64, call: &str| {
            format!(
                concat!(
                    r#"{{"head":[{{"content":"you are the trunk","role":"system"}}],"kind":"session.start","model":"a-model","opened":1,"seq":0,"t":0,"version":{version}}}"#,
                    "\n",
                    r#"{{"kind":"ask","seq":1,"t":5,"text":"x","turn":1}}"#,
                    "\n",
                    r#"{{"from":"awaiting","kind":"settlement","seq":2,"t":10,"to":"turn"}}"#,
                    "\n",
                    r#"{{"kind":"request","lane":"trunk","seq":3,"t":15,"turn":1}}"#,
                    "\n",
                    r#"{{{call}"arguments":"{{}}","id":"c","kind":"tool_call","request":3,"seq":4,"t":20,"turn":1}}"#,
                    "\n"
                ),
                version = version,
                call = call
            )
        };
        let ran = |cwd: &str| {
            format!(
                r#""argv":["true"],{cwd}"confined":["true"],"exit":0,"isolation":"sandbox","name":"bash","network":"none","outcome":"ran","stderr":"","stderr_bytes":0,"stdout":"","stdout_bytes":0,"#
            )
        };
        // Every outcome under which a bash call carries `argv`: in v4 its
        // `cwd` comes with it; in v3 it never could. `denylist` and
        // `declined` are themselves v4's, so a v3 log refuses them by the
        // version gate, never by this rule.
        let failed = r#""argv":["true"],"confined":["true"],"exit":1,"isolation":"none","name":"bash","network":"none","outcome":"command_failed","stderr":"","stderr_bytes":0,"stdout":"","stdout_bytes":0,"#;
        let cancelled = r#""argv":["true"],"isolation":"sandbox","name":"bash","network":"none","outcome":"cancelled","#;
        let refused_for = |reason: &str| {
            format!(r#""argv":["true"],"name":"bash","outcome":"refused","reason":"{reason}","#)
        };
        for (what, call, in_v3) in [
            ("ran", ran(""), true),
            ("command_failed", failed.to_owned(), true),
            ("cancelled", cancelled.to_owned(), true),
            ("refused not_allowed", refused_for("not_allowed"), true),
            ("refused max_steps", refused_for("max_steps"), true),
            ("refused denylist", refused_for("denylist"), false),
            ("refused declined", refused_for("declined"), false),
        ] {
            let refused = parse(&log(4, &call))
                .expect_err(&format!("{what}: a v4 argv without its cwd was read"));
            assert!(
                refused.why.contains(
                    "a `tool_call` carries `argv` without `cwd`, in a log that declares v4"
                ),
                "{what}: {refused}"
            );
            let as_v3 = parse(&log(3, &call));
            if in_v3 {
                as_v3.unwrap_or_else(|why| panic!("{what}: a v3 argv was refused: {why}"));
            } else {
                let why = as_v3.expect_err(&format!("{what}: read in a v3 log"));
                assert!(why.why.contains("which arrived in v4"), "{what}: {why}");
            }
        }
        for cwd in ["/", "/work/tree", "~", "~/src/repo"] {
            parse(&log(4, &ran(&format!(r#""cwd":"{cwd}","#))))
                .unwrap_or_else(|why| panic!("cwd `{cwd}` was refused: {why}"));
        }
        for cwd in ["", "work/tree", "./tree", "~user/tree", "~user", "~~"] {
            let refused = parse(&log(4, &ran(&format!(r#""cwd":"{cwd}","#))))
                .expect_err(&format!("cwd `{cwd}` was read"));
            assert!(
                refused.why.contains(&format!(
                    "`cwd` is `{cwd}`, which is not a working directory"
                )),
                "{refused}"
            );
        }
        for call in [
            r#""cwd":"/work/tree","name":"read","outcome":"ran","#,
            r#""cwd":"/work/tree","name":"bash","outcome":"refused","reason":"unparsable","#,
        ] {
            let refused = parse(&log(4, call)).expect_err("a cwd without an argv was read");
            assert!(
                refused
                    .why
                    .contains("a `tool_call` carries `cwd` without `argv`"),
                "{refused}"
            );
        }
    }

    /// A CALL'S FILES ARE REFERENCES, UNDER AN OUTCOME THAT FINISHED (#388,
    /// ruled at 5983588924): `files` reads under `ran` and `command_failed`
    /// on any name, and is refused under `refused` and `cancelled`; it is a
    /// non-empty list; each entry carries `path`, `sha256`, `media_type` and
    /// `bytes` and nothing else, so no content is inlined; a `path` is
    /// relative to the recording's directory -- not empty, not absolute, no
    /// `..`, no `~` -- and a `media_type` is a `type/subtype`.
    #[test]
    #[allow(clippy::too_many_lines)] // one list of cases, written out
    fn a_tool_calls_files_are_references_under_an_outcome_that_finished() {
        const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        const STREAMS_HELD: &str = r#""stderr":"","stderr_bytes":0,"stdout":"","stdout_bytes":0,"#;
        let entry = |path: &str, more: &str| {
            format!(
                r#"{{"bytes":48213,{more}"media_type":"image/png","path":"{path}","sha256":"{SHA}"}}"#
            )
        };
        let call = |name: &str, outcome: &str, rest: &str, files: &str| {
            format!(
                r#"{{{rest}"arguments":"{{}}","files":{files},"id":"c","kind":"tool_call","name":"{name}","outcome":"{outcome}","request":3,"seq":9,"t":45,"turn":1}}"#
            )
        };
        let one = format!("[{}]", entry("shots/turn-1.png", ""));
        let bash_ran = format!(
            r#""argv":["true"],"confined":["true"],"cwd":"/work/tree","exit":0,"isolation":"none","network":"none",{STREAMS_HELD}"#
        );
        let bash_failed = format!(
            r#""argv":["true"],"confined":["true"],"cwd":"/work/tree","exit":1,"isolation":"none","network":"none",{STREAMS_HELD}"#
        );
        for (what, text) in [
            ("bash ran", call("bash", "ran", &bash_ran, &one)),
            (
                "bash command_failed",
                call("bash", "command_failed", &bash_failed, &one),
            ),
            ("read ran", call("read", "ran", r#""exit":0,"#, &one)),
            (
                "edit command_failed",
                call("edit", "command_failed", r#""exit":1,"#, &one),
            ),
            (
                "two files",
                call(
                    "read",
                    "ran",
                    "",
                    &format!("[{},{}]", entry("a.png", ""), entry("b/c.png", "")),
                ),
            ),
        ] {
            line(&text).unwrap_or_else(|why| panic!("{what}: files were refused: {why}"));
        }
        let refused = |what: &str, text: String, needle: &str| {
            let why = line(&text).expect_err(&format!("{what} was read"));
            assert!(why.contains(needle), "{what}: {why}");
        };
        refused(
            "files under refused",
            call(
                "bash",
                "refused",
                r#""argv":["rm"],"cwd":"/w","reason":"denylist","#,
                &one,
            ),
            "a `tool_call` whose outcome is `refused` carries `files`",
        );
        refused(
            "files under cancelled",
            call(
                "bash",
                "cancelled",
                r#""isolation":"sandbox","network":"none","#,
                &one,
            ),
            "a `tool_call` whose outcome is `cancelled` carries `files`",
        );
        refused(
            "an empty files",
            call("read", "ran", "", "[]"),
            "`files` is empty",
        );
        refused(
            "files that are not a list",
            call("read", "ran", "", &entry("a.png", "")),
            "`files` is not a list",
        );
        for path in [
            "",
            "/etc/passwd",
            "../up.png",
            "shots/../../up.png",
            "shots/..",
            "~",
            "~/a.png",
            "~user/a.png",
            "a//b.png",
            ".",
            "./a.png",
            "a/./b.png",
            "shots/",
        ] {
            refused(
                &format!("path `{path}`"),
                call("read", "ran", "", &format!("[{}]", entry(path, ""))),
                &format!("`path` is `{path}`, which is not relative to the recording's directory"),
            );
        }
        // A backslash anywhere, written escaped in the line.
        for (written, read) in [(r"a\\b.png", r"a\b.png"), (r"\\a.png", r"\a.png")] {
            refused(
                &format!("path `{read}`"),
                call("read", "ran", "", &format!("[{}]", entry(written, ""))),
                &format!("`path` is `{read}`, which is not relative to the recording's directory"),
            );
        }
        // The accepted form: one or more non-empty components, none `.` or
        // `..`, joined by single `/`.
        for path in [
            "a.png",
            "shots/turn-1.png",
            "a/b/c.d/.hidden",
            "..a/b..",
            "a~/b",
        ] {
            line(&call("read", "ran", "", &format!("[{}]", entry(path, ""))))
                .unwrap_or_else(|why| panic!("path `{path}` was refused: {why}"));
        }
        for inlined in [
            r#""content":"iVBOR","#,
            r#""data":"iVBOR","#,
            r#""base64":"iVBOR","#,
        ] {
            let key = inlined.split('"').nth(1).expect("a key");
            refused(
                &format!("an entry with `{key}`"),
                call("read", "ran", "", &format!("[{}]", entry("a.png", inlined))),
                &format!(
                    "`files[0]`: carries `{key}`: a file is recorded by reference, never inlined"
                ),
            );
        }
        for missing in ["path", "sha256", "media_type", "bytes"] {
            let Value::Object(mut object) = json::line(&entry("a.png", ""))
                .map(Value::Object)
                .expect("an entry")
            else {
                panic!("an object");
            };
            object.remove(missing);
            let mut rendered = String::new();
            json::render(&Value::Object(object), &mut rendered);
            refused(
                &format!("an entry without `{missing}`"),
                call("read", "ran", "", &format!("[{rendered}]")),
                &format!("`files[0]`: no `{missing}`"),
            );
        }
        refused(
            "a sha256 that is not a digest",
            call(
                "read",
                "ran",
                "",
                &format!("[{}]", entry("a.png", "").replace(SHA, "f1e2569d")),
            ),
            "`files[0]`: `sha256` is not a sha256",
        );
        for media_type in ["png", "image/", "/png", "image/png/x", "image /png"] {
            refused(
                &format!("media_type `{media_type}`"),
                call(
                    "read",
                    "ran",
                    "",
                    &format!("[{}]", entry("a.png", "").replace("image/png", media_type)),
                ),
                &format!("`media_type` is `{media_type}`, which is not a `type/subtype`"),
            );
        }
        refused(
            "a negative byte count",
            call(
                "read",
                "ran",
                "",
                &format!("[{}]", entry("a.png", "").replace("48213", "-1")),
            ),
            "`files[0]`: `bytes` is negative",
        );
    }

    #[test]
    fn a_gap_in_seq_is_refused() {
        let mut lines = every_event();
        lines.remove(4);
        let document: String = lines.iter().map(|line| render(line) + "\n").collect();
        let refused = parse(&document).expect_err("a gap was read as a log");
        assert!(refused.why.contains("`seq`"), "{refused}");
    }

    #[test]
    fn a_reference_to_anything_but_an_earlier_request_is_refused() {
        let mut lines = every_event();
        lines[5].event = Event::Delta {
            request: 1,
            piece: Piece::Text("Hi".to_owned()),
        };
        let document: String = lines.iter().map(|line| render(line) + "\n").collect();
        let refused = parse(&document).expect_err("a reference to an ask was read");
        assert!(
            refused.why.contains("not an earlier `request`"),
            "{refused}"
        );
    }

    #[test]
    fn a_settlement_that_does_not_leave_the_state_it_is_in_is_refused() {
        let mut lines = every_event();
        lines[10].event = Event::Settlement {
            from: State::Capture,
            to: State::Awaiting,
        };
        let document: String = lines.iter().map(|line| render(line) + "\n").collect();
        let refused = parse(&document).expect_err("a broken chain was read");
        assert!(refused.why.contains("a settlement from"), "{refused}");
    }

    #[test]
    fn the_vocabularies_are_the_words_the_ruling_names() {
        let tags = |all: Vec<&str>| all.join(" ");
        assert_eq!(
            tags(Kind::ALL.iter().map(|it| it.tag()).collect()),
            "session.start ask settlement request refused delta stop.asked response \
             cancelled request.failed turn.settled idle.gap progress tool_call fork \
             fork.settled patch meditation delivered recalled flag meditation.held patch.refused wrapped wrap.accepted operator.note fork.queued steer steered steer.returned model.changed effort.changed ask.returned earlier.left_out shell shell.ended mcp.ended phase.ruled phase.proposed phase.answered phase.started tangent.open tangent.close capture reminded background.ended notice timeout.near fork.skipped fork.shadowed suggestion correction phase.noted trunk.clamped trunk.waited request.retried grade meditation.skipped files.awaited files.changed turn.undone"
        );
        assert_eq!(
            tags(FailReason::ALL.iter().map(|it| it.tag()).collect()),
            "server timeout transport crashed context_overflow refusal api_cap"
        );
        assert_eq!(
            tags(Refusal::ALL.iter().map(|it| it.tag()).collect()),
            "in-flight ended nothing-in-flight meditation-not-built nothing-to-meditate no-phase-graph not-a-phase \
             already-in-phase no-phase-edge stale tangent-open no-tangent bad-tangent not-the-scope nothing-running no-proposal unknown-entry not-live empty meditation-held nothing-held restates not-unilateral already-asked proposal-pending no-vision api-cap not-a-source not-in-source no-working-memory not-on-the-trunk not-a-pinned-ask not-a-suggestion answered-already not-the-operators wrapped-already anchor-not-unique model-fixed no-such-model too-long effort-fixed no-commands nothing-to-undo not-rebuilt asks-first"
        );
        assert_eq!(
            tags(SettleReason::ALL.iter().map(|it| it.tag()).collect()),
            "final cancelled max_steps timeout failed capped api_cap summary_failed stopped"
        );
        assert_eq!(
            tags(ToolOutcome::ALL.iter().map(|it| it.tag()).collect()),
            "ran refused command_failed cancelled"
        );
        assert_eq!(
            tags(ToolRefusal::ALL.iter().map(|it| it.tag()).collect()),
            "not_allowed max_steps unparsable unknown_tool denylist declined server_gone"
        );
        assert_eq!(
            tags(ApprovalScope::ALL.iter().map(|it| it.tag()).collect()),
            "once session workspace preseeded off"
        );
        assert_eq!(
            tags(EngineIdentity::ALL.iter().map(|it| it.tag()).collect()),
            "checked_commit literal_matched"
        );
        assert_eq!(
            tags(Lane::ALL.iter().map(|it| it.tag()).collect()),
            "trunk interview audit warm summary"
        );
        assert_eq!(
            tags(Warrant::ALL.iter().map(|it| it.tag()).collect()),
            "read scoping meditation evidence trouble open refutation operator"
        );
        assert_eq!(
            tags(ForkOutcome::ALL.iter().map(|it| it.tag()).collect()),
            "value decline unparseable truncated failed cancelled refused"
        );
        assert_eq!(
            tags(PatchOp::ALL.iter().map(|it| it.tag()).collect()),
            "add supersede resolve retire park"
        );
        assert_eq!(
            tags(MeditationReason::ALL.iter().map(|it| it.tag()).collect()),
            "operator phase budget cadence window"
        );
        assert_eq!(
            tags(FileChange::ALL.iter().map(|it| it.tag()).collect()),
            "new gone"
        );
        assert_eq!(
            tags(FileStays::ALL.iter().map(|it| it.tag()).collect()),
            "changed-since not-the-turns changed-meanwhile older no-copy in-the-way unwritable ignored outside as-asked"
        );
    }

    /// What holds after an undo (#1180) is the log without the turn, but for
    /// what stays; and an undo of the turn before it takes that away too, but for
    /// what it says stays in its turn.
    #[test]
    fn what_was_taken_back_holds_no_more() {
        let text =
            include_str!("../../formats/log/fixtures/valid/a-turn-that-was-taken-back.jsonl");
        let lines = parse(text).expect("it reads");
        let undone: Vec<usize> = (0..lines.len())
            .filter(|at| matches!(lines[*at].event, Event::TurnUndone { .. }))
            .collect();
        let holds = |until: usize| -> Vec<u64> {
            let held = holding(&lines[..until]);
            held.iter().map(|line| line.seq).collect()
        };
        let upto =
            |to: u64, more: &[u64]| -> Vec<u64> { (0..=to).chain(more.iter().copied()).collect() };
        assert_eq!(holds(undone[0]), upto(19, &[]), "nothing was taken back");
        assert_eq!(holds(undone[0] + 1), upto(7, &[16, 18, 19, 20]));
        assert_eq!(holds(undone[1] + 1), upto(7, &[16, 18, 19, 20, 28]));
        let last = undone[2] as u64;
        assert_eq!(holds(undone[2] + 1), upto(0, &[16, 18, 19, last]));
        let rest: Vec<u64> = (last..lines.len() as u64).collect();
        assert_eq!(
            holds(lines.len()),
            upto(0, &[&[16, 18, 19][..], &rest].concat())
        );
        assert!(matches!(holding(&lines[..5]), Cow::Borrowed(_)));
        // Two messages were held when the turn before it ended: the first began
        // it, and the second joined it. Neither waits any more.
        let text = include_str!(
            "../../formats/log/fixtures/valid/an-undo-of-a-turn-that-a-held-message-began.jsonl"
        );
        let lines = parse(text).expect("it reads");
        let seqs = |lines: &[Line]| lines.iter().map(|line| line.seq).collect::<Vec<u64>>();
        assert_eq!(seqs(&holding(&lines[..17])), [0, 1, 2, 3, 6, 7, 8, 16]);
    }

    /// A `tool_call`'s `isolation` and `network` are the drive's own words:
    /// `diet/src/isolation`'s `Isolation::tag` and `Network::tag`, every one,
    /// in order, plus `unrecorded` and nothing else (v3; `unrecorded` ruled
    /// on #297 for a placed replay, which the drive never writes). Two
    /// spellings of one policy are two readers that can disagree.
    #[test]
    fn the_policy_words_are_the_isolation_modules() {
        use crate::isolation;
        let plus_unrecorded = |mut words: Vec<&'static str>| {
            words.push("unrecorded");
            words
        };
        assert_eq!(
            Isolation::ALL.iter().map(|it| it.tag()).collect::<Vec<_>>(),
            plus_unrecorded(
                isolation::Isolation::ALL
                    .iter()
                    .map(|it| it.tag())
                    .collect::<Vec<_>>()
            )
        );
        assert_eq!(
            Network::ALL.iter().map(|it| it.tag()).collect::<Vec<_>>(),
            plus_unrecorded(
                isolation::Network::ALL
                    .iter()
                    .map(|it| it.tag())
                    .collect::<Vec<_>>()
            )
        );
    }

    /// A STREAM'S TEXT AND ITS BYTE COUNT COME TOGETHER (v3, ruled on #297
    /// Q3), refused by that rule itself: each half of each stream left out
    /// of a `ran` line is refused naming the pair, not only by the outcome's
    /// required keys, which would refuse it too and say less.
    #[test]
    fn a_streams_text_and_its_byte_count_come_together() {
        let ran = concat!(
            r#"{"argv":["true"],"arguments":"{}","confined":["true"],"exit":0,"#,
            r#""id":"c","isolation":"none","kind":"tool_call","name":"bash","network":"host","#,
            r#""outcome":"ran","request":3,"seq":9,"stderr":"","stderr_bytes":0,"#,
            r#""stdout":"","stdout_bytes":0,"t":45,"turn":1}"#
        );
        let object = json::line(ran).expect("an object");
        line(ran).expect("the whole line reads");
        for (text_key, bytes_key) in STREAMS {
            for (dropped, kept) in [(text_key, bytes_key), (bytes_key, text_key)] {
                let mut without = object.clone();
                without.remove(*dropped);
                let mut rendered = String::new();
                json::render(&Value::Object(without), &mut rendered);
                let refused = line(&rendered).expect_err("half a stream was read");
                assert!(
                    refused.contains(&format!("carries `{kept}` without `{dropped}`")),
                    "{refused}"
                );
            }
        }
    }

    /// A STREAM'S BYTE COUNT IS `0` EXACTLY WHEN ITS TEXT IS EMPTY, AND IS
    /// NOT OTHERWISE COMPARED WITH IT (v3, ruled on #297 at 5975957135):
    /// each stream's empty text beside a non-zero count is refused, and its
    /// text beside a zero count is refused, each naming both keys; a text
    /// whose length differs from its count -- a lossy decoding of output that
    /// is not UTF-8 -- still reads.
    #[test]
    fn a_streams_byte_count_is_zero_exactly_when_its_text_is_empty() {
        let ran = |stream: &str, text: &str, bytes: u64| {
            let (other, _) = STREAMS
                .iter()
                .find(|(key, _)| *key != stream)
                .expect("two streams");
            format!(
                concat!(
                    r#"{{"argv":["true"],"arguments":"{{}}","confined":["true"],"exit":0,"#,
                    r#""id":"c","isolation":"none","kind":"tool_call","name":"bash","network":"host","#,
                    r#""outcome":"ran","request":3,"seq":9,"{stream}":"{text}","{stream}_bytes":{bytes},"#,
                    r#""{other}":"","{other}_bytes":0,"t":45,"turn":1}}"#
                ),
                stream = stream,
                text = text,
                bytes = bytes,
                other = other,
            )
        };
        for (stream, bytes_key) in STREAMS {
            let refused = line(&ran(stream, "", 1)).expect_err("empty text with a count was read");
            assert!(
                refused.contains(&format!("`{stream}` is empty and `{bytes_key}` is 1")),
                "{refused}"
            );
            let refused = line(&ran(stream, "a", 0)).expect_err("text with no bytes was read");
            assert!(
                refused.contains(&format!("`{stream}` carries text and `{bytes_key}` is 0")),
                "{refused}"
            );
            line(&ran(stream, "\u{fffd}", 1))
                .unwrap_or_else(|why| panic!("a lossy `{stream}` was refused: {why}"));
            line(&ran(stream, "a", 1))
                .unwrap_or_else(|why| panic!("a whole `{stream}` was refused: {why}"));
        }
    }

    /// EVERY KEY A `tool_call` MUST CARRY, AND EVERY KEY IT MAY NOT, FOR EACH
    /// OUTCOME AND NAME (v3, ruled on #297: the design, Q1, 5974151057,
    /// 5974672735, 5974732908, 5974810417, 5975651100, 5975827372,
    /// 5975957135). The table below is
    /// the rule as ruled, written out here rather than read from
    /// [`outcome_keys`], so an entry gone from either list there is a case
    /// here the reader no longer refuses. From a line that reads, each
    /// required key dropped is refused naming it, each forbidden key added is
    /// refused naming it, and each optional key dropped (where the line
    /// carries it) or added (where it does not) still reads.
    ///
    /// Two rows for each `unrecorded` alone, without a claim: `isolation` and
    /// `network` admit it each on its own (5975651100). A non-`bash` call's
    /// streams are optional under `ran` and `command_failed`, written both
    /// with and without them (5975651100); a `bash` call's are required.
    /// `policy` is required of a `bash` `command_failed` and forbidden on
    /// every other name (5975957135). A refused `bash` call carries `argv`
    /// for each reason that parsed (`not_allowed`, `max_steps`) and for none
    /// that did not (`unparsable`, `unknown_tool`), and a refused `read`
    /// carries none whatever its reason (5974810417, 5974672735).
    ///
    /// A stream's text and its byte count come together
    /// ([`a_streams_text_and_its_byte_count_come_together`]), so a text key
    /// is dropped or added with its byte count, and the refusal must name the
    /// text key. A byte count alone is refused by the pairing whatever the
    /// outcome lists say, so its entry in them changes nothing a line can
    /// show.
    ///
    /// `approval` (v4, ruled at 5981588394 (c)) is optional under `ran`,
    /// `command_failed` and `cancelled`, on every name, and forbidden under
    /// `refused`; a refused `bash` call carries `argv` for `denylist` and
    /// `declined` too (ratified at 5982002587), and a refused `read` carries
    /// none (#388).
    ///
    /// `cwd` (v4, ruled at 5982826236) is written beside every `argv`, and
    /// is dropped and added with it, as a stream's byte count is with its
    /// text. To this line reader it is optional wherever `argv` is carried,
    /// and forbidden wherever `argv` is: a `cwd` without an `argv` is every
    /// line's refusal. That an `argv` carries its `cwd` is the whole log's
    /// rule in a log that declares v4
    /// ([`a_bash_call_in_a_v4_log_says_where_it_ran`]).
    ///
    /// `files` (v4, ruled at 5983588924) is optional under `ran` and
    /// `command_failed`, on every name, and forbidden under `refused` and
    /// `cancelled`.
    ///
    /// The names are `bash` and two others, `read` and `edit`, so a reader
    /// that singled out one other name rather than `bash` goes red too.
    #[test]
    #[allow(clippy::too_many_lines)] // one table, written out
    fn a_tool_calls_keys_fit_its_outcome_and_name() {
        // (what, the line, required, forbidden, optional)
        type Row = (
            &'static str,
            String,
            Vec<&'static str>,
            Vec<&'static str>,
            Vec<&'static str>,
        );
        const POLICY: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        const STREAMS_HELD: &str = r#""stderr":"","stderr_bytes":0,"stdout":"","stdout_bytes":0,"#;
        const BASH_STREAMS: &[&str] = &["stdout", "stdout_bytes", "stderr", "stderr_bytes"];
        let exec = |isolation: &str, network: &str| {
            format!(
                r#""argv":["true"],"cwd":"/work/tree","confined":["true"],"isolation":"{isolation}","network":"{network}","#
            )
        };
        let line_of = |name: &str, outcome: &str, rest: &str| {
            format!(
                r#"{{{rest}"arguments":"{{}}","id":"c","kind":"tool_call","name":"{name}","outcome":"{outcome}","request":3,"seq":9,"t":45,"turn":1}}"#
            )
        };
        let policy = format!(r#""policy":"{POLICY}","#);
        let ran_bash = format!("{}\"exit\":0,{STREAMS_HELD}", exec("sandbox", "none"));
        let ran_unrecorded = format!(
            r#""argv":["true"],"cwd":"/work/tree","exit":0,"isolation":"unrecorded","network":"unrecorded",{STREAMS_HELD}"#
        );
        let ran_isolation_unrecorded = format!(
            r#""argv":["true"],"cwd":"/work/tree","exit":0,"isolation":"unrecorded","network":"none",{STREAMS_HELD}"#
        );
        let ran_network_unrecorded =
            format!("{}\"exit\":0,{STREAMS_HELD}", exec("sandbox", "unrecorded"));
        let failed_bash = format!(
            "{}\"exit\":1,{policy}{STREAMS_HELD}",
            exec("sandbox", "none")
        );
        let failed_vm = format!("{}\"exit\":1,{policy}{STREAMS_HELD}", exec("vm", "none"));
        let failed_unprofiled = format!("{}\"exit\":1,{STREAMS_HELD}", exec("none", "none"));
        let failed_unrecorded = format!(
            r#""argv":["true"],"cwd":"/work/tree","exit":1,"isolation":"unrecorded","network":"unrecorded",{STREAMS_HELD}"#
        );
        let cancelled_bash = exec("sandbox", "none");
        let cancelled_unrecorded =
            r#""argv":["true"],"cwd":"/work/tree","isolation":"unrecorded","network":"unrecorded","#.to_owned();
        let read_ran = format!("\"exit\":0,{STREAMS_HELD}");
        let read_failed = format!("\"exit\":1,{STREAMS_HELD}");
        let read_failed_bare = "\"exit\":1,".to_owned();

        let streams_and = |more: &[&'static str]| -> Vec<&'static str> {
            BASH_STREAMS
                .iter()
                .copied()
                .chain(more.iter().copied())
                .collect()
        };
        let not_run = |more: &[&'static str]| -> Vec<&'static str> {
            ["exit", "policy", "files"]
                .into_iter()
                .chain(BASH_STREAMS.iter().copied())
                .chain(more.iter().copied())
                .collect()
        };
        // A refused call ran under no decision: `approval` is barred (v4).
        let refused_bars = |more: &[&'static str]| -> Vec<&'static str> {
            not_run(more).into_iter().chain(["approval"]).collect()
        };
        let streams_or_approval = || vec!["stdout", "stderr", "approval", "files"];
        let table: Vec<Row> = vec![
            (
                "bash ran",
                line_of("bash", "ran", &ran_bash),
                streams_and(&["argv", "confined", "isolation", "network"]),
                vec!["reason", "policy"],
                vec!["exit", "approval", "cwd", "files"],
            ),
            (
                "bash ran, unrecorded",
                line_of("bash", "ran", &ran_unrecorded),
                streams_and(&["argv", "isolation", "network"]),
                vec!["reason", "policy", "confined"],
                vec!["exit", "approval", "cwd", "files"],
            ),
            (
                "bash ran, only isolation unrecorded",
                line_of("bash", "ran", &ran_isolation_unrecorded),
                streams_and(&["argv", "isolation", "network"]),
                vec!["reason", "policy", "confined"],
                vec!["approval", "cwd", "files"],
            ),
            (
                "bash ran, only network unrecorded",
                line_of("bash", "ran", &ran_network_unrecorded),
                streams_and(&["argv", "confined", "isolation", "network"]),
                vec!["reason", "policy"],
                vec!["approval", "cwd", "files"],
            ),
            (
                "bash command_failed",
                line_of("bash", "command_failed", &failed_bash),
                streams_and(&["argv", "confined", "isolation", "network", "policy"]),
                vec!["reason"],
                vec!["exit", "approval", "cwd", "files"],
            ),
            (
                "bash command_failed under vm",
                line_of("bash", "command_failed", &failed_vm),
                streams_and(&["argv", "confined", "isolation", "network", "policy"]),
                vec!["reason"],
                vec!["approval", "cwd", "files"],
            ),
            (
                "bash command_failed under no profile",
                line_of("bash", "command_failed", &failed_unprofiled),
                streams_and(&["argv", "confined", "isolation", "network"]),
                vec!["reason", "policy"],
                vec!["approval", "cwd", "files"],
            ),
            (
                "bash command_failed, unrecorded",
                line_of("bash", "command_failed", &failed_unrecorded),
                streams_and(&["argv", "isolation", "network"]),
                vec!["reason", "policy", "confined"],
                vec!["approval", "cwd", "files"],
            ),
            (
                "bash refused not_allowed",
                line_of(
                    "bash",
                    "refused",
                    r#""argv":["rm"],"cwd":"/work/tree","reason":"not_allowed","#,
                ),
                vec!["reason", "argv"],
                refused_bars(&["confined", "isolation", "network"]),
                vec!["cwd"],
            ),
            (
                "bash refused max_steps",
                line_of(
                    "bash",
                    "refused",
                    r#""argv":["true"],"cwd":"/work/tree","reason":"max_steps","#,
                ),
                vec!["reason", "argv"],
                refused_bars(&["confined", "isolation", "network"]),
                vec!["cwd"],
            ),
            (
                "bash refused unparsable",
                line_of("bash", "refused", r#""reason":"unparsable","#),
                vec!["reason"],
                refused_bars(&["argv", "cwd", "confined", "isolation", "network"]),
                vec![],
            ),
            (
                "bash refused unknown_tool",
                line_of("bash", "refused", r#""reason":"unknown_tool","#),
                vec!["reason"],
                refused_bars(&["argv", "cwd", "confined", "isolation", "network"]),
                vec![],
            ),
            (
                "bash refused denylist",
                line_of(
                    "bash",
                    "refused",
                    r#""argv":["rm","-rf","/"],"cwd":"/work/tree","reason":"denylist","#,
                ),
                vec!["reason", "argv"],
                refused_bars(&["confined", "isolation", "network"]),
                vec!["cwd"],
            ),
            (
                "bash refused declined",
                line_of(
                    "bash",
                    "refused",
                    r#""argv":["true"],"cwd":"/work/tree","reason":"declined","#,
                ),
                vec!["reason", "argv"],
                refused_bars(&["confined", "isolation", "network"]),
                vec!["cwd"],
            ),
            (
                "bash cancelled",
                line_of("bash", "cancelled", &cancelled_bash),
                vec!["isolation", "network"],
                not_run(&["reason"]),
                vec!["confined", "approval", "cwd"],
            ),
            (
                "bash cancelled, unrecorded",
                line_of("bash", "cancelled", &cancelled_unrecorded),
                vec!["isolation", "network"],
                not_run(&["reason", "confined"]),
                vec!["approval", "cwd"],
            ),
            (
                "read ran",
                line_of("read", "ran", &read_ran),
                vec![],
                vec![
                    "reason",
                    "policy",
                    "argv",
                    "cwd",
                    "confined",
                    "isolation",
                    "network",
                ],
                streams_or_approval(),
            ),
            (
                "read ran, no streams",
                line_of("read", "ran", ""),
                vec![],
                vec![
                    "reason",
                    "policy",
                    "argv",
                    "cwd",
                    "confined",
                    "isolation",
                    "network",
                ],
                streams_or_approval(),
            ),
            (
                "read command_failed",
                line_of("read", "command_failed", &read_failed),
                vec![],
                vec![
                    "reason",
                    "policy",
                    "argv",
                    "cwd",
                    "confined",
                    "isolation",
                    "network",
                ],
                streams_or_approval(),
            ),
            (
                "read command_failed, no streams",
                line_of("read", "command_failed", &read_failed_bare),
                vec![],
                vec![
                    "reason",
                    "policy",
                    "argv",
                    "cwd",
                    "confined",
                    "isolation",
                    "network",
                ],
                streams_or_approval(),
            ),
            (
                "read refused",
                line_of("read", "refused", r#""reason":"unknown_tool","#),
                vec!["reason"],
                refused_bars(&["argv", "cwd", "confined", "isolation", "network"]),
                vec![],
            ),
            (
                "read refused not_allowed",
                line_of("read", "refused", r#""reason":"not_allowed","#),
                vec!["reason"],
                refused_bars(&["argv", "cwd", "confined", "isolation", "network"]),
                vec![],
            ),
            (
                "read refused declined",
                line_of("read", "refused", r#""reason":"declined","#),
                vec!["reason"],
                refused_bars(&["argv", "cwd", "confined", "isolation", "network"]),
                vec![],
            ),
            (
                "read cancelled",
                line_of("read", "cancelled", ""),
                vec![],
                not_run(&["reason", "argv", "cwd", "confined", "isolation", "network"]),
                vec!["approval"],
            ),
        ];
        // Every name but `bash` is one rule, so each `read` row is also an
        // `edit` row: a reader that took `read` for the only other name
        // would accept the `edit` line's exec keys.
        let table: Vec<_> = table
            .into_iter()
            .flat_map(|(what, text, required, forbidden, optional)| {
                let edit = what.strip_prefix("read ").map(|rest| {
                    (
                        format!("edit {rest}"),
                        text.replace(r#""name":"read""#, r#""name":"edit""#),
                        required.clone(),
                        forbidden.clone(),
                        optional.clone(),
                    )
                });
                std::iter::once((what.to_owned(), text, required, forbidden, optional)).chain(edit)
            })
            .collect();
        let value_of = |key: &str| -> Value {
            if key == "argv" || key == "confined" {
                Value::Array(vec![Value::String("true".to_owned())])
            } else if key == "isolation" {
                Value::String("sandbox".to_owned())
            } else if key == "network" {
                Value::String("none".to_owned())
            } else if key == "reason" {
                Value::String("not_allowed".to_owned())
            } else if key == "policy" {
                Value::String(POLICY.to_owned())
            } else if key == "stdout" || key == "stderr" {
                Value::String(String::new())
            } else if key == "approval" {
                Value::Object(BTreeMap::from([
                    ("decided_at".to_owned(), Value::Integer(40)),
                    ("scope".to_owned(), Value::String("once".to_owned())),
                    ("why".to_owned(), Value::String("not_approved".to_owned())),
                ]))
            } else if key == "cwd" {
                Value::String("/work/tree".to_owned())
            } else if key == "files" {
                Value::Array(vec![Value::Object(BTreeMap::from([
                    ("bytes".to_owned(), Value::Integer(1)),
                    (
                        "media_type".to_owned(),
                        Value::String("text/plain".to_owned()),
                    ),
                    ("path".to_owned(), Value::String("out/a.txt".to_owned())),
                    ("sha256".to_owned(), Value::String(POLICY.to_owned())),
                ]))])
            } else {
                Value::Integer(0)
            }
        };
        // A key's partner goes and comes with it: a stream's byte count with
        // its text, and `cwd` with `argv` (v4), so a probe of `argv` tests
        // `argv`'s own rule rather than the pairing's.
        let partner = |key: &str| {
            if key == "argv" {
                return Some("cwd");
            }
            STREAMS
                .iter()
                .find(|(text, _)| *text == key)
                .map(|(_, bytes)| *bytes)
        };
        let read_back = |object: &BTreeMap<String, Value>| {
            let mut rendered = String::new();
            json::render(&Value::Object(object.clone()), &mut rendered);
            line(&rendered)
        };
        let mut probed = 0;
        for (what, text, required, forbidden, optional) in &table {
            line(text).unwrap_or_else(|why| panic!("{what}: the line does not read: {why}"));
            let object = json::line(text).expect("an object");
            for key in required {
                let mut without = object.clone();
                assert!(without.remove(*key).is_some(), "{what}: carries no `{key}`");
                if let Some(bytes) = partner(key) {
                    without.remove(bytes);
                }
                let refused = read_back(&without)
                    .expect_err(&format!("{what}: a line without `{key}` was read"));
                assert!(
                    refused.contains(&format!("`{key}`")),
                    "{what}, without `{key}`: {refused}"
                );
                probed += 1;
            }
            for key in forbidden {
                let mut with = object.clone();
                assert!(
                    with.insert((*key).to_owned(), value_of(key)).is_none(),
                    "{what}: already carries `{key}`"
                );
                if let Some(bytes) = partner(key) {
                    with.insert(bytes.to_owned(), value_of(bytes));
                }
                let refused = read_back(&with)
                    .expect_err(&format!("{what}: a line carrying `{key}` was read"));
                assert!(
                    refused.contains(&format!("`{key}`")),
                    "{what}, with `{key}`: {refused}"
                );
                probed += 1;
            }
            for key in optional {
                let mut changed = object.clone();
                let carried = changed.remove(*key).is_some();
                if carried {
                    if let Some(bytes) = partner(key) {
                        changed.remove(bytes);
                    }
                } else {
                    changed.insert((*key).to_owned(), value_of(key));
                    if let Some(bytes) = partner(key) {
                        changed.insert(bytes.to_owned(), value_of(bytes));
                    }
                }
                read_back(&changed).unwrap_or_else(|why| {
                    panic!(
                        "{what}, {} `{key}`: refused: {why}",
                        if carried { "without" } else { "with" }
                    )
                });
                probed += 1;
            }
        }
        assert!(probed > 0, "nothing was probed");
    }
}
