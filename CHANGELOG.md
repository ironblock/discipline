# Changelog

This file says what changed in each version for a person who uses it, newest first. [`docs/releases.md`](docs/releases.md) says what each version means, also for the versions before 0.4.0.

## [Unreleased]

### Added

- **The app says which MCP servers a project recommends.** When a file of the project names some, the setup page shows what each one would run. No such server starts before you have added it. ([#1239](https://github.com/ironblock/discipline/issues/1239))
  - You add a server, or you say **Not now**. The page asks again when the file has changed.
  - The app reads `.mcp.json`, `.vscode/mcp.json` and `opencode.json` in the project folder.

### Changed

- The advice beside the level of effort names no level any more. It says what a lower one gains, and that the model may skip steps there. Before, it said to try `low` first on a small context window. ([#1192](https://github.com/ironblock/discipline/issues/1192))

### Fixed

- The app no longer writes over its `mcp.json` when it cannot read that file, for example because of a comma too many. Before, a pasted block took the place of all that was in it. The page names the file, and no session starts until you mend it or remove it. ([#1239](https://github.com/ironblock/discipline/issues/1239))

## [0.6.1] - 2026-12-28

This version mends five faults and adds nothing. The main one: Stop now works at once when your model server is asleep or out of reach.

The app runs on a Mac with macOS 14 or newer. Before the release it was tried on macOS 26 with an Intel processor alone. The app needs a model server that speaks the OpenAI API, such as vLLM or llama.cpp. Discipline is experimental, and it is no replacement for a production tool.

### Open the app

1. Download `exercise-0.6.1-apple-silicon.tar.gz` or `exercise-0.6.1-intel.tar.gz`, whichever fits your Mac.
2. Open the file, and move `exercise` to your Applications folder. If you have an older version, quit it first, and let the new one take its place. Your settings and your sessions stay.
3. Start `exercise` once. macOS refuses, because the app is not notarized by Apple. Open System Settings, go to Privacy & Security, and choose **Open Anyway**.
4. Fill in the setup page, if this is your first version. It asks for a project folder, the address of your server, a model and a context window. It also takes a key, if your server wants one.

The model's commands run in a sandbox. The app asks before each one only when you turn on the switch for that.

- A command can write only in the project folder and in a temporary folder.
- A command can read every file that you can read, except in places that are known to hold secrets, such as `~/.ssh` and `~/.aws`.
- A command can use the network.
- An MCP server runs outside the sandbox, with your own rights. The app starts only the servers that you add.

### Fixed

- When your model server is asleep or out of reach, Stop works at once. Before, it had to wait until macOS gave up on the server, which takes up to 75 seconds. A quit of the app no longer waits for ten seconds then, and the log of the session has its end. ([#1267](https://github.com/ironblock/discipline/pull/1267))
- When you press Stop just as a message goes out, the turn no longer ends with "could not connect". ([#1267](https://github.com/ironblock/discipline/pull/1267))
- When you press Stop before a command for the background has begun, it does not start. Before, it could start all the same and run on. That happened mostly in the first seconds of a session, in a large project. ([#1266](https://github.com/ironblock/discipline/pull/1266))
- When a session ends in the middle of a turn, its page also names the files that a command changed in that turn. The end waits until the files are compared, for four seconds at most. ([#1261](https://github.com/ironblock/discipline/issues/1261))
- You may run `serve` yourself and have two pages of one session open. A page that was offline while you answered a question on the other one now closes that question as soon as it is back. Before, it kept the question until the command had ended. ([#1267](https://github.com/ironblock/discipline/pull/1267))

### Not there yet

- The switch cannot be changed while a session runs, and a yes to everything cannot be taken back. To change either, start a session from the setup page. You can then go on with the old one from the list.
- Undo in a session that goes on from an old one reaches only the turns of the new one. An undo cannot be taken back.
- An MCP server that is reached over the network needs `npx mcp-remote` and its address in the block.
- A session itself gives an MCP server 30 seconds to start, and goes on without one that needs longer. **Try the servers** on the setup page has more time, for example to sign in again.
- The app does not say which MCP servers a project recommends. ([#1239](https://github.com/ironblock/discipline/issues/1239))
- The app is not notarized, and it does not update itself.

## [0.6.0] - 2026-12-25

You can now have the app ask you before the model does something. One switch on the setup page turns that on, and it is off at first.

This version also mends five faults. The worst of them left the model at work on your files after the app had crashed.

The app runs on a Mac with macOS 14 or newer. Before the release it was tried on macOS 26 with an Intel processor alone. The app needs a model server that speaks the OpenAI API, such as vLLM or llama.cpp. Discipline is experimental, and it is no replacement for a production tool.

### Open the app

1. Download `exercise-0.6.0-apple-silicon.tar.gz` or `exercise-0.6.0-intel.tar.gz`, whichever fits your Mac.
2. Open the file, and move `exercise` to your Applications folder. If you have an older version, quit it first, and let the new one take its place. Your settings and your sessions stay.
3. Start `exercise` once. macOS refuses, because the app is not notarized by Apple. Open System Settings, go to Privacy & Security, and choose **Open Anyway**.
4. Fill in the setup page, if this is your first version. It asks for a project folder, the address of your server, a model and a context window. It also takes a key, if your server wants one.

The model's commands run in a sandbox. The app asks before each one only when you turn on the switch for that.

- A command can write only in the project folder and in a temporary folder.
- A command can read every file that you can read, except in places that are known to hold secrets, such as `~/.ssh` and `~/.aws`.
- A command can use the network.
- An MCP server runs outside the sandbox, with your own rights. The app starts only the servers that you add.

### Added

- **A switch to be asked first.** Turn on **Ask me before the model does something** on the setup page. Each command, each change to a file and each tool of an MCP server then waits for your yes. ([#1251](https://github.com/ironblock/discipline/issues/1251))
  - The page shows what would happen. You say yes, yes to everything in this session, or no.
  - When you save a file while a change to it waits, your yes does not write over what you saved. Where the question is not true any more, the page asks again, and shows the change as it is now.
  - The model still reads and searches files without asking. A command always waits, also one that only reads, such as `ls`.
  - The switch is off at first. It counts once you start a session from that page.

### Changed

- **`serve` asks before the model does something, or it does not.** It asks with `approval = "ask"` in a regimen, or with `serve --approval ask`, as the switch in the app has it. Before, a regimen could have it ask about commands alone, and it judged each one by a list. ([#1251](https://github.com/ironblock/discipline/issues/1251))
  - A regimen of your own that has `allowed_commands` and does not say `approval` asks before nothing now. Its commands still run in the sandbox, unless it says `isolation = "none"`. Write `approval = "ask"` in it to be asked. `serve` reads neither `allowed_commands` nor `approval_policy` any more.
  - No list refuses a command any more. Before, a session that asked always refused `sudo`, `docker`, `git push`, `git reset --hard` and a few others. Now each of them runs like any other command.
  - A yes for the session is a yes to everything, also with `POST /approve`. Before, it covered the commands of one kind.
  - A yes for a whole project is gone. You can delete the folder `~/.local/state/discipline/approvals`. If you set `XDG_STATE_HOME`, it is in that folder.
  - A program of your own that answers the questions gets other fields. `event: waiting` has the `name` and the `arguments` of the call, in place of `command`, `reason` and `segments`.

### Fixed

- When an MCP server asks you to sign in, the setup page waits while you do that in your browser, for ten minutes at most. **Stop waiting** ends it sooner. Before, the app gave up after 30 seconds, and the next try began from the start. ([#1249](https://github.com/ironblock/discipline/issues/1249))
  - `diet-drive mcp-tools` waits as long.
- When the app crashes, or when you force it to quit, its session ends too. You can go on with that session at the next start. Before, the model worked on where nobody could reach it, and it could still change your files. ([#1252](https://github.com/ironblock/discipline/issues/1252))
  - The session of a `serve` profile still runs on, if the profile has its credential in a file or has none.
- After a rebuild of the context, a side question is taken only once the model has answered again. Until then it is refused, and the page says why. Before, it was asked, and you could not go on with that session later. ([#1254](https://github.com/ironblock/discipline/issues/1254))
  - A question about a step from before the rebuild stays refused.
  - An older session that has such a question can still only be read.
- With `interview_timing = "during_turn"` in a regimen, a session could stay busy for good after a turn, and what you said next never reached the model. That happened when the context window was nearly full, and when a summary of the context failed. ([#1256](https://github.com/ironblock/discipline/issues/1256))
- On Linux, an undo leaves a new file of yours alone. Before, it could in rare cases take that file for an older one and remove it. It asked you first then, and it kept a copy. ([#1263](https://github.com/ironblock/discipline/pull/1263))

### Not there yet

- The switch cannot be changed while a session runs, and a yes to everything cannot be taken back. To change either, start a session from the setup page. You can then go on with the old one from the list.
- When a session ends in the middle of a turn, the page often does not name the files that a command changed in that turn. ([#1261](https://github.com/ironblock/discipline/issues/1261))
- Undo in a session that goes on from an old one reaches only the turns of the new one. An undo cannot be taken back.
- An MCP server that is reached over the network needs `npx mcp-remote` and its address in the block.
- A session itself gives an MCP server 30 seconds to start, and goes on without one that needs longer. **Try the servers** on the setup page has more time, for example to sign in again.
- The app does not say which MCP servers a project recommends. ([#1239](https://github.com/ironblock/discipline/issues/1239))
- The app is not notarized, and it does not update itself.

## [0.5.0] - 2026-12-24

The app now opens as a plain page, and it has most of what 0.4.0 still lacked. You can go on with an old session, take a turn back, choose how much the model thinks, and give it tools from MCP servers.

This version also mends many faults. The worst of them could block a session for good, lose a part of a file, or change what you had typed.

The app runs on a Mac with macOS 14 or newer. Before the release it was tried on macOS 26 with an Intel processor alone. The app needs a model server that speaks the OpenAI API, such as vLLM or llama.cpp. Discipline is experimental, and it is no replacement for a production tool.

### Open the app

1. Download `exercise-0.5.0-apple-silicon.tar.gz` or `exercise-0.5.0-intel.tar.gz`, whichever fits your Mac.
2. Open the file, and move `exercise` to your Applications folder. If you have 0.4.0, quit it first, and let the new one take its place. Your settings and your sessions stay.
3. Start `exercise` once. macOS refuses, because the app is not notarized by Apple. Open System Settings, go to Privacy & Security, and choose **Open Anyway**.
4. Fill in the setup page, if this is your first version. It asks for a project folder, the address of your server, a model and a context window. It also takes a key, if your server wants one.

The model's commands run in a sandbox, and the app does not ask before each one.

- A command can write only in the project folder and in a temporary folder.
- A command can read every file that you can read, except in places that are known to hold secrets, such as `~/.ssh` and `~/.aws`.
- A command can use the network.
- An MCP server runs outside the sandbox, with your own rights. The app starts only the servers that you add.

### Added

- **Going on with an old session.** **Go on** stands beside each session in the list, and in an old session that is open. The new session has the old conversation, the notes and what you pinned, and it works in the same project folder. ([#1179](https://github.com/ironblock/discipline/issues/1179))
- **When an old session is refused.** Another server may keep refusing something from the old conversation. The page then offers to go on from the model's notes alone. ([#1223](https://github.com/ironblock/discipline/issues/1223))
- **The way back to it.** When the app opens on an empty session, **Earlier sessions** on that page opens the list. Before, only the File menu led there. ([#1243](https://github.com/ironblock/discipline/pull/1243))
- **Undo.** `Undo` under the last turn, or `/undo` in the ask box, takes the turn back. The files that it changed are as they were before it, the model knows nothing of it, and your words are in the box again. ([#1180](https://github.com/ironblock/discipline/issues/1180))
  - A file that you changed since then stays as it is, and the page names it.
  - Where files changed while a command ran, the page asks first, and you can leave those files as they are.
  - What an undo takes away is kept in a folder.
  - In a very large project the files cannot go back. The page says so, and then asks first.
  - What a tool of an MCP server did elsewhere stays, such as a ticket that it made.
- **Tools from MCP servers.** Paste the block that the page of a server gives into the setup page, and the model can use the tools of that server. ([#1184](https://github.com/ironblock/discipline/issues/1184))
  - The app starts each server once before the session does. It names the server's tools, and says how much of the context window they take.
  - The model uses these tools without asking you, so add only servers that you trust.
  - When a server does not start, the page says why. When one stops later, the page says so, and the session goes on.
- **How much the model is asked to think.** You choose a level of effort on the setup page or beside the model's name, and the next message goes at that level. On a small context window, try `low` first. ([#1182](https://github.com/ironblock/discipline/issues/1182), [#1192](https://github.com/ironblock/discipline/issues/1192))
- **Commands of your own.** A message that begins with `!` runs as a command in the project folder. The model is told what it printed with your next message. ([#1197](https://github.com/ironblock/discipline/pull/1197))
- **Every file that a turn changed.** The page also names the files that a command changed, and shows the lines. Before, it knew only the model's own edits. ([#1180](https://github.com/ironblock/discipline/issues/1180))
- **`/pin` and a fact** in the ask box pins the fact, so that no rebuild loses it. ([#1219](https://github.com/ironblock/discipline/pull/1219))
- **What a wrap costs.** A wrap keeps a part of a long output in its place. Its window now says beforehand how many tokens the server reads again. ([#1035](https://github.com/ironblock/discipline/issues/1035))
- **How often a setting works.** `diet-drive table` says for each arm how likely it is that at least one of three runs is right, and that all three are. ([#965](https://github.com/ironblock/discipline/issues/965))
- **What each run's turns did.** `diet-drive table` shows it before the means: the phase that each turn opened in, the start of its reply, and what became of its phase proposals. ([#1085](https://github.com/ironblock/discipline/issues/1085))

### Changed

- **The page is plain.** The page shows what you asked, what the model said, and one line for each thing that it did. A line opens to the output, or to the lines that changed. ([#1219](https://github.com/ironblock/discipline/pull/1219))
- **When something goes wrong,** a button on the page offers the next step.
- **What the page showed before** is behind **Details**, and the app remembers whether you opened it.
- A rebuild of the context lists only the messages that the model had. The page marks the others, and you can send them again. ([#1197](https://github.com/ironblock/discipline/pull/1197))
- A regimen that does not say otherwise now asks the model for its notes before a rebuild, and keeps the newest steps. The app did both before. ([#1208](https://github.com/ironblock/discipline/pull/1208))
- The menu for a side question offers one question about the whole turn first. The older questions are under "more". ([#1218](https://github.com/ironblock/discipline/pull/1218))

### Fixed

**Sessions that stopped or lost something**

- When the server refuses a text, the session goes on without it. The page marks what the model does not have. Before, such a text could block the session for good. ([#1200](https://github.com/ironblock/discipline/issues/1200), [#1197](https://github.com/ironblock/discipline/pull/1197))
- When the server's limit cuts off an answer in the middle of a tool call, the turn goes on. The model is told to write a long file in parts. Before, the turn failed, and a long file could never be written. ([#1205](https://github.com/ironblock/discipline/issues/1205))
- When the model calls a tool that does not exist, it is told so, with the names that are nearest, and the turn goes on. Before, one wrong letter in a name ended the turn. ([#1228](https://github.com/ironblock/discipline/pull/1228))
- When you quit the app or close its window while the model works, the app asks you first. It says that the turn stops, and that what it changed in your files stays. The app also asks when a command of yours still runs, and it never holds up a logout or a restart. ([#1243](https://github.com/ironblock/discipline/pull/1243))
- When you quit the app after a long session, the session's record is kept. Before, the app stopped the program that writes it after ten seconds, and the file stayed empty. ([#1183](https://github.com/ironblock/discipline/issues/1183))
- When `diet-drive` cannot write the session's log, for example on a full disk, it ends, and the model's commands end with it. Before, commands in the background ran on, and nothing stopped them. ([#1225](https://github.com/ironblock/discipline/pull/1225))
- A session can start from the last rebuild of an old one (`--carry`). It keeps what you had said before that rebuild, and the list of files that had changed by then. Before, both were gone after the next rebuild. ([#1209](https://github.com/ironblock/discipline/issues/1209))
- Some model servers send a call without an id, or one id twice. The session now gives such a call an id of its own. Before, `check-log` refused the log of that session. ([#1204](https://github.com/ironblock/discipline/pull/1204))
- When you clear or wrap an output, that holds after you close a tangent. Before, the close could bring the whole output back. ([#1214](https://github.com/ironblock/discipline/issues/1214))

**Your files, and what a command prints**

- A file that the model writes or edits is never left half written. When the disk is full, the file stays as it was, and the model is told so. Before, a large file could lose a part while the model was told that the edit had worked. ([#1225](https://github.com/ironblock/discipline/pull/1225), [#1234](https://github.com/ironblock/discipline/pull/1234))
- The model gets everything that a command printed, also on a busy machine. Before, it could be told that the command had printed nothing. ([#1225](https://github.com/ironblock/discipline/pull/1225))
- A command that prints without end does not fill your disk any more. The session keeps the first 256 MB of an output, and the command runs on. In the background, a command is stopped once it has printed 1 GB. ([#1225](https://github.com/ironblock/discipline/pull/1225))
- When you stop a command that has printed very much, the model gets the beginning and the end of that. Before, it got up to 3 MB, and your next message began with a rebuild of the context. ([#1225](https://github.com/ironblock/discipline/pull/1225))
- `diet-drive` takes its folders out of your computer's temporary folder when it ends. ([#1237](https://github.com/ironblock/discipline/pull/1237))

**What you type, and pictures**

- What you type in the Mac app stays as you typed it. Before, macOS changed straight quotes into curly ones and `--` into a dash, so the model read other code than you had typed. The app marks no misspelled words any more, because macOS changes the text only where it checks the spelling. ([#1235](https://github.com/ironblock/discipline/pull/1235))
- When your model server refuses a picture, the page says so at the picture, and shows what the server said. The next picture is tried. Before, only the model was told, and it got no other picture in that session. ([#1244](https://github.com/ironblock/discipline/pull/1244))
- When you come back from Settings, or load the page again, the pictures in the box are still there, as its words are. ([#1226](https://github.com/ironblock/discipline/pull/1226))
- When your message has a word that ends in `.png` and names no file, it goes to the model as you wrote it. Before, "save it as icon.png" was refused, and so was the address of a picture on the web. ([#1233](https://github.com/ironblock/discipline/pull/1233))
- When a picture cannot go with your message, the box says why, and what you can do. An upload that has no answer ends after a minute. ([#1233](https://github.com/ironblock/discipline/pull/1233))

**The page**

- A long session stays quick while the model writes, also when the model is fast. Before, a letter that you typed could take almost a second to appear. ([#1215](https://github.com/ironblock/discipline/pull/1215), [#1220](https://github.com/ironblock/discipline/pull/1220), [#1222](https://github.com/ironblock/discipline/pull/1222))
- When you scroll up while the model writes, you stay there. Before, the page could take you back to its end. ([#1219](https://github.com/ironblock/discipline/pull/1219))
- When you open something at the end of the page, it stays where you pressed it. ([#1231](https://github.com/ironblock/discipline/pull/1231))
- The mark on a wrapped output counts what the server really reads again. ([#1035](https://github.com/ironblock/discipline/issues/1035))

**On a Mac**

- With Xcode, the first `git` of a session is as quick as the next one. Before, it could take four seconds. The same holds for `make`, `cc`, `swift` and other tools that builds use. ([#1242](https://github.com/ironblock/discipline/pull/1242))
- When you stop a command, what it was just starting stops too. Before, about every third stop of a command that starts one program after another left one of them running. ([#1225](https://github.com/ironblock/discipline/pull/1225))
- A session no longer hangs when a server starts in the same moment as one of the session's own helpers. ([#1236](https://github.com/ironblock/discipline/pull/1236))

**Rebuilds with a regimen of your own**

- When you stop the model while it sums up the older messages (`meditation_carry = "native_summary"`), it stops at once. ([#936](https://github.com/ironblock/discipline/issues/936))
- When the model answers the question before a rebuild with the question's own example, the session keeps no note of it. ([#20](https://github.com/ironblock/discipline/issues/20))

### Not there yet

- Undo in a session that goes on from an old one reaches only the turns of the new one. An undo cannot be taken back.
- An MCP server that is reached over the network needs `npx mcp-remote` and its address in the block. Where it asks you to sign in, the app waits only 30 seconds for that. Sign in from Terminal first, with `npx -y mcp-remote` and the address. ([#1249](https://github.com/ironblock/discipline/issues/1249))
- The app does not say which MCP servers a project recommends. ([#1239](https://github.com/ironblock/discipline/issues/1239))
- The app is not notarized, and it does not update itself.

## [0.4.0] - 2026-12-22

This is the first version with an app to download. The app is called `exercise`, and it runs on a Mac with macOS 14 or newer. Until now it was tried on macOS 26 alone.

The app needs a model server that speaks the OpenAI API, such as vLLM or llama.cpp. Discipline is experimental, and it is no replacement for a production tool.

### Open the app

1. Download `exercise-0.4.0-apple-silicon.tar.gz` or `exercise-0.4.0-intel.tar.gz`, whichever fits your Mac.
2. Open the file, and move `exercise` to your Applications folder.
3. Start `exercise` once. macOS refuses, because the app is not notarized by Apple. Open System Settings, go to Privacy & Security, and choose **Open Anyway**.
4. Fill in the setup page. It asks for a project folder, the address of your server, a model and a context window. It also takes a key, if your server wants one.

The model's commands run in a sandbox, and the app does not ask before each one.

- A command can write only in the project folder and in a temporary folder.
- A command can read every file that you can read, except in places that are known to hold secrets, such as `~/.ssh` and `~/.aws`.
- A command can use the network.

### Added

- **A session on any server that speaks the OpenAI API.** Nothing has to be registered, and no file has to be written. ([#1189](https://github.com/ironblock/discipline/pull/1189), [#1190](https://github.com/ironblock/discipline/pull/1190))
- **A context window of at most 131,072 tokens.** You can type a larger number, if your server has it. ([#1202](https://github.com/ironblock/discipline/pull/1202))
- **A rebuilt context that keeps the work.** Before the context is full, the session asks the model what it knows that stands nowhere else. The new context holds those notes, your messages, the model's last steps, and older steps without their long outputs. ([#1167](https://github.com/ironblock/discipline/pull/1167), [#1188](https://github.com/ironblock/discipline/pull/1188))
- **In the ask box,** `@` completes the name of a file in the project, and `/` opens your own commands from the folder `.opencode`. A message that you send while the model works reaches it after its current step. ([#1193](https://github.com/ironblock/discipline/pull/1193), [#1194](https://github.com/ironblock/discipline/pull/1194), [#1191](https://github.com/ironblock/discipline/pull/1191))
- **Within a session,** you can pin a fact so that no rebuild loses it, and change to another model of the same server. ([#1191](https://github.com/ironblock/discipline/pull/1191), [#1196](https://github.com/ironblock/discipline/pull/1196))
- **The page shows** each edit as a diff, the files that changed, and how full the context is. ([#1185](https://github.com/ironblock/discipline/pull/1185))
- **Old sessions.** The app lists them, and opens one to read. ([#1195](https://github.com/ironblock/discipline/pull/1195))
- **Notes by hand.** You can keep a passage, ask the model a side question, or put a short text in the place of a long result. ([#1024](https://github.com/ironblock/discipline/pull/1024), [#1026](https://github.com/ironblock/discipline/pull/1026), [#1033](https://github.com/ironblock/discipline/pull/1033))
- **Comparisons.** `diet-drive pair` and `diet-drive arms` run one scripted session under several settings, and `diet-drive table` compares what each cost. ([#940](https://github.com/ironblock/discipline/pull/940), [#951](https://github.com/ironblock/discipline/pull/951), [#941](https://github.com/ironblock/discipline/pull/941))

### Changed

- A rebuild keeps each of your messages word for word, and names the files that the model changed. ([#1126](https://github.com/ironblock/discipline/pull/1126), [#1135](https://github.com/ironblock/discipline/pull/1135))
- Each sandboxed session has a temporary folder of its own. ([#836](https://github.com/ironblock/discipline/pull/836))

### Fixed

- When the server refuses a message before the model has begun to work, that message does not come back at a rebuild of the context. Before, it could block the session for good. ([#1203](https://github.com/ironblock/discipline/pull/1203))

### Removed

- What the prototype does not run. [`docs/removed.md`](https://github.com/ironblock/discipline/blob/develop/docs/removed.md) has a line for each part, and says which old logs no longer read. ([#1164](https://github.com/ironblock/discipline/pull/1164))

### Not there yet

- Going on with an old session ([#1179](https://github.com/ironblock/discipline/issues/1179))
- A setting for the model's effort ([#1182](https://github.com/ironblock/discipline/issues/1182))
- Undo ([#1180](https://github.com/ironblock/discipline/issues/1180))
- Tools from MCP servers ([#1184](https://github.com/ironblock/discipline/issues/1184))
- A way on when the server refuses a text in the middle of a turn. It can still block a session, and then only a new session helps. ([#1200](https://github.com/ironblock/discipline/issues/1200))
