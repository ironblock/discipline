# The native shell (#719)

The same web surface in a native window: the webview loads the bundle `pnpm build:drive` writes (`../dist/app`), and `serve` runs as the shell's sidecar, or, by a setting, the shell drives a `serve` running elsewhere. No feature of a session lives only here. What lives only here is how a session starts and where it is kept: the setup page, the menu, the folder that each session has, and the list of the old ones.

This crate is its own Cargo workspace, outside the repository's, so CI's cargo never needs a webview's libraries. The checks of a pull request do not build it. The workflow `.github/workflows/build-app.yml` builds it when a person asks for it and for each release, and it is checked by hand, as below. A built app is on the repository's Releases page.

## From a checkout to a running app

`exercise/src-tauri/build.sh` is this list. It looks for each tool first, and for each one that is missing it prints a sentence that says how to get it. Then it stops. It installs none of the tools.

1. On a Mac, install Apple's command line tools: `xcode-select --install`.
2. Install [rustup](https://rustup.rs). `rust-toolchain.toml` pins the version of Rust, and rustup's `cargo` fetches that version by itself. **Homebrew's Rust ignores the pin,** so the script puts rustup's folder first on your `PATH` for itself.
3. Install the Tauri command line: `cargo install tauri-cli --version 2.12.3 --locked`.
4. Install [Node](https://nodejs.org) 24 or newer.
5. Run `exercise/src-tauri/build.sh`. It runs these commands from the repository root:

   ```
   COREPACK_ENABLE_DOWNLOAD_PROMPT=0 npx --yes pnpm@11.20.0 --dir exercise install --frozen-lockfile
   npx --yes pnpm@11.20.0 --dir exercise build:drive
   exercise/src-tauri/sidecar.sh
   cd exercise/src-tauri && cargo tauri build --bundles app
   ```

   `sidecar.sh` builds `diet-drive` and places it at `binaries/diet-drive-<host triple>`, where Tauri's `externalBin` looks.
6. Open the app, whose path the script prints: `open exercise/src-tauri/target/release/bundle/macos/exercise.app`. You can move it to your Applications folder.

The app is signed ad hoc, and it is not notarized. A copy that you made on the same Mac opens at once, and so does one that you fetched with `gh run download`. macOS holds back a copy that a browser downloaded. To open that copy, try it once, then open System Settings, go to Privacy & Security, and choose **Open Anyway**.

## Pins

| what | version | published |
|---|---|---|
| `tauri` | `=2.12.4` | 2026-10-14 |
| `tauri-build` | `=2.7.3` | 2026-10-14 |
| `tauri-plugin-shell` | `=2.5.0` | 2026-10-10 |
| `tauri-plugin-notification` | `=2.7.0` | 2026-10-14 |
| `tauri-plugin-opener` | `=2.7.2` | 2026-10-14 |
| `tauri-plugin-dialog` | `=2.8.3` | 2026-10-14 |
| `ctrlc` (`termination`) | `=3.5.2` | 2026-02-10 |
| `base64` | `=0.23.1` | 2026-08-04 |
| `getrandom` (the version Tauri builds with, for a session's credential) | `=0.3.4` | 2025-10-14 |
| `sha2` (the version Tauri builds with, for the digest of a project's file) | `=0.10.9` | 2025-04-30 |
| `chrono` (`clock`, for the local time in a session folder's name) | `=0.4.45` | 2026-06-04 |
| `security-framework` (macOS only) | `=3.7.0` | 2026-02-20 |
| `objc2-app-kit` (macOS only; the version Tauri builds with, for the overlay title bar's measured inset) | `=0.3.2` | 2025-10-04 |
| `tauri-cli` (`cargo install tauri-cli --version 2.12.3 --locked`) | `2.12.3` | 2026-10-14 |

`Cargo.lock` pins the rest. The crates need Rust 1.90 or newer, and `rust-toolchain.toml` pins the version that builds them.

## The first launch, and after

With no settings the app opens on a setup page. The page asks for eight things:

- **The project folder.** You pick it in the system's own folder panel.
- **The address of the model server**, for example `http://localhost:8000/v1`.
- **The API key.** Leave it empty for a server that asks for none.
- **The model.** You choose it from the list that the server gives, or you type its name.
- **The effort**, which is how much the model is asked to think. The usual levels are `low`, `medium` and `high`, and you can type another. Until you choose one, the server decides. A lower level is quicker and fills the context more slowly, but the model may skip steps.
- **The context window**, in tokens. The page fills in the number that a session takes: what the server offers, and at most 131,072. The server's own number stands beside it when that is larger, and you can type it.
- **Ask me before the model does something**, a switch that is off at first. When it is on, each command, each change to a file and each tool of an MCP server waits for your yes, and the page shows what it would do. You say yes to it, yes to everything until the session ends, or no. The model still reads and searches files without asking. The sandbox is the same with the switch on and off.
- **MCP servers**, when the model should have their tools. Paste the block that the page of a server gives, `{"mcpServers": {"NAME": {"command": …}}}`. Each server is a program that runs on your computer with your own rights, and it can reach files outside the project folder. The model uses its tools without asking you, unless the switch is on. So add only servers that you trust. What a server gets, and what the model sees of it, is in [`diet/README.md`](../../diet/README.md) under **Tools from MCP servers**.

**Start session** first starts each MCP server once and ends it again. The page waits until each one has listed its tools or has ended. That can take minutes, because a server may have to be downloaded first, or may ask you to sign in in your browser. **Stop waiting** ends the waiting, and so do ten minutes. The page then shows what each one offers, and about how many tokens the tools add to every request. A change to the servers or to the project folder ends the waiting too, because the servers have to be tried again then. No server runs on after that, and none does when you leave the page or quit the app while it waits. When you change the model server, its key, the model or the context window while **Start session** waits, no session starts until you press the button again. Each server opens to the names of its tools. For a server that does not start the page says why, with the last lines that the server wrote. It also says where a block still has a placeholder, such as `${…}`, which other programs fill in and this app does not. **Start anyway** starts the session all the same. The session tries that server once more, and goes on without it when it fails again. A server that had not listed its tools when the waiting ended is left out of that session, which would wait for it once more. The next session starts it like the others. A session gives a server thirty seconds, which is enough once you have signed in, because `mcp-remote` keeps the sign-in. When the tools leave the model too little room to work in, no session starts, and the page says how much room there is. **Try the servers** does the same without a session. While a session runs, a try starts each server beside the one that this session has. A server that can run only once, because it holds a port for example, fails then. **Start anyway** starts it once that session has ended.

Then **Start session** keeps these eight things and starts a session. The next launch goes straight to a new session with the same folder and the same servers.

**A project can recommend MCP servers.** The app looks for three files in the project folder that name some: `.mcp.json`, `.vscode/mcp.json` and `opencode.json`. When one of them names a server that you do not have, the setup page says so under the project folder.

- **What would run** is on the page: the program and its arguments. The values that the project gives a server may be keys, so the page shows only their names.
- **A server that is reached over the network** cannot be added, because a session starts only programs that run here. The page gives you the block that starts it through `npx mcp-remote`, to paste. It names the headers that this block leaves out.
- **Add** puts the server beside your own on this page. From then on it is like one that you pasted: **Start session** tries it, and then keeps it. Nothing of such a file starts or is kept before you add it.
- **Not now** hides what the page still offers. The app remembers that for this text of each file that names the server, and asks again when such a file has changed.
- A session that starts without the setup page, with New Session for example, says at its beginning which servers the project recommends. Settings… shows them.
- **The text that you saw is the one that counts.** Anyone who can change the project can change such a file, and so can the model. When the file has another text by the time you start, no session starts, and the page tells you to choose the folder again.
- **The page says what it does not show.** A character that cannot be seen has a code in its place. Of a very long command the page says how much is missing. It also says when a server would take the place of one of yours.
- The app reads no file that a link brings in from outside the project folder, and none above 256 KB. It reads plain JSON alone. The page says so when it cannot read a file, for example because of a comment in it.
- **An added server starts with every session, in every project.** So the app keeps the project that it came from by its full path: in the place of `${workspaceFolder}`, and before a relative `cwd`. A block that you paste stays as it is, and there a relative `cwd` counts from each project. When an added server does not start, the page gives you the full path to write in its block.
- Other programs start a server that names no `cwd` in the project folder, and this app starts it in an empty one. So such a server does not start when it names a file of the project by a relative path. The page then says how to give the full path.

| menu | key | what it does |
|---|---|---|
| File, New Session | Cmd-N | It ends this session and starts another in the same folder. |
| File, Open Folder… | Cmd-O | It does the same in a folder that you pick. The next launch opens that folder. |
| File, Sessions… | Cmd-Shift-O | It lists the sessions that the app has kept. You open one to read, or go on with it. Cancel goes back to the session that runs. |
| exercise, Settings… | Cmd-, | It opens the setup page, filled in with what is kept. Cancel goes back to the session. |
| Help, Show Session Folder | | It opens the folder that holds this session's log and record. |

The app asks you first when the model has not finished its turn. The turn stops then, and what it changed in your files stays, because an undo ends with its session. The app also asks when a command of yours runs, which stops too. It asks the same when you quit it or close its window. On Linux the key is Ctrl, and Settings… is in the File menu.

The first page of a session leads to the same list, with **Earlier sessions**, when the app has kept some. The list has the newest session first. Each entry shows the first words that you asked, the project, the day, the model and the number of turns. Type a word of any of these, and the list keeps the sessions that hold it. The arrow keys go through the list, and Enter opens a session. An old session is drawn as it was, from its log. No program runs behind it, so it has no box to ask in. The session that runs now is marked, and opening it goes back to it. A session that you ended is an old one like the others, and Cancel then says that the session has ended. A session in which nothing was asked is not listed.

**Go on** starts a new session from where an old one stopped. It ends the session that is running, as New Session does. The button is on each entry of the list, and on the page of an old session. The new session works in the old one's project folder, and the next launch opens that folder. It uses the model server, the model and the MCP servers that Settings holds now, which may be others than before. It asks you first when the switch is on now, whatever the old session did. When you typed no context window in Settings, the session has at least the one that the conversation had, up to what the server offers now. The model has the conversation, its notes and what you pinned, and it is told that files may have changed since then. The old session stays as it was. The new session's page shows what comes after it, and says at its top which session it goes on from, with a button to read that one. When the app can see that a session cannot go on, the list says why. The list reads only the two ends of a log, so it does not see damage between them. `serve` then refuses the start, the window says why, and your settings stay as they were. You can still read such a session. Another server may keep refusing something from the old session. The page then offers to go on from the model's notes alone, and the old session stays as it was. The app never goes on with a session by itself.

A start that fails says why, in the sentence that `serve` gave. **Try again** and **Settings…** are under it. When a session has run and then stopped, **Try again** starts a new one in the same folder, and the one that stopped is in the list. When a profile's session has run and stopped, only **Settings…** is there, because another start would empty the profile's log.

The model's commands run with the `PATH` of your own shell, so they find the tools that you installed. macOS gives an app that is opened from the Finder a `PATH` of the system's folders alone. So the app asks your login shell for its `PATH`, once, before it first runs `diet-drive`. If the shell does not answer within five seconds, the app adds Homebrew's folders to the `PATH` that it has. In the same question it asks for the proxy that your shell's files set, by the names that `diet-drive` reads: `HTTPS_PROXY` and `NO_PROXY`, and the same names in lower case. A proxy that the app's own environment names stays as it is. The app takes nothing else from the shell, and it shows and logs none of the values. An app that is started from a terminal keeps the terminal's environment.

## Where things are kept

| what | where, on macOS |
|---|---|
| settings | `~/Library/Application Support/app.discipline.exercise/settings.json` |
| the model server's key | `endpoint.key` in the same folder. Only you can read it (mode 0600), and the sandbox lets no command of the model's read it. |
| the MCP servers | `mcp.json` in the same folder, as one `{"mcpServers": {…}}` block, whichever form you pasted. It may hold keys too, so it is kept as the key is. When you have changed the file by hand and the app cannot read it, no session starts, and the app does not write over it. |
| what you said **Not now** to | `not-now.json` in the same folder, as the SHA-256 digests of the files' texts. Nothing is written in the project. |
| sessions | `sessions/` in the same folder. Each start has a folder of its own there, named by its time and its project, for example `2026-01-31_09-15-00_my-app`. |

On Linux the first four are in `~/.config/app.discipline.exercise/`, and `sessions/` is in `~/.local/share/app.discipline.exercise/`.

A session's folder holds `session.log`, `session.record.jsonl` and what `serve` keeps beside them. No start writes in the folder of another, and the app never deletes a session. A start that `serve` refused leaves no folder.

The page sends the key to the shell and never gets it back. The shell gives `diet-drive` the path of the key's file. While you are still on the setup page the key is in no file yet, so the shell writes it to `diet-drive`'s stdin. The key goes only to the server that you typed it for. The app keeps one key, so a start with another server drops the key before it. The block of the MCP servers goes the same way. The page shows the names of the servers that are kept, and nothing else of their block. A block that you paste adds to the kept servers, and one of the same name takes the kept one's place. **Remove** beside a name takes that server out. Either counts once you start a session from the page.

## Where it drives

The first of these that is set:

- `EXERCISE_DRIVE`: a running `serve`'s URL, https, or http on `127.0.0.1` or `localhost`: the page sends the credential there, and the CSP connects nowhere else. That `serve` must admit the webview's origin: `--allow-origin tauri://localhost` (macOS and Linux).
- `EXERCISE_PROFILE`: a `serve` profile in the per-user config (`diet-drive serve --profile`), run as the sidecar with that origin admitted.
- `settings.json` (**Where things are kept**, above). It names exactly one of these:
  - `{"drive": "<url>"}` or `{"profile": "<name>"}`, which you write by hand, and optionally `"auth_file"` or `"auth": "keychain"`.
  - `{"serve": {…}}`, which the setup page writes. It holds `worktree`, `endpoint` and `model`, and `context_window` and `effort` when you named one, each named as `serve`'s flag is, as in a profile. It holds `"approval": "ask"` when the switch **Ask me before the model does something** is on. For a gateway that asks for headers of its own, add `header_file` by hand, the full path of a file of `Name: value` lines, and the setup page keeps it while the server stays the same.

When none is set, the app opens on the setup page. A start from that page takes the place of a `drive` or a `profile` in `settings.json`, and the page says so first. An environment variable still comes first at the next launch.

New Session and Open Folder… work for a session that the setup page started. With a profile they are off. A profile names one log file for all of its sessions, so a second session would empty the log of the first. The profile also says whether its session asks before the model does something, and the switch has no part in it. Go on needs a model server from Settings, and says so.

## The credential

When the setup page starts a session, the shell makes a new credential of 32 random bytes for that start. It gives the credential to the sidecar on its stdin (`serve --auth-stdin`) and writes it nowhere.

For a `drive` or a `profile`, a `serve` with `--auth-file` (which a regimen that runs commands requires) is driven with the same file: `EXERCISE_AUTH_FILE`, or settings.json's `auth_file`. The sidecar is started with it, and the page asks the shell for the `Authorization` value over IPC (`drive_authorization`, granted to the `main` window alone in `capabilities/default.json`); it is never in a URL or the bundle (`src/drive/credential.ts`).

### From the keychain (macOS)

With a profile, the credential can live in the login keychain instead of a file: set `EXERCISE_AUTH=keychain`, or settings.json's `"auth": "keychain"`. The shell reads the generic password with service `app.discipline.exercise` and account the profile, gives it to the sidecar on its stdin (`serve --auth-stdin`), and gives the page the same value over IPC. No file is written. The keychain and an auth file are never named together.

The shell never writes the keychain. Add the item once, as `user:password`; `security` prompts for it, so it is in no shell history:

```
security add-generic-password -s app.discipline.exercise -a <profile> -w
```

macOS asks once to allow the app's read of the item. A `drive` URL names no profile, so it takes an auth file.

The page renders model output and holds a credential, so its CSP (`tauri.conf.json`) runs no script but the bundle's own, and connects only to the IPC, loopback and https. `./csp-probe.sh` is its recorded check: it builds the shell over `csp-probe/` and lists which beacons ran; `--no-csp` is the control. Expected with the CSP: `bundle-script-ran`, `eval-refused`, `inline-script-ran` (a script in the bundle's own HTML, which Tauri hashes into the CSP when it builds; the page has none). Never `injected-script-ran`, `inline-handler-ran` or `eval-ran`.

When the app exits, by a quit or by `SIGTERM`, `SIGINT` or `SIGHUP`, it ends the session as the page's `end` does, and waits until the session has ended. The session's log is whole then. The app does not wait for the record. The sidecar goes on by itself, writes the record and exits, which can take minutes for a long session. The same happens when another session takes this one's place. The app kills a sidecar that has not ended its session after ten seconds.

When the app is gone without an exit, after a crash or a force quit (`SIGKILL`), the sidecar ends the session by itself. The app holds the sidecar's stdin open for as long as it wants the session, and a NUL after the credential says so. The system closes that input when the app is gone. The sidecar then stops what runs, ends the session, writes the record and exits, and what the session started ends with it. So the session stands in the list at the next start, and **Go on** works. The sidecar of a profile gets its credential on its stdin only with the keychain. With an auth file, or with no credential, it runs on, and you have to stop it yourself.

A logout or a restart of the Mac quits the app in the same way, so the log is whole then too. The app does not ask you first then, whatever the session is doing, because a question that nobody answers would hold up the Mac. It does not ask for a signal either. macOS can stop the sidecar before it has written the record. `diet-drive record` writes a lost record again from the log ([`diet/drive/BEGIN.md`](../../diet/drive/BEGIN.md)).

When a profile names a port, its sidecar holds that port until it exits. When you open the app again before that, the start fails. The window then says that the address is in use, and no file is emptied. **Try again** works once the record is written.

The setup page can ask the shell for five things: what is kept (but not the key, nor the block of the MCP servers), the system's folder panel, the models of a server, a try of MCP servers, and a start. It can also ask which MCP servers the project recommends, without the values that the project gives them, and have the shell remember a **Not now**. The shell refuses all of these to every other page. The page of the session that runs, which draws the model's output, can neither start a session or an MCP server, nor have the shell ask a server, nor open the settings. It can have the list of sessions shown, and is told nothing of what is in it. It is told the names of the MCP servers that its project recommends, and nothing else of them. The setup page never names a path. The shell holds the project folder that the panel gave it, and it decides where it writes each file. Each of the page's commands is granted to the `main` window alone. Of Tauri's own commands a page has the two that the window's top edge needs, which are to start a drag and to zoom the window on a double click. It has none of those for the menu, for paths or for events.

A command counts only from the page that the shell shows now. Two things decide that, and both are needed:

- **The page's token** says which page a command comes from. The shell gives each page a token of its own, 32 random bytes in the page's address, and a new one each time that it shows a page. The page gives its token with each command (`src/drive/ipc.ts`), and the shell refuses every other token, before it looks at what the command asks for. Without the token, a command that the page before had sent could be taken for one of the page that is shown now.
- **The window's arrival** says that the page before has stopped. A page goes on running for a moment after the shell has sent the window to another one, and a script in it can stop that load. The page can also read the next page's address, with the token in it, because WebKit gives it that address in an event as it goes (`pageswap`). So a token counts only once its own page has begun in the window. Without the arrival, the page that is sent away could use the next page's token.

A command that goes on for a while has the token looked at again when it takes anything from the shell for its page. So a page gets nothing that was opened after it.

A token is good for one load. The page that is sent away can also write the next address in the place of its own, and **Back** would then bring that page to life at the new address. So when the window moves by itself, as it does for **Reload** and for **Back**, the shell shows its page again with a new token.

The list of sessions gets the facts of each session from the shell, which has `diet-drive sessions` read them from the logs. It names a session by an id that the shell gave it, and it can ask the shell to open that session or its folder, or to go on with it. The page of an old session draws what a model wrote, as a session's page does. So the shell gives it the log and the pictures of that one session. It gives it neither the list, nor another session, nor the credential of the session that runs. The page can ask to go on with the session that it shows, and it names no session, no folder, no server and no model: the shell takes the folder from the session's log and the rest from the settings. The page of a session that goes on from another one can ask the shell to open that one to read, and it does not name it either.

## Notifications

When the session begins to wait on the operator, the page asks the shell to tell them (`src/drive/notices.ts`), and the shell sends a system notification only while its window is not focused. The command, `notify`, is granted to the `main` window alone, and none of the notification plugin's own commands is. A click on a notification brings the window forward. The moments are those the page already shows:

- a call that waits for a yes: *a command waits for you*, *a change to a file waits for you*, *a new file waits for you* or *a tool of NAME waits for you*, with the command's first line, the file or the tool;
- a meditation held for the operator (#150's gate): *the meditation is held*;
- the model's phase proposal (#651): *the model proposes a phase move*, with its from and to.

Each is told once, as it begins.

## Links

A link in model output opens in the system's browser when it is http, https or mailto (`on_new_window`, the app audit); anything else, and any new window, is refused. The opener is called from Rust alone: the page is granted none of its commands.

A profile whose serve listens anywhere but `127.0.0.1` or `localhost` is refused at start, since the page's CSP connects nowhere else.

## Attachments

The composer's **attach** button opens macOS's own file panel: the webview answers the page's file input itself (`wry`'s `NSOpenPanel`, #1048). That panel does not filter to PNG, so any file can be chosen; `POST /files` refuses anything else, and the page says so.
