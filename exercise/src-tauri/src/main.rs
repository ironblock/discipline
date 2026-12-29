//! The native shell (#719): the surface's built bundle in a webview, and
//! `serve` as its sidecar -- or, by a setting, a `serve` running elsewhere.
//!
//! Nothing here is a feature of its own: the page is the same bundle the
//! browser loads (`pnpm build:drive`, `../dist/app`), told where its drive is
//! by `?drive=<url>` (`src/drive/base.ts`).
//!
//! Where the drive is, first found of:
//! - `EXERCISE_DRIVE`: a running `serve`'s URL, `http(s)://...`;
//! - `EXERCISE_PROFILE`: a `serve` profile (`diet-drive serve --profile`), run
//!   as the sidecar;
//! - `settings.json` in the app's config directory: `{"drive": "<url>"}`,
//!   `{"profile": "<name>"}` or `{"serve": {...}}`, exactly one of them.
//!
//! With none of these the window opens on the setup page (`src/ui/Setup.tsx`),
//! which asks for a project folder, a model server and its key, a model and its
//! context window. The shell keeps them as `serve`, the key in a file of its
//! own (`setup.rs`), and runs `serve` on them as the sidecar, with a credential
//! made for that start and a folder of its own for its log and record. The menu
//! starts another session, in the same folder or another, and opens the setup
//! page again. One start at a time is heard ([`Now`]): a later one takes the
//! sidecar, the window and the menu from the one before it.
//!
//! The menu also opens a list of the kept sessions (`src/ui/Sessions.tsx`),
//! which `diet-drive sessions` makes from their logs, and a person opens one of
//! them to read (`src/ui/OldSession.tsx`), or goes on with it. That starts a new
//! session from its log (`serve --resume`), in its own project folder, with the
//! server and the model that the settings hold. The page of an old session draws
//! what a model wrote, as a session's does. So it is given that session's log and
//! pictures, and it can ask to go on with that session and with no other. The page
//! of the session that runs can have the list shown ([`open_sessions`]), which its
//! first page offers when something is kept (`?sessions=yes`). It is told nothing
//! of what is in it.
//!
//! A project may have a file that names MCP servers (`recommended.rs`). The setup page
//! shows what each one would run, and none joins the person's own unless they add it
//! there. A session's page is told the names alone, for a line that leads to Settings.
//!
//! The page names no path. The project folder is the one that the person picks
//! in the system's own panel, which the shell opens, and every file that the
//! shell writes is where the shell puts it.
//!
//! What a page may ask for depends on which page the shell shows ([`Now`]). The
//! page before it goes on running for a moment after the shell has sent the
//! window on, and for longer when it stops the load. So each page has a token of
//! its own in its address (`?token=`), new each time the shell shows a page, and
//! a command counts only with the token of the page that is shown now
//! ([`Now::address`], [`counted`]). The page that is sent away hears that address
//! as it goes, so the token counts once its page has begun ([`Now::arrives`]).
//!
//! A drive that asks for a credential (`serve --auth-file`, which a regimen
//! that runs commands requires) is given one by the auth file the shell is
//! started with: `EXERCISE_AUTH_FILE`, or settings.json's `auth_file`. The
//! sidecar is started with it. Or, on macOS, by the login keychain (#1047):
//! `EXERCISE_AUTH=keychain`, or settings.json's `"auth": "keychain"`, reads
//! the generic password of service `app.discipline.exercise` and account the
//! profile, and gives it to the sidecar on its stdin (`serve --auth-stdin`);
//! no file is written, and the shell never writes the keychain. Either way
//! the page asks for the `Authorization` value
//! over IPC (`drive_authorization`, granted to the `main` window alone), never
//! in its URL (`src/drive/credential.ts`). The page renders model output, so its
//! CSP (`tauri.conf.json`) runs no script but the bundle's own.
//!
//! The page tells the shell when the session begins to wait on the operator
//! (`src/drive/notices.ts`, #1049): `notify`, granted to the `main` window
//! alone, sends a system notification while that window is not focused, and
//! a click on one brings the window forward.
//!
//! On macOS the window's title bar is an overlay: the page draws to the top
//! edge, the traffic lights over its header's left end. The shell measures
//! their right edge and tells the page (`?titlebar=<points>`), whose header
//! clears it and is the window's drag region (`src/ui/titlebar.ts`). For that
//! region a page is granted two of Tauri's own commands, the start of a drag and
//! the zoom on a double click, and it has no other of them
//! (`capabilities/default.json`).
//!
//! The sidecar admits the webview's origin (`--allow-origin`), which `serve`
//! answers across origins (#719's CORS). When the app exits, by a quit or by a
//! termination signal, it ends the session and leaves `serve` to write its
//! record ([`quit`]). A person who quits, or closes the window, is asked first when
//! the session is at something ([`may_quit`]). Nobody is asked for a signal, or when the
//! system ends the app. When the app is gone without an exit, `serve` ends the session
//! by itself, because the input that the app held open for it has ended ([`Held::of`]).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "macos")]
mod leaving;
mod login_shell;
mod recommended;
mod sessions;
mod setup;

use std::collections::BTreeMap;
use std::io::{Read as _, Write as _};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use base64::Engine as _;

use tauri::async_runtime::{Receiver, spawn_blocking};
use tauri::http::HeaderMap;
use tauri::ipc::{CommandArg, CommandItem, Invoke, InvokeError, Response};
use tauri::menu::{HELP_SUBMENU_ID, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::webview::PageLoadEvent;
use tauri::{
    AppHandle, Manager, RunEvent, Runtime, Url, WebviewUrl, WebviewWindowBuilder, WindowEvent, Wry,
};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_shell::ShellExt;
use tauri_plugin_shell::process::{CommandChild, CommandEvent};

use recommended::Recommended;
use sessions::Old;
use setup::{KEY_FILE, Key, MCP_FILE, Setup};

/// The webview's origin on macOS and Linux, which the sidecar admits.
const ORIGIN: &str = "tauri://localhost";

/// The header in which a page gives its token with each command
/// (`src/drive/ipc.ts`).
const PAGE_HEADER: &str = "Exercise-Page";

/// The commands that count from the setup page alone: what is kept, the system's
/// folder panel, the MCP servers that the project recommends, that the person does not
/// add them, the models of a server at any address, a try of the MCP servers of a
/// block, which are programs that it names, the end of that, and a start.
const OF_THE_SETUP_PAGE: [&str; 8] = [
    "kept_setup",
    "choose_folder",
    "recommended_servers",
    "decline_servers",
    "list_models",
    "try_servers",
    "stop_trying",
    "start_session",
];

/// The commands that count from the list of the kept sessions alone.
const OF_THE_LIST: [&str; 3] = ["list_sessions", "read_session", "show_session"];

/// Why a command from a page before does not count.
const NOT_SHOWN: &str =
    "The app does not show this page any more. Choose what to do next from its menu.";

/// Where the drive is.
enum Drive {
    /// A `serve` running elsewhere, by its URL.
    Remote(String),
    /// A `serve` profile, run as the sidecar.
    Profile(String),
    /// What a person entered on the setup page, run as the sidecar.
    Own(Setup),
}

/// A page of the shell's own that the person opened over the session.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Over {
    /// The setup page.
    Settings,
    /// The list of the kept sessions.
    Sessions,
    /// One of them, to read.
    Old(Old),
}

/// How far the window is on its way to the page that the shell shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Way {
    /// The shell has sent it there. What the page before began to load may still
    /// come first.
    #[default]
    Sent,
    /// The webview loads that page now, and it is the next to begin.
    Loading,
    /// That page has begun, and the page before it has stopped.
    There,
}

/// What the window is on, and what the next session starts from.
#[derive(Default)]
struct Now {
    /// Which start this is, counted from the launch. What the sidecar of an
    /// earlier one still says is not heard.
    start: u64,
    /// What the session was started from, when that is the setup page's.
    setup: Option<Setup>,
    /// The kept session that it goes on from, when it goes on from one.
    going_on: Option<Old>,
    /// The start has come to a session.
    started: bool,
    /// The session's own folder, where its log and its record are.
    folder: Option<PathBuf>,
    /// The page that the start has come to: what Cancel goes back to. None
    /// before the first start.
    page: Option<String>,
    /// The pages of the shell's own that are open over it, the last one on top.
    /// No start moves the window from them, and the top one alone says what the
    /// window's page may ask for.
    over: Vec<Over>,
    /// The kept sessions as the list last had them. The page names one by its id.
    sessions: Vec<Old>,
    /// The session has ended as it should. Its own page still shows it, and says so.
    ended: bool,
    /// There is no session, and the window says why. Its page may then ask for
    /// the settings, which the page that draws a session's output may not.
    failed: bool,
    /// It may ask for the same start again, too. Not once a profile's session
    /// has run: the profile names one log, and a start empties it.
    again: bool,
    /// The project folder that the setup page shows.
    picked: Option<String>,
    /// The try of the MCP servers that it asked for last, with its program once that
    /// is started. The program goes on for as long as its input is open. So it ends
    /// the servers when this is dropped, and also when the app is gone.
    trying: Option<Option<CommandChild>>,
    /// The traffic lights' right edge ([`titlebar_inset`]).
    titlebar: Option<f64>,
    /// The page that the shell shows now ([`Now::address`]).
    shown: Option<String>,
    /// What that page gives with each command. It counts once the window is there.
    token: Option<String>,
    way: Way,
    /// The first address that the window came to. The shell's pages are all beside
    /// it, wherever a page has gone by itself.
    home: Option<Url>,
}

impl Now {
    /// The address of PAGE, which the shell shows now, with a token that no page
    /// before it has. That page's own is worth nothing from here on, so this comes
    /// with whatever PAGE may ask for, and before the window is sent there. What the
    /// page before it still tries ends.
    fn address(&mut self, page: &str) -> String {
        self.trying = None;
        self.shown = Some(page.to_owned());
        self.token = setup::token().ok();
        self.way = Way::Sent;
        let token = self.token.as_deref().unwrap_or_default();
        format!("{page}&token={token}")
    }

    /// The webview is about to load URL, which it asks about before each load. What
    /// begins next in the window is what it asked about last. The address that it
    /// reports when a page begins says less: that can be the address of a page that
    /// it was only asked for, while another one begins.
    fn sets_out(&mut self, url: &Url) {
        if self.way == Way::There {
            return; // A link inside the page, or a load that `arrives` hears of.
        }
        let sent = self.shown.as_deref().zip(self.token.as_deref());
        let sent = sent.map(|(page, token)| format!("/{page}&token={token}"));
        let asked = url.query().map(|query| format!("{}?{query}", url.path()));
        self.way = if asked.is_some() && asked == sent {
            self.home.get_or_insert_with(|| url.clone());
            Way::Loading
        } else {
            Way::Sent
        };
    }

    /// A page begins in the window. When it is the one that the shell shows, its
    /// token counts from here on, and not before: the page that leaves hears the
    /// next page's address as it goes.
    ///
    /// A token is good for one load. The page that left can have put the next
    /// page's address in the place of its own, and a step back then brings it to
    /// life there. So when the window has moved by itself, as it does for Reload
    /// and for Back, this gives the page that the shell shows, to be shown again
    /// with another token.
    fn arrives(&mut self) -> Option<String> {
        let was = std::mem::take(&mut self.way);
        if was == Way::Loading {
            self.way = Way::There;
        }
        self.shown.clone().filter(|_| was == Way::There)
    }

    /// Whether a command with TOKEN comes from the page that the shell shows now.
    fn shows(&self, token: Option<&str>) -> bool {
        self.way == Way::There && token.is_some() && token == self.token.as_deref()
    }

    /// Nothing, when COMMAND, which came with TOKEN, counts.
    ///
    /// # Errors
    ///
    /// Why it does not, as a sentence: the shell shows another page now, or it is
    /// the setup page's command, or the list's, and this is another page.
    fn counts(&self, token: Option<&str>, command: &str) -> Result<(), String> {
        if !self.shows(token) {
            return Err(NOT_SHOWN.to_owned());
        }
        if OF_THE_SETUP_PAGE.contains(&command) {
            self.on_settings()?;
        }
        if OF_THE_LIST.contains(&command) {
            self.on_list()?;
        }
        Ok(())
    }

    /// Another start, from SETUP, and from where GOING_ON stopped when that is
    /// one: its number. The window is on the start.
    fn begin(&mut self, setup: Option<Setup>, going_on: Option<Old>) -> u64 {
        self.start += 1;
        self.setup = setup;
        self.going_on = going_on;
        self.started = false;
        self.folder = None;
        self.page = shell_page("starting", &[]).ok();
        self.over.clear();
        self.ended = false;
        self.failed = false;
        self.again = false;
        self.start
    }

    /// What the app keeps of the last start, when that was from a setup. That of a
    /// session which goes on names the old one's project folder, and counts once the
    /// session runs: a start that is refused leaves the person's settings as they were.
    /// The next start has the servers again that this one was made without.
    fn kept(&self) -> Option<Setup> {
        let counts = self.started || self.going_on.is_none();
        let setup = self.setup.clone().filter(|_| counts)?;
        let without = Vec::new();
        Some(Setup { without, ..setup })
    }

    /// START has come to a session. What is to be written into settings.json, when it
    /// goes on from an old one: a start from the setup page has written its own.
    fn has_started(&mut self, start: u64) -> Option<Setup> {
        if self.start != start {
            return None;
        }
        self.started = true;
        self.setup.clone().filter(|_| self.going_on.is_some())
    }

    /// START has come to PAGE: the page to show for it. None when another start
    /// has begun since, and none over a page of the shell's own, whose Cancel
    /// goes there.
    fn come_to(&mut self, start: u64, page: String) -> Option<String> {
        if self.start != start {
            return None;
        }
        self.page = Some(page);
        self.page.clone().filter(|_| self.over.is_empty())
    }

    /// START has come to no session, or lost the one that it had (RAN), for the
    /// reason WHY: the page that says so, shown as [`Now::come_to`] shows one. After
    /// a session that ran, another start is a new one: from where the one before it
    /// stopped, it would leave out what was said since.
    fn fail(&mut self, start: u64, why: &str, ran: bool) -> Option<String> {
        if self.start != start {
            return None;
        }
        self.failed = true;
        self.again = !ran || self.setup.is_some();
        if ran {
            self.going_on = None;
        }
        let mut more = vec![("why", why)];
        more.extend((!self.again).then_some(("again", "no")));
        // One that could not go on from an old session leaves that one to read.
        more.extend(self.going_on.is_some().then_some(("earlier", "yes")));
        let page = shell_page("failed", &more).ok()?;
        self.come_to(start, page)
    }

    /// The program of START's session has stopped with CODE, and gave WHY when it
    /// had a reason to: the page that says so. None for a session that ended as it
    /// should (0), whose own page still shows it.
    fn stopped(&mut self, start: u64, code: Option<i32>, why: Option<String>) -> Option<String> {
        if code == Some(0) {
            self.ended |= self.start == start;
            return None;
        }
        self.fail(start, &why.unwrap_or_else(|| stopped(code)), true)
    }

    /// Nothing, when the window is on the setup page.
    ///
    /// # Errors
    ///
    /// When it is not: a call from any other page is not the person's.
    fn on_settings(&self) -> Result<(), String> {
        if self.over.last() == Some(&Over::Settings) {
            Ok(())
        } else {
            Err("The settings are not open.".to_owned())
        }
    }

    /// PROGRAM makes the try that the setup page has asked for. When the page waits
    /// for none any more, its input ends here.
    fn tries(&mut self, program: CommandChild) {
        if let Some(trying) = &mut self.trying {
            *trying = Some(program);
        }
    }

    /// The project folder for a start from the setup page.
    ///
    /// # Errors
    ///
    /// When the window is not on that page.
    fn chosen(&self) -> Result<Option<String>, String> {
        self.on_settings()?;
        Ok(self.picked.clone())
    }

    /// Whether the window shows the page that says why there is no session.
    fn on_failure(&self) -> bool {
        self.failed && self.over.is_empty()
    }

    /// The project folder of the session whose page the window shows, when that was
    /// started from the setup page's settings.
    fn works_in(&self) -> Option<String> {
        let setup = self.setup.as_ref().filter(|_| self.over.is_empty());
        setup.map(|setup| setup.folder.clone())
    }

    /// The folder of the session that runs, when one does. One that has ended or
    /// has stopped is a kept session like the others.
    fn running(&self) -> Option<&PathBuf> {
        let over = self.ended || self.failed;
        self.folder.as_ref().filter(|_| !over)
    }

    /// Nothing, on the page that says why there is no session, which has a way to
    /// the setup page.
    ///
    /// # Errors
    ///
    /// The other way there, for any other page: a session's, which could not get
    /// its credential.
    fn may_open_settings(&self) -> Result<(), String> {
        if self.on_failure() {
            Ok(())
        } else {
            Err("Open Settings… from the menu.".to_owned())
        }
    }

    /// The setup page, open on the project folder FOLDER. None when the window
    /// is on it already, since showing it again would empty its fields.
    fn open_settings(&mut self, folder: Option<String>) -> Option<String> {
        if self.over.last() == Some(&Over::Settings) {
            return None;
        }
        self.picked = folder;
        self.over = vec![Over::Settings];
        shell_page("setup", &[]).ok()
    }

    /// The list of the kept sessions. None when the window is on it already,
    /// since showing it again would empty its field.
    fn open_sessions(&mut self) -> Option<String> {
        if self.over.last() == Some(&Over::Sessions) {
            return None;
        }
        self.over = vec![Over::Sessions];
        shell_page("sessions", &[]).ok()
    }

    /// Nothing, when the window is on the list of the kept sessions.
    ///
    /// # Errors
    ///
    /// When it is not: a call from any other page is not the person's.
    fn on_list(&self) -> Result<(), String> {
        if self.over.last() == Some(&Over::Sessions) {
            Ok(())
        } else {
            Err("The list of sessions is not open.".to_owned())
        }
    }

    /// The kept session that the open list names ID.
    ///
    /// # Errors
    ///
    /// When the window is not on the list, or the list has none by that name.
    fn listed(&self, id: &str) -> Result<&Old, String> {
        self.on_list()?;
        let mut sessions = self.sessions.iter();
        sessions
            .find(|old| old.id == id)
            .ok_or_else(|| "That session is not in the list.".to_owned())
    }

    /// The page that shows the kept session ID, which the person opened from the
    /// list.
    fn open_old(&mut self, id: &str) -> Result<String, String> {
        let old = self.listed(id)?.clone();
        self.read(old)
    }

    /// The page that shows the session which the one on this page goes on from:
    /// the one that runs, or the old one that is open.
    ///
    /// # Errors
    ///
    /// When there is none, or when its log is not among the kept sessions.
    fn open_earlier(&mut self) -> Result<String, String> {
        let earlier = match self.over.last() {
            None => self.going_on.clone(),
            Some(Over::Old(old)) => {
                let mut sessions = self.sessions.iter();
                let from = old.from;
                sessions
                    .find(|kept| from.is_some_and(|from| kept.began == from))
                    .cloned()
            }
            Some(_) => None,
        };
        self.read(earlier.ok_or("The earlier session is not among the ones that are kept.")?)
    }

    /// The page that shows OLD, over the one that is open.
    fn read(&mut self, old: Old) -> Result<String, String> {
        let page = old_page(&old, self.over.last(), self.titlebar)?;
        self.over.push(Over::Old(old));
        Ok(page)
    }

    /// The old session that the window shows: the one that its page may ask for.
    fn old(&self) -> Result<&Old, String> {
        match self.over.last() {
            Some(Over::Old(old)) => Ok(old),
            _ => Err("No old session is open.".to_owned()),
        }
    }

    /// One page back, to the one that this one was opened over: another of the
    /// shell's own, or the session, or what its start has come to since. None when
    /// no page of the shell's own is open, or when there is nothing behind it.
    fn go_back(&mut self) -> Option<String> {
        let left = self.over.pop()?;
        match (self.over.pop(), left) {
            // The list says where the person was in it.
            (Some(Over::Sessions), Over::Old(old)) => {
                self.over = vec![Over::Sessions];
                shell_page("sessions", &[("from", &old.id)]).ok()
            }
            (Some(Over::Old(old)), _) => self.read(old).ok(),
            // Before the first start there is the setup page alone.
            (_, left) if self.page.is_none() => {
                let there = left == Over::Settings;
                let page = self.open_settings(self.picked.clone());
                page.filter(|_| !there)
            }
            // The page of a session that has ended would look for its program.
            _ if self.ended => self.fail(self.start, "The session has ended.", true),
            _ => self.page.clone(),
        }
    }
}

/// The shell's state, for a moment: nobody waits, asks the person or asks the
/// main thread for anything while they hold it.
#[derive(Default)]
struct Shell {
    now: Mutex<Now>,
    /// Held while one session is ended and the next one's sidecar is started,
    /// so that no sidecar is left without a holder. The app's exit waits for
    /// it on the main thread, so nobody asks that thread for anything here.
    handover: Mutex<()>,
    /// Held while MCP servers are tried, until they are gone. The next try and the
    /// next session wait for that, since a server may want the same port again.
    tried: tauri::async_runtime::Mutex<()>,
}

/// The state's lock, whatever a thread that held it came to.
fn locked<T>(state: &Mutex<T>) -> MutexGuard<'_, T> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// [`Shell::now`].
fn now<R: Runtime>(app: &AppHandle<R>) -> MutexGuard<'_, Now> {
    locked(&app.state::<Shell>().inner().now)
}

/// The page that asks for a command, by the token that came with it.
struct Page(Option<String>);

impl Page {
    /// The page whose message has HEADERS.
    fn of(headers: &HeaderMap) -> Self {
        let token = headers
            .get(PAGE_HEADER)
            .and_then(|token| token.to_str().ok());
        Self(token.map(str::to_owned))
    }

    /// [`now`], while the shell still shows this page. An async command begins
    /// after [`counted`] has let it through, on a thread of its own, and the window
    /// can be on another page by then. So what such a command reads or changes for
    /// its page, it does through this: the check and the rest are under one lock.
    ///
    /// # Errors
    ///
    /// When the shell shows another page now.
    fn now<'a, R: Runtime>(&self, app: &'a AppHandle<R>) -> Result<MutexGuard<'a, Now>, String> {
        let now = now(app);
        if now.shows(self.0.as_deref()) {
            Ok(now)
        } else {
            Err(NOT_SHOWN.to_owned())
        }
    }
}

/// A command that names a `Page` among its arguments is given the one that asks.
impl<'a, R: Runtime> CommandArg<'a, R> for Page {
    fn from_command(command: CommandItem<'a, R>) -> Result<Self, InvokeError> {
        Ok(Self::of(command.message.headers()))
    }
}

/// The menu's items that can be chosen only at times ([`refresh_menu`]).
struct Items {
    new: MenuItem<Wry>,
    open: MenuItem<Wry>,
    folder: MenuItem<Wry>,
}

/// The sidecar, held so its session is ended when the app exits or another
/// session takes its place.
struct Sidecar(Mutex<Option<Held>>);

/// A running sidecar: the process, which start it is of, where it listens once
/// it has said so, and its `Authorization` value.
struct Held {
    child: CommandChild,
    start: u64,
    listening: Option<String>,
    authorization: Option<String>,
}

impl Held {
    /// CHILD, the sidecar of START, given the credential PAIR on its stdin when it reads
    /// one there. `serve` then ends the session when that input ends (#1252), and it is
    /// open for as long as this is held. So the session ends with the app, however that
    /// ends. A profile's `serve` that has its credential from a file, or has none, reads
    /// nothing there, and it runs on when the app is killed.
    fn of(
        mut child: CommandChild,
        start: u64,
        pair: Option<&str>,
        authorization: Option<String>,
    ) -> Self {
        // One line, whose end an item of the keychain may hold. Every command serve runs is
        // given a null stdin, so none reads there. A sidecar that is gone already says why
        // in what it printed.
        if let Some(pair) = pair.and_then(|pair| pair.lines().next()) {
            let _ = child.write(&setup::held_open(pair));
        }
        Self {
            child,
            start,
            listening: None,
            authorization,
        }
    }
}

/// How long a quit waits for serve to end its session before it is killed (the
/// app audit, finding 5).
const QUIT_WAIT: Duration = Duration::from_secs(10);

/// How long a start waits for the MCP servers of the session before it, once
/// that is over. `diet-drive` gives them four seconds to end.
const SERVERS_WAIT: Duration = Duration::from_secs(6);

/// How long the page of a session that has started waits for the kept sessions to
/// be looked through. It has no way to them when that takes longer.
const EARLIER_WAIT: Duration = Duration::from_secs(1);

/// The `Authorization` value for the drive, when it asks for one: held once
/// the drive's start has read it, after the window opened.
struct Credential(Mutex<Option<String>>);

/// Set while a panel or a question of the shell's is open: one at a time.
static ASKING: AtomicBool = AtomicBool::new(false);

/// The keychain item's service; its account is the profile.
const KEYCHAIN_SERVICE: &str = "app.discipline.exercise";

/// Where the drive's credential comes from.
enum Auth {
    /// An auth file, `user:password`, named to the sidecar.
    File(String),
    /// The login keychain's item for the profile, piped to the sidecar.
    Keychain,
}

/// The drive's `Authorization` value, for the page's own window alone, and there
/// for the session's page.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // a command takes its arguments by value
fn drive_authorization(app: AppHandle) -> Option<String> {
    let on_session = now(&app).over.is_empty();
    let credential = locked(&app.state::<Credential>().inner().0).clone();
    credential.filter(|_| on_session)
}

/// A system notification of `title` and `body`, from the page's own window
/// while it is not focused; a focused window is already in front of the
/// operator, and is told nothing.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // a command takes its arguments by value
fn notify(
    app: AppHandle,
    window: tauri::Window,
    title: String,
    body: String,
) -> Result<(), String> {
    if window.label() != "main" || window.is_focused().unwrap_or(false) {
        return Ok(());
    }
    app.notification()
        .builder()
        .title(title)
        .body(body)
        .show()
        .map_err(|why| why.to_string())
}

/// What the setup page opens with: what is kept, with the server that the key
/// is kept for in the key's place and the names of the MCP servers in the place
/// of their block, and whether its Cancel has somewhere to go.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // a command takes its arguments by value
fn kept_setup(app: AppHandle) -> serde_json::Value {
    let kept = kept(&app);
    let key = config_dir(&app).is_ok_and(|dir| dir.join(KEY_FILE).exists());
    let own = kept_block(&app);
    let unread = own.as_ref().err().cloned();
    let servers = setup::server_names(&own.ok().flatten().unwrap_or_default());
    let (folder, back, own) = {
        let now = now(&app);
        (now.picked.clone(), now.page.is_some(), now.setup.is_some())
    };
    // What a start from the page takes the place of, when that was named by hand.
    let instead = match settings(&app).map(|kept| setting(kept.as_ref())) {
        Ok(Ok(Some(Drive::Profile(profile)))) if !own => Some(format!("the profile {profile}")),
        Ok(Ok(Some(Drive::Remote(url)))) if !own => Some(format!("the session at {url}")),
        _ => None,
    };
    serde_json::json!({
        "folder": folder,
        "endpoint": kept.as_ref().map(|kept| &kept.endpoint),
        "model": kept.as_ref().map(|kept| &kept.model),
        "contextWindow": kept.as_ref().and_then(|kept| kept.context_window),
        "effort": kept.as_ref().and_then(|kept| kept.effort.as_ref()),
        "askFirst": kept.as_ref().is_some_and(|kept| kept.ask_first),
        "keyFor": kept.filter(|_| key).and_then(|kept| setup::server(&kept.endpoint)),
        "servers": servers,
        "serversUnread": unread,
        "back": back,
        "instead": instead,
    })
}

/// The project folder that the person picks in the system's own panel, for the
/// setup page to show; none when they close the panel. The page names none.
#[tauri::command]
async fn choose_folder(app: AppHandle, page: Page) -> Option<String> {
    spawn_blocking(move || {
        let from = page.now(&app).ok()?.picked.clone();
        let picked = pick_folder(&app, from.as_deref())?;
        page.now(&app).ok()?.picked = Some(picked.clone());
        Some(picked)
    })
    .await
    .ok()
    .flatten()
}

/// The MCP servers that the project folder on the setup page recommends, for the
/// person to add or not: what each would run, and none of the values that it is given.
#[tauri::command]
async fn recommended_servers(app: AppHandle, page: Page) -> Result<serde_json::Value, String> {
    let folder = page.now(&app)?.picked.clone();
    Ok(recommended_in(&app, folder).await.told())
}

/// The names of the MCP servers that the project of the session recommends, for the
/// page of that session.
#[tauri::command]
async fn recommended_names(app: AppHandle, page: Page) -> Result<Vec<String>, String> {
    let folder = page.now(&app)?.works_in();
    Ok(recommended_in(&app, folder).await.names())
}

/// What the project folder FOLDER recommends.
async fn recommended_in(app: &AppHandle, folder: Option<String>) -> Recommended {
    let app = app.clone();
    let read = spawn_blocking(move || {
        let (folder, config) = (folder?, config_dir(&app).ok()?);
        // Nothing can be added while nobody knows what the person has.
        let kept = kept_block(&app).ok()?;
        Some(recommended::recommended(
            Path::new(&folder),
            kept.as_deref(),
            &config,
        ))
    });
    read.await.ok().flatten().unwrap_or_default()
}

/// The person does not add the servers of the files whose texts have these DIGESTS.
/// They are asked again once such a file has another text.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // a command takes its arguments by value
fn decline_servers(app: AppHandle, digests: Vec<String>) -> Result<(), String> {
    let config = config_dir(&app)?;
    recommended::decline(&config, digests)
        .map_err(|why| format!("This could not be kept in {}: {why}.", config.display()))
}

/// The models that the server at ENDPOINT lists, as `diet-drive models` says
/// them. KEY is what the page's field holds, or none for the kept one.
#[tauri::command]
async fn list_models(app: AppHandle, endpoint: String, key: Option<String>) -> serde_json::Value {
    ask_models(&app, &endpoint, key.as_deref())
        .await
        .unwrap_or_else(|why| setup::not_listed(&why))
}

/// [`list_models`]. A key that was only just typed is in no file yet, so
/// `diet-drive` reads it from its stdin.
async fn ask_models(
    app: &AppHandle,
    endpoint: &str,
    key: Option<&str>,
) -> Result<serde_json::Value, String> {
    let endpoint = setup::address(endpoint)?;
    let kept_key = config_dir(app)?.join(KEY_FILE);
    let kept = kept(app);
    let key = setup::key_for(kept.as_ref(), &endpoint, key);
    let file = match key {
        Key::Kept if kept_key.exists() => Some(kept_key.to_string_lossy().into_owned()),
        Key::Kept | Key::None => None,
        Key::Typed(_) => Some(setup::STDIN.to_owned()),
    };
    // The person's shell is asked first, away from the thread that others await on.
    let _ = spawn_blocking(login_shell::env).await;
    let headers = setup::headers_for(kept.as_ref(), &endpoint);
    let args = setup::models_args(&endpoint, file.as_deref(), headers);
    let (events, mut child) = diet_drive(app, args)?;
    if let Key::Typed(key) = key {
        let _ = child.write(key.as_bytes());
    }
    // The key ends where the pipe closes.
    drop(child);
    let printed = printed(events).await;
    Ok(setup::models_answer(
        printed.first().map_or(&[], Vec::as_slice),
    ))
}

/// What the MCP servers of a block offer, or why one does not start, as
/// `diet-drive mcp-tools` says it: it starts each of them for the project folder
/// that the page shows, and ends them. It waits until each has listed its tools or
/// has ended, for ten minutes at most, or until the page waits no longer
/// ([`stop_trying`]) or is gone. The block is the one that a start would keep:
/// SERVERS is what the page's field holds, REMOVED names the kept servers that go, and
/// ADDED names those of the project's that come ([`recommended::added`]).
/// `CONTEXT_WINDOW` is the one that the page shows, which their tools take a part of.
#[tauri::command]
async fn try_servers(
    app: AppHandle,
    page: Page,
    servers: String,
    removed: Vec<String>,
    added: Option<BTreeMap<String, String>>,
    context_window: String,
) -> serde_json::Value {
    let window = setup::window(&context_window).ok().flatten();
    let folder = page.now(&app).ok().and_then(|now| now.picked.clone());
    let added = recommended::added(folder.as_deref(), &added.unwrap_or_default());
    let (kept, added) = match kept_block(&app).and_then(|kept| Ok((kept, added?))) {
        Ok(both) => both,
        Err(why) => return setup::not_tried(&why),
    };
    // What is no block goes as it was typed: `diet-drive` says why, and where it breaks.
    let block = setup::block_of(kept.as_deref(), &removed, added, &servers);
    ask_servers(&app, &page, (&block.unwrap_or(servers), window))
        .await
        .unwrap_or_else(|why| setup::not_tried(&why))
}

/// The setup page waits no longer for the MCP servers that it tries. [`try_servers`]
/// says what came of them by then, once they are gone.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // a command takes its arguments by value
fn stop_trying(app: AppHandle) {
    now(&app).trying = None;
}

/// [`try_servers`]. The block is in no file yet, so `diet-drive` reads it from its
/// stdin.
async fn ask_servers(
    app: &AppHandle,
    page: &Page,
    (block, window): (&str, Option<u64>),
) -> Result<serde_json::Value, String> {
    let folder = {
        let mut now = page.now(app)?;
        now.trying = Some(None);
        now.picked.clone()
    };
    // The person's shell is asked first, away from the thread that others await on.
    let _ = spawn_blocking(login_shell::env).await;
    let shell = app.state::<Shell>();
    let _alone = shell.tried.lock().await;
    let args = setup::servers_args(folder.as_deref(), window);
    let (events, mut child) = diet_drive(app, args)?;
    let _ = child.write(&setup::held_open(block));
    // The page may be gone by now, and the input ends here then.
    let _ = page.now(app).map(|mut now| now.tries(child));
    let printed = printed(events).await;
    Ok(setup::servers_answer(
        printed.first().map_or(&[], Vec::as_slice),
    ))
}

/// The lines that a `diet-drive` which answers and exits prints, in its EVENTS.
async fn printed(mut events: Receiver<CommandEvent>) -> Vec<Vec<u8>> {
    let mut lines = Vec::new();
    while let Some(event) = events.recv().await {
        match event {
            CommandEvent::Stdout(line) => lines.push(line),
            CommandEvent::Stderr(line) => {
                eprintln!("diet-drive: {}", String::from_utf8_lossy(&line).trim_end());
            }
            _ => {}
        }
    }
    lines
}

/// Keep what the setup page's fields hold, and start a session from it. False
/// when a turn is running and the person would rather not lose it.
///
/// # Errors
///
/// A sentence for the page to show, when a part is missing or cannot be used,
/// or cannot be kept.
// Each is a field of the page, which Tauri hands over by its name.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
async fn start_session(
    app: AppHandle,
    page: Page,
    endpoint: String,
    key: Option<String>,
    model: String,
    context_window: String,
    effort: String,
    ask_first: bool,
    servers: String,
    removed: Vec<String>,
    added: Option<BTreeMap<String, String>>,
    without: Option<Vec<String>>,
) -> Result<bool, String> {
    let folder = page.now(&app)?.chosen()?;
    let kept = kept(&app);
    let entered = Setup::entered(
        kept.as_ref(),
        folder,
        &endpoint,
        &model,
        &context_window,
        &effort,
        ask_first,
    )?;
    let setup = Setup {
        without: without.unwrap_or_default(),
        ..entered
    };
    spawn_blocking(move || {
        let added = recommended::added(Some(&setup.folder), &added.unwrap_or_default())?;
        // `diet-drive` would refuse it, and the session before would be over by then.
        kept_block(&app)?;
        if !may_end(&app) {
            return Ok(false);
        }
        keep(&app, &setup, key.as_deref(), (&servers, &removed, added))?;
        begin(&app, Some(setup), None);
        Ok(true)
    })
    .await
    .map_err(|why| why.to_string())?
}

/// Start a session that goes on from a kept one: the one that the list names ID,
/// or, with none, the old session that the window shows. It works in that one's
/// own project folder, with the server and the model that the settings hold. They
/// hold that folder too once the session runs. False when a turn is running and the
/// person would rather not lose it.
///
/// # Errors
///
/// A sentence for the page to show, when the page may not ask for that session, or
/// when no session can go on from it.
#[tauri::command]
async fn go_on(app: AppHandle, page: Page, id: Option<String>) -> Result<bool, String> {
    let old = {
        let now = page.now(&app)?;
        match id {
            Some(id) => now.listed(&id)?.clone(),
            None => now.old()?.clone(),
        }
    };
    let mut setup = kept(&app).ok_or_else(|| {
        let settings = settings(&app).ok().flatten();
        no_server(setting(settings.as_ref()).ok().flatten().as_ref())
    })?;
    old.goes_on_in()?.clone_into(&mut setup.folder);
    spawn_blocking(move || {
        if !may_end(&app) {
            return Ok(false);
        }
        begin(&app, Some(setup), Some(old));
        Ok(true)
    })
    .await
    .map_err(|why| why.to_string())?
}

/// Why the app has no model server for a session to go on with, when what it starts
/// is DRIVE.
fn no_server(drive: Option<&Drive>) -> String {
    match drive {
        Some(Drive::Profile(profile)) => format!(
            "The app is set to start the profile {profile}, and a session of a profile cannot be \
             gone on with from here. Choose a model server in Settings… first."
        ),
        Some(Drive::Remote(url)) => format!(
            "The app is set to show the session at {url}, which it did not start, so no session \
             can go on there. Choose a model server in Settings… first."
        ),
        _ => "The app has no model server yet. Open Settings… from the menu to choose one."
            .to_owned(),
    }
}

/// The session that the one on this page goes on from, opened to read. The page
/// names none.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // a command takes its arguments by value
fn read_earlier(app: AppHandle) -> Result<(), String> {
    open(&app, Now::open_earlier)
}

/// The setup page, from the page that says why there is no session, and from no
/// other.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // a command takes its arguments by value
fn open_settings(app: AppHandle) -> Result<(), String> {
    now(&app).may_open_settings()?;
    to_settings(&app);
    Ok(())
}

/// One page back, from a page of the shell's own: its Cancel, and an old
/// session's way back to the list.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // a command takes its arguments by value
fn go_back(app: AppHandle) {
    show(&app, Now::go_back);
}

/// The kept sessions, newest first, for the page that lists them.
///
/// # Errors
///
/// A sentence for the page to show, when the sessions cannot be listed.
#[tauri::command]
async fn list_sessions(app: AppHandle, page: Page) -> Result<Vec<serde_json::Value>, String> {
    let listed = kept_sessions(&app).await?;
    let mut now = page.now(&app)?;
    now.sessions = listed;
    let running = now.running();
    let told = now
        .sessions
        .iter()
        .map(|old| old.told(running == Some(&old.folder)));
    Ok(told.collect())
}

/// The kept sessions, newest first, as `diet-drive` lists them.
async fn kept_sessions(app: &AppHandle) -> Result<Vec<Old>, String> {
    let dir = sessions_dir(app)?;
    let printed = if dir.is_dir() {
        // The person's shell is asked first, away from the thread that others await on.
        let _ = spawn_blocking(login_shell::env).await;
        printed(diet_drive(app, sessions::args(&dir))?.0).await
    } else {
        Vec::new()
    };
    sessions::listed(&dir, &printed)
}

/// Whether the app has kept a session to go back to, found out while another one
/// starts.
fn look_for_earlier(app: &AppHandle) -> std::sync::mpsc::Receiver<bool> {
    let (told, has) = channel();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let kept = kept_sessions(&app).await.unwrap_or_default();
        let _ = told.send(kept.iter().any(Old::was_asked));
    });
    has
}

/// The list of the kept sessions, as the menu opens it. The page of the session that
/// runs draws what a model wrote, so it is told nothing of them.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // a command takes its arguments by value
fn open_sessions(app: AppHandle) {
    show(&app, Now::open_sessions);
}

/// The kept session that the list names ID, opened to read.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // a command takes its arguments by value
fn read_session(app: AppHandle, id: String) -> Result<(), String> {
    open(&app, move |now| now.open_old(&id))
}

/// Show the page that WHICH opens, or say why it opens none.
fn open(
    app: &AppHandle,
    which: impl FnOnce(&mut Now) -> Result<String, String> + Send + 'static,
) -> Result<(), String> {
    let (told, opened) = channel();
    show(app, move |now| {
        let page = which(now);
        let _ = told.send(page.as_ref().err().cloned());
        page.ok()
    });
    opened.recv().ok().flatten().map_or(Ok(()), Err)
}

/// The folder of the kept session that the list names ID, opened in the Finder.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // a command takes its arguments by value
fn show_session(app: AppHandle, id: String) -> Result<(), String> {
    let folder = now(&app).listed(&id)?.folder.clone();
    tauri_plugin_opener::open_path(folder, None::<&str>).map_err(|why| why.to_string())
}

/// The log of the old session that the window shows. Its page names no session.
#[tauri::command]
async fn old_log<R: Runtime>(app: AppHandle<R>, page: Page) -> Result<Response, String> {
    let log = page.now(&app)?.old()?.log();
    bytes_of(log)
        .await
        .map_err(|why| format!("The log of this session cannot be read: {why}."))
}

/// A picture of the old session that the window shows, by its digest.
#[tauri::command]
async fn old_file<R: Runtime>(
    app: AppHandle<R>,
    page: Page,
    sha256: String,
) -> Result<Response, String> {
    let picture = page.now(&app)?.old()?.picture(&sha256);
    bytes_of(picture.ok_or("That is no picture of this session.")?).await
}

/// The file at PATH, as bytes: a long session's log is tens of megabytes, which
/// no JSON should carry.
async fn bytes_of(path: PathBuf) -> Result<Response, String> {
    let read = spawn_blocking(move || std::fs::read(path)).await;
    match read {
        Ok(Ok(bytes)) => Ok(Response::new(bytes)),
        Ok(Err(why)) => Err(why.to_string()),
        Err(why) => Err(why.to_string()),
    }
}

/// The start that failed, once more, where it may be made again.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // a command takes its arguments by value
fn try_again(app: AppHandle) {
    let (again, setup, going_on) = {
        let now = now(&app);
        (
            now.again && now.on_failure(),
            now.setup.clone(),
            now.going_on.clone(),
        )
    };
    if again {
        begin(&app, setup, going_on);
    }
}

/// What the setup page is filled in with: what the session was started from, or
/// what settings.json holds when the session was started from something else.
fn kept(app: &AppHandle) -> Option<Setup> {
    let own = now(app).kept();
    own.or_else(|| Setup::read(settings(app).ok()??.1.get("serve")?))
}

/// The block of the MCP servers that is kept, when one is ([`setup::kept_block`]).
fn kept_block(app: &AppHandle) -> Result<Option<String>, String> {
    setup::kept_block(&config_dir(app)?.join(MCP_FILE))
}

/// Keep SETUP in settings.json, and KEY, as the page gave it, in a file of its own. A
/// key that was kept for another server is dropped. So are the MCP servers that
/// REMOVED names. Those that the person ADDED from the project's files, and those of
/// the block SERVERS, are kept beside the others.
fn keep(
    app: &AppHandle,
    setup: &Setup,
    key: Option<&str>,
    (servers, removed, added): (&str, &[String], serde_json::Map<String, serde_json::Value>),
) -> Result<(), String> {
    let dir = config_dir(app)?;
    let key = match setup::key_for(kept(app).as_ref(), &setup.endpoint, key) {
        Key::Kept => None,
        Key::Typed(key) => Some(key),
        Key::None => Some(""),
    };
    let block = setup::block_to_keep(kept_block(app)?.as_deref(), removed, added, servers)?;
    std::fs::create_dir_all(&dir)
        .and_then(|()| key.map_or(Ok(()), |key| setup::replace(&dir.join(KEY_FILE), key)))
        .and_then(|()| block.map_or(Ok(()), |text| setup::replace(&dir.join(MCP_FILE), &text)))
        .and_then(|()| setup::write_private(&dir.join("settings.json"), &setup.settings()))
        .map_err(|why| {
            format!(
                "The settings could not be kept in {}: {why}.",
                dir.display()
            )
        })
}

/// The page's window, brought in front of the operator.
fn bring_forward(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(Sidecar(Mutex::new(None)))
        .manage(Credential(Mutex::new(None)))
        .manage(Shell::default())
        .menu(menu)
        .on_menu_event(|app, event| chosen(app, event.id().as_ref()))
        .invoke_handler(counted(tauri::generate_handler![
            drive_authorization,
            notify,
            kept_setup,
            choose_folder,
            recommended_servers,
            recommended_names,
            decline_servers,
            list_models,
            try_servers,
            stop_trying,
            start_session,
            open_settings,
            try_again,
            go_back,
            open_sessions,
            list_sessions,
            read_session,
            show_session,
            go_on,
            old_log,
            old_file,
            read_earlier
        ]))
        .setup(|app| {
            // A window that cannot open says why and exits, as a refused flag
            // does, rather than panicking.
            if let Err(why) = start(app) {
                eprintln!("exercise: {why}");
                std::process::exit(1);
            }
            Ok(())
        })
        // The window is the app's only one, so closing it is a quit.
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event
                && !may_quit(window.app_handle())
            {
                api.prevent_close();
            }
        })
        .build(tauri::generate_context!())
        .unwrap_or_else(|why| {
            eprintln!("exercise: {why}");
            std::process::exit(1);
        });
    app.run(|app, event| {
        if let RunEvent::Exit = event {
            // What the sidecar says from here on is the quit's, not news.
            now(app).start += 1;
            let shell = app.state::<Shell>();
            let _handover = locked(&shell.handover);
            if let Some(held) = sidecar_held(app) {
                quit(held, Instant::now() + QUIT_WAIT);
            }
        }
    });
}

/// COMMANDS, each only when it counts ([`Now::counts`]). Any other is refused
/// here, before anything looks at what it asks for.
fn counted<R: Runtime>(
    commands: impl Fn(Invoke<R>) -> bool + Send + Sync + 'static,
) -> impl Fn(Invoke<R>) -> bool + Send + Sync + 'static {
    move |invoke| {
        let message = &invoke.message;
        let page = Page::of(message.headers());
        let shell = message.webview_ref().state::<Shell>();
        let counts = locked(&shell.inner().now).counts(page.0.as_deref(), message.command());
        match counts {
            Ok(()) => commands(invoke),
            Err(why) => {
                invoke.resolver.reject(why);
                true
            }
        }
    }
}

/// The sidecar, taken from the shell's state by the one who ends it.
fn sidecar_held(app: &AppHandle) -> Option<Held> {
    locked(&app.state::<Sidecar>().inner().0).take()
}

/// Tauri's own menu, with the shell's items in it: New Session, Open Folder… and
/// Sessions… in File, Settings… where the platform keeps it, and the session's
/// folder in Help.
fn menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    // Sessions… and Settings… are always on. The others are off until there is
    // something for them to act on.
    let item = |id, text, on, key| MenuItem::with_id(app, id, text, on, key);
    let new = item("new", "New Session", false, Some("CmdOrCtrl+N"))?;
    let open = item("open", "Open Folder…", false, Some("CmdOrCtrl+O"))?;
    let sessions = item("sessions", "Sessions…", true, Some("CmdOrCtrl+Shift+O"))?;
    let settings = item("settings", "Settings…", true, Some("CmdOrCtrl+,"))?;
    let folder = item("folder", "Show Session Folder", false, None)?;
    let line = || PredefinedMenuItem::separator(app);

    let menu = Menu::default(app)?;
    let submenus: Vec<Submenu<Wry>> = menu
        .items()?
        .iter()
        .filter_map(|item| item.as_submenu().cloned())
        .collect();
    let file = submenus
        .iter()
        .find(|submenu| submenu.text().is_ok_and(|text| text == "File"));
    let file = match file {
        Some(file) => file.clone(),
        None => {
            let file = Submenu::new(app, "File", true)?;
            menu.prepend(&file)?;
            file
        }
    };
    file.insert_items(&[&new, &open, &sessions, &line()?], 0)?;
    // On macOS, in the app's own menu under About; elsewhere, in File.
    if cfg!(target_os = "macos")
        && let Some(own) = submenus.first()
    {
        own.insert_items(&[&settings, &line()?], 2)?;
    } else {
        file.insert(&settings, 3)?;
    }
    if let Some(help) = submenus
        .iter()
        .find(|submenu| submenu.id() == HELP_SUBMENU_ID)
    {
        help.append(&folder)?;
    }
    app.manage(Items { new, open, folder });
    Ok(menu)
}

/// The menu as things are: a session is started again, in this folder or
/// another, from what the setup page keeps, and a session of the app's own has
/// a folder to show.
fn refresh_menu(app: &AppHandle) {
    let (own, folder) = {
        let now = now(app);
        (now.setup.is_some(), now.folder.is_some())
    };
    let items = app.state::<Items>();
    let _ = items.new.set_enabled(own);
    let _ = items.open.set_enabled(own);
    let _ = items.folder.set_enabled(folder);
}

/// A menu item was chosen. What asks the person or waits for the drive does so
/// on a thread of its own, since this one draws the window.
fn chosen(app: &AppHandle, item: &str) {
    match item {
        "settings" => to_settings(app),
        "sessions" => {
            show(app, Now::open_sessions);
            bring_forward(app);
        }
        "folder" => {
            let folder = now(app).folder.clone();
            if let Some(folder) = folder
                && let Err(why) = tauri_plugin_opener::open_path(folder, None::<&str>)
            {
                eprintln!("exercise: {why}");
            }
        }
        "new" | "open" => {
            let app = app.clone();
            let elsewhere = item == "open";
            std::thread::spawn(move || another_session(&app, elsewhere));
        }
        _ => {}
    }
}

/// End this session and start another: in the same project folder, or, when
/// ELSEWHERE, in one that the person picks, which is kept in the first's place.
fn another_session(app: &AppHandle, elsewhere: bool) {
    let Some(mut setup) = kept(app) else { return };
    if elsewhere {
        let Some(folder) = pick_folder(app, Some(&setup.folder)) else {
            return;
        };
        setup.folder = folder;
    }
    if !may_end(app) {
        return;
    }
    if elsewhere && let Err(why) = keep(app, &setup, None, Default::default()) {
        app.dialog()
            .message(why)
            .kind(MessageDialogKind::Error)
            .blocking_show();
        return;
    }
    begin(app, Some(setup), None);
}

/// A panel or a question of the shell's, while it is open ([`ASKING`]).
struct Asking;

impl Asking {
    /// None when another one is open.
    fn begin() -> Option<Self> {
        (!ASKING.swap(true, Ordering::SeqCst)).then_some(Self)
    }
}

impl Drop for Asking {
    fn drop(&mut self) {
        ASKING.store(false, Ordering::SeqCst);
    }
}

/// The folder that the person picks in the system's own panel, which opens on
/// FROM. Never on the main thread, which draws the panel.
fn pick_folder(app: &AppHandle, from: Option<&str>) -> Option<String> {
    let _asking = Asking::begin()?;
    let mut panel = app.dialog().file().set_title("Choose a project folder");
    if let Some(from) = from {
        panel = panel.set_directory(from);
    }
    let picked = panel.blocking_pick_folder()?.into_path().ok()?;
    picked.to_str().map(str::to_owned)
}

/// What a session is at that ends with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Work {
    /// The model is on a turn.
    Turn,
    /// A command of the person's own runs.
    Command,
}

/// The question before WORK ends with its session: its title, what it says, and what
/// the button that agrees says. An undo ends with the session too, so nothing takes
/// back what a turn has changed by then.
fn question(work: Work) -> [&'static str; 3] {
    match work {
        Work::Turn => [
            "End the running turn?",
            // It works, or it waits for an answer of theirs.
            "The model has not finished. Its turn stops, and what it changed in your files stays.",
            "End the Turn",
        ],
        Work::Command => [
            "Stop the running command?",
            "A command of yours is still running. It stops with this session.",
            "Stop the Command",
        ],
    }
}

/// What the session is at that would end with it, when it is at something.
fn under_way(app: &AppHandle) -> Option<Work> {
    let (listening, authorization) = locked(&app.state::<Sidecar>().inner().0)
        .as_ref()
        .and_then(|held| Some((held.listening.clone()?, held.authorization.clone())))?;
    work_of(&listening, authorization.as_deref())
}

/// Whether the session may be ended now. When it is at something, the person is
/// asked. Never on the main thread, which draws the question.
fn may_end(app: &AppHandle) -> bool {
    let Some(work) = under_way(app) else {
        return true;
    };
    let Some(_asking) = Asking::begin() else {
        return false;
    };
    let [title, says, agrees] = question(work);
    app.dialog()
        .message(says)
        .title(title)
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            agrees.to_owned(),
            "Cancel".to_owned(),
        ))
        .blocking_show()
}

/// Whether the app may end at once, for a person who quits or closes its window. When
/// the session is at something, they are asked on another thread, since this one draws
/// the window, and the app ends once they agree.
fn may_quit(app: &AppHandle) -> bool {
    if under_way(app).is_none() {
        return true;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        if may_end(&app) {
            app.exit(0);
        }
    });
    false
}

/// The setup page, filled in with what is kept.
fn to_settings(app: &AppHandle) {
    let folder = kept(app).map(|kept| kept.folder);
    show(app, move |now| now.open_settings(folder));
    bring_forward(app);
}

/// The page's window opened: on the setup page when nothing names a drive, else
/// on the start of one.
fn start(app: &mut tauri::App) -> Result<(), String> {
    let handle = app.handle().clone();
    // A SIGTERM, SIGINT or SIGHUP exits as a quit does, so the session is
    // ended then too. After a SIGKILL, serve ends it by itself ([`Held::of`]).
    let quit = handle.clone();
    ctrlc::set_handler(move || quit.exit(0)).map_err(|why| why.to_string())?;
    #[cfg(target_os = "macos")]
    {
        let quits = handle.clone();
        if let Err(why) = leaving::ask_first(move || may_quit(&quits)) {
            eprintln!("exercise: {why}");
        }
    }
    // A click on a notification (#1049) brings the page's window forward.
    let clicked = handle.clone();
    handle
        .notification()
        .on_action(move |_| bring_forward(&clicked))
        .map_err(|why| why.to_string())?;
    let named = settings(&handle).and_then(|kept| setting(kept.as_ref()));
    let asks = matches!(named, Ok(None));
    // The window opens at once (the app audit, finding 6), on the shell's own
    // page saying the start; then it shows the drive's page, or why there is
    // none, rather than a stderr no one launched from Finder sees.
    // What names a drive or a profile, or cannot be read, the start reads.
    let setup = match named {
        Ok(Some(Drive::Own(setup))) => Some(setup),
        _ => None,
    };
    let waits = setup.is_some() && kept_block(&handle) != Ok(None);
    let first = if asks {
        shell_page("setup", &[])
    } else {
        starting_page(waits)
    }?;
    let first = now(&handle).address(&first);
    let window = WebviewWindowBuilder::new(app, "main", WebviewUrl::App(first.into()))
        .title("exercise")
        .inner_size(1280.0, 860.0);
    // On macOS the page draws to the top edge, the traffic lights over its
    // header's left end, which the page insets by their measured edge.
    #[cfg(target_os = "macos")]
    let window = window
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true);
    let handed = handle.clone();
    let window = window
        // How far the window is, and whether it has moved by itself. Every load may
        // go on: a link that opens in the browser is asked about here too.
        .on_navigation(move |url| {
            now(&handed).sets_out(url);
            true
        })
        .on_page_load(|window, load| {
            if load.event() == PageLoadEvent::Started {
                show(window.app_handle(), Now::arrives);
            }
        })
        // A link in model output opens in the system's browser when it is the
        // web's or mail's (the app audit, finding 19); no window ever opens here.
        .on_new_window(|url, _| {
            if openable(&url) {
                let _ = tauri_plugin_opener::open_url(url.as_str(), None::<&str>);
            }
            tauri::webview::NewWindowResponse::Deny
        })
        .build()
        .map_err(|why| why.to_string())?;
    // Read here, on the main thread, as AppKit asks.
    let titlebar = titlebar_inset(&window);
    now(&handle).titlebar = titlebar;
    if asks {
        now(&handle).open_settings(None);
        return Ok(());
    }
    let mine = now(&handle).begin(setup.clone(), None);
    drive(&handle, mine, setup);
    Ok(())
}

/// Start a session from SETUP or, with none, from what the environment and
/// settings.json name, in place of the one that runs, and from where GOING_ON
/// stopped when that is one. The window says so at once.
fn begin(app: &AppHandle, setup: Option<Setup>, going_on: Option<Old>) {
    let shell = app.clone();
    let waits = setup.is_some() && kept_block(app) != Ok(None);
    show(app, move |now| {
        let mine = now.begin(setup.clone(), going_on);
        now.page = starting_page(waits).ok();
        drive(&shell, mine, setup);
        now.page.clone()
    });
}

/// The rest of start MINE, on a thread of its own: the session before it may
/// take a while to end, and the model server a while to answer.
fn drive(app: &AppHandle, mine: u64, setup: Option<Setup>) {
    let app = app.clone();
    std::thread::spawn(move || {
        refresh_menu(&app);
        let came_to = drive_page(&app, mine, setup);
        if let Err(why) = &came_to {
            eprintln!("exercise: {why}");
            drop_empty_folder(&app, mine);
        } else {
            let goes_on_in = now(&app).has_started(mine);
            if let Some(setup) = goes_on_in
                && let Err(why) = keep(&app, &setup, None, Default::default())
            {
                eprintln!("exercise: {why}");
            }
        }
        refresh_menu(&app);
        show(&app, move |now| match came_to {
            Ok(page) => now.come_to(mine, page),
            Err(why) => now.fail(mine, &why, false),
        });
    });
}

/// The drive of start MINE found, its credential held, and the sidecar started
/// when it is one: the drive's page.
fn drive_page(app: &AppHandle, mine: u64, setup: Option<Setup>) -> Result<String, String> {
    let (drive, auth) = if let Some(setup) = setup {
        (Drive::Own(setup), None)
    } else {
        let settings = settings(app)?;
        let drive = setting(settings.as_ref())?
            .ok_or("Nothing is set up yet. Open Settings… to start a session.")?;
        let auth = match drive {
            Drive::Own(_) => None,
            _ => auth(settings.as_ref())?,
        };
        (drive, auth)
    };
    // The credential's text, `user:password`: made for this start when the
    // sidecar is the app's own, else read where it is named.
    let pair = match (&drive, &auth) {
        (Drive::Own(_), _) => Some(setup::credential()?),
        (_, None) => None,
        (_, Some(Auth::File(path))) => Some(read_auth_file(path)?),
        (Drive::Profile(profile), Some(Auth::Keychain)) => Some(keychain(profile)?),
        (Drive::Remote(_), Some(Auth::Keychain)) => {
            return Err("the keychain's account is a profile, and a `drive` URL names none; use an auth file".to_owned());
        }
    };
    let authorization = pair
        .as_deref()
        .map(|pair| {
            basic(pair)
                .ok_or_else(|| "the credential is not user:password, as serve reads it".to_owned())
        })
        .transpose()?;
    let titlebar = now(app).titlebar;
    let earlier = look_for_earlier(app);
    let has_earlier = || earlier.recv_timeout(EARLIER_WAIT).unwrap_or(false);
    // Before the handover, since the person's shell may take a while to answer, and
    // the servers that the last page tried a while to end.
    if !matches!(drive, Drive::Remote(_)) {
        login_shell::env();
        drop(app.state::<Shell>().tried.blocking_lock());
    }
    let events = {
        let shell = app.state::<Shell>();
        let _handover = locked(&shell.handover);
        if let Some(held) = sidecar_held(app) {
            let at = held.listening.clone();
            let authorization = held.authorization.clone();
            quit(held, Instant::now() + QUIT_WAIT);
            if let Some(at) = at {
                let deadline = Instant::now() + SERVERS_WAIT;
                until_servers_end(&at, authorization.as_deref(), deadline);
            }
        }
        if now(app).start != mine {
            return Err("another session has taken this one's place".to_owned());
        }
        locked(&app.state::<Credential>().inner().0).clone_from(&authorization);
        let args = match &drive {
            Drive::Remote(url) => return page(url, titlebar, has_earlier()),
            Drive::Profile(profile) => profile_args(profile, auth.as_ref()),
            Drive::Own(setup) => {
                let folder = own_folder(app, setup)?;
                let dir = config_dir(app)?;
                let [key, mcp] = [KEY_FILE, MCP_FILE].map(|name| Some(dir.join(name)));
                let secrets = (
                    key.as_deref().filter(|key| key.exists()),
                    mcp.as_deref().filter(|mcp| mcp.exists()),
                );
                let resume = now(app).going_on.as_ref().map(Old::log);
                let args = setup.serve_args(secrets, ORIGIN, &folder, resume.as_deref());
                now(app).folder = Some(folder);
                args
            }
        };
        let stdin = pair.filter(|_| args.iter().any(|arg| arg == "--auth-stdin"));
        spawn(app, mine, args, stdin.as_deref(), authorization)?
    };
    page(&sidecar(app, mine, events)?, titlebar, has_earlier())
}

/// A new folder for the log and the record of the session that SETUP starts.
///
/// # Errors
///
/// A sentence, when there is none to be made, or no project folder to work in.
fn own_folder(app: &AppHandle, setup: &Setup) -> Result<PathBuf, String> {
    now(app).setup = Some(setup.clone());
    let project = std::path::Path::new(&setup.folder);
    if !project.is_dir() {
        return Err(format!(
            "The project folder {} is not there. Choose another one in Settings…",
            setup.folder
        ));
    }
    let sessions = sessions_dir(app)?;
    // serve refuses a log where the model's commands can write.
    if setup::holds(project, &sessions) {
        return Err(format!(
            "The project folder {} holds this app's own files, and the model could write to them. \
             Choose a folder inside it in Settings…",
            setup.folder
        ));
    }
    let started = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S").to_string();
    setup::session_folder(&sessions, &started, &setup.folder)
        .map_err(|why| format!("No folder could be made in {}: {why}.", sessions.display()))
}

/// The folder of start MINE, which came to no session, when nothing was written
/// in it: a refused start leaves none behind.
fn drop_empty_folder(app: &AppHandle, mine: u64) {
    let mut now = now(app);
    if now.start == mine
        && let Some(folder) = &now.folder
        && std::fs::remove_dir(folder).is_ok()
    {
        now.folder = None;
    }
}

/// The right edge of the window's traffic lights, in points from its left
/// edge, as AppKit lays them out under the overlay title bar: the zoom
/// button's frame in the window. None where there are none to read.
#[cfg(target_os = "macos")]
fn titlebar_inset(window: &tauri::WebviewWindow) -> Option<f64> {
    use objc2_app_kit::{NSWindow, NSWindowButton};
    let ns_window = window.ns_window().ok()?;
    // SAFETY: Tauri's pointer is the window's NSWindow, live while `window` is,
    // and this runs on the main thread.
    let ns_window: &NSWindow = unsafe { &*ns_window.cast::<NSWindow>() };
    let zoom = ns_window.standardWindowButton(NSWindowButton::ZoomButton)?;
    let frame = zoom.convertRect_toView(zoom.bounds(), None);
    Some(frame.origin.x + frame.size.width)
}

/// No overlay title bar off macOS.
#[cfg(not(target_os = "macos"))]
fn titlebar_inset(_window: &tauri::WebviewWindow) -> Option<f64> {
    None
}

/// Show the page of the bundle's that WHICH names from the shell's state, in the
/// main window; none leaves the window as it is.
///
/// All of it is done on the main thread, at once when the caller is on it. The
/// window moves there. A move that another thread asked for would wait in line,
/// and one that a menu choice made in the meantime would be undone by it. What it
/// changes in the state, it changes under one lock, so that the page before never
/// has a moment with what the new one may ask for.
fn show<R: Runtime>(
    app: &AppHandle<R>,
    which: impl FnOnce(&mut Now) -> Option<String> + Send + 'static,
) {
    let shell = app.clone();
    let _ = app.run_on_main_thread(move || {
        let aimed = shell
            .get_webview_window("main")
            .and_then(|window| Some((window.url().ok()?, window)));
        let mut now = now(&shell);
        let Some(page) = which(&mut now) else { return };
        let address = now.address(&page);
        let home = now.home.clone();
        drop(now);
        if let Some((here, window)) = aimed
            && let Ok(url) = home.unwrap_or(here).join(&address)
        {
            let _ = window.navigate(url);
        }
    });
}

/// The shell's own page KIND (`src/drive/shellPage.ts`), with MORE said to it.
fn shell_page(kind: &str, more: &[(&str, &str)]) -> Result<String, String> {
    page_with(&[&[("shell", kind)], more].concat())
}

/// The page that says that a start is under way, and whether it WAITS for MCP servers.
fn starting_page(waits: bool) -> Result<String, String> {
    let more = waits.then_some(("servers", "yes"));
    shell_page("starting", more.as_slice())
}

/// The page that shows OLD, which says whose session it was and when, why none can
/// go on from it when none can, and whether the way BACK is to the list. It draws
/// to the window's top edge, as a session's page does.
fn old_page(old: &Old, back: Option<&Over>, titlebar: Option<f64>) -> Result<String, String> {
    let began = old.began.to_string();
    let edge = edge(titlebar);
    let mut said = vec![("began", began.as_str())];
    said.extend(old.project.as_deref().map(|folder| ("folder", folder)));
    said.extend(old.why_not.as_deref().map(|why| ("why", why)));
    said.extend((back == Some(&Over::Sessions)).then_some(("back", "list")));
    said.extend(edge.as_deref().map(|edge| ("titlebar", edge)));
    shell_page("old", &said)
}

/// The app's config directory, where settings.json and the key's file are.
fn config_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_config_dir().map_err(|why| why.to_string())
}

/// The folder that each start has a folder of its own in.
fn sessions_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let data = app.path().app_data_dir().map_err(|why| why.to_string())?;
    Ok(data.join("sessions"))
}

/// settings.json in the app's config directory, when there is one.
fn settings(app: &AppHandle) -> Result<Option<(PathBuf, serde_json::Value)>, String> {
    let path = config_dir(app)?.join("settings.json");
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(why) => return Err(format!("{}: {why}", path.display())),
    };
    let value = serde_json::from_str(&text).map_err(|why| format!("{}: {why}", path.display()))?;
    Ok(Some((path, value)))
}

/// A string setting from settings.json.
fn named(settings: Option<&(PathBuf, serde_json::Value)>, key: &str) -> Option<String> {
    settings?
        .1
        .get(key)
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
}

/// Where the drive is, as the module's doc orders the places it is named; none
/// when no place names one.
fn setting(settings: Option<&(PathBuf, serde_json::Value)>) -> Result<Option<Drive>, String> {
    if let Ok(url) = std::env::var("EXERCISE_DRIVE") {
        return remote(url).map(Some);
    }
    if let Ok(profile) = std::env::var("EXERCISE_PROFILE") {
        return Ok(Some(Drive::Profile(profile)));
    }
    kept_drive(settings)
}

/// [`setting`], from settings.json alone.
fn kept_drive(settings: Option<&(PathBuf, serde_json::Value)>) -> Result<Option<Drive>, String> {
    let Some((path, kept)) = settings else {
        return Ok(None);
    };
    let path = path.display();
    match (
        named(settings, "drive"),
        named(settings, "profile"),
        kept.get("serve"),
    ) {
        (None, None, None) => Ok(None),
        (Some(url), None, None) => remote(url).map(Some),
        (None, Some(profile), None) => Ok(Some(Drive::Profile(profile))),
        (None, None, Some(serve)) => match Setup::read(serve) {
            Some(setup) => Ok(Some(Drive::Own(setup))),
            None => Err(format!(
                "{path}: `serve` lacks its `worktree`, `endpoint` or `model`"
            )),
        },
        _ => Err(format!(
            "{path}: name exactly one of `drive`, `profile` or `serve`"
        )),
    }
}

/// Where the drive's credential comes from, when one is named: the
/// keychain, by `EXERCISE_AUTH` or settings.json's `auth`, or an auth file,
/// by `EXERCISE_AUTH_FILE` or settings.json's `auth_file`; never both.
fn auth(settings: Option<&(PathBuf, serde_json::Value)>) -> Result<Option<Auth>, String> {
    let chosen = std::env::var("EXERCISE_AUTH")
        .ok()
        .or_else(|| named(settings, "auth"));
    let file = std::env::var("EXERCISE_AUTH_FILE")
        .ok()
        .or_else(|| named(settings, "auth_file"));
    chosen_auth(chosen.as_deref(), file)
}

/// [`auth`], from what was named.
fn chosen_auth(chosen: Option<&str>, file: Option<String>) -> Result<Option<Auth>, String> {
    match (chosen, file) {
        (None, None) => Ok(None),
        (None, Some(path)) => Ok(Some(Auth::File(path))),
        (Some("keychain"), None) => Ok(Some(Auth::Keychain)),
        (Some("keychain"), Some(_)) => {
            Err("the keychain and an auth file each name the credential: name one".to_owned())
        }
        (Some(other), _) => Err(format!("auth `{other}` is not `keychain`")),
    }
}

/// An auth file's text.
fn read_auth_file(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|why| format!("{path} cannot be read: {why}"))
}

/// The login keychain's generic password for `profile`, `user:password`.
/// macOS asks the operator, once, to let the app read it.
#[cfg(target_os = "macos")]
fn keychain(profile: &str) -> Result<String, String> {
    use security_framework::passwords::get_generic_password;
    let password = get_generic_password(KEYCHAIN_SERVICE, profile).map_err(|why| {
        format!("the keychain has no readable item {KEYCHAIN_SERVICE} for {profile}: {why}")
    })?;
    String::from_utf8(password)
        .map_err(|_| format!("the keychain's item {KEYCHAIN_SERVICE} for {profile} is not text"))
}

/// The keychain is macOS's.
#[cfg(not(target_os = "macos"))]
fn keychain(_profile: &str) -> Result<String, String> {
    Err(format!(
        "the keychain ({KEYCHAIN_SERVICE}) is read on macOS only; use an auth file"
    ))
}

/// `Basic <base64>` for an auth file's text, or none when serve would refuse it.
fn basic(written: &str) -> Option<String> {
    let pair = written
        .strip_suffix("\r\n")
        .or_else(|| written.strip_suffix('\n'))
        .unwrap_or(written);
    let usable = pair
        .split_once(':')
        .is_some_and(|(user, _)| !user.is_empty())
        && !pair.chars().any(char::is_control);
    usable.then(|| {
        format!(
            "Basic {}",
            base64::engine::general_purpose::STANDARD.encode(pair)
        )
    })
}

/// A remote drive's URL, as the page takes it: https, or http on loopback.
/// The page sends the credential to it, so plain http leaves this machine
/// only refused; the CSP's `connect-src` admits the same.
fn remote(url: String) -> Result<Drive, String> {
    match Url::parse(&url) {
        Ok(parsed) if parsed.scheme() == "https" => Ok(Drive::Remote(url)),
        Ok(parsed)
            if parsed.scheme() == "http"
                && matches!(parsed.host_str(), Some("127.0.0.1" | "localhost")) =>
        {
            Ok(Drive::Remote(url))
        }
        _ => Err(format!(
            "`{url}` is no https URL, nor an http one on 127.0.0.1 or localhost"
        )),
    }
}

/// serve's arguments for PROFILE: the webview's origin admitted, and the shell's
/// credential when AUTH names one, by its file or on stdin.
fn profile_args(profile: &str, auth: Option<&Auth>) -> Vec<String> {
    let mut args = vec!["serve", "--profile", profile, "--allow-origin", ORIGIN];
    match auth {
        Some(Auth::File(file)) => args.extend(["--auth-file", file]),
        Some(Auth::Keychain) => args.push("--auth-stdin"),
        None => {}
    }
    args.into_iter().map(str::to_owned).collect()
}

/// `diet-drive` with ARGS, and what the person's shell adds to its environment
/// ([`login_shell`]), which the first call waits for.
fn diet_drive(
    app: &AppHandle,
    args: Vec<String>,
) -> Result<(Receiver<CommandEvent>, CommandChild), String> {
    app.shell()
        .sidecar("diet-drive")
        .map_err(|why| why.to_string())?
        .args(args)
        .envs(login_shell::env().iter().map(|(name, value)| (name, value)))
        .spawn()
        .map_err(|why| format!("diet-drive could not be started: {why}"))
}

/// `diet-drive` with ARGS as the sidecar of start MINE, STDIN the credential that it
/// reads there; what it will say. It is held from here on, so that a quit or another
/// start ends it whatever it is at. The caller holds the handover.
fn spawn(
    app: &AppHandle,
    mine: u64,
    args: Vec<String>,
    stdin: Option<&str>,
    authorization: Option<String>,
) -> Result<Receiver<CommandEvent>, String> {
    let (events, child) = diet_drive(app, args)?;
    let held = Held::of(child, mine, stdin, authorization);
    *locked(&app.state::<Sidecar>().inner().0) = Some(held);
    Ok(events)
}

/// The URL of start MINE's sidecar, from the first line that its EVENTS bring.
/// A sidecar that gives none is let go.
fn sidecar(
    app: &AppHandle,
    mine: u64,
    mut events: Receiver<CommandEvent>,
) -> Result<String, String> {
    let said = listening(&mut events);
    let state = app.state::<Sidecar>();
    let mut held = locked(&state.inner().0);
    let ours = held.as_mut().filter(|held| held.start == mine);
    let listening = match (said, ours) {
        (Ok(listening), Some(ours)) => {
            ours.listening = Some(listening.clone());
            tauri::async_runtime::spawn(hear(app.clone(), mine, events));
            listening
        }
        (Ok(_), None) => return Err("another session has taken this one's place".to_owned()),
        (Err(why), ours) => {
            if ours.is_some()
                && let Some(held) = held.take()
            {
                let _ = held.child.kill();
            }
            return Err(why);
        }
    };
    Ok(format!("http://{listening}/"))
}

/// Where the sidecar listens, from its first line.
fn listening(events: &mut Receiver<CommandEvent>) -> Result<String, String> {
    while let Some(event) = events.blocking_recv() {
        match event {
            CommandEvent::Stdout(line) => {
                // A start that serve refuses is its own sentence.
                if let Some(why) = setup::refusal(&line) {
                    return Err(why);
                }
                let first: serde_json::Value = serde_json::from_slice(&line)
                    .map_err(|why| format!("serve's first line is no JSON: {why}"))?;
                let Some(listening) = first.get("listening").and_then(serde_json::Value::as_str)
                else {
                    return Err(format!("serve's first line names no address: {first}"));
                };
                // The page reaches serve only where its CSP admits (finding 23).
                if !csp_admits(listening) {
                    return Err(format!(
                        "serve listens on {listening}, which the page's CSP does not admit: \
                         give the profile --listen 127.0.0.1"
                    ));
                }
                return Ok(listening.to_owned());
            }
            CommandEvent::Stderr(line) => {
                eprintln!("serve: {}", String::from_utf8_lossy(&line).trim_end());
            }
            CommandEvent::Terminated(ended) => return Err(stopped(ended.code)),
            _ => {}
        }
    }
    Err("serve's output closed before it listened".to_owned())
}

/// What the sidecar of start MINE says after its first line goes to the shell's
/// own stderr, so the channel never fills. Its exit is told to the window
/// ([`Now::stopped`]).
async fn hear(app: AppHandle, mine: u64, mut events: Receiver<CommandEvent>) {
    let mut why = None;
    while let Some(event) = events.recv().await {
        match event {
            CommandEvent::Stdout(line) => {
                eprintln!("serve: {}", String::from_utf8_lossy(&line).trim_end());
                why = setup::refusal(&line).or(why);
            }
            CommandEvent::Stderr(line) => {
                eprintln!("serve: {}", String::from_utf8_lossy(&line).trim_end());
            }
            CommandEvent::Terminated(ended) => {
                eprintln!("serve: exited ({:?})", ended.code);
                let why = why.take();
                show(&app, move |now| now.stopped(mine, ended.code, why));
            }
            _ => {}
        }
    }
}

/// Why there is no session, when `diet-drive` is gone and gave no sentence.
fn stopped(code: Option<i32>) -> String {
    let how = code.map_or_else(
        || "on a signal".to_owned(),
        |code| format!("with exit code {code}"),
    );
    format!("The session's program, diet-drive, stopped {how}.")
}

/// End a session (the app audit, finding 5), and leave serve to write its
/// record and exit by itself, since a long session's record takes minutes
/// (#1183). One that has not ended its session by DEADLINE is killed. So is one
/// that does not listen yet, which has no session. No signal handler: #230's
/// ruling.
fn quit(held: Held, deadline: Instant) {
    let ended = held
        .listening
        .as_deref()
        .is_some_and(|at| end(at, held.authorization.as_deref(), deadline));
    if !ended {
        let _ = held.child.kill();
    }
}

/// End the session at LISTENING as the page would -- `end`, asked again until
/// serve takes it, and with a turn in flight, a cancel of it first. Whether the
/// session is over by DEADLINE. Its state says so, once its log does. That serve
/// took the `end` is not enough: it may have a call that waits for an answer, or
/// a fork, to stop first. When serve no longer listens, the session is over too,
/// since it listens until its record is written.
fn end(listening: &str, authorization: Option<&str>, deadline: Instant) -> bool {
    let command =
        |body: &str| exchange(listening, &command_request(listening, authorization, body));
    let mut taken = false;
    while Instant::now() < deadline {
        if !taken {
            let Some(reply) = command(r#"{"kind":"end"}"#) else {
                return true;
            };
            taken = status_of(&reply).is_some_and(|status| (200..300).contains(&status));
        }
        let Some(state) = state_of(listening, authorization) else {
            return true;
        };
        if is_over(&state) {
            return true;
        }
        if !taken && let Some(turn) = running_turn(&state) {
            let _ = command(&format!(r#"{{"kind":"cancel","turn":{turn}}}"#));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    false
}

/// Wait until the MCP servers of the session at LISTENING have ended too, by
/// DEADLINE at the latest. That session is over, and the next one may start the
/// same servers, which may want the same port. When serve no longer listens, they
/// have ended.
fn until_servers_end(listening: &str, authorization: Option<&str>, deadline: Instant) {
    let run = || state_of(listening, authorization).is_some_and(|state| servers_run(&state));
    while Instant::now() < deadline && run() {
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Whether `GET /state` says that an MCP server of the session runs.
fn servers_run(body: &str) -> bool {
    let state = serde_json::from_str::<serde_json::Value>(body);
    state.is_ok_and(|state| state["mcp_servers"].as_u64().is_some_and(|run| run > 0))
}

/// What the session at LISTENING says that it is doing (`GET /state`), when
/// serve listens there.
fn state_of(listening: &str, authorization: Option<&str>) -> Option<String> {
    let reply = exchange(listening, &get_request(listening, authorization, "/state"))?;
    let body = reply.split_once("\r\n\r\n").map_or("", |(_, body)| body);
    Some(body.to_owned())
}

/// Whether `GET /state` says that the session is over.
fn is_over(body: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(body).is_ok_and(|state| state["session"] == "ended")
}

/// What the session at LISTENING is at that would end with it.
fn work_of(listening: &str, authorization: Option<&str>) -> Option<Work> {
    work(&state_of(listening, authorization)?)
}

/// What `GET /state` says that the session is at: a turn, or else a command of the
/// person's own.
fn work(body: &str) -> Option<Work> {
    if running_turn(body).is_some() {
        return Some(Work::Turn);
    }
    let state = serde_json::from_str::<serde_json::Value>(body).ok()?;
    let commands = state["shells"].as_u64()?;
    (commands > 0).then_some(Work::Command)
}

/// A `POST /commands` of `body`, with the credential when there is one, as
/// the page sends a command.
fn command_request(listening: &str, authorization: Option<&str>, body: &str) -> String {
    let credential = authorization
        .map(|value| format!("Authorization: {value}\r\n"))
        .unwrap_or_default();
    format!(
        "POST /commands HTTP/1.1\r\nHost: {listening}\r\n{credential}Content-Type: application/json\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// A `GET` of `path`, with the credential when there is one.
fn get_request(listening: &str, authorization: Option<&str>, path: &str) -> String {
    let credential = authorization
        .map(|value| format!("Authorization: {value}\r\n"))
        .unwrap_or_default();
    format!("GET {path} HTTP/1.1\r\nHost: {listening}\r\n{credential}Connection: close\r\n\r\n")
}

/// One request to serve on loopback, and its whole reply, which is empty when
/// serve does not answer within two seconds; none when nothing listens there.
fn exchange(listening: &str, request: &str) -> Option<String> {
    let mut stream = TcpStream::connect(listening).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    stream
        .set_write_timeout(Some(Duration::from_secs(1)))
        .ok()?;
    stream.write_all(request.as_bytes()).ok()?;
    let mut reply = Vec::new();
    let _ = stream.read_to_end(&mut reply);
    Some(String::from_utf8_lossy(&reply).into_owned())
}

/// An HTTP reply's status code.
fn status_of(reply: &str) -> Option<u16> {
    reply
        .strip_prefix("HTTP/1.1 ")?
        .split(' ')
        .next()?
        .parse()
        .ok()
}

/// The turn `GET /state` says is running, or waits on an approval: what a
/// quit cancels so that `end` is taken.
fn running_turn(body: &str) -> Option<u64> {
    let state: serde_json::Value = serde_json::from_str(body).ok()?;
    let turn = state.get("turn")?;
    if matches!(
        turn.get("state")?.as_str()?,
        "running" | "awaiting-approval"
    ) {
        turn.get("number")?.as_u64()
    } else {
        None
    }
}

/// Whether a link the page opens goes to the system's browser: the web's
/// and mail's alone (the app audit, finding 19).
fn openable(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https" | "mailto")
}

/// Whether the page's CSP (`connect-src`, `tauri.conf.json`) admits a drive
/// at `listening`, serve's `host:port`: loopback by name or by 127.0.0.1
/// (the app audit, finding 23).
fn csp_admits(listening: &str) -> bool {
    listening.rsplit_once(':').is_some_and(|(host, port)| {
        matches!(host, "127.0.0.1" | "localhost") && port.parse::<u16>().is_ok()
    })
}

/// The bundle's page, told its drive by `?drive=<url>`, and whether there are EARLIER
/// sessions for its first page to lead to.
fn page(drive: &str, titlebar: Option<f64>, earlier: bool) -> Result<String, String> {
    let edge = edge(titlebar);
    let mut said = vec![("drive", drive)];
    said.extend(edge.as_deref().map(|edge| ("titlebar", edge)));
    said.extend(earlier.then_some(("sessions", "yes")));
    page_with(&said)
}

/// The traffic lights' edge, whole points up, for the top of the page to clear.
fn edge(titlebar: Option<f64>) -> Option<String> {
    let edge = titlebar.filter(|edge| edge.is_finite() && *edge > 0.0)?;
    Some(edge.ceil().to_string())
}

/// The bundle's page, with what is SAID to it in its query.
fn page_with(said: &[(&str, &str)]) -> Result<String, String> {
    let mut url = Url::parse("tauri://localhost/index.html").map_err(|why| why.to_string())?;
    url.query_pairs_mut().extend_pairs(said);
    Ok(format!("index.html?{}", url.query().unwrap_or_default()))
}

#[cfg(test)]
mod tests {
    use std::io::{Read as _, Write as _};
    use std::path::Path;
    use std::time::{Duration, Instant};

    use tauri::Manager as _;
    use tauri::async_runtime::Receiver;
    use tauri_plugin_shell::ShellExt as _;
    use tauri_plugin_shell::process::CommandEvent;

    use super::{
        Auth, Drive, Held, NOT_SHOWN, Now, OF_THE_LIST, OF_THE_SETUP_PAGE, PAGE_HEADER, Page,
        Setup, Shell, Work, basic, chosen_auth, command_request, counted, csp_admits, end,
        kept_drive, locked, no_server, old_file, old_log, openable, page, profile_args, question,
        quit, remote, running_turn, sessions, shell_page, show, starting_page, status_of, stopped,
        until_servers_end, work, work_of,
    };

    fn setup() -> Setup {
        Setup {
            folder: "/projects/my-app".to_owned(),
            endpoint: "http://localhost:8000/v1".to_owned(),
            model: "my-model".to_owned(),
            context_window: None,
            effort: None,
            ask_first: false,
            header_file: None,
            without: Vec::new(),
        }
    }

    /// settings.json holding TEXT, as [`super::settings`] reads it.
    fn settings(text: &str) -> (std::path::PathBuf, serde_json::Value) {
        let value = serde_json::from_str(text).expect("settings.json reads");
        ("settings.json".into(), value)
    }

    #[test]
    fn settings_name_a_drive_a_profile_or_what_the_setup_page_kept() {
        let drive = |text: &str| kept_drive(Some(&settings(text)));
        assert!(matches!(
            drive(r#"{"drive": "http://127.0.0.1:7801/"}"#),
            Ok(Some(Drive::Remote(url))) if url == "http://127.0.0.1:7801/"
        ));
        assert!(matches!(
            drive(r#"{"profile": "floor", "auth": "keychain"}"#),
            Ok(Some(Drive::Profile(profile))) if profile == "floor"
        ));
        assert!(matches!(
            drive(&setup().settings()),
            Ok(Some(Drive::Own(kept))) if kept == setup()
        ));
        for refused in [
            r#"{"drive": "http://127.0.0.1:7801/", "profile": "floor"}"#,
            r#"{"profile": "floor", "serve": {}}"#,
            r#"{"serve": {"model": "my-model"}}"#,
        ] {
            assert!(drive(refused).is_err(), "{refused}");
        }
    }

    /// With no settings.json, or one that names nothing to run, there is nothing
    /// to start: the window opens on the setup page, whose Cancel has nothing to
    /// go back to.
    #[test]
    fn a_first_launch_with_no_settings_opens_the_setup_page() {
        assert!(matches!(kept_drive(None), Ok(None)));
        assert!(matches!(kept_drive(Some(&settings("{}"))), Ok(None)));
        let mut now = Now::default();
        let page = now.open_settings(None);
        assert_eq!(page.as_deref(), Some("index.html?shell=setup"));
        assert_eq!(now.go_back(), None);
        assert_eq!(now.open_settings(None), None, "it is there already");
    }

    /// The page of a start that failed may try it again or open the settings. A
    /// session's page may do neither, and a profile's session, once it has run,
    /// is not started again over its log.
    #[test]
    fn a_failed_start_offers_a_way_on() {
        let mut now = Now::default();
        let start = now.begin(Some(setup()), None);
        assert!(!now.failed && !now.again);
        let why = now.may_open_settings().expect_err("a start is no failure");
        assert!(why.contains("from the menu"), "{why}");
        let page = now.fail(start, "no answer", false);
        assert_eq!(
            page.as_deref(),
            Some("index.html?shell=failed&why=no+answer")
        );
        assert!(now.failed && now.again);
        assert_eq!(now.may_open_settings(), Ok(()));
        let start = now.begin(Some(setup()), None);
        now.come_to(start, "the session".to_owned());
        assert!(!now.failed && !now.again);
        assert!(now.fail(start, "it stopped", true).is_some());
        assert!(now.failed && now.again, "its log is its own");

        // The page of an old session that is open over it may do neither.
        now.sessions = vec![sessions::of_a_test("one")];
        now.open_sessions();
        now.open_old("one").expect("opened");
        assert!(now.failed && !now.on_failure());
        assert!(now.may_open_settings().is_err());

        let profile = now.begin(None, None);
        assert!(now.fail(profile, "refused", false).is_some());
        assert!(now.again, "a refused start has emptied nothing");
        let profile = now.begin(None, None);
        now.come_to(profile, "the session".to_owned());
        let page = now.fail(profile, "it stopped", true).expect("a page");
        assert!(page.ends_with("&again=no"), "{page}");
        assert!(now.failed && !now.again);
    }

    /// Only the setup page starts a session, on the folder that the shell's own
    /// panel gave it: not the page that draws a session's output, though the
    /// settings were open before.
    #[test]
    fn a_session_is_started_from_the_open_settings_alone() {
        let mut now = Now::default();
        now.open_settings(Some("/projects/my-app".to_owned()));
        assert_eq!(now.chosen(), Ok(Some("/projects/my-app".to_owned())));
        let start = now.begin(Some(setup()), None);
        now.come_to(start, "the session".to_owned());
        assert!(now.chosen().is_err());
        now.open_settings(Some("/projects/my-app".to_owned()));
        now.go_back();
        assert!(now.chosen().is_err());
        now.open_sessions();
        assert!(now.chosen().is_err());
    }

    /// The token in the address of a page.
    fn token(address: &str) -> Option<&str> {
        address.rsplit_once("&token=").map(|(_, token)| token)
    }

    /// The webview is about to load what is at ADDRESS.
    fn sets_out(now: &mut Now, address: &str) {
        let url = format!("tauri://localhost/{address}");
        now.sets_out(&tauri::Url::parse(&url).expect("a URL"));
    }

    /// The window comes to ADDRESS, where the shell sent it.
    fn arrive(now: &mut Now, address: &str) {
        sets_out(now, address);
        assert_eq!(now.arrives(), None, "{address}");
    }

    /// The page that leaves hears the next page's address as it goes (WebKit's
    /// `pageswap`), and could use the token in it at once. It counts for nobody until
    /// that page has begun.
    #[test]
    fn a_token_counts_once_its_page_has_begun() {
        let mut now = Now::default();
        let list = now.address("index.html?shell=sessions");
        assert!(!now.shows(token(&list)), "it was only sent there");
        sets_out(&mut now, &list);
        assert!(!now.shows(token(&list)), "the page before still runs");
        assert_eq!(now.arrives(), None);
        assert!(now.shows(token(&list)));

        let setup = now.address("index.html?shell=setup");
        assert!(!now.shows(token(&setup)) && !now.shows(token(&list)));
        // What the page before had begun to load comes first, and the webview reports
        // it under the address that it was asked for since.
        assert_eq!(now.arrives(), None);
        assert!(!now.shows(token(&setup)), "another page has begun");
        // That page moves the window, to an address of its own making.
        let theirs = setup.replace("shell=setup", "drive=https%3A%2F%2Fdrive.example");
        for elsewhere in [&list, &theirs, "", "index.html"] {
            sets_out(&mut now, &setup);
            sets_out(&mut now, elsewhere);
            assert_eq!(now.arrives(), None);
            assert!(!now.shows(token(&setup)), "at {elsewhere}");
        }
        arrive(&mut now, &setup);
        assert!(now.shows(token(&setup)));
    }

    /// The page that left can have taken the next address for its own, and Back
    /// brings it to life there. So a second load at an address counts for nothing,
    /// and the page that the shell shows is shown again. The same is done for a
    /// reload, and for a page that moved the window somewhere else.
    #[test]
    fn a_token_is_good_for_one_load() {
        let mut now = Now::default();
        let mut address = now.address("index.html?shell=setup");
        arrive(&mut now, &address);
        for moved_to in [None, Some("index.html?shell=sessions&token="), Some("")] {
            let first = address.clone();
            // A link inside the page is asked about like a load, and nothing begins.
            sets_out(&mut now, &format!("{first}#here"));
            assert!(now.shows(token(&first)), "it is on the same page");
            sets_out(&mut now, moved_to.unwrap_or(&first));
            let page = now.arrives().expect("a page to show again");
            assert_eq!(page, "index.html?shell=setup");
            assert!(!now.shows(token(&first)), "at {moved_to:?}");
            address = now.address(&page);
            assert_ne!(address, first);
            arrive(&mut now, &address);
            assert!(now.shows(token(&address)) && !now.shows(token(&first)));
        }
    }

    /// The shell's pages are its own, also when a page has taken the window to
    /// another site.
    #[test]
    fn a_page_is_shown_at_the_shells_own_address() {
        use tauri::test::{mock_builder, mock_context, noop_assets};
        let app = mock_builder()
            .manage(Shell::default())
            .build(mock_context(noop_assets()))
            .expect("an app");
        let window = tauri::WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default());
        let window = window.build().expect("a window");
        {
            let mut now = locked(&app.state::<Shell>().inner().now);
            let first = now.address("index.html?shell=setup");
            arrive(&mut now, &first);
        }
        let theirs = tauri::Url::parse("https://drive.example/index.html").expect("a URL");
        window.navigate(theirs).expect("moved");
        show(app.handle(), Now::open_sessions);
        let shown = window.url().expect("an address").to_string();
        let list = "tauri://localhost/index.html?shell=sessions&token=";
        assert!(shown.starts_with(list), "{shown}");
    }

    /// The shell answers the page that it shows now. Any page that it sent away
    /// before, a session's or one of its own, has an older token, also when the
    /// window is sent back to the same page.
    #[test]
    fn a_page_that_the_shell_has_sent_away_may_ask_for_nothing() {
        let mut now = Now::default();
        assert!(!now.shows(None) && !now.shows(Some("")), "before any page");
        with_sessions(&mut now);
        let start = now.begin(Some(setup()), None);
        let session = now.come_to(start, "index.html?drive=x".to_owned());
        let mut shown = vec![now.address(&session.expect("a page"))];
        arrive(&mut now, &shown[0]);
        assert!(shown[0].starts_with("index.html?drive=x&token="));
        let moves: [fn(&mut Now) -> Option<String>; 6] = [
            Now::open_sessions,
            |now| now.open_old("one").ok(),
            Now::go_back,
            Now::go_back,
            |now| now.open_settings(None),
            Now::go_back,
        ];
        for go in moves {
            let page = go(&mut now).expect("a page");
            let address = now.address(&page);
            arrive(&mut now, &address);
            assert!(now.shows(token(&address)), "{address}");
            assert!(!now.shows(None) && !now.shows(Some("")));
            for before in &shown {
                assert!(!now.shows(token(before)), "{before} after {address}");
            }
            shown.push(address);
        }
        // Back on the session's page, whose first token is an old one.
        assert_eq!(
            shown[0].split("&token=").next(),
            shown[4].split("&token=").next()
        );
    }

    /// Stand for the shell's commands, one of any page's and one of the setup
    /// page's.
    #[tauri::command]
    fn ask() -> &'static str {
        "answered"
    }
    #[tauri::command(rename = "list_models")]
    fn ask_for_models() -> &'static str {
        "answered"
    }

    /// The rule through Tauri's own IPC, whatever the command is: the page that is
    /// shown is answered, and a page that was sent away is not. The setup page's
    /// commands are answered to that page alone.
    #[test]
    fn a_command_counts_from_the_page_that_is_shown_alone() {
        use tauri::ipc::{CallbackFn, InvokeBody};
        use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder, mock_context, noop_assets};
        let app = mock_builder()
            .manage(Shell::default())
            .invoke_handler(counted(tauri::generate_handler![ask, ask_for_models]))
            .build(mock_context(noop_assets()))
            .expect("an app");
        let window = tauri::WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default());
        let window = window.build().expect("a window");
        let answers = |command: &str, token: Option<&str>| {
            let mut headers = tauri::http::HeaderMap::new();
            if let Some(token) = token {
                headers.insert(PAGE_HEADER, token.parse().expect("a header"));
            }
            let asked = tauri::webview::InvokeRequest {
                cmd: command.to_owned(),
                callback: CallbackFn(0),
                error: CallbackFn(1),
                url: tauri::Url::parse("tauri://localhost").expect("a URL"),
                body: InvokeBody::default(),
                headers,
                invoke_key: INVOKE_KEY.to_owned(),
            };
            get_ipc_response(&window, asked).is_ok()
        };
        let answered = |token| answers("ask", token);
        let shown = |page| {
            let shell = app.state::<Shell>();
            let mut now = locked(&shell.inner().now);
            let address = now.address(page);
            arrive(&mut now, &address);
            address
        };
        assert!(!answered(None));
        let old = shown("index.html?shell=old");
        assert!(answered(token(&old)));
        let list = shown("index.html?shell=sessions");
        assert!(!answered(token(&old)), "the page before");
        assert!(!answered(None) && !answered(Some("")));
        assert!(answered(token(&list)));

        assert!(
            !answers("list_models", token(&list)),
            "it is the setup page's"
        );
        locked(&app.state::<Shell>().inner().now).open_settings(None);
        let setup = shown("index.html?shell=setup");
        assert!(answers("list_models", token(&setup)) && answered(token(&setup)));
        assert!(!answers("list_models", token(&list)), "the page before");
    }

    /// The setup page's commands count from that page alone, and the list's from the
    /// list alone. Any other counts from every page, and looks at the page itself.
    #[test]
    fn a_command_of_one_page_counts_from_that_page_alone() {
        type Open = fn(&mut Now) -> Option<String>;
        let mut now = Now::default();
        with_sessions(&mut now);
        let start = now.begin(Some(setup()), None);
        now.come_to(start, "index.html?drive=x".to_owned());
        let pages: [(Open, &[&str]); 4] = [
            (|now| now.page.clone(), &[]),
            (Now::open_sessions, &OF_THE_LIST),
            (|now| now.open_old("one").ok(), &[]),
            (|now| now.open_settings(None), &OF_THE_SETUP_PAGE),
        ];
        for (open, own) in pages {
            let page = open(&mut now).expect("a page");
            let address = now.address(&page);
            arrive(&mut now, &address);
            for command in OF_THE_LIST.iter().chain(&OF_THE_SETUP_PAGE) {
                let counts = now.counts(token(&address), command).is_ok();
                assert_eq!(counts, own.contains(command), "{command} from {page}");
            }
            assert_eq!(now.counts(token(&address), "old_log"), Ok(()), "{page}");
        }
    }

    /// An async command begins after its check, and the window can be on another page
    /// by then. The page that asked is answered while it is shown. After that it gets
    /// neither its own session nor the one that is open now.
    #[test]
    fn an_async_command_is_answered_for_the_page_that_asked() {
        use tauri::async_runtime::block_on;
        use tauri::ipc::{InvokeResponseBody, IpcResponse as _};
        use tauri::test::{mock_builder, mock_context, noop_assets};
        let dir = std::env::temp_dir().join(format!("exercise-asked-{}", std::process::id()));
        let picture = "0123456789abcdef".repeat(4);
        let app = mock_builder()
            .manage(Shell::default())
            .build(mock_context(noop_assets()))
            .expect("an app");
        let app = app.handle();
        let state = app.state::<Shell>();
        for id in ["one", "two"] {
            let mut old = sessions::of_a_test(id);
            old.folder = dir.join(id);
            std::fs::create_dir_all(old.folder.join("files")).expect("a folder");
            std::fs::write(old.log(), format!("the log of {id}")).expect("a log");
            let file = old.picture(&picture).expect("a picture's place");
            std::fs::write(file, format!("the picture of {id}")).expect("a picture");
            locked(&state.inner().now).sessions.push(old);
        }
        let open = |id: &str| {
            let mut now = locked(&state.inner().now);
            now.open_sessions();
            let page = now.open_old(id).expect("opened");
            let address = now.address(&page);
            arrive(&mut now, &address);
            token(&address).map(str::to_owned)
        };
        let text = |answer: Result<super::Response, String>| match answer.map(|told| told.body()) {
            Ok(Ok(InvokeResponseBody::Raw(bytes))) => String::from_utf8(bytes).expect("text"),
            Ok(_) => "no bytes".to_owned(),
            Err(why) => why,
        };
        let log = |asks: &Option<String>| text(block_on(old_log(app.clone(), Page(asks.clone()))));
        let file = |asks: &Option<String>| {
            let asked = old_file(app.clone(), Page(asks.clone()), picture.clone());
            text(block_on(asked))
        };

        let one = open("one");
        assert_eq!(log(&one), "the log of one");
        assert_eq!(file(&one), "the picture of one");
        let two = open("two");
        assert_eq!(log(&two), "the log of two");
        assert_eq!(file(&two), "the picture of two");
        for gone in [&one, &None] {
            assert_eq!(log(gone), NOT_SHOWN);
            assert_eq!(file(gone), NOT_SHOWN);
        }
        std::fs::remove_dir_all(&dir).expect("removed");
    }

    /// Another thread's page is shown by the main thread, between what else the main
    /// thread does. Else a menu choice could come between the state's change and the
    /// window's move, and leave the window on a page that the shell does not show.
    #[test]
    fn a_page_is_shown_by_the_main_thread_whoever_asks_for_it() {
        use tauri::test::{mock_builder, mock_context, noop_assets};
        let app = mock_builder()
            .manage(Shell::default())
            .build(mock_context(noop_assets()))
            .expect("an app");
        let window = tauri::WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default());
        let window = window.build().expect("a window");
        let main = std::thread::current().id();
        let (told, shown_by) = std::sync::mpsc::channel();
        app.run(move |app, event| {
            if let tauri::RunEvent::Ready = event {
                let (app, window, told) = (app.clone(), window.clone(), told.clone());
                let asked = std::thread::spawn(move || {
                    show(&app, move |now| {
                        let _ = told.send(std::thread::current().id());
                        now.open_sessions()
                    });
                    let _ = window.close();
                });
                asked.join().expect("asked");
            }
        });
        assert_eq!(shown_by.recv(), Ok(main));
    }

    /// The page of a session is told what its own project recommends (#1239), and no
    /// other page is told that by the same command: neither the setup page, which may
    /// show another folder, nor an old session's, which draws what a model wrote.
    #[test]
    fn only_the_page_of_a_session_has_the_project_that_it_works_in() {
        let mut now = Now::default();
        assert_eq!(now.works_in(), None, "there is no session");
        with_sessions(&mut now);
        now.begin(Some(setup()), None);
        let there = Some("/projects/my-app".to_owned());
        assert_eq!(now.works_in(), there);
        now.open_settings(Some("/projects/other".to_owned()));
        assert_eq!(now.works_in(), None);
        now.go_back();
        assert_eq!(now.works_in(), there);
        now.open_sessions();
        now.open_old("one").expect("opened");
        assert_eq!(now.works_in(), None);
        // A profile names its own servers, and Settings… would take its place.
        now.begin(None, None);
        assert_eq!(now.works_in(), None);
    }

    /// The list of the kept sessions, as the page last had it.
    fn with_sessions(now: &mut Now) {
        now.sessions = ["two", "one"].map(sessions::of_a_test).to_vec();
    }

    /// The list opens over the session, and Cancel goes back to what the start
    /// has come to since. Before the first start there is the setup page, with
    /// the folder that was picked on it.
    #[test]
    fn the_list_of_sessions_opens_over_the_session_and_cancel_goes_back() {
        let mut now = Now::default();
        let start = now.begin(Some(setup()), None);
        let page = now.open_sessions();
        assert_eq!(page.as_deref(), Some("index.html?shell=sessions"));
        assert_eq!(now.open_sessions(), None, "it is there already");
        assert_eq!(now.come_to(start, "the session".to_owned()), None);
        assert_eq!(now.go_back().as_deref(), Some("the session"));
        assert_eq!(now.go_back(), None, "nothing is open");

        let mut now = Now::default();
        now.open_settings(None);
        now.picked = Some("/projects/my-app".to_owned());
        assert!(now.open_sessions().is_some());
        assert_eq!(now.go_back().as_deref(), Some("index.html?shell=setup"));
        assert_eq!(now.picked.as_deref(), Some("/projects/my-app"));
    }

    /// An old session is opened from the list, and leads back to it.
    #[test]
    fn an_old_session_is_opened_from_the_list_and_leads_back_to_it() {
        let mut now = Now::default();
        let start = now.begin(Some(setup()), None);
        now.come_to(start, "the session".to_owned());
        now.titlebar = Some(77.2);
        with_sessions(&mut now);
        now.open_sessions();
        assert_eq!(
            now.open_old("one").as_deref(),
            Ok(
                "index.html?shell=old&began=1790998444960&folder=%2Fprojects%2Fmy-app&back=list\
                 &titlebar=78"
            )
        );
        assert_eq!(
            now.go_back().as_deref(),
            Some("index.html?shell=sessions&from=one")
        );
        assert_eq!(now.go_back().as_deref(), Some("the session"));
    }

    /// A session that goes on from another leads to it, and back: the one that
    /// runs, and an old one to the one before it.
    #[test]
    fn a_session_leads_to_the_one_that_it_goes_on_from_and_back() {
        let mut first = sessions::of_a_test("first");
        let mut second = sessions::of_a_test("second");
        (first.began, second.began) = (1, 2);
        second.from = Some(first.began);
        let mut now = Now {
            sessions: vec![second.clone(), first.clone()],
            ..Now::default()
        };
        let start = now.begin(Some(setup()), Some(second));
        now.come_to(start, "the session".to_owned());
        let to_second = now.open_earlier().expect("the one that it goes on from");
        assert_eq!(now.old().map(|old| old.id.as_str()), Ok("second"));
        assert!(!to_second.contains("back=list"), "{to_second}");
        now.open_earlier().expect("the one before that");
        assert_eq!(now.old().map(|old| old.id.as_str()), Ok("first"));
        assert!(now.open_earlier().is_err(), "it goes on from none");
        assert_eq!(now.old().map(|old| old.id.as_str()), Ok("first"));

        assert_eq!(now.go_back(), Some(to_second));
        assert_eq!(now.old().map(|old| old.id.as_str()), Ok("second"));
        assert_eq!(now.go_back().as_deref(), Some("the session"));

        // From the list, the way back ends in the list, on the one that was opened there.
        now.open_sessions();
        now.open_old("second").expect("opened");
        now.open_earlier().expect("the one before that");
        assert!(
            now.go_back()
                .is_some_and(|page| page.ends_with("&back=list"))
        );
        assert_eq!(
            now.go_back().as_deref(),
            Some("index.html?shell=sessions&from=second")
        );

        // Another start goes on from none.
        let start = now.begin(Some(setup()), None);
        now.come_to(start, "a new one".to_owned());
        assert!(now.open_earlier().is_err());
        now.sessions = vec![first];
        assert!(now.open_earlier().is_err());
    }

    /// A start that failed is made again as it was: one that went on from an old
    /// session goes on from it.
    /// A session that goes on works in the old one's project folder. The settings
    /// take that folder once the session runs. A start that is refused leaves them
    /// as they were, for the setup page, for New Session and for the next launch.
    #[test]
    fn a_session_that_goes_on_moves_the_settings_once_it_runs() {
        let mut now = Now::default();
        let without_one = Setup {
            without: vec!["notes".to_owned()],
            ..setup()
        };
        let mine = now.begin(Some(without_one), None);
        assert_eq!(now.kept(), Some(setup()), "the next one starts all servers");
        assert_eq!(
            now.has_started(mine),
            None,
            "the setup page has written them"
        );

        let there = Setup {
            folder: "/projects/another".to_owned(),
            ..setup()
        };
        let one = || Some(sessions::of_a_test("one"));
        let refused = now.begin(Some(there.clone()), one());
        assert_eq!(now.kept(), None, "what settings.json holds still counts");
        now.fail(refused, "refused", false);
        assert_eq!(now.kept(), None);
        assert!(now.again && now.setup.as_ref() == Some(&there));

        let start = now.begin(Some(there.clone()), one());
        assert_eq!(now.has_started(refused), None, "an earlier start");
        assert_eq!(now.kept(), None);
        assert_eq!(now.has_started(start), Some(there.clone()));
        assert_eq!(now.kept(), Some(there.clone()));
        now.fail(start, "it stopped", true);
        assert_eq!(now.kept(), Some(there.clone()));
    }

    /// With a profile or a `drive` in settings.json there is a server, and still
    /// none that an old session can go on with.
    #[test]
    fn why_a_session_cannot_go_on_is_true_of_what_the_app_starts() {
        let profile = no_server(Some(&Drive::Profile("floor".to_owned())));
        assert!(profile.contains("the profile floor"), "{profile}");
        assert!(profile.contains("cannot be gone on with from here"));
        let url = "http://127.0.0.1:7801/";
        let remote = no_server(Some(&Drive::Remote(url.to_owned())));
        assert!(remote.contains(url), "{remote}");
        for why in [profile, remote] {
            assert!(!why.contains("no model server yet"), "{why}");
            assert!(why.ends_with("Choose a model server in Settings… first."));
        }
        assert!(no_server(None).contains("no model server yet"));
    }

    #[test]
    fn a_start_that_went_on_from_a_session_goes_on_from_it_again() {
        let mut now = Now::default();
        let start = now.begin(Some(setup()), Some(sessions::of_a_test("one")));
        let page = now.fail(start, "refused", false);
        let failed = "index.html?shell=failed&why=refused&earlier=yes";
        assert_eq!(page.as_deref(), Some(failed));
        assert!(now.again);
        assert_eq!(now.going_on, Some(sessions::of_a_test("one")));
        now.open_earlier().expect("it is still there to read");
        assert_eq!(now.old().map(|old| old.id.as_str()), Ok("one"));
        assert_eq!(now.go_back().as_deref(), Some(failed));
        now.begin(Some(setup()), None);
        assert_eq!(now.going_on, None);
    }

    /// A page asks for what the person opened, and for nothing else: the page of
    /// a session, old or new, can neither open another one nor name one.
    #[test]
    fn a_page_is_given_the_old_session_that_is_open_and_no_other() {
        let mut now = Now::default();
        with_sessions(&mut now);
        let start = now.begin(Some(setup()), None);
        now.come_to(start, "the session".to_owned());
        assert!(now.listed("one").is_err(), "from the session's page");
        assert!(now.old().is_err(), "from the session's page");

        now.open_sessions();
        assert_eq!(now.listed("one").map(|old| old.id.as_str()), Ok("one"));
        assert!(now.old().is_err(), "from the list");
        for unknown in ["", "three", "../one", "/data/sessions/one"] {
            assert!(now.open_old(unknown).is_err(), "{unknown}");
        }

        now.open_old("one").expect("opened");
        assert_eq!(now.old().map(|old| old.id.as_str()), Ok("one"));
        assert!(now.open_old("two").is_err(), "from an old session's page");
        assert!(now.listed("two").is_err(), "from an old session's page");
        now.begin(Some(setup()), None);
        assert!(now.old().is_err(), "from the page of a start");
    }

    /// A session that has run is in the list, to go on with. Another start does not
    /// go on from the one before it again, whether it ended or its program stopped.
    #[test]
    fn a_start_after_a_session_that_ran_is_a_new_one() {
        for code in [Some(0), Some(3), None] {
            let mut now = Now::default();
            let start = now.begin(Some(setup()), Some(sessions::of_a_test("one")));
            now.come_to(start, "the session".to_owned());
            now.stopped(start, code, None);
            if code == Some(0) {
                // Its own page is still shown, and leads to the one before it.
                now.open_earlier().expect("it is there to read");
                let page = now.go_back().expect("a page");
                assert!(!page.contains("earlier"), "{page}");
            }
            assert!(now.on_failure() && now.again, "{code:?}");
            assert_eq!(now.going_on, None, "{code:?}");
        }
    }

    /// A profile's sidecar is started as it was before the setup page.
    #[test]
    fn a_profile_is_started_by_its_name_with_the_credential_named_for_it() {
        let start = [
            "serve",
            "--profile",
            "floor",
            "--allow-origin",
            "tauri://localhost",
        ];
        assert_eq!(profile_args("floor", None), start);
        assert_eq!(
            profile_args("floor", Some(&Auth::File("auth".to_owned())))[5..],
            ["--auth-file", "auth"]
        );
        assert_eq!(
            profile_args("floor", Some(&Auth::Keychain))[5..],
            ["--auth-stdin"]
        );
    }

    /// The list marks the session that runs. One that has stopped is there to
    /// read, as any other is.
    #[test]
    fn a_session_that_has_stopped_is_not_the_one_that_runs() {
        let mut now = Now::default();
        let start = now.begin(Some(setup()), None);
        now.folder = Some("/data/sessions/one".into());
        now.come_to(start, "the session".to_owned());
        assert_eq!(now.running(), now.folder.as_ref());
        let page = now.stopped(start, Some(3), None).expect("a page");
        assert!(page.contains("exit+code+3"), "{page}");
        assert_eq!(now.running(), None);
        assert!(now.folder.is_some(), "Show Session Folder still opens it");
        let page = now.stopped(start, None, Some("The disk is full.".to_owned()));
        assert_eq!(
            page.as_deref(),
            Some("index.html?shell=failed&why=The+disk+is+full.")
        );
    }

    /// A session that the person ended is over too, though `serve` stopped as it
    /// should. Its own page goes on showing it, and may no more than it could. That
    /// page is gone once another has been opened over it, so the way back says that
    /// there is no session.
    #[test]
    fn a_session_that_has_ended_is_not_the_one_that_runs() {
        let mut now = Now::default();
        let before = now.begin(Some(setup()), None);
        let start = now.begin(Some(setup()), None);
        now.folder = Some("/data/sessions/one".into());
        now.come_to(start, "the session".to_owned());
        assert_eq!(now.stopped(before, Some(0), None), None);
        assert_eq!(now.running(), now.folder.as_ref(), "it was another one");

        assert_eq!(now.stopped(start, Some(0), None), None, "its page stays");
        assert_eq!(now.running(), None);
        assert!(!now.failed && now.may_open_settings().is_err());
        assert!(now.folder.is_some(), "Show Session Folder still opens it");
        for open in [Now::open_sessions, |now: &mut Now| now.open_settings(None)] {
            assert!(open(&mut now).is_some());
            assert_eq!(now.running(), None);
            assert_eq!(
                now.go_back().as_deref(),
                Some("index.html?shell=failed&why=The+session+has+ended.")
            );
            assert!(now.on_failure() && now.again, "another can be started");
        }
        now.begin(Some(setup()), None);
        now.folder = Some("/data/sessions/two".into());
        assert_eq!(now.running(), now.folder.as_ref());
    }

    /// Two starts in a row: what the first one comes to is not shown, whichever
    /// comes last.
    #[test]
    fn a_later_start_takes_the_window_from_the_one_before_it() {
        let mut now = Now::default();
        let first = now.begin(Some(setup()), None);
        let second = now.begin(Some(setup()), None);
        assert_eq!(
            now.come_to(second, "second".to_owned()).as_deref(),
            Some("second")
        );
        assert_eq!(now.come_to(first, "first".to_owned()), None);
        assert_eq!(now.page.as_deref(), Some("second"));
    }

    /// What the setup page tries goes on until the page waits no longer, whether its
    /// program has started by then or not. It also ends when the shell shows another
    /// page. The program is told by the end of its input, here `sh` in its place.
    #[test]
    fn a_try_ends_when_the_setup_page_waits_no_longer_or_is_gone() {
        let program = || {
            let nowhere = Path::new("none");
            let (held, events) = sidecar_of(String::new(), "cat > /dev/null; exit 7", nowhere);
            (held.child, events)
        };
        let ended = |mut events: Receiver<CommandEvent>| {
            let given_up = later();
            while Instant::now() < given_up {
                if let Ok(CommandEvent::Terminated(exited)) = events.try_recv() {
                    return exited.code;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            None
        };
        let mut now = Now::default();
        now.open_settings(None);
        let stop: fn(&mut Now) = |now| now.trying = None;
        let leave: fn(&mut Now) = |now| drop(now.address("index.html?shell=sessions"));
        for ends in [stop, leave] {
            let (child, mut events) = program();
            now.trying = Some(None);
            now.tries(child);
            std::thread::sleep(Duration::from_millis(300));
            assert!(events.try_recv().is_err(), "it goes on");
            ends(&mut now);
            assert_eq!(ended(events), Some(7));
        }
        // The person stopped before it was there.
        let (child, events) = program();
        now.trying = Some(None);
        stop(&mut now);
        now.tries(child);
        assert_eq!(ended(events), Some(7));
    }

    /// The setup page is left by its own buttons alone: a start that ends
    /// meanwhile waits behind it, and asking for it again does not empty it.
    #[test]
    fn nothing_takes_the_setup_page_away_while_it_is_filled_in() {
        let mut now = Now::default();
        let start = now.begin(Some(setup()), None);
        let page = now.open_settings(Some("/projects/my-app".to_owned()));
        assert_eq!(page.as_deref(), Some("index.html?shell=setup"));
        assert_eq!(now.come_to(start, "the session".to_owned()), None);
        now.picked = Some("/projects/another".to_owned());
        assert_eq!(now.open_settings(None), None);
        assert_eq!(now.picked.as_deref(), Some("/projects/another"));
        assert_eq!(now.go_back().as_deref(), Some("the session"));
        assert_eq!(
            now.come_to(start, "its end".to_owned()).as_deref(),
            Some("its end")
        );
    }

    /// A `serve` on loopback that gives ANSWERS, one to a request, then is gone:
    /// its address, and what it was asked, told before it answers.
    fn serve(answers: &'static [&'static str]) -> (String, std::sync::mpsc::Receiver<String>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("loopback");
        let at = std::net::TcpListener::local_addr(&listener);
        let at = at.expect("an address").to_string();
        let (tell, told) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for answer in answers {
                let (mut stream, _) = listener.accept().expect("a request");
                let mut asked = [0_u8; 1024];
                let read = stream.read(&mut asked).expect("read");
                let asked = String::from_utf8_lossy(&asked[..read]).into_owned();
                let line = asked.lines().next().unwrap_or_default().to_owned();
                let body = asked.split_once("\r\n\r\n").map_or("", |(_, body)| body);
                let _ = tell.send(format!("{line} {body}"));
                stream.write_all(answer.as_bytes()).expect("answered");
            }
        });
        (at, told)
    }

    const TAKEN: &str = "HTTP/1.1 204 No Content\r\n\r\n";
    const REFUSED: &str = "HTTP/1.1 409 Conflict\r\n\r\n{\"refused\":\"in-flight\"}";
    const RUNNING: &str = "HTTP/1.1 200 OK\r\n\r\n{\"turn\":{\"number\":3,\"state\":\"running\"}}";
    const ENDED: &str = "HTTP/1.1 200 OK\r\n\r\n{\"session\":\"ended\"}";

    /// A session ends with its turn cancelled, since serve refuses to end with one
    /// in flight, and it is over once it says so.
    #[test]
    fn a_session_is_ended_with_its_running_turn() {
        let (at, asked) = serve(&[REFUSED, RUNNING, TAKEN, TAKEN, ENDED]);
        assert!(end(&at, None, Instant::now() + Duration::from_secs(5)));
        assert_eq!(
            asked.try_iter().collect::<Vec<_>>(),
            [
                r#"POST /commands HTTP/1.1 {"kind":"end"}"#,
                "GET /state HTTP/1.1 ",
                r#"POST /commands HTTP/1.1 {"kind":"cancel","turn":3}"#,
                r#"POST /commands HTTP/1.1 {"kind":"end"}"#,
                "GET /state HTTP/1.1 ",
            ]
        );
    }

    /// A deadline that has passed when a session was asked once whether it is over.
    fn soon() -> Instant {
        Instant::now() + Duration::from_millis(100)
    }

    /// One that is not needed.
    fn later() -> Instant {
        Instant::now() + Duration::from_secs(5)
    }

    /// serve may take an `end` before the session is over, and it refuses one
    /// after. It may also take longer than a request waits for its answer.
    #[test]
    fn a_session_is_over_when_it_says_so_and_not_when_it_takes_the_end() {
        // Taken, and a call that waits for an answer is not stopped yet.
        let (at, _) = serve(&[TAKEN, RUNNING]);
        assert!(!end(&at, None, soon()));
        let (at, asked) = serve(&[TAKEN, RUNNING, ENDED]);
        assert!(end(&at, None, later()));
        // It is asked to end once, and no turn is cancelled.
        assert_eq!(
            asked.try_iter().skip(1).collect::<Vec<_>>(),
            ["GET /state HTTP/1.1 ", "GET /state HTTP/1.1 "]
        );
        // Ended on its page before, and still writing its record.
        let (at, _) = serve(&[REFUSED, ENDED]);
        assert!(end(&at, None, later()));
        // No answer in time, and then too many connections.
        const BUSY: &str = "HTTP/1.1 503 Service Unavailable\r\n\r\n{}";
        let (at, _) = serve(&["", BUSY, BUSY, BUSY, TAKEN, ENDED]);
        assert!(end(&at, None, later()));
        // It listens until its record is written, so one that is gone is over,
        // after its answer or before it.
        let (at, _) = serve(&[TAKEN]);
        assert!(end(&at, None, later()));
        assert!(end(&at, None, later()));
    }

    /// A start waits until the MCP servers of the session before it have ended: one
    /// of the next session's may want the same port. It waits for no answer that
    /// does not come, and not after its deadline.
    #[test]
    fn a_start_waits_until_the_servers_before_it_have_ended() {
        const ONE: &str = "HTTP/1.1 200 OK\r\n\r\n{\"session\":\"ended\",\"mcp_servers\":1}";
        const NONE: &str = "HTTP/1.1 200 OK\r\n\r\n{\"session\":\"ended\",\"mcp_servers\":0}";
        for (answers, asks) in [
            (&[ONE, ONE, NONE, ONE][..], 3),
            (&[ENDED, ONE], 1),
            (&[ONE], 1),
        ] {
            let (at, asked) = serve(answers);
            until_servers_end(&at, None, later());
            assert_eq!(asked.try_iter().count(), asks, "{answers:?}");
        }
        let (at, _) = serve(&[ONE, ONE, ONE, ONE, ONE]);
        let began = Instant::now();
        until_servers_end(&at, None, soon());
        assert!(began.elapsed() < Duration::from_secs(4));
    }

    /// A sidecar whose session is AT, and which is `sh` with SCRIPT, FILE its `$0`.
    /// And what it will say.
    fn sidecar_of(at: String, script: &str, file: &Path) -> (Held, Receiver<CommandEvent>) {
        use tauri::test::{mock_builder, mock_context, noop_assets};
        let app = mock_builder()
            .plugin(tauri_plugin_shell::init())
            .build(mock_context(noop_assets()))
            .expect("an app");
        let file = file.to_string_lossy().into_owned();
        let sh = app.shell().command("sh").args(["-c", script, &file]);
        let (events, child) = sh.spawn().expect("started");
        let mut held = Held::of(child, 1, None, None);
        held.listening = Some(at);
        (held, events)
    }

    /// The sidecar is given its credential with a NUL after it, which says that the app
    /// holds its input open, and the input is open until the app lets go of it (#1252).
    /// Here `sh` stands for `serve`: it writes down what it is given, and exits when its
    /// input ends.
    #[test]
    fn the_sidecar_is_given_the_credential_on_an_input_that_stays_open() {
        let given = std::env::temp_dir().join(format!("exercise-given-{}", std::process::id()));
        for pair in ["user:pass", "user:pass\n", "user:pass\r\n"] {
            let _ = std::fs::remove_file(&given);
            let (held, mut events) = sidecar_of(String::new(), "cat > \"$0\"; exit 7", &given);
            let held = Held::of(held.child, 1, Some(pair), None);
            let give_up = later();
            while std::fs::read(&given).ok().as_deref() != Some(b"user:pass\0") {
                assert!(Instant::now() < give_up, "{:?}", std::fs::read(&given));
                std::thread::sleep(Duration::from_millis(10));
            }
            std::thread::sleep(Duration::from_millis(300));
            assert!(events.try_recv().is_err(), "it goes on");
            drop(held);
            assert_eq!(exit_code(events), Some(7), "its input has ended");
        }
        std::fs::remove_file(&given).expect("removed");
    }

    /// The code that a sidecar exits with, and none when it is killed.
    fn exit_code(mut events: Receiver<CommandEvent>) -> Option<i32> {
        loop {
            if let CommandEvent::Terminated(exited) = events.blocking_recv().expect("it exits") {
                return exited.code;
            }
        }
    }

    /// A long session's record takes minutes, and serve goes on listening then.
    /// This one writes its record only once the quit has let go of it, so no wait
    /// is long enough for it.
    #[test]
    fn a_quit_does_not_kill_serve_while_it_writes_its_record() {
        let record = std::env::temp_dir().join(format!("exercise-quit-{}", std::process::id()));
        // It is asked at most five times in the second that this quit waits.
        let (at, _) = serve(&[TAKEN, ENDED, ENDED, ENDED, ENDED, ENDED, ENDED, ENDED]);
        let writes = "cat > /dev/null; echo whole > \"$0\"";
        let (held, events) = sidecar_of(at, writes, &record);
        quit(held, Instant::now() + Duration::from_secs(1));
        assert_eq!(exit_code(events), Some(0));
        let written = std::fs::read_to_string(&record).expect("the record");
        assert_eq!(written, "whole\n");
        std::fs::remove_file(&record).expect("removed");
    }

    /// One that has not ended its session in time is killed, so that none stays
    /// behind.
    #[test]
    fn a_quit_kills_a_serve_that_does_not_end_its_session() {
        let (at, _) = serve(&[REFUSED, RUNNING, REFUSED]);
        let (held, events) = sidecar_of(at, "cat > /dev/null", Path::new("none"));
        quit(held, soon());
        assert_eq!(exit_code(events), None);
    }

    /// The person is asked before a session ends only while it is at something.
    #[test]
    fn what_a_session_is_at_is_known_from_the_session_itself() {
        let (at, _) = serve(&[RUNNING]);
        assert_eq!(work_of(&at, None), Some(Work::Turn));
        let (at, _) = serve(&["HTTP/1.1 200 OK\r\n\r\n{\"session\":\"running\",\"shells\":1}"]);
        assert_eq!(work_of(&at, None), Some(Work::Command));
        let (at, _) = serve(&["HTTP/1.1 200 OK\r\n\r\n{\"session\":\"running\",\"shells\":0}"]);
        assert_eq!(work_of(&at, None), None);
    }

    /// The question says what becomes of the turn and of the files. The model's turn
    /// comes before a command that the person runs beside it.
    #[test]
    fn the_question_says_what_stops_and_what_stays() {
        let both = r#"{"turn":{"number":3,"state":"running"},"shells":2}"#;
        assert_eq!(work(both), Some(Work::Turn));
        assert_eq!(
            question(Work::Turn),
            [
                "End the running turn?",
                "The model has not finished. Its turn stops, and what it changed in your files \
                 stays.",
                "End the Turn",
            ]
        );
        assert_eq!(
            question(Work::Command),
            [
                "Stop the running command?",
                "A command of yours is still running. It stops with this session.",
                "Stop the Command",
            ]
        );
    }

    #[test]
    fn a_program_that_stopped_is_named_with_how_it_did() {
        assert!(stopped(Some(101)).contains("exit code 101"));
        assert!(stopped(None).contains("on a signal"));
    }

    /// The app audit, finding 6: the window opens at once on the
    /// start's own page, and a failure is said there, its reason in the URL.
    #[test]
    fn the_shells_own_page_says_starting_and_why_a_start_failed() {
        assert_eq!(
            starting_page(false).as_deref(),
            Ok("index.html?shell=starting")
        );
        assert_eq!(
            starting_page(true).as_deref(),
            Ok("index.html?shell=starting&servers=yes")
        );
        assert_eq!(
            shell_page("failed", &[("why", "serve exited (code 1)")]).as_deref(),
            Ok("index.html?shell=failed&why=serve+exited+%28code+1%29")
        );
    }

    /// The app audit, finding 5: the shell ends the session as the page
    /// would, a `POST /commands` with the credential, before it lets serve go.
    #[test]
    fn the_shell_ends_the_session_with_a_command_as_the_page_sends_one() {
        assert_eq!(
            command_request("127.0.0.1:7801", Some("Basic YTpi"), r#"{"kind":"end"}"#),
            "POST /commands HTTP/1.1\r\nHost: 127.0.0.1:7801\r\nAuthorization: Basic YTpi\r\n\
             Content-Type: application/json\r\nContent-Length: 14\r\nConnection: close\r\n\r\n\
             {\"kind\":\"end\"}"
        );
        assert!(!command_request("127.0.0.1:7801", None, "{}").contains("Authorization"));
        assert_eq!(status_of("HTTP/1.1 409 Conflict\r\n\r\n{}"), Some(409));
        assert_eq!(status_of("garbage"), None);
    }

    /// With a turn in flight `end` is refused (`in-flight`), so the shell
    /// cancels the turn `/state` names as running, then ends.
    #[test]
    fn a_running_turn_is_read_from_the_state() {
        assert_eq!(
            running_turn(r#"{"turn":{"number":3,"state":"running"}}"#),
            Some(3)
        );
        assert_eq!(
            running_turn(r#"{"turn":{"number":3,"state":"awaiting-approval"}}"#),
            Some(3)
        );
        assert_eq!(
            running_turn(r#"{"turn":{"number":3,"state":"settled","reason":"final"}}"#),
            None
        );
        assert_eq!(running_turn(r#"{"session":"idle"}"#), None);
    }

    /// The app audit, finding 19: a link in the page opens in the system's
    /// browser when it is the web's or mail's, and nothing else opens.
    #[test]
    fn a_link_opens_outside_only_for_the_web_and_mail() {
        for opened in [
            "https://docs.example/page",
            "http://localhost:5173/",
            "mailto:someone@example.com",
        ] {
            let url = tauri::Url::parse(opened).expect("a URL");
            assert!(openable(&url), "{opened}");
        }
        for kept in [
            "file:///etc/hosts",
            "javascript:alert(1)",
            "tauri://localhost/index.html",
            "data:text/html,hi",
            "ssh://example.com",
        ] {
            let url = tauri::Url::parse(kept).expect("a URL");
            assert!(!openable(&url), "{kept}");
        }
    }

    /// The app audit, finding 23: the page reaches the sidecar only where
    /// its CSP's `connect-src` admits, so an address it does not is refused
    /// at start, not met as an unreachable drive.
    #[test]
    fn the_sidecar_is_reached_only_where_the_csp_admits() {
        for admitted in ["127.0.0.1:7801", "localhost:7801"] {
            assert!(csp_admits(admitted), "{admitted}");
        }
        for refused in ["[::1]:7801", "0.0.0.0:7801", "drive.example:7801"] {
            assert!(!csp_admits(refused), "{refused}");
        }
    }

    #[test]
    fn the_credential_is_named_by_the_keychain_or_a_file_never_both() {
        assert!(matches!(chosen_auth(None, None), Ok(None)));
        assert!(matches!(
            chosen_auth(None, Some("auth".to_owned())),
            Ok(Some(Auth::File(path))) if path == "auth"
        ));
        assert!(matches!(
            chosen_auth(Some("keychain"), None),
            Ok(Some(Auth::Keychain))
        ));
        assert!(chosen_auth(Some("keychain"), Some("auth".to_owned())).is_err());
        assert!(chosen_auth(Some("file"), None).is_err());
    }

    #[test]
    fn an_auth_file_is_read_as_serve_reads_it() {
        // `user:pass`, base64: what a page's Basic header carries.
        let header = Some("Basic dXNlcjpwYXNz".to_owned());
        assert_eq!(basic("user:pass"), header);
        assert_eq!(basic("user:pass\n"), header);
        assert_eq!(basic("user:pass\r\n"), header);
        // Whitespace other than one trailing break is the credential's.
        assert_eq!(
            basic("user:pass \n"),
            Some("Basic dXNlcjpwYXNzIA==".to_owned())
        );
        for refused in ["", "\n", "nocolon", ":pass", "user:pa\nss", "user:pass\n\n"] {
            assert_eq!(basic(refused), None, "{refused:?}");
        }
    }

    #[test]
    fn a_remote_drive_is_https_or_loopback_http() {
        for admitted in [
            "https://drive.example/",
            "http://127.0.0.1:7801/",
            "http://localhost:7801/",
        ] {
            assert!(
                matches!(remote(admitted.to_owned()), Ok(Drive::Remote(_))),
                "{admitted}"
            );
        }
        for refused in ["http://drive.example/", "file:///x", "drive"] {
            assert!(remote(refused.to_owned()).is_err(), "{refused}");
        }
    }

    /// The overlay title bar (macOS): the drive's page is told the traffic
    /// lights' right edge, whole points up, so its header clears them; with
    /// none read, or none to read, it is told nothing.
    #[test]
    fn the_drive_page_names_the_traffic_lights_edge_for_the_header() {
        let drive = "http://127.0.0.1:7801";
        assert_eq!(
            page(drive, Some(77.2), false).as_deref(),
            Ok("index.html?drive=http%3A%2F%2F127.0.0.1%3A7801&titlebar=78")
        );
        for none in [None, Some(0.0), Some(f64::NAN)] {
            assert_eq!(
                page(drive, none, false).as_deref(),
                Ok("index.html?drive=http%3A%2F%2F127.0.0.1%3A7801"),
                "{none:?}"
            );
        }
        // Where something is kept, the first page has a way to it.
        assert_eq!(
            page(drive, None, true).as_deref(),
            Ok("index.html?drive=http%3A%2F%2F127.0.0.1%3A7801&sessions=yes")
        );
    }

    /// The page's window is granted the shell's own commands, and the two of
    /// Tauri's that the overlay title bar's drag region uses. Each is named: a set
    /// such as `core:default` would give a script in a page Tauri's menu, its paths
    /// and its events too. None is a plugin's.
    #[test]
    fn the_main_window_is_granted_the_shells_commands_and_dragging_alone() {
        let capability: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/default.json"))
                .expect("the capability reads");
        assert_eq!(capability["windows"], serde_json::json!(["main"]));
        let granted = capability["permissions"].as_array().expect("a list");
        for command in OF_THE_SETUP_PAGE.iter().chain(&OF_THE_LIST) {
            let named = format!("allow-{}", command.replace('_', "-"));
            assert!(granted.iter().any(|grant| *grant == named), "{command}");
        }
        assert_eq!(
            capability["permissions"],
            serde_json::json!([
                "allow-drive-authorization",
                "allow-notify",
                "allow-kept-setup",
                "allow-choose-folder",
                "allow-recommended-servers",
                "allow-recommended-names",
                "allow-decline-servers",
                "allow-list-models",
                "allow-try-servers",
                "allow-stop-trying",
                "allow-start-session",
                "allow-open-settings",
                "allow-try-again",
                "allow-go-back",
                "allow-open-sessions",
                "allow-list-sessions",
                "allow-read-session",
                "allow-show-session",
                "allow-go-on",
                "allow-old-log",
                "allow-old-file",
                "allow-read-earlier",
                "core:window:allow-start-dragging",
                "core:window:allow-internal-toggle-maximize"
            ])
        );
    }
}
