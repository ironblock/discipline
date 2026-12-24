# Changelog

This file says what changed in each version for a person who uses it, newest first. [`docs/releases.md`](docs/releases.md) says what each version means, also for the versions before 0.4.0.

## [Unreleased]

### Added

- **How much the model is asked to think.** You choose a level of effort on the setup page or beside the model's name in a session, and it holds from the next message on. ([#1182](https://github.com/ironblock/discipline/issues/1182))
- **`/pin` and a fact** in the ask box pins the fact, so that no rebuild loses it.
- **Undo.** `Undo` under the last turn, or `/undo` in the ask box, takes the turn back. The files that it changed are as they were before it, the model knows nothing of it, and your words are in the box again. A file that you changed since then, or between two steps of the turn, stays as it is, and the page names it. Where files changed while a command or a tool of an MCP server ran, it asks first, and you can leave those files as they are. It asks too where no file can go back. What an undo takes away is kept in a folder. What a tool of an MCP server did elsewhere stays, such as a ticket that it made, and the page says so. Another undo takes the turn before that. ([#1180](https://github.com/ironblock/discipline/issues/1180))
- **Every file that a turn changed.** The page also names the files that a command or a tool of an MCP server changed, and shows the lines. Before, it knew only the model's own edits. ([#1180](https://github.com/ironblock/discipline/issues/1180))
- **Commands of your own.** A message that begins with `!` runs as a command in the project folder. The model is told what it printed with your next message. ([#1197](https://github.com/ironblock/discipline/pull/1197))
- **The way back to an earlier session.** When the app opens on an empty session, **Earlier sessions** on that page opens the list of the ones that it has kept. Before, only the File menu led there.
- **Advice for a small context window.** The setup page and the list of levels say to try `low` effort first. ([#1192](https://github.com/ironblock/discipline/issues/1192))
- **How often a setting works.** `diet-drive table` says for each arm how likely one run of three is right, and how likely all three are. ([#965](https://github.com/ironblock/discipline/issues/965))
- **A batch's turns.** `diet-drive table` shows each run's turns above its means: the phase each turn opened in, the start of its reply, and its phase proposals with their results. ([#1085](https://github.com/ironblock/discipline/issues/1085))
- **What a wrap costs.** A wrap keeps a part of a long output in its place. Its window now says beforehand how many tokens the server reads again. ([#1035](https://github.com/ironblock/discipline/issues/1035))
- **Tools from MCP servers.** Paste the block that the page of a server gives into the setup page, and the model can use the tools of that server. Another block adds to the servers that are kept, and each has a Remove of its own. The page names the tools of each server, because the model uses them without asking you. The app starts each server once before the session does. It says why one does not start, and how much of the context window the tools take. In a session, each call is one line that names the tool, its server and what the call is about. When a server stops, the page says so, and the session goes on. `serve --mcp FILE` takes the same block from a file. A server runs outside the sandbox with your own rights, so add only servers that you trust. ([#1184](https://github.com/ironblock/discipline/issues/1184))

### Changed

- **The page is plain.** It shows what you asked, what the model said, and one line for each thing that it did. A line opens to the output, or to the lines that changed. When something goes wrong, a button offers the next step. All that the page showed before is behind **Details**, and the app remembers whether you opened it.
- A rebuild of the context lists the messages that the model had. A message that met a busy server, or that you stopped before the model said anything, is not among them. Neither is what you said in a tangent that you closed. The page marks each, and you can send it again. ([#1197](https://github.com/ironblock/discipline/pull/1197))
- The menu for a side question offers one question about the whole turn first. The older questions are under "more".

### Fixed

- What you type in the Mac app stays as you typed it. Before, macOS changed straight quotes into curly ones, `--` into a dash and three dots into one sign, so the model read other code than you had typed. The app marks no misspelled words any more, because macOS changes the text only where it checks the spelling.
- When the server refuses a text, the session goes on without it. That holds for a message, for one that you send while the model works, and for the output of a command. The page marks what the model does not have. Before, such a text could block the session for good. ([#1197](https://github.com/ironblock/discipline/pull/1197))
- When you quit the app or close its window while the model works on a turn, the app asks you first, as New Session does. The question now says that the turn stops, and that what it changed in your files stays. Before, a quit ended the turn without a question. The app also asks when a command of yours still runs. It never holds up a logout or a restart of the Mac.
- When you quit the app after a long session, the session's record is kept. The app closes at once. `diet-drive`, the program that runs the session, goes on until it has written `session.record.jsonl`. Before, the app stopped it after ten seconds, and the file stayed empty. ([#1183](https://github.com/ironblock/discipline/issues/1183))
- When the server's limit cuts off an answer in the middle of a tool call, the turn goes on. The model is told to write a long file in parts. Before, the turn failed, and a long file could never be written. ([#1205](https://github.com/ironblock/discipline/issues/1205))
- When the model calls a tool that does not exist, it is told so, with the names that are nearest, and the turn goes on. Before, one wrong letter in a name ended the turn.
- When the model answers the question before a rebuild with the question's own example, the session keeps no note of it. ([#20](https://github.com/ironblock/discipline/issues/20))
- When you stop the model while it sums up the older messages for a rebuild (`meditation_carry = "native_summary"`), it stops at once. Before, the stop was refused, or it came only after the summary. ([#936](https://github.com/ironblock/discipline/issues/936))
- The mark on a wrapped output counts what the server really reads again. Before, it also counted the long output that the wrap had taken away. ([#1035](https://github.com/ironblock/discipline/issues/1035))
- When you clear or wrap an output, that holds after you close a tangent. Before, the close could bring the whole output back, and you could not go on with that session later. ([#1214](https://github.com/ironblock/discipline/issues/1214))
- When you go on with an old session, the model keeps every output that the server had taken before, also when the server refuses your first message. When the server refuses the next message too, the last output of the old session leaves the conversation, and the page says so. Another server may refuse that output for good, and then no message would get through. ([#1214](https://github.com/ironblock/discipline/issues/1214))
- When you go on with an old session on another server, that server may keep refusing something further back in it. The page says so after the second refusal, and offers to go on from the model's notes alone. The old session stays whole. Before, every message was refused, and nothing led on. ([#1223](https://github.com/ironblock/discipline/issues/1223))
- When a message of an old session comes back to the box, its pictures come back too, also when you had sent a picture without words. When the file of a picture is gone, the box says so. Before, a picture could be lost without a word. ([#1214](https://github.com/ironblock/discipline/issues/1214))
- When the page is loaded again, the pictures in the box are still there, as its words are. In the app that is each time that you come back from Settings or from the list of sessions. Before, the words stayed and the pictures were gone without a word. ([#1214](https://github.com/ironblock/discipline/issues/1214))
- When your message has a word that ends in `.png` and names no file, it goes to the model as you wrote it. The box says that no picture went along. Before, "save it as icon.png" was refused, and so was the address of a picture on the web.
- When a picture cannot go with your message, the box says why, and what you can do. An upload that has no answer ends after a minute. Before, the box named some of the reasons by a code, and you could not send anything while an upload had no answer.
- When your model server refuses a picture, the page says at the picture that the model did not get it, and shows what the server said. That holds for a picture that you send, and for one that the model reads. Another model, or another server that you go on with, may refuse the pictures from before, and the page says that under your message. Before, only the model was told, and it could describe a picture that it had never had.
- When your model server refuses one picture, for example because it is too large, the model gets the next one. Before, it got no other picture in that session.
- A session that starts from the last rebuild of an old one (`--carry`) keeps what you had said before that rebuild, and the list of files that had changed by then. Before, both were gone after the next rebuild. ([#1209](https://github.com/ironblock/discipline/issues/1209))
- When you scroll up while the model writes, you stay there. Before, the page could take you back to its end: on a slow machine, and in the app after the PageUp key. ([#1219](https://github.com/ironblock/discipline/pull/1219))
- When you open something at the end of the page, it stays where you pressed it. Before, the page went on to its new end, and what you had pressed moved away, sometimes out of view.
- The page stays fast in a session with more than 300 edits. Before, it counted the lines of every edit again each time the model wrote something. ([#1219](https://github.com/ironblock/discipline/pull/1219))
- When you stop a command on a Mac, what the command was just starting stops too. Before, about every third stop of a command that starts one program after another left one of them running.
- On a Mac, a session no longer hangs when a server starts in the same moment as one of the session's own helpers, for example the `git` that reads your aliases. Before, the session waited until that server had ended.
- On a Mac with Xcode, the first `git` of a session is as quick as the next one. Before, it took about four seconds, and the model could read a line from `xcodebuild` that did not belong to its command. The same holds for `make`, `cc`, `swift` and other tools that builds use. After each update of Xcode, a session looks them up once more, in the background.
- The model gets everything that a command printed, also on a busy machine. Before, it could be told that the command had printed nothing.
- A command that prints without end does not fill your disk any more. The session keeps the first 256 MB of an output, and the command runs on. In the background, a command is stopped once it has printed 1 GB. The page and the model say so.
- An edit of a large file no longer loses a part of it when the disk is full or hangs. Before, a file of more than 3 MB could lose a part, and the model was told that the edit had worked. Now such an edit is refused.
- A file that the model writes or edits is never left half written. When the disk is full, the file stays as it was, and the model is told so. Before, a part of the new text could be left, and the old text was gone.
- When you stop a command that has printed very much, the model gets the beginning and the end of that. Before, it got up to 3 MB, and your next message began with a rebuild of the context.
- `diet-drive` takes its folders out of your computer's temporary folder when it ends, also when it refuses its start. Before, each refused start left one there. Where it cannot do that, because it was killed or because a command of its session still runs, a later start does it.
- When `diet-drive` cannot write the session's log, for example on a full disk, it ends, and the model's commands end with it. Before, commands in the background ran on, and nothing stopped them.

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
