# `exercise`

The reference coding harness: it implements `diet`'s dogma perfectly, is
inspectable if you choose, and is otherwise a conventional, minimal harness.
The loop it drives is #117.

From the author's charter for it, of 2026-09-24 (#31):

> Very basically, my goal is this: a reference implementation of an agentic coding harness that implements the dogma of `diet` *perfectly*, and allows deep inspection of the exact behaviors of the entire system *if the user so chooses*, while otherwise functioning like a conventional (if minimal) coding harness. It should be attractive, but with an "as much design as is necessary, as little design as possible" aesthetic. The purpose of lanes/slots/rows/sidings should be functional, and should map to *why* those things exist, and they should be visually distinct from "the primary session".
>
> A successful implementation of `exercise` could look almost exactly like the Claude app I'm using to talk to you right now, just with extra optional "click here to peek behind the curtain" functionality that a user could very reasonably never need to see.

And on its shape:

> The *primary* session is the canonical trunk, the "`main`" from which all interviews "branch" like commits in a git graph. It can and should look different, and the forks should be optional "extra" detail that *can* be viewed.
>
> I wanted to have interviews literally branch off of the message node that originated them and occupy space in the literal slot that was serving their interview.
>
> I imagined every message node having its stats as a header or footer — everything relevant to the turn (pp/tg, wall clock, concurrency, latency, ratio of CoT to output; the list could go on). I intended for these to be monospaced and low contrast so that they were unobtrusive.

`exercise` is the vehicle that exercises `diet`. `diet` meets the UX and
workflow requirements this application expresses, not the other way round.

## What is here: R1, the surface

```
npx --yes pnpm@11.20.0 -C exercise install
npx --yes pnpm@11.20.0 -C exercise dev           # the harness on the canned transport, http://localhost:5173 (?speed=4 to hurry it)
npx --yes pnpm@11.20.0 -C exercise storybook     # the surface at every moment of the specimen, http://localhost:6006
npx --yes pnpm@11.20.0 -C exercise verify        # typecheck, lint, unit tests, every story as a browser test
npx --yes pnpm@11.20.0 -C exercise perf          # a performance trace: frames, long frames, layout, style, script, a profile (--ablate, --css)
npx --yes pnpm@11.20.0 -C exercise build:replay  # the replay page for Pages (#32), into _site/replay/
```

**Replay with no model:** with `dev` running, open
`http://localhost:5173/?session=first-drive` (also `cancelled-capture`,
`step-limit`; add `&speed=4` to hurry it), and a recorded session plays
through to its receipt. **`verify`'s browser tests need Playwright's
Chromium:** if this machine has none, run
`npx --yes pnpm@11.20.0 -C exercise exec playwright install chromium` once.

Every command in this file runs from the repository root; every file it
cites is this directory's, `exercise/`, unless it says the repository's. pnpm
is pinned in this directory's `package.json` (`packageManager`), and the commands run
that version through `npx --yes`: a pnpm at another version switches to the
pinned one by itself, and on an Intel Mac that switch fails (#194). The
repository's `exercise` check runs it the same way.

**The replay page** (#32, `replay.html`, `src/replay.tsx`) is the surface
built for GitHub Pages: a recorded session replayed from this origin, with
no drive, no endpoint and nothing fetched but the site's own files. It
publishes `quake-fps`, which is the log of a session of this harness, and
`first-drive`, `cancelled-capture` and `step-limit`, which an earlier harness
recorded. All four were recorded whole (`src/replay/published.ts`);
`voxel-stress` is not published, since its side calls were written after the
session, and the page says so.
Each published recording is a file of its own beside the page,
`data/<name>.js`, and carries its **admission** beside it in the tree:
`src/drive/recorded/<name>.admission.json`, written by
`python3 exercise/scripts/admission.py admit <name>`. The admission names the table
it was admitted under -- a snapshot of the genesis table, written once into
the repository's `scripts/` as `hygiene-admitted-<id>-patterns.tsv` and its siblings -- with
the snapshot's digests, the recording's own digest, and its scrub. A recording
edited since, or a snapshot edited, fails the build; a change to the live
table does not, since each recording stays under its snapshot until it is
admitted again, deliberately. A snapshot no admission names any more is
removed by the next `admit`, which says so, and the build refuses a tree that
still holds one (#257). A published recording with no admission does not
build. The repository's `check_site` (`verify.sh`) scans the built site: the
shell under the Pages table, each recording under its admitted snapshot, then
each against its admission. `scripts/replay-smoke.mjs` opens the built
page under a path, as Pages serves it, and loads a recording through its real
path.

**A newer session on the replay page.** `quake-fps` can be made again from the
log of a later session. This takes what is private out of the log, cuts its long
waits short, makes its pictures smaller, and leaves every line in its place
(`src/drive/real-session.ts`):

```sh
node exercise/scripts/record-session.mjs quake-fps LOG_DIR --folder HOME_OF_THE_RUN=/work --folder ITS_OTHER_FOLDER=/tmp/session
python3 exercise/scripts/admission.py admit quake-fps
```

1. Read the whole text of the log yourself before you publish it. No pattern
   finds a person's habits or the name of another project.
2. Change the words beside the recording, and the speed at which it starts, when
   they are no longer true. Both are in `src/replay/published.ts`.
3. The site withholds each picture until a person has looked at it and adds the
   line `Declared-clean: SHA256 by NAME on YYYY-MM-DD` to the recording's
   `migration`. Admit it again after that.

**Authored examples** (#272; the maintainer's ruling on #32) are published
apart from the recordings, never as sessions: `kitchen-sink` is listed under
"Authored examples (not sessions)" and replayed under the maintainer's
sentence, `EXAMPLE_LABEL` in `src/replay/published.ts`, pinned over the page
for the whole replay. The kitchen sink is one of everything: a session in which
each thing that the harness does happens, most of them once. It leaves out a
change of model, the sandbox and what only an experiment turns on, among
others. [`diet/scenarios/README.md`](../diet/scenarios/README.md) has the whole
list, with the reasons. It is what `diet/scenarios/kitchen-sink.jsonl`
writes (#798), committed as `src/drive/examples/kitchen-sink.json` by
`node exercise/scripts/kitchen-sink.mjs write`: the scenario run on the canned
substrate, its own paths, process and job ids scrubbed (`src/drive/scenario-log.ts`),
and **retimed** -- every `t` placed on assumed rates (`src/drive/retime.ts`),
not measured, which the example's `timing` and its `retimed:` line say. It is admitted by the same `admit`,
under the same snapshot, with an `Authored:` line carrying the sentence where a
recording carries its `Scrubbed:` line.

**The sink lags** (the maintainer's ruling, 2026-11-11). Its `check`, in
verify's `exercise` check, compares the committed log with what the scenario
writes today, lane by lane, and:

- **fails** when `diet/scenarios/kitchen-sink.jsonl` is not the file the
  example was written from (its `scenario_sha256`): a PR that changes the
  scenario writes the example too (`node exercise/scripts/kitchen-sink.mjs write`,
  then `python3 exercise/scripts/admission.py admit kitchen-sink`);
- **warns** when only the code changed what the scenario writes: `STALE`, built
  at the example's `build_commit`, with each lane that differs. On CI the
  warning is an annotation and the lane diff is in the job's summary, so a
  reviewer sees the behaviour change. Nothing fails, so a PR merges without
  writing the example and develop stays green;
- passes when each lane is what the scenario writes.

`exercise/scripts/regenerate-kitchen-sink.sh` catches the example up in one
command: from a clean branch at develop's head, it builds, writes, admits,
checks with `check --current` (which fails on a stale example), and commits.
Dispatch runs it after a merge leaves develop's sink stale, or routes it to a
seat, and merges it ahead of the queue. A PR whose tests need its new behaviour
in the example may write the example itself, as before.

The tests and stories read the example's values through `src/drive/moments.ts`
(#875), by a line's kind and content, never pinned: a stale example is a real
earlier run of the scenario, so what they read stays true of it.

**Driving `diet`.** `?drive` drives `diet`'s own session, served over HTTP
by `diet-drive serve` (`src/drive/http.ts`); the page reaches it same-origin
through the dev server's proxy (`vite.config.ts`). How to start one --
`serve`, then this surface, with a model server or with none -- is in one
place, the repository's [`diet/drive/BEGIN.md`](../diet/drive/BEGIN.md);
this file keeps no recipe of its own.

**The desktop app** (`src-tauri/`) is this page in a native window, and it
starts `serve` itself. On its first launch it asks for a project folder and a
model server, and it takes the MCP servers whose tools the model should have. A switch
there has a session ask the person before the model does something. When a file of the
project names MCP servers, the app shows what they would run, and starts none that the
person has not added.

[`src-tauri/README.md`](src-tauri/README.md) says how to build it, what its
menu does, and where it keeps settings, keys and sessions. It lists the
sessions that it kept, opens an old one to read, and goes on with one in a new
session.

`npx --yes pnpm@11.20.0 -C exercise perf` (`scripts/perf.mjs`) drives a production build in headless
Chromium through three sessions -- the kitchen sink, `first-drive` and
`voxel-stress` -- each in three phases (replay, scroll, pointing), and says
where frames go. Headless Chromium rasterises and composites in software:
its script, style and layout numbers are the app's, its paint and
compositing numbers are not (glass costs frames there and none on a GPU).
Compare runs with each other, not with a machine.

CI runs the same thing as the repository's `exercise` check (`./verify.sh --only exercise`, owned in the repository's `.github/check-owners.tsv`, run by its `.github/workflows/pkg-exercise.yml`).

- **The page is plain until a person opens its details.** It shows what they
  asked, what the model said, one line for each thing that it did, and the
  box. A line opens to the output of a command, or to the lines that an edit
  changed. A call to a tool of an MCP server names the tool, as its server calls
  it for a person, the server, and the first short text that it was given. It
  opens to all that it was given and what it gave. The first page of a session
  says whose tools the model can use beside its own. In the desktop app it leads
  to the sessions that the app has kept. It also names the MCP servers that the
  project recommends there, until the person has answered.
  Under a finished turn stands which files it changed. `Details`, at
  the top, opens the page that shows how all of it was done, and
  `close details` goes back. The block that the person reads stays where it
  stood. The browser keeps the choice, and `?details=on` in the address makes
  it for one visit.
  - **What a person must know or answer is on the plain page.** A question to
    them stands over the box. A message, an answer, a command of their own or
    an output that the model does not have is marked. So is a picture that the
    model server refused, and its mark opens to what the server said. Where the
    server refused the pictures from before a message, that stands under it. A call
    that never began is not said to have run. Where the session keeps only the
    beginning of an output, the page says how much was printed. A command in the
    background that was stopped for that says so. A request that failed says why,
    and a button offers the next step: to ask again, to go on, or to make
    room when the conversation is too long. When the server keeps refusing
    in a session that goes on from an earlier one, another button lets the
    model go on from its notes alone, which can be read first. A rebuild of
    the context is one line that says whether it left anything out. An MCP
    server that did not start is named at the top, and one that stops is named
    where that happened, each with the last lines that it wrote. In the desktop
    app, the page also says that Settings… gives the first one more time. How
    full the context is stands at the top from three quarters on. While the
    page has no connection, it says why. The box keeps what is typed then, also
    before the first connection. It keeps its words and its pictures when the
    page is loaded again. What an earlier session gives back stands in the box
    with its pictures, and the box says that the model does not have it. Where
    a picture cannot be there, the box says which one is missing and why: its
    file is gone, or it was attached in another session. A message that names
    a picture where there is no file goes without one, and the box says that
    too.
  - **Nothing on it moves by itself.** What is new comes in at the end.
    Whoever scrolls up stays where they went, and what a person opens at the
    end stays where they pressed it, on either page. What
    the model does now, and for how long, stands in a row over the box, and
    the row keeps its height when it is empty. A call has its line once it
    runs. While the model still writes it, the row says so, with the name of
    the file and how many lines there are.
  - **A press counts for what the person saw.** Stop and Send have places of
    their own. The second half of a double click does nothing, and a question
    takes no answer in its first half second. After a press, the keyboard is
    in the box.
  - **Forks, keeps, wraps, working memory, the numbers and the levers** are
    with the details. So are the tools of each MCP server, with what they take
    of every request, under `servers`.
- **The last turn can be taken back.** `Undo` stands under it, beside the
  files that it changed. Under a turn that ended short and changed none, it
  stands in the row of the next step. `/undo` in the box does the same. The
  model then has nothing of the turn, and each file that it changed is as it
  was before. What the person had said is in the box again, so that they can
  change it and send it. Another undo takes the turn before that: the button
  there says `Undo this turn too`, until something new is asked. The page
  keeps a line where the turn stood, which opens to what they had said, to the
  model's answer, to what became of the files, and to the folder that holds
  what the turn had written. Under the line stands each file that is not as it
  was before, with the reason: the person changed it since, for example, or
  git ignores it. So does a command that the undo stopped. So does the folder,
  where a file went back that the person may have saved. Where the tool of an
  MCP server ran, it says that what the tool did outside the project folder
  stays, such as a ticket that it made. While the model works, nothing is
  taken back, and the box says to stop it first. A press on `Undo` counts from
  half a second after the button came, since it comes under the turn before as
  soon as one is gone.
  - **The drive can ask first,** and the question stands over the box. Where
    files changed while a command or a tool of an MCP server ran, it names
    them: the person may have saved one of them then, and nobody can tell.
    They can take the turn back with these files or without them. It says too
    that nobody looks at the files which git ignores, and so does the opened
    line of such a turn. What a server's tool did elsewhere stays, and the
    question says that as well.
    Where no file can go back, it names them, says why, and asks whether to
    take back only the conversation. The keyboard is at the question and at
    none of its answers, so that nobody answers it with the next word that
    they type. Tab and Enter answer. `Cancel` and Esc leave everything.
  - **The first command, edit or tool of a server can wait** for the first copy
    of the project's files, which takes seconds in a large project. After one
    second the page says so. After twenty it goes on, and then the files of
    that turn cannot go back.
- **The files that a turn changed** are the ones that the log names once the
  turn is over, whoever wrote them: an edit, a command or a tool of a server.
  Each opens to its changed lines. While a turn runs, and in a log from before
  v59, only the model's edits are known, and the list on top says that it can
  leave files out.
- **With the details open, the trunk is a conversation of blocks.** One block
  per message, role by fill, prose proportional, chain-of-thought italic. Each
  block's header says what went in -- its role, and what it read -- and its
  footer what came out, in one shape for both:
  `+100 tok in 5.0 s (20 t/s pp)`, counting up while it runs (and, while it
  reads, its top edge fills with the new part). A tool call is one block after
  the message that wrote it, by the same rule: its header what writing it
  took, its body like a REPL -- the command, and what it printed under it,
  first lines until opened from under them -- and its footer the tool's stats
  instead of tokens: `18 lines · 475 B in 30 ms`, and its exit.
- **The box stays open while the model works,** in a session that is
  driven. Enter sends what is typed and stops nothing. The message stands
  under the running step, marked `waiting`, until the model reads it. Then
  it stands at its place in the turn, or it is the next turn's ask. Until
  then `take back` puts it back in the box. A turn that is cancelled or
  fails puts it back too. Esc twice cancels the turn.
- **The model's name** stands in the box, and in the header of the details.
  Where the session runs on a person's own server and that server lists
  another model, the name opens the list, by the mouse or the keyboard. Typing
  narrows it. The next message goes to the model that is taken. The page marks
  where the model was changed, and says how much the model can take or that
  the server does not say it. Until a message has gone, it says that the new
  model reads the conversation from the start. The model in use can be taken
  again. The session then reads again how much it can take. While a turn runs
  the list says when a model can be taken. On any other session, and on a
  replay, the name is only a name.
- **The level of effort** stands beside the model in a session on a person's
  own server. It is how much the model is asked to think. It opens a list in
  the same way: the server's own default, `low`, `medium` and `high`, and any
  other level that a person types. It says what a lower level gains and what
  it can cost, and names no level as the best. The next message asks for the
  level that is taken. The page marks where the level was changed, and says
  until a message has gone that the server may read the whole conversation
  again. When a server
  refuses a level, the page says so before the answer that came without it, and
  repeats what the server said.
- **`@` in the box completes the name of a project file.** Typed at the start
  of the text or after a space, it opens a list of the project's files and
  folders, and the letters after it narrow the list. Enter or Tab takes the
  marked entry, a click takes any entry, and Esc closes the list. The message
  then holds the path from the project's folder, without the `@`. The model
  gets the path and not the text of the file, and reads the file with its own
  tools. The list holds what the model's `glob` tool finds. Where the machine
  has ripgrep, that leaves out what the project's ignore rules name. The list
  says so when files may be missing from it: while a large project is read for
  the first time, and when it was too large to read whole. A replay lists
  nothing, and neither does a session with no project folder.
- **`/` in an empty box lists commands.** Three are built in. `/pin` and a fact
  pins the fact, as the field of working memory does, and also while a turn
  runs. `/undo` takes the last turn back. `/refill` rebuilds the context, as
  the refill button of the details does. The others are the person's own, and
  stand before these. They are the Markdown files that OpenCode 2 reads: those
  under `commands/` or `command/` in the project's `.opencode`, and in
  `~/.config/opencode` or the folder that `OPENCODE_CONFIG_DIR` names. Enter
  puts a command's text in the box, and the person sends it with Enter as any
  message, so they see what goes to the model. The words typed after a
  command's name stand where its text says `$ARGUMENTS`, or `$1` to `$9`, and
  otherwise after the text. A file that is left out has a line under the list
  that says why.
  - **A project's command was written by whoever wrote the project.** It is
    only text, and a person sees it before they send it. The box grows with
    its text, up to a part of the window, and says when it holds more than it
    shows. A file that holds a character that does not show is left out.
  - **Some of what OpenCode 2 does with these files is not done here.** A
    shell command in the text (`` !`git diff` ``) is not run, and a file's
    name (`@README.md`) is not replaced by the file: both stay as they are
    written. The fields that name an agent or a model are ignored. The
    commands in an `opencode.json` are not read.
  - **A new session and the settings have no command.** They stay in the
    desktop app's menu (Cmd-N and Cmd-,). This page draws what a model wrote,
    so it must not be able to start a session on another server.
- **A text that begins with `!` is a command for the shell,** and not a
  message, also when it was pasted. The box says so and changes its look, and
  its button says `run`. A space before the `!` makes it a message, and so
  does `![`, which begins a picture in Markdown. Enter runs the command in the
  project folder, in the sandbox that the model's own commands run in. It
  runs at once, also while a turn runs, and nothing asks before it. It
  stands in the conversation under `you ran`, apart from the model's calls,
  with its output and its exit code, and `stop` ends it. The model knows
  nothing of it until the person's next message, which tells it the command,
  the exit code and the output. A session with no project folder runs no
  commands and says so. `@` lists files here too, and Tab takes one. Enter
  always runs the command as it is typed.
- **Behind the curtain** of the details, each server slot other than the
  trunk's is a column. An interview sits level with the trunk message it came
  from, in the slot that served it, with the patches it landed, cabled to it.
  A meditation is drawn across every column, as the one deliberate prefill
  event. Condensed, each side call is a bar that keeps its place and grows as
  it writes. Narrow, the curtain draws no more than the row has room for: bars
  when whole side calls do not fit, closed when bars do not either; then a
  side call opens under the message it came from.
- **Working memory** is on the right of the details: a column when the row has
  room, a drawer on the right edge when it does not. Each side call on screen
  has a line into every entry it wrote. While a session that keeps working
  memory is driven, its field **Pin a fact** takes a fact in the person's own
  words: Enter pins it, and Shift+Enter starts a new line. The model learns it
  with the next message, and each rebuild of the context carries it. A pin is
  marked `pinned by you`, and `edit` and `retire` work on it.
- **Lines** -- the trunk's cables to its side calls, and those into working
  memory -- are traces by default, routed as a wiring harness
  (`src/ui/harness.ts`): each net on its own track in a gutter, forking to
  where it goes, hopping what it crosses. They can be sweeps (curves)
  instead; see settings.
- **Settings** (`settings`, in the header of the details, `src/ui/prefs.ts`)
  are what a person may prefer: theme, mode (dark, light, the system's),
  connectors (traces or sweeps, and a trace's crossings and corners), motion
  (the system's, on, off), lines into memory, the minimap. Remembered in the
  browser; any may be set for one visit from the address by name
  (`?theme=paper&mode=light&connectors=sweep`). Each is a toolbar switch in
  Storybook, and so is whether the details are open. The plain page follows
  the mode, and looks the same in every theme.
- **What `diet` can't emit yet** has a story in Storybook (`Session/Moments`).
  It outlines everything on screen drawn from a field `diet` does not write
  yet -- a session's arm and system prompt size (#678), the server's slots
  (#677), the surface's pre-v5 fork shape and the ratify and extraction lanes
  of its recorded sessions (#427) (`NEEDS` in `src/drive/log.ts`, each need
  with the ticket that closes it) -- naming what it is. A session `diet` drove
  outlines nothing.

## How it is put together

| path | what it is |
| --- | --- |
| `src/drive/log.ts` | The session's log as the surface reads it: `diet/formats/log` (v0 through v3), its types **generated** from the format (the repository's `diet/formats/log/log.ts`, #144) and imported. On top of them, what the surface draws that the log does not say yet is marked AHEAD, each tagged with the step of #117 that will add it. Log v3's tool call -- the `tool_call` line and the delta's `tool_call` piece -- is generated like the rest (#297), and drawn (#300). `log.test.ts` folds every one of `diet`'s valid logs. A node's id is the `seq` of the line it began at. |
| `src/drive/script.ts`, `place.ts` | The authored shape the specimen, the kitchen sink and the recorded sessions are written in -- labels (`q/2`, `i/1`) where the log has `seq` references -- and the step that places a script in the log. A script's `tool.begin`/`tool.end` are placed as log v3's call, served-shaped: the calls' fragments before their response, each `tool_call` line at the call's end (`place.ts` says what that cannot carry). Only the log is folded; stories find nodes by label through `idOf`. |
| `src/drive/projection.ts`, `projections.ts` | **Every placed session, read by `diet`'s own log reader** (#300, ruled 5974717646): the repository's `exercise` check writes each one's PROJECTION (`scripts/export-projections.mjs`) and runs `diet check-log` on it. The projection takes out what the format does not have yet -- side lanes, forks, patches, meditations, and the AHEAD keys -- declared in one list that only shrinks: an entry the format's generated types carry fails the typecheck. |
| `src/drive/transport.ts` | The drive interface: subscribe to the session's log; send an ask, cancel, declare a meditation. |
| `src/drive/http.ts` | The transport against `diet`'s served session: `/events` as server-sent events, `/commands` as JSON. A closed stream asks, once, what it was answered with (finding 17, #117): 410 rebuilds from a new session's first line, anything else is shown to the author with its reason. |
| `src/drive/shell.ts`, `src/drive/shellPage.ts`, `src/ui/ShellPages.tsx`, `src/ui/Setup.tsx` | The desktop app's own pages, while its window has no session: the setup page, a start under way, and why there is no session. What the setup page's fields hold is a pure function of what happened to them (`src/ui/setup.ts`). The app keeps the settings and starts the session, and the page asks it to by name. A browser never shows these pages. |
| `src/ui/Sessions.tsx`, `src/ui/sessions.ts`, `src/ui/OldSession.tsx`, `src/ui/goOn.ts`, `src/ui/GoesOn.tsx`, `src/session/old.ts` | The sessions that the desktop app kept: a list that a person narrows by typing, one of them open to read, and the way to go on with it. A session that goes on from another one (its start line's `resumed_from`) says so at the top of its trunk, in the app and in a browser, and in the app it leads to that one. An old session's log comes whole from the app, and is folded once by the same `fold()` as a live one, with no transport and no composer. A log of 50 MB opens in about a second, since the surface mounts only the trunk's newest blocks until a person asks for more. |
| `src/drive/specimen.ts` | **Authored, not recorded.** One session walking the definition of done, as a script. Deleted when a recorded session replaces it. |
| `src/drive/canned.ts` | A transport that plays the specimen with real timing, and `snapshot()`, the same session stopped at any moment. |
| `src/drive/recorded/quake-fps.json` | **The log of a real session**, as `diet-drive serve` wrote it, with its deltas and its times: nothing is migrated, and the file has one line for each line of the log. `scripts/record-session.mjs` makes it, and its `migration` header says what was changed. Only the replay page plays it (`src/drive/replay-only.ts`): the app carries the recordings below, in one file that it loads for `?session=`, and this one is larger than all of them. |
| `src/drive/recorded/` | **Recorded, not authored** -- adapter-shaped inputs: foreign logs through a PII-scrubbed migration, allowed as stand-ins by #31's fixture rule as amended (Planning, #25, 2026-09-28); the migration is an adapter, not a second parser of `diet`. Sessions the predecessor recorded against a real model, migrated once by `scripts/migrate-recorded.py` (each file's `migration` header says what the migration decided) and scrubbed of names and paths. `?session=first-drive` replays one (also `cancelled-capture`, `step-limit`); `Session/Recorded` stops each where it went wrong. `voxel-stress` is an OpenCode session (`scripts/migrate-opencode.py`): native tool calls, several a step, six tools -- its side calls did not run, and are stitched on by `scripts/stitch-sides.py`, their answers written by a model from the trunk's own text; a stand-in until a drive's recording replaces it. A kind the vocabulary lacks is carried under its own name, never dropped. Deltas and progress frames are synthesized from each response's timings, since neither was recorded. |
| `src/drive/served/` | **Served, as `diet-drive serve` wrote it** -- a log in the format itself, not migrated: `rehearsal-turns-1-4.log` is lines 1-1440 of the rehearsal drive's log (#177), four turns, the fourth stopped mid-answer with its prefill's `progress` lines and no response. Committed under the recorded-fixture rule after the genesis scan. `served.test.ts` folds it at every line; `Session/Live` serves it to `?drive` through a stand-in for `serve` (#288). Beside it, `stopped-in-prefill.ts` is **constructed, not served**: the lines a stop in prefill would add after seq 1185, since no turn in the rehearsal stopped there (ruled on #294); a real capture replaces it. Log v3's tool calls are the courier's own fixtures (`diet/formats/log/fixtures/valid/a-v3-tool-call-*`, #297): `served.test.ts` folds them, through diet's projection, and `Session/Live` serves a ran, a refused and a policy-failed call (#300). |
| `src/drive/examples/kitchen-sink.json` | **Written by a scenario, retimed** (#798): one of everything in one session, as `diet/scenarios/kitchen-sink.jsonl` drives it on the canned scenario substrate -- every line `diet`'s own, the model's replies the scenario's, its times placed on assumed rates (`retime.ts`), not measured. `?session=kitchen-sink` replays it; `Session/Kitchen sink` stops it at moments. Published on the replay page as an example (#272). |
| `src/ui/sets.ts` | The registries for the open sets -- lanes, tools, outcomes, patch ops, reasons, refusals: each known member and how it is drawn, and a neutral fallback, under its own name, for everything else. |
| `src/session/gap.ts`, `useIdleGap.ts` | The idle gap (Q4 on #117), measured on the page: from a turn settling to the person's next accepted command, split into notice, read, compose, away and blocked -- integer ms, summing exactly to the gap -- and carried as `idle_gap` on the command that ends it, which the drive logs as `idle.gap`. `diet` logs it only if that command is admitted (#146); the canned transport does the same. The receipt's sixth number is exact once every gap was measured. |
| `src/session/fold.ts` | The only place an event becomes something drawable. Every node is branded `Folded`, carries the log positions it came from, and the steps of #117 it waits on. A page folds its log as it grows (`folding()`): a piece of an answer goes onto the session that is there, and after any other line the log is folded whole, with the pieces of each answer that has ended put together. `folding.test.ts` holds both to one session. |
| `src/ui/` | The parts. `Block` is the session event; messages, tool calls and lane bars refine it. |
| `src/ui/FileWork.tsx`, `diff.ts`, `work.ts` | The standard file tools drawn as file work (`tool_surface = "standard"`). An `edit` is a diff of its `old_string` and `new_string` -- the lines taken out and put in, with the unchanged lines its strings hold around them, signed as well as coloured -- and a `write` is the file it made. `read`, `grep` and `glob` are one line each (`sets.ts`). The log does not say whether a standard tool's call failed, so a call counts as landed only when its result begins with the tool's success sentence (`work.ts`); any other result is drawn as a failure with the tool's error under it. |
| `src/ui/Changed.tsx`, `Gauge.tsx`, `gauge.ts` | In the header: the files this session changed, from the `edit` and `write` calls that landed (a `bash` call's changes are not guessed, and the list says so), each linking to its last call (one file is one row when the paths agree after `./`, `/./` and a closing slash are folded and, where a call's `cwd` is in the log, an absolute path under it is made relative; `cwd` is logged for `bash`, so a `write` or `edit` named by an absolute path, or by `~/`, is its own row unless the log names the directory); and the context gauge, the prompt of the last answered trunk request (`timings`, or `usage`) out of the window `session.start` names in `step_and_output_limits`, with a tick at the size a meditation's line says the context is rebuilt at. |
| `src/ui/Approval.tsx`, `src/drive/question.ts` | The question before a call (#1251), over the box of either page: the command, the lines that go and come, or what a server's tool is given, and three answers. |
| `src/ui/Plain.tsx`, `PlainBox.tsx`, `plain.ts`, `plain.css` | The plain page. `SessionView` draws either page over one fold, one clock and one composer, so a draft stays as the details open and close. `plain.ts` holds each sentence and what it depends on, as pure functions. The log does not say that a call to an MCP server's tool failed, so it is known by the words that `diet` puts before the tool's error, or in the place of a result that did not come. `plain.css` gives the theme's tokens plain values, so what both pages share is flat without a rule of its own. |
| `src/stories/` | `Session/Plain`: the plain page in each of its states, from sessions that `day.ts` tells. Every one is held to type of 13 pixels or more, a contrast of 4.5 to 1 or more, and nothing that blurs or moves by itself, dark and light (`plainly.ts`). The other stories show the page with its details open. `Session/Moments`: the whole surface at eleven moments of the specimen. `Session/Recorded`: a real session where it went wrong. `Session/Kitchen sink`: one of everything, as a scenario drives it. `Session/Failures`: every way a session fails, drawn. `Session/Setup`: the desktop app's own pages. `Session/Sessions`: the sessions that it kept, as a list, open to read and gone on with. `Session/Live`: the canned transport, to drive by hand, and one ask driven by the test. `Parts`: one story per state each part distinguishes, and each open set's fallback. |

Theme tokens (`src/theme/tokens.css`) are named for kinds of text and
meanings, never for faces or hues; several resolve to the same value on
purpose. Surfaces bind to tokens that say how a thing sits -- relief (in
the prefix, being written, evicted at a meditation, beside it), glass, light,
texture, the live field -- and every default is neutral.

With the details open, a look is a **theme** and a **mode**. `tokens.css` is
the dark palette and every default, and `themes/light.css` the light palette. A theme's file in
`src/theme/themes/` sets only what it treats differently, under
`[data-theme]`, and what it treats differently by mode under
`[data-theme][data-mode]`, so each token has one home per look and nothing
depends on import order. The palette makes every colour an LED with the
meaning it has on a server: blue is you, white the model, green work, amber
attention, red a fault; violet, magenta and cyan are diet, asking, deciding
and reading (the lamps are in `tokens.css`). `bloom` is frosted slabs over
pools of their own colour, glass beside the prefix, light pooled where the
work is, what runs glowing while it runs, each header and footer a shaded band.
`paper` is the same meanings flat and printed. `emboss` raises the prefix
out of one material, square-edged, lit from the top left.
The mapping behind all of them: material = in the prefix, glass = beside it,
light = happening now.
