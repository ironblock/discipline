//! What a turn did to the project's files, and the way back (#1180).
//!
//! The session takes the state of the project's files as a turn begins, and
//! again when it has ended. What differs is what changed, whoever wrote it: an
//! `edit`, a command, or a program that a command started. [`Copies::undo`]
//! puts back what the turn changed.
//!
//! **A state is a git tree** in a store of the session's own, beside its log
//! ([`Copies::new`]). The store holds each file byte for byte: no filter, no
//! line ending and no program of the project's own configuration has a part in
//! it. Nothing is written into the project's `.git`, not even a time: git
//! stamps the pack of an object that it is asked to write and finds in a store
//! it borrows from, so a git that writes here is not told of the project's
//! objects. What the project's repository holds already is not copied. It is
//! read from there when it is needed.
//!
//! **Which files.** The ones that a call's changes are counted over
//! ([`super::call_changes`]), in a repository or in none. What git ignores is
//! not looked at, and neither is a submodule or a file with a name that is not
//! UTF-8. Nor is the text that a `write` or an `edit` puts beside a file for a
//! moment ([`BESIDE`]). A file over [`SNAPSHOT_MAX_BYTES`] is looked at and not
//! copied. A file that is not looked at does not go back. It is named all the same when an
//! `edit` or a `write` of the turn wrote it, as those say which file they write
//! ([`Stays::Ignored`], [`Stays::Outside`]).
//!
//! **What goes back:** a file that the turn changed, and that still is as the
//! turn left it. Every other file stays, and is named with why ([`Stays`]). A
//! person's own work must not be lost by an undo, and a person works on the
//! same files while the model does. So a file counts as the turn's only when
//! it was last changed while one of the turn's calls ran, by the times that
//! the file system keeps, and while no command of the person's own did. One
//! that somebody changed between two calls stays too, whatever a later call wrote
//! into it: each call that can change a file notes those as it begins
//! ([`Copies::note`]). But where a person was asked about an `edit` or a `write` and
//! allowed it, what they had saved in its file goes back ([`Copies::saved`]). And
//! where the turn left the project on another branch, and did not make that itself,
//! every file stays, since what differs there is the branch's
//! ([`NoState::Elsewhere`]).
//!
//! **What nobody can tell** is who wrote a file while a command ran, or a tool of an
//! MCP server. A person may have saved it then. So the turn says which files these
//! are ([`Change::by_command`]), and a person can be asked before they go back
//! ([`Copies::ahead`]). And an undo loses none of them: it first puts each file that
//! it changes or takes away into a folder, as the turn had left it
//! ([`Copies::undo`]).
//!
//! **All of a file goes back, or nothing.** What each file was is written beside the
//! project's files first. Only when all of it is there does it take their place. So
//! a disk that is full is found before anything has changed.
//!
//! **A store goes with its session** ([`Copies::close`]). What a session left
//! that was killed goes when another one starts ([`sweep`]): each holds a lock
//! on its stores, which the system frees when the program is gone.
//!
//! **The oldest copies go first,** since a person takes back the last turn, and
//! not the first. A session has two stores, which it uses by turns. Where a
//! state would bring the one in use over [`MOST_KEPT`], the other is deleted and
//! begins again with that state, whole: so each store alone holds every file as
//! it was then, however long ago that was written. A file whose copy is gone
//! stays at an undo, and is named.
//!
//! **What it costs.** The first state reads every file once. Later ones ask
//! only for each file's times and size, and read what changed. A project over
//! [`MOST_FILES`], or a state that would copy more than [`MOST_COPIED`] files
//! or [`MOST_COPIED_BYTES`], is not taken ([`NoState::TooLarge`]).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use super::call_changes::{RACY, Stat, listed};
use super::carry::SNAPSHOT_MAX_BYTES;
use super::tool_loop::{GIT_CONFIG, git_reading};
use crate::isolation;

/// The most files that a project may have for its states to be taken.
pub const MOST_FILES: usize = 100_000;

/// The most files that one state copies into the store.
pub const MOST_COPIED: usize = 20_000;

/// The most bytes that one state copies into the store.
pub const MOST_COPIED_BYTES: u64 = 256 * 1024 * 1024;

/// The most bytes that one of a session's two stores takes in, so that both hold
/// 1 GiB at most. git packs them, so they are fewer on the disk.
pub const MOST_KEPT: u64 = 512 * 1024 * 1024;

/// What the smallest file takes on a disk.
const BLOCK: u64 = 4096;

/// The most bytes that a file may have, before the turn and after it together,
/// for its changed lines to be given; and all of the turn's files together
/// ([`Copies::lines`]).
const MOST_GIVEN: (u64, u64) = (1024 * 1024, 4 * 1024 * 1024);

/// How far a file system's clock may lie behind this program's. None is ahead of
/// it, so that a change after a call has ended is not the call's.
const BEFORE: Duration = Duration::from_millis(20);

/// From so many new files on, or from so many bytes, the project's repository
/// is asked which of them it holds, and one pack takes the others.
const MANY: (usize, u64) = (200, 8 * 1024 * 1024);

/// How many files a git of its own reads, where there are more.
const EACH_READS: usize = 500;

/// How a `write` and an `edit` name a file's new text while it stands beside that
/// file, until it takes its place: what comes before some digits, and after them. An
/// undo names a folder so, for the texts of all files that go back. Another session's
/// can stand there as a state is taken, or one of a drive that was killed.
const BESIDE: (&str, &str) = (".diet-", "~");

/// When something ran: from when to when.
pub type Span = (SystemTime, SystemTime);

/// The files that the `edit`s and `write`s of a turn wrote, from the project folder or
/// whole, each as the last of them left it.
pub(super) type Wrote = BTreeMap<String, Stat>;

/// Every byte as it is, whatever the project's attributes say, and lines
/// counted in every file that is text.
const ATTRIBUTES: &str = "* -text -eol -crlf -ident -filter -working-tree-encoding !diff !merge\n";

/// Why the state of the files was not taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoState {
    /// No git on this computer.
    NoGit,
    /// More files in the project than are looked at, or more to copy than one
    /// state copies: how many files.
    TooLarge(usize),
    /// The turn's calls did not wait for it any longer, and so changed files
    /// while it was taken.
    Late,
    /// The turn left the project at another commit, and on another branch, which this
    /// names, or on none. A branch that it made itself is none of these.
    Elsewhere(Option<String>),
    /// Anything else, in the words of what failed.
    Failed(String),
}

impl fmt::Display for NoState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoGit => f.write_str("There is no git here to keep copies of the files."),
            Self::TooLarge(files) => write!(
                f,
                "The project folder is too large to keep copies of the files: {files} of them."
            ),
            Self::Late => f.write_str(
                "The turn went on before the first copy of the project's files was made.",
            ),
            Self::Elsewhere(Some(branch)) => write!(
                f,
                "The turn switched the project to another branch, {branch}."
            ),
            Self::Elsewhere(None) => f.write_str(
                "The turn switched the project to another commit, which is on no branch.",
            ),
            Self::Failed(why) => write!(f, "No copies of the files could be made: {why}"),
        }
    }
}

/// Why a file that differs from before the turn is left as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stays {
    /// It changed after the turn.
    ChangedSince,
    /// It changed while the turn ran, and none of the turn's calls was running,
    /// or a command of the person's was too.
    NotTheTurns,
    /// It changed while none of the turn's calls ran, and one of them changed it
    /// too.
    ChangedMeanwhile,
    /// The turn brought it here and did not make it: it is older than the
    /// turn, and what it was is held nowhere else.
    Older,
    /// There is no copy of it: it is too large for one, or it could not be
    /// read.
    NoCopy,
    /// Something that is not the turn's stands where it was.
    InTheWay,
    /// It could not be written.
    Unwritable,
    /// It is not looked at, since git does not list it: it ignores it, or the
    /// file is in a submodule. An `edit` or a `write` of the turn wrote it.
    Ignored,
    /// The same, of a file outside the project folder.
    Outside,
    /// It changed while a command of the turn ran, and the person wants it to stay.
    AsAsked,
}

/// A file as the file system says it is.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Looked {
    stat: Stat,
    kind: Kind,
    /// Its permission bits.
    permissions: u32,
    /// When it came to be, where the file system keeps that.
    created: Option<SystemTime>,
    /// Whether another name leads to the same file.
    linked: bool,
    /// Changed so shortly before it was looked at that its times may hide a
    /// later change.
    racy: bool,
}

/// What kind of file it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    File,
    Link,
    /// A file that is not copied.
    Large,
}

impl Looked {
    /// What stands at `at`, when it is a file or a link.
    fn at(at: &Path) -> Option<Self> {
        let meta = std::fs::symlink_metadata(at).ok()?;
        let kind = if meta.file_type().is_symlink() {
            Kind::Link
        } else if !meta.is_file() {
            return None;
        } else if meta.len() > SNAPSHOT_MAX_BYTES {
            Kind::Large
        } else {
            Kind::File
        };
        let racy = meta.modified().map_or(true, |at| {
            SystemTime::now()
                .duration_since(at)
                .map_or(true, |ago| ago < RACY)
        });
        Some(Self {
            stat: Stat::of(&meta),
            kind,
            permissions: permissions(&meta),
            created: meta.created().ok(),
            linked: links(&meta) > 1,
            racy,
        })
    }

    /// Whether it may hold something else than when it was looked at as `was`.
    fn may_differ(&self, was: &Self) -> bool {
        was.racy || self.stat != was.stat || self.permissions != was.permissions
    }
}

/// A file's permission bits.
fn permissions(meta: &std::fs::Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt as _;
    meta.permissions().mode() & 0o7777
}

/// How many names lead to a file.
fn links(meta: &std::fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt as _;
    meta.nlink()
}

/// Gives the file at `at` these permission bits.
fn permit(at: &Path, permissions: u32) {
    use std::os::unix::fs::PermissionsExt as _;
    let _ = std::fs::set_permissions(at, std::fs::Permissions::from_mode(permissions));
}

/// Where the project's repository stands.
#[derive(Debug, Clone, Default)]
struct Head {
    /// The commit: none before the first one, and in no repository.
    commit: Option<String>,
    /// The branch, but for where a commit alone is checked out.
    branch: Option<String>,
    /// Every branch that is there.
    branches: BTreeSet<String>,
}

impl Head {
    fn of(project: &Path) -> Self {
        let asked = [
            "rev-parse",
            "HEAD",
            "--symbolic-full-name",
            "HEAD",
            "--branches",
        ];
        let said = git_reading(project, &asked).filter(|said| said.status.success());
        let said = said.map_or_else(String::new, |said| {
            String::from_utf8_lossy(&said.stdout).into_owned()
        });
        let mut lines = said.lines().map(str::to_owned);
        Self {
            commit: lines.next(),
            branch: lines.next().filter(|branch| branch != "HEAD"),
            branches: lines.collect(),
        }
    }
}

/// The state of the project's files at one time.
#[derive(Debug, Clone)]
struct State {
    tree: String,
    files: Arc<BTreeMap<String, Looked>>,
    head: Head,
    at: SystemTime,
}

/// A file as one of a turn's two states has it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Held {
    /// git's mode, and its name for the bytes. None where there is no copy.
    blob: Option<(String, String)>,
    looked: Looked,
}

/// One file that is not after the turn what it was before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// Its path, from the project folder.
    pub path: String,
    was: Option<Held>,
    is: Option<Held>,
    /// The lines that came in, and the ones that went out, where they were
    /// counted: not in a file that is no text.
    pub lines: Option<(u64, u64)>,
    /// Whether an undo takes this back though nobody can tell who wrote it: it
    /// changed while a command ran, before an `edit` or a `write` of the turn wrote
    /// it, or since, or with none.
    pub by_command: bool,
    /// The name that the file had before, when the turn gave it this one.
    moved_from: Option<String>,
    stays: Option<Stays>,
}

impl Change {
    /// Whether the turn made the file. Of one that is not looked at nobody knows.
    #[must_use]
    pub fn is_new(&self) -> bool {
        self.was.is_none() && !self.is_unseen()
    }

    /// Whether the file is not looked at, and known by a call of the turn alone.
    fn is_unseen(&self) -> bool {
        matches!(self.stays, Some(Stays::Ignored | Stays::Outside))
    }

    /// Whether the turn took the file away.
    #[must_use]
    pub fn is_gone(&self) -> bool {
        self.is.is_none()
    }

    /// Whether one of the turn's calls changed it, as far as its times tell.
    #[must_use]
    pub fn is_the_turns(&self) -> bool {
        self.stays != Some(Stays::NotTheTurns)
    }
}

/// What a turn did to the project's files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Turn {
    /// Every file that differs, by its path. Not each of them is the turn's
    /// ([`Change::is_the_turns`]).
    pub changes: Vec<Change>,
    /// The commit that the project was at after the turn, where that is another
    /// than before. An undo leaves it there.
    pub commit: Option<String>,
    /// Why every file stays, where the turn left the project on another branch.
    elsewhere: Option<NoState>,
    /// The trees that hold the files as they were before the turn, and after.
    trees: (String, String),
}

/// What an undo would do to the files of a turn as they stand now
/// ([`Copies::ahead`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ahead {
    /// Whether any would go back.
    pub goes: bool,
    /// The ones that would, though a person may have saved them while a command ran
    /// ([`Change::by_command`]).
    pub by_command: Vec<String>,
    /// The turn's own that would stay, and why.
    pub left: Vec<(String, Stays)>,
}

/// The files of a turn that go back, and the ones that stay, with why.
type Parted<'a> = (Vec<&'a Change>, Vec<(String, Stays)>);

/// What an undo did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Back {
    /// The files that are as they were before the turn.
    pub back: Vec<String>,
    /// The ones that stay as they are, and why.
    pub left: Vec<(String, Stays)>,
    /// Whether any of them was there, and so is in the folder that
    /// [`Copies::undo`] was given.
    pub kept: bool,
}

/// How a store is named: when its session opened, between these two. Nothing had
/// such a name before there were stores of this kind, and [`sweep`] goes by it.
const NAMED: (&str, &str) = ("undo-copies-", ".git");

/// The first store of the session that `opened` then, in its `recording`.
#[must_use]
pub fn store_in(recording: &Path, opened: u64) -> PathBuf {
    recording.join(format!("{}{opened}{}", NAMED.0, NAMED.1))
}

/// Deletes each store in `folder` that no living program holds: what a session
/// left there that was killed. One that is empty is just being made, and is not yet
/// held.
pub fn sweep(folder: &Path) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let opened = (name.strip_prefix(NAMED.0)).and_then(|name| name.strip_suffix(NAMED.1));
        let opened = opened.map(|opened| opened.strip_suffix("-2").unwrap_or(opened));
        let is_one = opened.is_some_and(|opened| {
            !opened.is_empty() && opened.bytes().all(|byte| byte.is_ascii_digit())
        });
        let at = entry.path();
        let filled = || std::fs::read_dir(&at).is_ok_and(|mut inner| inner.next().is_some());
        if is_one && filled() && locked(&at).is_some() {
            let _ = std::fs::remove_dir_all(&at);
        }
    }
}

/// The folder `at`, open and locked: none while another program has it so.
fn locked(at: &Path) -> Option<std::fs::File> {
    let folder = std::fs::File::open(at).ok()?;
    folder.try_lock().ok()?;
    Some(folder)
}

/// One of the session's two git directories.
#[derive(Debug)]
struct Store {
    at: PathBuf,
    /// Whether it is there.
    opened: bool,
    /// Held for as long as this program needs it ([`sweep`]).
    lock: Option<std::fs::File>,
    /// How many bytes it has taken in.
    kept: u64,
}

impl Store {
    fn new(at: PathBuf) -> Self {
        Self {
            at,
            opened: false,
            lock: None,
            kept: 0,
        }
    }

    /// Deletes it, and all that it holds.
    fn clear(&mut self) {
        let _ = std::fs::remove_dir_all(&self.at);
        (self.opened, self.lock, self.kept) = (false, None, 0);
    }
}

/// The session's copies of the project's files.
#[derive(Debug)]
pub struct Copies {
    /// The store in use, and the one that was in use before it.
    store: Store,
    before: Store,
    project: PathBuf,
    /// Where the project's repository keeps its objects, when it is in one.
    borrowed: Option<PathBuf>,
    /// The program that git is.
    program: &'static str,
    /// Each file as the last state that was taken has it.
    files: Arc<BTreeMap<String, Looked>>,
    /// The state that the running turn began with, or why there is none.
    began: Option<Result<State, NoState>>,
    /// The files that somebody changed since, while none of its calls ran.
    noted: BTreeSet<String>,
    /// How each file stood that the state does not have, before the first `edit` or
    /// `write` of the turn changed it.
    came: BTreeMap<String, Looked>,
    /// The files that an `edit` or a `write` of the turn found otherwise than the last
    /// one had left them, or the state has them: something else changed them too.
    also: BTreeSet<String>,
    /// Whether this git writes many files into one pack.
    packs: bool,
    /// Why no state is taken any more in this session.
    given_up: Option<NoState>,
    /// The bounds: [`MOST_FILES`], [`MOST_COPIED`], [`MOST_COPIED_BYTES`] and
    /// [`MOST_KEPT`].
    most: (usize, usize, u64, u64),
}

impl Copies {
    /// Copies of the files in `project`, kept in `store`: a directory that is
    /// not there yet, where no command of the model's can write. The second
    /// store is beside it, with `-2` at the end of its name.
    #[must_use]
    pub fn new(store: &Path, project: &Path) -> Self {
        let mut second = store.file_stem().unwrap_or_default().to_owned();
        second.push("-2");
        let mut before = store.with_file_name(second);
        if let Some(end) = store.extension() {
            before.set_extension(end);
        }
        Self {
            store: Store::new(store.to_path_buf()),
            before: Store::new(before),
            project: project.to_path_buf(),
            borrowed: None,
            program: "git",
            files: Arc::default(),
            began: None,
            noted: BTreeSet::new(),
            came: BTreeMap::new(),
            also: BTreeSet::new(),
            packs: false,
            given_up: None,
            most: (MOST_FILES, MOST_COPIED, MOST_COPIED_BYTES, MOST_KEPT),
        }
    }

    /// The state of the files, as a turn begins: before the first of its calls
    /// runs.
    ///
    /// # Errors
    ///
    /// Why it was not taken. The turn then has nothing to go back to.
    pub fn begin(&mut self) -> Result<(), NoState> {
        let began = self.take();
        let said = began.as_ref().map(|_| ()).map_err(Clone::clone);
        self.began = Some(began);
        self.noted.clear();
        self.came.clear();
        self.also.clear();
        said
    }

    /// The turn's calls did not wait for the state that [`Self::begin`] took. So
    /// it can hold already what they did.
    pub fn too_late(&mut self) {
        if let Some(Ok(_)) = self.began {
            self.began = Some(Err(NoState::Late));
        }
    }

    /// A call of the turn begins that can change a file: notes each file that is
    /// not as it was before the turn, and that was last changed while no call ran.
    /// `calls` says when the turn's calls ran until now, and `wrote` what its `edit`s
    /// and `write`s left. One more of these changes the `one` that it names. A command
    /// can change any file: so each is looked at that the state before the turn has,
    /// and each that the turn `wrote`, since it can have made it. None is read.
    ///
    /// Of the `one`, two things are kept that nothing tells once the call has put
    /// another file in its place: where it came from ([`first`]), and whether something
    /// else has changed it too. Where a person has allowed the call, as it says beside
    /// the path, the file is theirs as it is now ([`Self::saved`]).
    pub(super) fn note(&mut self, calls: &[Span], wrote: &Wrote, one: Option<(&str, bool)>) {
        if one.is_some_and(|(path, allowed)| allowed && self.saved(path, calls)) {
            return;
        }
        let one = one.map(|(path, _)| path);
        let Some(Ok(began)) = &self.began else {
            return;
        };
        if let Some(path) = one
            && let Some(is) = Looked::at(&self.project.join(path))
        {
            let was = began.files.get(path);
            let last = wrote.get(path).or(was.map(|was| &was.stat));
            if last.is_none_or(|last| last.bytes() != is.stat.bytes()) {
                self.also.insert(path.to_owned());
            }
            if was.is_none() {
                let came = first((path, &is), (began, &self.came), wrote);
                self.came.insert(path.to_owned(), came);
            }
        }
        let changed = |path: &&str| {
            let Ok(meta) = std::fs::symlink_metadata(self.project.join(path)) else {
                return false;
            };
            let is = Stat::of(&meta);
            let was = began.files.get(*path);
            let called = |at| calls.iter().any(|(from, to)| ran(at, *from, *to));
            was.is_none_or(|was| was.stat.bytes() != is.bytes())
                && !is.stamps().into_iter().any(called)
        };
        let every = began.files.keys().chain(wrote.keys());
        let every = every.filter(|_| one.is_none()).map(String::as_str);
        let noted: Vec<String> = every
            .chain(one)
            .filter(changed)
            .map(str::to_owned)
            .collect();
        self.noted.extend(noted);
    }

    /// An `edit` or a `write` of the file at `path` begins, which a person has allowed.
    /// They may have saved the file while they were asked. Then the state that the turn
    /// began with has it as they saved it, and an undo gives them that back. Whether it
    /// has it so now. `calls` says when the turn's calls ran until now: what one of them
    /// left there is not theirs.
    fn saved(&mut self, path: &str, calls: &[Span]) -> bool {
        let Some(Ok(began)) = &self.began else {
            return false;
        };
        let Some(is) = Looked::at(&self.project.join(path)) else {
            return false;
        };
        let theirs = match began.files.get(path) {
            Some(was) => was.stat.bytes() != is.stat.bytes(),
            // The project has it under another spelling of its name.
            None => !(began.files.values()).any(|file| file.stat.which() == is.stat.which()),
        };
        let called = |at| calls.iter().any(|(from, to)| ran(at, *from, *to));
        if !theirs
            || is.kind == Kind::Large
            || is.stat.stamps().into_iter().any(called)
            || Path::new(path).is_absolute()
            || self.add(vec![path]).is_err()
        {
            return false;
        }
        // git takes no file of a `.git`, and `add` leaves out what it does not take.
        let held = self.git(&["ls-files", "-z", "--"]).argument(path).run(b"");
        if held.is_ok_and(|held| held.stdout.is_empty()) {
            return false;
        }
        let Ok(tree) = self.tree(&self.index()) else {
            return false;
        };
        self.store.kept += is.stat.len().max(BLOCK);
        Arc::make_mut(&mut self.files).insert(path.to_owned(), is);
        if let Some(Ok(began)) = &mut self.began {
            (began.tree, began.files) = (tree, Arc::clone(&self.files));
        }
        self.noted.remove(path);
        self.also.remove(path);
        self.came.remove(path);
        true
    }

    /// What the turn changed that [`Self::begin`] saw begin: `calls` says when
    /// each of its calls ran, and `wrote` what the `edit`s and `write`s of them left.
    /// `theirs` says when a command of the person's did, and is asked once the state
    /// after the turn is taken, since one can run then.
    ///
    /// # Errors
    ///
    /// Why it cannot be said.
    pub(super) fn end(
        &mut self,
        (calls, wrote): (&[Span], &Wrote),
        theirs: impl FnOnce() -> Vec<Span>,
    ) -> Result<Turn, NoState> {
        let began = self
            .began
            .take()
            .ok_or_else(|| NoState::Failed("the turn's beginning was not seen".to_owned()))??;
        let ended = self.take()?;
        let theirs = theirs();
        let elsewhere = elsewhere(&self.project, &began, &ended.head);
        let mut changes = self.differences(&began, &ended)?;
        let before: BTreeMap<_, (&String, Stat)> = began
            .files
            .iter()
            .map(|(path, file)| (file.stat.which(), (path, file.stat)))
            .collect();
        for change in &mut changes {
            let came = (change.is.as_ref().filter(|_| change.was.is_none()))
                .map(|is| first((&change.path, &is.looked), (&began, &self.came), wrote));
            let known = (came.as_ref()).and_then(|came| before.get(&came.stat.which()));
            change.moved_from = known
                .filter(|(path, _)| !ended.files.contains_key(*path))
                .map(|(path, _)| (*path).clone());
            let known = known.map(|(_, stat)| *stat);
            let theirs = (&*theirs, &self.noted);
            let came = (known, came.as_ref());
            change.stays = judged(change, (calls, wrote), theirs, (began.at, came));
            let by_edits = |is: &Held| {
                let last = wrote.get(&change.path);
                last.is_some_and(|last| last.bytes() == is.looked.stat.bytes())
                    && !self.also.contains(&change.path)
            };
            change.by_command = (change.is.as_ref()).is_some_and(|is| !by_edits(is))
                && change.stays.is_none()
                && elsewhere.is_none();
        }
        self.count_lines(&began.tree, &ended.tree, &mut changes)?;
        changes.extend(self.unseen(wrote, [&began, &ended]));
        changes.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(Turn {
            changes,
            commit: (ended.head.commit).filter(|is| began.head.commit.as_ref() != Some(is)),
            elsewhere,
            trees: (began.tree, ended.tree),
        })
    }

    /// Each file that a call `wrote` and that none of `states` has, though it is
    /// there.
    fn unseen(&self, wrote: &Wrote, states: [&State; 2]) -> Vec<Change> {
        // It may be one of theirs under another spelling of its name.
        let has = |state: &State, path: &str, is: &Looked| {
            state.files.contains_key(path)
                || (state.files.values()).any(|file| file.stat.which() == is.stat.which())
        };
        let mut out = Vec::new();
        for path in wrote.keys() {
            let Some(is) = Looked::at(&self.project.join(path)) else {
                continue;
            };
            if states.iter().any(|state| has(state, path, &is)) {
                continue;
            }
            let outside = Path::new(path).is_absolute();
            out.push(Change {
                path: path.clone(),
                was: None,
                is: Some(Held {
                    blob: None,
                    looked: is,
                }),
                lines: None,
                by_command: false,
                moved_from: None,
                stays: Some(if outside {
                    Stays::Outside
                } else {
                    Stays::Ignored
                }),
            });
        }
        out
    }

    /// The lines that came in and went out of each of `named`, files that `turn`
    /// changed, as `diff -u` writes them: by its path, from the first `@@` on.
    /// None for a file that is no text or too large ([`MOST_GIVEN`]).
    ///
    /// # Errors
    ///
    /// Why they cannot be given.
    pub fn lines(
        &self,
        turn: &Turn,
        named: &[&Change],
    ) -> Result<BTreeMap<String, String>, NoState> {
        let mut room = MOST_GIVEN.1;
        let mut paths: Vec<&str> = named
            .iter()
            .filter(|change| {
                let size = |held: &Option<Held>| held.as_ref().map_or(0, |of| of.looked.stat.len());
                let size = size(&change.was) + size(&change.is);
                let given = change.lines.is_some() && size <= MOST_GIVEN.0.min(room);
                room -= if given { size } else { 0 };
                given
            })
            .map(|change| change.path.as_str())
            .collect();
        paths.sort_unstable();
        if paths.is_empty() {
            return Ok(BTreeMap::new());
        }
        let mut git = self
            .git(&["diff-tree", "-r", "-p", "--no-color", "--no-renames"])
            .argument("--no-ext-diff")
            .argument("--no-textconv")
            .argument(&turn.trees.0)
            .argument(&turn.trees.1)
            .argument("--")
            .borrowing();
        git.command.env("GIT_LITERAL_PATHSPECS", "1");
        for path in &paths {
            git = git.argument(path);
        }
        let said = git.run(b"")?;
        let said = format!("\n{}", String::from_utf8_lossy(&said.stdout));
        // No line of a file begins like this: each has a sign before it.
        let files = said.split("\ndiff --git ").skip(1);
        // git names them in this order, whatever it makes of a name.
        Ok(paths
            .iter()
            .zip(files)
            .filter_map(|(path, file)| {
                let lines = file[file.find("\n@@")? + 1..].trim_end_matches('\n');
                Some(((*path).to_owned(), format!("{lines}\n")))
            })
            .collect())
    }

    /// What an undo of `turn` would do now. Nothing is done.
    ///
    /// # Errors
    ///
    /// Why no file would go back.
    pub fn ahead(&self, turn: &Turn) -> Result<Ahead, NoState> {
        let (goes, left) = self.parted(turn, false)?;
        let own = |path: &str| {
            let mut own = turn.changes.iter().filter(|change| change.is_the_turns());
            own.any(|change| change.path == path)
        };
        Ok(Ahead {
            by_command: (goes.iter().filter(|change| change.by_command))
                .map(|change| change.path.clone())
                .collect(),
            goes: !goes.is_empty(),
            left: left.into_iter().filter(|(path, _)| own(path)).collect(),
        })
    }

    /// The files that `turn` changed, as they stand now: the ones that go back, and
    /// the ones that stay, with why. Where they are to `leave`, the ones stay that
    /// changed while a command ran.
    fn parted<'a>(&self, turn: &'a Turn, leave: bool) -> Result<Parted<'a>, NoState> {
        if let Some(why) = &turn.elsewhere {
            return Err(why.clone());
        }
        let mut left: Vec<(String, Stays)> = Vec::new();
        let mut chosen: Vec<&Change> = Vec::new();
        let (unseen, changes): (Vec<&Change>, Vec<&Change>) =
            turn.changes.iter().partition(|change| change.is_unseen());
        left.extend(unseen.iter().filter_map(|change| {
            Looked::at(&self.project.join(&change.path))?;
            Some((change.path.clone(), change.stays?))
        }));
        for (change, now) in changes.iter().zip(self.now(&changes)?) {
            let asked = (leave && change.by_command).then_some(Stays::AsAsked);
            match now {
                Now::AsBefore => {}
                Now::Else => left.push((change.path.clone(), Stays::ChangedSince)),
                Now::AsLeft => match change.stays.or(asked) {
                    Some(why) => left.push((change.path.clone(), why)),
                    None => chosen.push(change),
                },
            }
        }
        let readable = self.readable(&chosen)?;
        chosen.retain(|change| {
            let was = change.was.as_ref().and_then(|was| was.blob.as_ref());
            let copied = was.is_none_or(|(_, blob)| readable.contains(blob));
            if !copied {
                left.push((change.path.clone(), Stays::NoCopy));
            }
            copied
        });
        left.extend(
            without_what_is_in_the_way(&self.project, &mut chosen)
                .into_iter()
                .map(|path| (path, Stays::InTheWay)),
        );
        left.sort_by(|a, b| a.0.cmp(&b.0));
        Ok((chosen, left))
    }

    /// Puts the files back that `turn` changed, each that still is as the turn
    /// left it. Each of these is first copied to its path in the folder `into`,
    /// which is not there yet: so whatever was in it is there still. Where they are
    /// to `leave`, the ones stay that changed while a command ran.
    ///
    /// # Errors
    ///
    /// What kept every file from going back. None has changed then.
    pub fn undo(&mut self, turn: &Turn, leave: bool, into: &Path) -> Result<Back, NoState> {
        let (chosen, left) = self.parted(turn, leave)?;
        let mut out = Back {
            left,
            ..Back::default()
        };
        if chosen.is_empty() {
            return Ok(out);
        }
        let failed = self.put_back(&chosen, into).inspect_err(|_| {
            let _ = std::fs::remove_dir_all(into);
        })?;
        out.kept = chosen.iter().any(|change| change.is.is_some());
        for change in &chosen {
            match failed.get(&change.path) {
                Some(why) => out.left.push((change.path.clone(), *why)),
                None => out.back.push(change.path.clone()),
            }
        }
        out.left.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(out)
    }

    /// Deletes the stores: nothing can go back after it.
    pub fn close(&mut self) {
        self.store.clear();
        self.before.clear();
    }

    /// Takes the state of the project's files now.
    fn take(&mut self) -> Result<State, NoState> {
        if let Some(why) = &self.given_up {
            return Err(why.clone());
        }
        let taken = self.taken(false);
        // The first one was too much. After it only what is new can be.
        if let Err(why @ (NoState::NoGit | NoState::TooLarge(_))) = &taken
            && self.files.is_empty()
        {
            self.given_up = Some(why.clone());
            self.close();
        }
        taken
    }

    /// Takes the state into the store that has the one before it, or `whole` into
    /// one that has none.
    fn taken(&mut self, whole: bool) -> Result<State, NoState> {
        let at = SystemTime::now();
        let files = Arc::new(self.looked_at()?);
        if !self.store.opened {
            self.open()?;
        }
        let held = if whole {
            Arc::default()
        } else {
            Arc::clone(&self.files)
        };
        let kept = |file: &Looked| file.kind != Kind::Large;
        let gone: Vec<&str> = held
            .iter()
            .filter(|(path, was)| kept(was) && !files.get(*path).is_some_and(kept))
            .map(|(path, _)| path.as_str())
            .collect();
        self.git(&["update-index", "--force-remove", "-z", "--stdin"])
            .given(&gone)?;
        let mut changed: Vec<&str> = files
            .iter()
            .filter(|(path, is)| kept(is) && held.get(*path).is_none_or(|was| is.may_differ(was)))
            .map(|(path, _)| path.as_str())
            .collect();
        let bytes =
            |paths: &[&str]| -> u64 { paths.iter().map(|path| files[*path].stat.len()).sum() };
        if changed.len() >= MANY.0 || bytes(&changed) >= MANY.1 {
            changed = self.borrow(&files, changed)?;
        }
        // The store has one already that is only read again, as its times may hide
        // a change.
        let new: Vec<&str> = (changed.iter().copied())
            .filter(|path| {
                held.get(*path)
                    .is_none_or(|was| was.stat != files[*path].stat)
            })
            .collect();
        if new.len() > self.most.1 || bytes(&new) > self.most.2 {
            return Err(NoState::TooLarge(new.len()));
        }
        let more: u64 = (new.iter())
            .map(|path| files[*path].stat.len().max(BLOCK))
            .sum();
        if !whole && self.store.kept > 0 && self.store.kept + more > self.most.3 {
            return self.anew();
        }
        self.add(changed)?;
        self.store.kept += more;
        let tree = self.tree(&self.index())?;
        self.files = Arc::clone(&files);
        Ok(State {
            tree,
            files,
            head: Head::of(&self.project),
            at,
        })
    }

    /// Takes the state whole into the other store, since the one in use is full.
    /// What the other held goes: the copies of the oldest turns.
    fn anew(&mut self) -> Result<State, NoState> {
        std::mem::swap(&mut self.store, &mut self.before);
        self.store.clear();
        let taken = self.taken(true);
        if let Err(why) = &taken {
            // The turns so far go back still, from the store that is full.
            self.store.clear();
            std::mem::swap(&mut self.store, &mut self.before);
            if matches!(why, NoState::NoGit | NoState::TooLarge(_)) {
                self.given_up = Some(why.clone());
            }
        }
        taken
    }

    /// Every file of the project as it is now: the ones listed, and the ones
    /// held that are ignored since.
    fn looked_at(&self) -> Result<BTreeMap<String, Looked>, NoState> {
        let mut paths = listed(&self.project).map_err(NoState::Failed)?;
        paths.retain(|path| !stands_beside(path));
        if paths.len() > self.most.0 {
            return Err(NoState::TooLarge(paths.len()));
        }
        paths.extend(self.files.keys().cloned());
        let mut folders = BTreeMap::new();
        let mut files: BTreeMap<String, Looked> = paths
            .into_iter()
            .filter(|path| is_in_folders(&self.project, path, &mut folders))
            .filter_map(|path| Some((Looked::at(&self.project.join(&path))?, path)))
            .map(|(is, path)| (path, is))
            .collect();
        for path in second_names(&self.project, &files) {
            files.remove(&path);
        }
        Ok(files)
    }

    /// Makes the store, and finds the project's objects.
    fn open(&mut self) -> Result<(), NoState> {
        let whole = |path: &Path| std::fs::canonicalize(path).ok();
        if let (Some(project), Some(beside)) =
            (whole(&self.project), self.store.at.parent().and_then(whole))
            && beside.starts_with(project)
        {
            // The log is written while a turn runs, and would be the turn's.
            let why = "the session's own log is kept in the project folder";
            return Err(NoState::Failed(why.to_owned()));
        }
        let said = isolation::said_by(Command::new(self.program).arg("--version"));
        let said = said.map_err(|_| NoState::NoGit)?;
        if !said.status.success() {
            return Err(NoState::NoGit);
        }
        self.packs = version(&line(&said)).is_some_and(|version| version >= (2, 37));
        let mut init = vec!["init", "-q", "--bare", "--template="];
        let asked = ["rev-parse", "--git-path", "objects", "--show-object-format"];
        if let Some(said) = git_reading(&self.project, &asked).filter(|said| said.status.success())
        {
            let said = String::from_utf8_lossy(&said.stdout).into_owned();
            let mut lines = said.lines();
            self.borrowed = lines
                .next()
                .and_then(|objects| std::fs::canonicalize(self.project.join(objects)).ok());
            if lines.next() == Some("sha256") {
                init.push("--object-format=sha256");
            }
        }
        let _ = std::fs::create_dir(&self.store.at);
        self.store.lock = locked(&self.store.at);
        self.git(&init).run(b"")?;
        let info = self.store.at.join("info");
        std::fs::create_dir_all(&info)
            .and_then(|()| std::fs::write(info.join("attributes"), ATTRIBUTES))
            .map_err(|why| NoState::Failed(format!("{}: {why}", info.display())))?;
        self.store.opened = true;
        Ok(())
    }

    /// Enters each of `paths` that the project's repository holds byte for
    /// byte, and gives the ones that are to be copied.
    fn borrow<'a>(
        &self,
        files: &BTreeMap<String, Looked>,
        paths: Vec<&'a str>,
    ) -> Result<Vec<&'a str>, NoState> {
        if self.borrowed.is_none() {
            return Ok(paths);
        }
        let (read, mut copied): (Vec<&str>, Vec<&str>) = paths
            .into_iter()
            .partition(|path| files[*path].kind == Kind::File);
        let blobs = self.hashed(&read)?;
        let there = self.known(blobs.iter().flatten().map(String::as_str))?;
        let mut entries = Vec::new();
        for (path, blob) in read.iter().zip(&blobs) {
            match blob {
                Some(blob) if there.contains(blob) => {
                    let mode = if files[*path].permissions & 0o100 == 0 {
                        "100644"
                    } else {
                        "100755"
                    };
                    entries.push(format!("{mode} {blob}\t{path}"));
                }
                Some(_) => copied.push(path),
                // It cannot be read, so it cannot be copied either.
                None => {}
            }
        }
        let entries: Vec<&str> = entries.iter().map(String::as_str).collect();
        self.git(&["update-index", "-z", "--index-info"])
            .given(&entries)?;
        Ok(copied)
    }

    /// Copies `paths` into the store, and enters them. One that cannot be read
    /// is left out.
    fn add(&self, mut paths: Vec<&str>) -> Result<(), NoState> {
        const ADD: &[&str] = &["update-index", "--add", "--replace", "-z", "--stdin"];
        let packed = self.packs && paths.len() >= MANY.0;
        loop {
            let mut git = self.git(ADD);
            if packed {
                git = git.configured("core.bigFileThreshold=1");
            }
            let Err(why) = git.given(&paths) else {
                return Ok(());
            };
            // git names the one that stopped it, and has entered none.
            let NoState::Failed(said) = &why else {
                return Err(why);
            };
            let stopped = said
                .lines()
                .find_map(|line| line.strip_prefix("fatal: Unable to process path "));
            let before = paths.len();
            // With it go all that are gone since, as a call that did not wait can
            // take many away.
            paths.retain(|path| Some(*path) != stopped && self.has(path));
            if paths.len() == before {
                return Err(why);
            }
        }
    }

    /// git's name for the bytes of each file at `paths`, in their order: none
    /// for one that cannot be read. Nothing is written.
    fn hashed(&self, paths: &[&str]) -> Result<Vec<Option<String>>, NoState> {
        let at_once = std::thread::available_parallelism()
            .map_or(1, std::num::NonZero::get)
            .clamp(1, 8);
        let each = paths.len().div_ceil(at_once).max(EACH_READS);
        let mut out = Vec::with_capacity(paths.len());
        std::thread::scope(|scope| {
            let parts: Vec<_> = paths
                .chunks(each)
                .map(|part| scope.spawn(move || self.hashed_by_one(part)))
                .collect();
            for part in parts {
                let part = part
                    .join()
                    .map_err(|_| NoState::Failed("a reader stopped".to_owned()))?;
                out.extend(part?);
            }
            Ok(out)
        })
    }

    fn hashed_by_one(&self, mut paths: &[&str]) -> Result<Vec<Option<String>>, NoState> {
        let mut out = Vec::with_capacity(paths.len());
        while !paths.is_empty() {
            let mut input = String::new();
            for path in paths {
                input.push_str(&quoted(path));
                input.push('\n');
            }
            let said = self
                .git(&["hash-object", "--no-filters", "--stdin-paths"])
                .said(input.as_bytes())?;
            let named = String::from_utf8_lossy(&said.stdout);
            let named: Vec<&str> = named.lines().collect();
            out.extend(named.iter().map(|blob| Some((*blob).to_owned())));
            // git stops at the first that it cannot read, and names it.
            if let Some(stopped) = paths.get(named.len()) {
                let words = String::from_utf8_lossy(&said.stderr);
                if !words.contains(stopped) {
                    return Err(NoState::Failed(words.trim().to_owned()));
                }
                out.push(None);
            }
            paths = paths.get(named.len() + 1..).unwrap_or_default();
            while let [gone, rest @ ..] = paths
                && !self.has(gone)
            {
                out.push(None);
                paths = rest;
            }
        }
        Ok(out)
    }

    /// Whether anything stands at `path` in the project.
    fn has(&self, path: &str) -> bool {
        std::fs::symlink_metadata(self.project.join(path)).is_ok()
    }

    /// Which of `blobs` can be read, from the store or from the project's
    /// repository.
    fn known<'a>(&self, blobs: impl Iterator<Item = &'a str>) -> Result<BTreeSet<String>, NoState> {
        let asked: BTreeSet<&str> = blobs.collect();
        let mut input = String::new();
        for blob in asked {
            input.push_str(blob);
            input.push('\n');
        }
        let said = self
            .git(&["cat-file", "--batch-check=%(objectname) %(objecttype)"])
            .borrowing()
            .run(input.as_bytes())?;
        Ok(String::from_utf8_lossy(&said.stdout)
            .lines()
            .filter_map(|line| line.strip_suffix(" blob"))
            .map(str::to_owned)
            .collect())
    }

    /// The bytes that `changes` go back to and that can be read.
    fn readable(&self, changes: &[&Change]) -> Result<BTreeSet<String>, NoState> {
        let blobs: Vec<&str> = changes
            .iter()
            .filter_map(|change| change.was.as_ref()?.blob.as_ref())
            .map(|(_, blob)| blob.as_str())
            .collect();
        if blobs.is_empty() {
            return Ok(BTreeSet::new());
        }
        self.known(blobs.into_iter())
    }

    /// The tree that `index` holds.
    fn tree(&self, index: &Path) -> Result<String, NoState> {
        // What is borrowed is not in the store.
        let said = self
            .git(&["write-tree", "--missing-ok"])
            .indexed(index)
            .run(b"")?;
        Ok(line(&said))
    }

    /// The files that differ from `from` to `to`, by their path.
    fn differences(&self, from: &State, to: &State) -> Result<Vec<Change>, NoState> {
        let mut out: BTreeMap<String, Change> = BTreeMap::new();
        let said = self
            .git(&[
                "diff-tree",
                "-r",
                "-z",
                "--raw",
                "--no-abbrev",
                "--no-renames",
            ])
            .argument(&from.tree)
            .argument(&to.tree)
            .borrowing()
            .run(b"")?;
        let said = String::from_utf8_lossy(&said.stdout);
        let mut parts = said.split('\0');
        while let (Some(entry), Some(path)) = (parts.next(), parts.next()) {
            let mut words = entry.trim_start_matches(':').split(' ');
            let (Some(old), Some(new), Some(was), Some(is)) =
                (words.next(), words.next(), words.next(), words.next())
            else {
                return Err(NoState::Failed(format!("git said {entry:?}")));
            };
            let held = |state: &State, mode: &str, blob: &str| {
                Some(Held {
                    looked: state.files.get(path)?.clone(),
                    blob: (mode != "000000").then(|| (mode.to_owned(), blob.to_owned())),
                })
            };
            let change = Change {
                path: path.to_owned(),
                was: held(from, old, was),
                is: held(to, new, is),
                lines: None,
                by_command: false,
                moved_from: None,
                stays: None,
            };
            out.insert(path.to_owned(), change);
        }
        // The ones that no tree holds: too large to copy, or read by nobody.
        let bare = |state: &State, path: &String| {
            let file = state.files.get(path)?;
            let shut = file.kind == Kind::File && file.permissions & 0o444 == 0;
            (file.kind == Kind::Large || shut).then(|| file.clone())
        };
        for path in from.files.keys().chain(to.files.keys()) {
            let (was, is) = (bare(from, path), bare(to, path));
            let same = match (&was, &is) {
                (Some(was), Some(is)) => was.stat == is.stat,
                (None, None) => true,
                _ => false,
            };
            if same || out.contains_key(path) {
                continue;
            }
            let held = |looked| Held { blob: None, looked };
            let change = Change {
                path: path.clone(),
                was: was.map(held),
                is: is.map(held),
                lines: None,
                by_command: false,
                moved_from: None,
                stays: None,
            };
            out.insert(path.clone(), change);
        }
        Ok(out.into_values().collect())
    }

    /// Counts the lines that came in and went out from `from` to `to`, in each
    /// of `changes` that is text.
    fn count_lines(&self, from: &str, to: &str, changes: &mut [Change]) -> Result<(), NoState> {
        if changes.is_empty() {
            return Ok(());
        }
        let said = self
            .git(&["diff-tree", "-r", "-z", "--numstat", "--no-renames"])
            .argument("--no-ext-diff")
            .argument("--no-textconv")
            .argument(from)
            .argument(to)
            .borrowing()
            .run(b"")?;
        let said = String::from_utf8_lossy(&said.stdout);
        let counted: BTreeMap<&str, (u64, u64)> = said
            .split('\0')
            .filter_map(|counted| {
                let mut words = counted.splitn(3, '\t');
                let added = words.next()?.parse().ok()?;
                let removed = words.next()?.parse().ok()?;
                Some((words.next()?, (added, removed)))
            })
            .collect();
        for change in changes {
            change.lines = counted.get(change.path.as_str()).copied();
        }
        Ok(())
    }

    /// Each of `changes`' files that is there now.
    fn there(&self, changes: &[&Change]) -> BTreeMap<String, Looked> {
        let mut folders = BTreeMap::new();
        let mut there: BTreeMap<String, Looked> = changes
            .iter()
            .filter(|change| is_in_folders(&self.project, &change.path, &mut folders))
            .filter_map(|change| {
                let is = Looked::at(&self.project.join(&change.path))?;
                Some((change.path.clone(), is))
            })
            .collect();
        for path in second_names(&self.project, &there) {
            there.remove(&path);
        }
        there
    }

    /// How each of `changes`' files stands now.
    fn now(&self, changes: &[&Change]) -> Result<Vec<Now>, NoState> {
        let mut there = self.there(changes);
        let looked: Vec<Option<Looked>> = changes
            .iter()
            .map(|change| there.remove(&change.path))
            .collect();
        // Its times alone may have changed: then its bytes tell.
        let read: Vec<&str> = changes
            .iter()
            .zip(&looked)
            .filter(|(change, now)| {
                now.as_ref().is_some_and(|now| {
                    now.kind == Kind::File
                        && change
                            .is
                            .as_ref()
                            .is_none_or(|is| now.may_differ(&is.looked))
                })
            })
            .map(|(change, _)| change.path.as_str())
            .collect();
        let blobs: BTreeMap<&str, Option<String>> =
            read.iter().copied().zip(self.hashed(&read)?).collect();
        let same = |held: Option<&Held>, now: Option<&Looked>, path: &str| match (held, now) {
            (None, None) => true,
            (Some(held), Some(now)) => {
                let bytes = match (&held.blob, blobs.get(path)) {
                    (Some((_, blob)), Some(Some(now))) => blob == now,
                    _ => held.looked.stat == now.stat,
                };
                bytes && held.looked.kind == now.kind && held.looked.permissions == now.permissions
            }
            _ => false,
        };
        Ok(changes
            .iter()
            .zip(&looked)
            .map(|(change, now)| {
                if same(change.is.as_ref(), now.as_ref(), &change.path) {
                    Now::AsLeft
                } else if same(change.was.as_ref(), now.as_ref(), &change.path) {
                    Now::AsBefore
                } else {
                    Now::Else
                }
            })
            .collect())
    }

    /// Puts back what each of `changes` was, or deletes what was not there, and names
    /// the ones that could not be, with why. First each is copied `into` the folder,
    /// and what it was is written beside the project's files. A disk that is full keeps
    /// all of them as they are. What is left then is to give each its place, which is
    /// quick. One that somebody has saved meanwhile stays.
    fn put_back(
        &self,
        changes: &[&Change],
        into: &Path,
    ) -> Result<BTreeMap<String, Stays>, NoState> {
        let moment = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        let moment = moment.map_or(0, |since| since.as_nanos());
        let beside = format!("{}{moment:x}{}", BESIDE.0, BESIDE.1);
        let put = self.put_from(&beside, changes, into);
        let _ = std::fs::remove_dir_all(self.project.join(beside));
        put
    }

    /// The same, with the texts in the folder `beside` meanwhile.
    fn put_from(
        &self,
        beside: &str,
        changes: &[&Change],
        into: &Path,
    ) -> Result<BTreeMap<String, Stays>, NoState> {
        let at = |path: &str| self.project.join(path);
        let standing = self.there(changes);
        for path in standing.keys() {
            kept_as_is(&at(path), &into.join(path))
                .map_err(|why| NoState::Failed(format!("{path} could not be kept: {why}")))?;
        }
        let (coming, leaving): (Vec<&Change>, Vec<&Change>) = changes
            .iter()
            .copied()
            .partition(|change| change.was.is_some());
        self.write_beside(beside, &coming)?;
        let was = |path: &str| standing.get(path).map(|is| is.stat);
        let mut failed = BTreeMap::new();
        let mut why_none = None;
        let mut goes = |path: &str, does: &dyn Fn(&Path) -> std::io::Result<()>| {
            let at = at(path);
            let (stays, why) = if Looked::at(&at).map(|is| is.stat) == was(path) {
                let Err(why) = does(&at) else { return };
                (Stays::Unwritable, format!("{path}: {why}"))
            } else {
                let why = "was changed at the same moment";
                (Stays::ChangedSince, format!("{path} {why}"))
            };
            failed.insert(path.to_owned(), stays);
            why_none.get_or_insert(why);
        };
        for change in &leaving {
            goes(&change.path, &|at| std::fs::remove_file(at));
        }
        // A folder that has another name now is made anew under its first.
        for change in &leaving {
            let mut folder = Path::new(&change.path).parent();
            while let Some(empty) = folder
                && !empty.as_os_str().is_empty()
                && std::fs::remove_dir(self.project.join(empty)).is_ok()
            {
                folder = empty.parent();
            }
        }
        let beside = self.project.join(beside);
        for change in &coming {
            goes(&change.path, &|at| {
                takes_its_place(&beside.join(&change.path), at)
            });
        }
        match why_none {
            Some(why) if failed.len() == changes.len() => Err(NoState::Failed(why)),
            _ => Ok(failed),
        }
    }

    /// Writes what each of `coming` was into the folder `beside`, all of it, with the
    /// permissions that it had.
    fn write_beside(&self, beside: &str, coming: &[&Change]) -> Result<(), NoState> {
        if coming.is_empty() {
            return Ok(());
        }
        let next = self.store.at.join("next");
        let _ = std::fs::remove_file(&next);
        let entries: Vec<String> = (coming.iter())
            .filter_map(|change| {
                let (mode, blob) = change.was.as_ref()?.blob.as_ref()?;
                Some(format!("{mode} {blob}\t{}", change.path))
            })
            .collect();
        let entries: Vec<&str> = entries.iter().map(String::as_str).collect();
        self.git(&["update-index", "-z", "--index-info"])
            .indexed(&next)
            .given(&entries)?;
        // What it says of a full disk is in no plain words, and not every git says it. So
        // each file is looked at.
        let _ = self
            .git(&["checkout-index", "--all"])
            .argument(&format!("--prefix={beside}/"))
            .indexed(&next)
            .borrowing()
            .run(b"");
        for change in coming {
            let Some(was) = change.was.as_ref().map(|was| &was.looked) else {
                continue;
            };
            let at = self.project.join(beside).join(&change.path);
            let whole = |is: &Looked| (is.kind, is.stat.len()) == (was.kind, was.stat.len());
            let Some(is) = Looked::at(&at).filter(whole) else {
                let why = "could not be written, maybe because the disk is full";
                return Err(NoState::Failed(format!("{} {why}", change.path)));
            };
            // git knows of no permission but the one to run a file.
            if was.kind == Kind::File && was.permissions != is.permissions {
                permit(&at, was.permissions);
            }
        }
        Ok(())
    }

    /// The index of the last state that was taken.
    fn index(&self) -> PathBuf {
        self.store.at.join("index")
    }

    /// git on the session's own store, over the project's files.
    fn git(&self, arguments: &[&str]) -> Git<'_> {
        let mut command = Command::new(self.program);
        command.env_clear();
        if let Some(path) = std::env::var_os("PATH") {
            command.env("PATH", path);
        }
        command
            // No configuration and no attributes but the store's own, and
            // nothing fetched.
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_ATTR_NOSYSTEM", "1")
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_DIR", &self.store.at)
            .env("GIT_INDEX_FILE", self.index())
            .current_dir(&self.project)
            .args(GIT_CONFIG)
            .args(["-c", "core.compression=1"]);
        if arguments.first() != Some(&"init") {
            command.env("GIT_WORK_TREE", &self.project);
        }
        Git {
            copies: self,
            command,
            arguments: arguments.iter().map(|word| (*word).to_owned()).collect(),
        }
    }
}

/// How a file of a turn stands when the turn is taken back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Now {
    /// As the turn left it.
    AsLeft,
    /// As it was before the turn.
    AsBefore,
    /// In another way.
    Else,
}

/// One run of git on the session's store.
struct Git<'a> {
    copies: &'a Copies,
    command: Command,
    arguments: Vec<String>,
}

impl Git<'_> {
    /// The same, with one more argument.
    fn argument(mut self, word: &str) -> Self {
        self.arguments.push(word.to_owned());
        self
    }

    /// The same, with `key=value` of git's configuration.
    fn configured(mut self, set: &str) -> Self {
        self.command.args(["-c", set]);
        self
    }

    /// The same, over another index.
    fn indexed(mut self, index: &Path) -> Self {
        self.command.env("GIT_INDEX_FILE", index);
        self
    }

    /// The same, for a git that only reads objects: it reads the ones of the
    /// store before this one too, and the project's.
    fn borrowing(mut self) -> Self {
        let before = &self.copies.before;
        let before = before.opened.then(|| before.at.join("objects"));
        // Quoted, a path may hold the character that parts two of them.
        let objects: Vec<String> = (before.iter().chain(&self.copies.borrowed))
            .map(|objects| quoted_whole(&objects.to_string_lossy()))
            .collect();
        if !objects.is_empty() {
            self.command
                .env("GIT_ALTERNATE_OBJECT_DIRECTORIES", objects.join(":"));
        }
        self
    }

    /// Runs it, when there is anything to give: each of `entries`, ended by a
    /// NUL.
    fn given(self, entries: &[&str]) -> Result<(), NoState> {
        if entries.is_empty() {
            return Ok(());
        }
        let mut input = Vec::new();
        for entry in entries {
            input.extend_from_slice(entry.as_bytes());
            input.push(0);
        }
        self.run(&input).map(|_| ())
    }

    /// Runs it with `input`: a git that fails is an error, in its own words.
    fn run(self, input: &[u8]) -> Result<Output, NoState> {
        let named = self.arguments.first().cloned().unwrap_or_default();
        let said = self.said(input)?;
        if said.status.success() {
            return Ok(said);
        }
        let words = String::from_utf8_lossy(&said.stderr).trim().to_owned();
        Err(NoState::Failed(if words.is_empty() {
            format!("git {named} ended with {}", said.status)
        } else {
            words
        }))
    }

    /// Runs it with `input`, and gives what it said, whether it failed or not.
    fn said(mut self, input: &[u8]) -> Result<Output, NoState> {
        let failed = |why: &std::io::Error| {
            if why.kind() == std::io::ErrorKind::NotFound {
                NoState::NoGit
            } else {
                NoState::Failed(format!("git could not run: {why}"))
            }
        };
        self.command
            .args(&self.arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = isolation::started(&mut self.command).map_err(|why| failed(&why))?;
        let stdin = child.stdin.take();
        std::thread::scope(|scope| {
            // Beside the reading: git writes while it is still given names.
            scope.spawn(move || {
                if let Some(mut stdin) = stdin {
                    let _ = stdin.write_all(input);
                }
            });
            child.wait_with_output().map_err(|why| failed(&why))
        })
    }
}

/// Whether `path` names a file's text that stands beside it ([`BESIDE`]).
fn stands_beside(path: &str) -> bool {
    path.split('/').any(|name| {
        let digits = (name.strip_prefix(BESIDE.0)).and_then(|name| name.strip_suffix(BESIDE.1));
        digits.is_some_and(|it| !it.is_empty() && it.bytes().all(|byte| byte.is_ascii_hexdigit()))
    })
}

/// Gives the file at `beside` the place `at`: over the file that is there, or where a
/// folder is that has nothing but empty ones in it.
fn takes_its_place(beside: &Path, at: &Path) -> std::io::Result<()> {
    fn clear(folder: &Path) -> std::io::Result<()> {
        for entry in std::fs::read_dir(folder)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                clear(&entry.path())?;
            }
        }
        std::fs::remove_dir(folder)
    }
    if let Some(folder) = at.parent() {
        std::fs::create_dir_all(folder)?;
    }
    if std::fs::symlink_metadata(at).is_ok_and(|meta| meta.is_dir()) {
        clear(at)?;
    }
    std::fs::rename(beside, at)
}

/// How the file that stands at `path` as it `is` stood before the `edit`s and `write`s
/// of the turn: each puts another in the place of the one that it changes. A command
/// can have given that one another name since, and then it is known by what they
/// `wrote`. `began` is the state before the turn, and `came` how the files were that
/// it does not have.
fn first(
    (path, is): (&str, &Looked),
    (began, came): (&State, &BTreeMap<String, Looked>),
    wrote: &Wrote,
) -> Looked {
    let same = |(_, left): &(&String, &Stat)| left.which() == is.stat.which();
    let named = wrote.iter().find(same).map_or(path, |(named, _)| named);
    let first = came.get(named).or_else(|| began.files.get(named));
    first.unwrap_or(is).clone()
}

/// Why every file stays, where the turn left the project at another commit and on
/// another branch, or on none. On the branch that it began on, each commit is the
/// turn's own, also one that it made anew. So is a branch that was not there then, if
/// nothing older tells it from where the turn began. A colleague's that is checked out
/// for the first time was not there either, and it holds their work.
fn elsewhere(project: &Path, began: &State, ended: &Head) -> Option<NoState> {
    let was = &began.head;
    let there = ended.branch.as_ref();
    let own = |there: &String| {
        was.branch.as_ref() == Some(there)
            || (!was.branches.contains(there) && !older_between(project, began, ended))
    };
    if was.commit == ended.commit || there.is_some_and(own) {
        return None;
    }
    let name = |branch: &str| {
        let name = branch.strip_prefix("refs/heads/").unwrap_or(branch);
        name.to_owned()
    };
    Some(NoState::Elsewhere(there.map(|there| name(there))))
}

/// Whether a commit from before the turn is on one of the two and not on the other:
/// where it began, and where it `ended`. So it is taken to be where git cannot say.
fn older_between(project: &Path, began: &State, ended: &Head) -> bool {
    let (Some(was), Some(is)) = (&began.head.commit, &ended.commit) else {
        return false;
    };
    let since = began.at.duration_since(SystemTime::UNIX_EPOCH);
    // git counts in seconds, and a turn can commit within the one that it began in.
    let before = since.map_or(0, |since| since.as_secs()).saturating_sub(1);
    let asked = [
        "rev-list",
        "-1",
        &format!("--min-age={before}"),
        &format!("{was}...{is}"),
    ];
    let said = git_reading(project, &asked);
    !said.is_some_and(|said| said.status.success() && said.stdout.is_empty())
}

/// Why `change`'s file stays at an undo, as far as that is known when the turn
/// has ended. `calls` says when the turn's calls ran, and `wrote` which files its
/// `edit`s and `write`s left. `theirs` says when the person's own
/// commands ran, and `noted` names the files that changed between two calls
/// ([`Copies::note`]). The turn began at `began`, and `known` is how the same file
/// stood then under another name, when it did. `came` is how a file stood that was not
/// there then, before an `edit` or a `write` of the turn.
fn judged(
    change: &Change,
    (calls, wrote): (&[Span], &Wrote),
    (theirs, noted): (&[Span], &BTreeSet<String>),
    (began, (known, came)): (SystemTime, (Option<Stat>, Option<&Looked>)),
) -> Option<Stays> {
    let no_copy = |held: &Option<Held>| held.as_ref().is_some_and(|held| held.blob.is_none());
    // Of a file that is gone nothing says who took it. To put it back loses
    // nothing.
    let Some(is) = &change.is else {
        return no_copy(&change.was).then_some(Stays::NoCopy);
    };
    let stat = &is.looked.stat;
    let while_one_ran = |spans: &[Span]| {
        let mut stamps = stat.stamps().into_iter();
        stamps.any(|at| spans.iter().any(|(from, to)| ran(at, *from, *to)))
    };
    // In a folder that was given another name a file keeps its times.
    if known != Some(*stat) && (!while_one_ran(calls) || while_one_ran(theirs)) {
        return Some(if wrote.contains_key(&change.path) {
            Stays::ChangedMeanwhile
        } else {
            Stays::NotTheTurns
        });
    }
    // Under another name it holds what they wrote still.
    let mut names = [Some(&change.path), change.moved_from.as_ref()].into_iter();
    if names.any(|name| name.is_some_and(|name| noted.contains(name))) {
        return Some(Stays::ChangedMeanwhile);
    }
    if no_copy(&change.is) || no_copy(&change.was) {
        return Some(Stays::NoCopy);
    }
    // It was there before the turn, or it came in it. On a Mac, one that a turn unpacks
    // says that it was made when it was last changed, long ago. Nothing says so on Linux.
    // There a small file has these two times alike since it was written at once.
    let came = came?;
    let made = came.created?;
    let since = made.duration_since(SystemTime::UNIX_EPOCH).ok()?;
    let unpacked = cfg!(target_os = "macos") && since == came.stat.stamps()[0];
    if known.is_some() || unpacked {
        None
    } else if made + BEFORE < began {
        // Moved here from a place that is not looked at.
        Some(Stays::Older)
    } else {
        // Somebody made it between two calls, and a later one changed it.
        let called = calls.iter().any(|(from, to)| ran(since, *from, *to));
        (!called).then_some(Stays::ChangedMeanwhile)
    }
}

/// Copies the file or the link at `from` to `to`, whose folders it makes.
fn kept_as_is(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(folder) = to.parent() {
        std::fs::create_dir_all(folder)?;
    }
    #[cfg(unix)]
    if let Ok(leads) = std::fs::read_link(from) {
        return std::os::unix::fs::symlink(leads, to);
    }
    std::fs::copy(from, to).map(|_| ())
}

/// The paths of `files` that are a second name for a file that is there under
/// another: where the file system holds two spellings of a name for one, the
/// listing can have both. The one on the disk is no second name.
fn second_names(project: &Path, files: &BTreeMap<String, Looked>) -> Vec<String> {
    let mut names: BTreeMap<_, Vec<&String>> = BTreeMap::new();
    for (path, file) in files {
        if !file.linked {
            names.entry(file.stat.which()).or_default().push(path);
        }
    }
    let whole = std::fs::canonicalize(project).unwrap_or_else(|_| project.to_path_buf());
    let mut out = Vec::new();
    for names in names.into_values().filter(|names| names.len() > 1) {
        let on_the_disk = std::fs::canonicalize(project.join(names[0]));
        let kept = names
            .iter()
            .position(|name| {
                on_the_disk
                    .as_ref()
                    .is_ok_and(|at| *at == whole.join(name.as_str()))
            })
            .unwrap_or(0);
        out.extend(
            names
                .iter()
                .enumerate()
                .filter(|(at, _)| *at != kept)
                .map(|(_, name)| (*name).clone()),
        );
    }
    out
}

/// Whether `at`, a time that the file system keeps, lies between `from` and
/// `to`.
fn ran(at: Duration, from: SystemTime, to: SystemTime) -> bool {
    let since = |time: SystemTime| {
        time.duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
    };
    let (from, to) = (since(from).saturating_sub(BEFORE), since(to));
    // Some file systems keep whole seconds.
    let from = if at.subsec_nanos() == 0 {
        Duration::from_secs(from.as_secs())
    } else {
        from
    };
    from <= at && at <= to
}

/// Whether every folder above `path` in `project` is one, and no link to
/// another. `folders` holds what was found of each.
fn is_in_folders(project: &Path, path: &str, folders: &mut BTreeMap<String, bool>) -> bool {
    let Some((folder, _)) = path.rsplit_once('/') else {
        return true;
    };
    if let Some(is) = folders.get(folder) {
        return *is;
    }
    let is = is_in_folders(project, folder, folders)
        && std::fs::symlink_metadata(project.join(folder)).is_ok_and(|meta| meta.is_dir());
    folders.insert(folder.to_owned(), is);
    is
}

/// Takes each file out of `chosen` that cannot go back for what stands in its
/// place, and names it. With it goes one that the turn gave another name and
/// that cannot come back under its first: it would be nowhere then.
fn without_what_is_in_the_way(project: &Path, chosen: &mut Vec<&Change>) -> Vec<String> {
    let mut out = Vec::new();
    loop {
        let paths = |new: bool| -> BTreeSet<&str> {
            chosen
                .iter()
                .filter(|change| change.is_new() == new)
                .map(|change| change.path.as_str())
                .collect()
        };
        let (leaving, coming) = (paths(true), paths(false));
        let before = chosen.len();
        chosen.retain(|change| {
            let goes = if change.is_new() {
                let first = change.moved_from.as_deref();
                first.is_none_or(|first| coming.contains(first))
            } else {
                !in_the_way(project, &change.path, &leaving)
            };
            if !goes {
                out.push(change.path.clone());
            }
            goes
        });
        // One that stays can be in the way of another.
        if chosen.len() == before {
            return out;
        }
    }
}

/// Whether something stands where the file at `path` is to go back to, or
/// where one of its folders was, that is not among the files that are
/// `leaving`.
fn in_the_way(project: &Path, path: &str, leaving: &BTreeSet<&str>) -> bool {
    for (cut, _) in path.match_indices('/') {
        let folder = &path[..cut];
        match std::fs::symlink_metadata(project.join(folder)) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => return !leaving.contains(folder),
            // Nothing is there, so nothing is under it.
            Err(_) => return false,
        }
    }
    let at = project.join(path);
    let mut folders = vec![(at.clone(), path.to_owned())];
    if !at.is_dir() || at.is_symlink() {
        return false;
    }
    while let Some((folder, named)) = folders.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let named = format!("{named}/{}", entry.file_name().to_string_lossy());
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                folders.push((entry.path(), named));
            } else if !leaving.contains(named.as_str()) {
                return true;
            }
        }
    }
    false
}

/// The first line that a git said.
fn line(said: &Output) -> String {
    String::from_utf8_lossy(&said.stdout)
        .lines()
        .next()
        .unwrap_or_default()
        .trim()
        .to_owned()
}

/// The first two numbers of `git version 2.50.1`.
fn version(said: &str) -> Option<(u32, u32)> {
    let mut numbers = said
        .split(' ')
        .nth(2)?
        .split('.')
        .map(|number| number.parse().ok());
    Some((numbers.next()??, numbers.next()??))
}

/// `path` as `hash-object` reads one line: as it is, or quoted as C has it when
/// it holds something that would end the line or begin a quote.
fn quoted(path: &str) -> String {
    if path.starts_with('"') || path.chars().any(char::is_control) {
        quoted_whole(path)
    } else {
        path.to_owned()
    }
}

/// `path` between quotes, as C has them.
fn quoted_whole(path: &str) -> String {
    let mut out = String::from("\"");
    for c in path.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            c if c.is_ascii_control() => {
                let _ = fmt::Write::write_fmt(&mut out, format_args!("\\{:03o}", u32::from(c)));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::{PermissionsExt as _, symlink};

    /// A folder of a test's own, with the project in it and the copies beside
    /// it. It goes with the test.
    struct Place(PathBuf);

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    impl Place {
        /// A project that no repository holds.
        fn plain(name: &str) -> Self {
            let at = std::env::temp_dir().join(format!("diet-undo-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&at);
            fs::create_dir_all(at.join("project")).expect("a folder");
            Self(at)
        }

        /// The same, in a repository.
        fn repository(name: &str) -> Self {
            let place = Self::plain(name);
            place.git(&["init", "-q"]);
            place
        }

        fn project(&self) -> PathBuf {
            self.0.join("project")
        }

        fn copies(&self) -> Copies {
            Copies::new(&self.0.join("store"), &self.project())
        }

        /// git as the person runs it.
        fn git(&self, arguments: &[&str]) {
            self.git_at(SystemTime::now(), arguments);
        }

        /// The same, where its clock says `now`.
        fn git_at(&self, now: SystemTime, arguments: &[&str]) {
            let now = now.duration_since(SystemTime::UNIX_EPOCH);
            let now = format!("{} +0000", now.expect("a time").as_secs());
            let done = Command::new("git")
                .args(["-c", "user.name=a", "-c", "user.email=a@example.com"])
                // Its own upkeep goes on after a commit has ended, and changes the
                // repository while a test looks at it.
                .args(["-c", "maintenance.auto=false"])
                .args(arguments)
                .env("GIT_COMMITTER_DATE", now)
                .current_dir(self.project())
                .output()
                .expect("git runs");
            assert!(done.status.success(), "{arguments:?}: {done:?}");
        }

        fn commit(&self) {
            self.git(&["add", "-A"]);
            self.git(&["commit", "-q", "--allow-empty", "-m", "a commit"]);
        }

        fn write(&self, path: &str, text: &str) {
            let at = self.project().join(path);
            fs::create_dir_all(at.parent().expect("a folder")).expect("its folder");
            fs::write(at, text).expect("a file");
        }

        fn remove(&self, path: &str) {
            let at = self.project().join(path);
            if at.is_dir() && !at.is_symlink() {
                fs::remove_dir_all(at).expect("a folder");
            } else {
                fs::remove_file(at).expect("a file");
            }
        }

        fn permit(&self, path: &str, mode: u32) {
            fs::set_permissions(self.project().join(path), fs::Permissions::from_mode(mode))
                .expect("a file");
        }

        /// Everything in `under` but a repository's own folder: each path with
        /// its permissions, and its bytes or where it leads. Of a file that nobody
        /// may read there are none.
        fn all(&self, under: &str) -> BTreeMap<String, (u32, Vec<u8>)> {
            let (root, mut out) = (self.0.join(under), BTreeMap::new());
            let mut folders = vec![root.clone()];
            while let Some(folder) = folders.pop() {
                for entry in fs::read_dir(folder).expect("a folder") {
                    let at = entry.expect("an entry").path();
                    let meta = fs::symlink_metadata(&at).expect("its state");
                    if at.file_name().is_some_and(|name| name == ".git") {
                        continue;
                    }
                    let bytes = if meta.is_dir() {
                        folders.push(at.clone());
                        Vec::new()
                    } else if meta.is_symlink() {
                        let to = fs::read_link(&at).expect("a link");
                        to.to_string_lossy().into_owned().into_bytes()
                    } else {
                        fs::read(&at).unwrap_or_default()
                    };
                    let mode = meta.permissions().mode() & 0o7777;
                    let path = at.strip_prefix(&root).expect("under it");
                    out.insert(path.to_string_lossy().into_owned(), (mode, bytes));
                }
            }
            out
        }

        /// The same, without the folders.
        fn files(&self, under: &str) -> BTreeMap<String, (u32, Vec<u8>)> {
            let mut all = self.all(under);
            all.retain(|path, _| {
                let meta = fs::symlink_metadata(self.0.join(under).join(path));
                !meta.expect("its state").is_dir()
            });
            all
        }

        /// The repository's own files: each with its bytes and its times.
        fn repositorys_own(&self) -> BTreeMap<PathBuf, (Vec<u8>, [Duration; 2])> {
            let mut out = BTreeMap::new();
            let mut folders = vec![self.project().join(".git")];
            while let Some(folder) = folders.pop() {
                for entry in fs::read_dir(folder).expect("a folder") {
                    let at = entry.expect("an entry").path();
                    let meta = fs::symlink_metadata(&at).expect("its state");
                    if meta.is_dir() {
                        folders.push(at);
                    } else {
                        let bytes = fs::read(&at).expect("a file");
                        out.insert(at, (bytes, Stat::of(&meta).stamps()));
                    }
                }
            }
            out
        }
    }

    /// What `turn` does to the files, as one call of a turn.
    fn turn(copies: &mut Copies, turn: impl FnOnce()) -> Turn {
        copies.begin().expect("a state");
        let from = SystemTime::now();
        turn();
        copies
            .end((&[(from, SystemTime::now())], &Wrote::new()), Vec::new)
            .expect("a state")
    }

    /// What an `edit` or a `write` left of each of `paths`, where they are there now.
    fn left(place: &Place, paths: &[&str]) -> Wrote {
        let left = |path: &&str| {
            let meta = fs::symlink_metadata(place.project().join(path)).ok()?;
            Some(((*path).to_owned(), Stat::of(&meta)))
        };
        paths.iter().filter_map(left).collect()
    }

    /// A turn, one call after the other.
    struct Calls<'a> {
        place: &'a Place,
        copies: &'a mut Copies,
        spans: Vec<Span>,
        wrote: Wrote,
    }

    impl<'a> Calls<'a> {
        fn begin(place: &'a Place, copies: &'a mut Copies) -> Self {
            copies.begin().expect("a state");
            Self {
                place,
                copies,
                spans: Vec::new(),
                wrote: Wrote::new(),
            }
        }

        fn call(&mut self, one: Option<(&str, bool)>, does: impl FnOnce()) {
            std::thread::sleep(BEFORE * 2);
            self.copies.note(&self.spans, &self.wrote, one);
            let from = SystemTime::now();
            does();
            self.spans.push((from, SystemTime::now()));
            std::thread::sleep(BEFORE * 2);
        }

        /// A command runs. Whoever saves a file then does it in the same way.
        fn runs(&mut self, does: impl FnOnce()) {
            self.call(None, does);
        }

        /// An `edit` or a `write` gives the file at `path` this text. A copy of it with
        /// the new text takes its place ([`super::super::standard`]).
        fn writes(&mut self, path: &str, text: &str) {
            self.writes_as((path, false), text);
        }

        /// The same, of a call that a person has allowed. While they were asked they
        /// saved the file with a text of theirs, or left it.
        fn may_write(&mut self, path: &str, theirs: Option<&str>, text: &str) {
            if let Some(theirs) = theirs {
                std::thread::sleep(BEFORE * 2);
                fs::write(self.place.project().join(path), theirs).expect("a file");
            }
            self.writes_as((path, true), text);
        }

        fn writes_as(&mut self, (path, allowed): (&str, bool), text: &str) {
            let place = self.place;
            self.call(Some((path, allowed)), || {
                let at = |path: &str| place.project().join(path);
                let beside = at(".diet-0123456789ab~");
                if at(path).exists() {
                    let copied = Command::new("cp")
                        .arg("-a")
                        .arg(at(path))
                        .arg(&beside)
                        .status();
                    assert!(copied.expect("cp runs").success());
                }
                fs::write(&beside, text).expect("a file");
                fs::rename(&beside, at(path)).expect("it takes its place");
            });
            self.wrote.extend(left(place, &[path]));
        }

        fn ends(self) -> Turn {
            let done = self.copies.end((&self.spans, &self.wrote), Vec::new);
            done.expect("a state")
        }
    }

    /// Takes `turn` back, with a folder of its own for what goes. Whatever is not
    /// there any more, or is another than until now, is in that folder as it was.
    fn undo(place: &Place, copies: &mut Copies, turn: &Turn) -> Back {
        let mut names = (1..).map(|n| format!("undone-{n}"));
        let name = names.find(|name| !place.0.join(name).exists());
        let name = name.expect("a name");
        let before = place.files(&copies.project.to_string_lossy());
        let back = copies.undo(turn, false, &place.0.join(&name));
        let back = back.expect("it can be said");
        assert_eq!(back.kept, place.0.join(&name).exists());
        let kept = if back.kept {
            place.files(&name)
        } else {
            BTreeMap::new()
        };
        for (path, is) in &kept {
            assert_eq!(before.get(path), Some(is), "{path}");
        }
        for path in &back.back {
            assert!(
                !before.contains_key(path) || kept.contains_key(path),
                "{path}"
            );
        }
        back
    }

    /// When a call ran that ended well before now.
    fn long_ago() -> Span {
        let ago = |seconds| SystemTime::now() - Duration::from_secs(seconds);
        (ago(100), ago(90))
    }

    fn named(paths: &[&str]) -> Vec<String> {
        paths.iter().map(|path| (*path).to_owned()).collect()
    }

    /// Files of every kind, some of them committed, and what a filter and line
    /// endings would change in them.
    fn furnish(place: &Place) {
        place.write(".gitattributes", "* text=auto\n*.txt filter=shout\n");
        place.write("a.txt", "one\n");
        place.write("windows.txt", "one\r\ntwo\r\n");
        place.write("folder/b.txt", "two\n");
        place.write("deep/down/c.txt", "three\n");
        place.write("becomes/a/folder", "of files\n");
        // A link will lead to this one, outside the project.
        place.write("../outside/a/folder", "of files too\n");
        place.write("file", "a file\n");
        place.write("key", "a key\n");
        place.permit("key", 0o600);
        place.write("run.sh", "echo hi\n");
        place.permit("run.sh", 0o755);
        place.write("same.txt", "the same\n");
        symlink("a.txt", place.project().join("link")).expect("a link");
    }

    /// A turn that changes a file in every way.
    fn disturb(place: &Place) {
        place.write("a.txt", "ONE\nand more\n");
        place.write("windows.txt", "one\ntwo\n");
        place.remove("folder");
        place.write("made/by/the/turn.txt", "new\n");
        place.write("new.txt", "new\nand new\n");
        // A folder that is a file now, a file that is a folder, and a folder
        // that is a link to somewhere else.
        place.remove("deep/down");
        place.write("deep/down", "a file\n");
        place.remove("file");
        place.write("file/inner", "in a folder\n");
        place.remove("becomes");
        symlink("../outside", place.project().join("becomes")).expect("a link");
        place.write("key", "another key\n");
        place.permit("key", 0o644);
        place.permit("run.sh", 0o644);
        place.remove("link");
        symlink("new.txt", place.project().join("link")).expect("a link");
    }

    /// An undo puts back every file that the turn changed, byte for byte and
    /// with its permissions, and takes away what the turn made, folders too. It
    /// is the same in a repository, committed or not, and in none. The
    /// repository's own files are as they were, their times too.
    #[test]
    fn an_undo_puts_back_what_a_turn_changed_made_and_took_away() {
        for kind in ["plain", "untracked", "committed"] {
            let place = if kind == "plain" {
                Place::plain(kind)
            } else {
                Place::repository(kind)
            };
            furnish(&place);
            if kind == "committed" {
                place.commit();
                place.write("same.txt", "changed, and not committed\n");
            }
            let mut copies = place.copies();
            let (before, own) = (place.all("project"), kind != "plain");
            let repository = own.then(|| place.repositorys_own());
            let done = turn(&mut copies, || disturb(&place));
            let after = place.all("project");
            assert_ne!(before, after);
            let back = undo(&place, &mut copies, &done);
            assert_eq!(place.all("project"), before, "{kind}");
            assert!(back.left.is_empty(), "{kind}: {back:?}");
            assert_eq!(back.back.len(), done.changes.len(), "{kind}");
            assert_eq!(own.then(|| place.repositorys_own()), repository, "{kind}");
            // Another turn after it goes on from there.
            let again = turn(&mut copies, || disturb(&place));
            assert_eq!(again.changes.len(), done.changes.len(), "{kind}");
            undo(&place, &mut copies, &again);
            assert_eq!(place.all("project"), before, "{kind}");
        }
    }

    /// The turn's files are named with the lines that came in and went out,
    /// whoever wrote them. One that is no text has none.
    #[test]
    fn a_turns_changes_are_named_with_their_lines() {
        let place = Place::repository("lines");
        place.write(".gitattributes", "*.md -diff\n");
        place.write("a.md", "one\ntwo\nthree\n");
        place.write("gone.md", "one\ntwo\n");
        place.commit();
        let mut copies = place.copies();
        let done = turn(&mut copies, || {
            place.write("a.md", "one\ndiff --git 2\nthree\nfour\n");
            place.remove("gone.md");
            place.write("docs/new.md", &"a line\n".repeat(61));
            place.write("picture", "a\0b\n");
        });
        let said: Vec<_> = done
            .changes
            .iter()
            .map(|change| {
                let there = (!change.is_new(), !change.is_gone());
                (change.path.as_str(), there, change.lines)
            })
            .collect();
        assert_eq!(
            said,
            [
                ("a.md", (true, true), Some((2, 1))),
                ("docs/new.md", (false, true), Some((61, 0))),
                ("gone.md", (true, false), Some((0, 2))),
                ("picture", (false, true), None),
            ]
        );
        assert!(done.changes.iter().all(Change::is_the_turns));
        assert_eq!(done.commit, None);
        let all: Vec<&Change> = done.changes.iter().collect();
        let given = copies.lines(&done, &all).expect("the lines");
        assert_eq!(
            given.keys().map(String::as_str).collect::<Vec<_>>(),
            ["a.md", "docs/new.md", "gone.md"]
        );
        assert_eq!(
            given["a.md"],
            "@@ -1,3 +1,4 @@\n one\n-two\n+diff --git 2\n three\n+four\n"
        );
        assert_eq!(given["gone.md"], "@@ -1,2 +0,0 @@\n-one\n-two\n");
        assert_eq!(turn(&mut copies, || {}).changes, []);
        // Of a large text the lines are counted alone, and so they are past what
        // the lines of all the files together may come to.
        let done = turn(&mut copies, || {
            place.write("large", &"a line\n".repeat(200_000));
            for n in 1..=5 {
                place.write(&n.to_string(), &"a line\n".repeat(130_000));
            }
        });
        let all: Vec<&Change> = done.changes.iter().collect();
        assert_eq!(all[5].lines, Some((200_000, 0)));
        let given = copies.lines(&done, &all).expect("the lines");
        assert!(given.keys().eq(&["1", "2", "3", "4"]));
    }

    /// A file that was changed a moment before it was looked at may have changed
    /// again without another time to tell. And some file systems keep whole
    /// seconds.
    #[test]
    fn a_time_that_may_hide_a_change_is_not_trusted() {
        let place = Place::plain("times");
        place.write("a", "one\n");
        let at = place.project().join("a");
        let is = Looked::at(&at).expect("a file");
        assert!(is.may_differ(&is));
        fs::File::open(&at)
            .and_then(|file| file.set_modified(long_ago().0))
            .expect("a file");
        let is = Looked::at(&at).expect("a file");
        assert!(!is.may_differ(&is));
        let after = |millis| SystemTime::UNIX_EPOCH + Duration::from_millis(millis);
        let call = |at| ran(Duration::from_millis(at), after(9_400), after(9_800));
        assert!(call(9_000) && call(9_400) && call(9_800));
        assert!(!call(8_000) && !call(9_001) && !call(9_801) && !call(10_000));
    }

    /// What the turn had left is in a folder after an undo, each file by its path:
    /// with its permissions, and a link as a link. The store goes with its session.
    #[test]
    fn what_an_undo_takes_away_is_not_lost() {
        let place = Place::plain("kept");
        place.write("a", "one\n");
        place.write("gone", "one\n");
        let mut copies = place.copies();
        let done = turn(&mut copies, || {
            place.write("a", "two\n");
            place.write("folder/run.sh", "echo hi\n");
            place.permit("folder/run.sh", 0o750);
            symlink("a", place.project().join("link")).expect("a link");
            place.remove("gone");
        });
        assert!(undo(&place, &mut copies, &done).kept);
        copies.close();
        assert!(!place.0.join("store").exists());
        let kept = place.all("undone-1");
        assert!(kept.keys().eq(["a", "folder", "folder/run.sh", "link"]));
        assert_eq!(kept["a"].1, b"two\n");
        assert_eq!(kept["folder/run.sh"], (0o750, b"echo hi\n".to_vec()));
        assert_eq!(kept["link"].1, b"a");
        // Of a turn that only took files away nothing is to be kept.
        let mut copies = place.copies();
        let done = turn(&mut copies, || place.remove("a"));
        let back = undo(&place, &mut copies, &done);
        assert_eq!((back.kept, back.back), (false, named(&["a"])));
    }

    /// Where one file cannot be kept, none goes back, and no folder is left of the
    /// ones that could be.
    #[test]
    fn where_a_file_cannot_be_kept_none_goes_back() {
        let place = Place::plain("unkept");
        place.write("a", "one\n");
        place.write("b", "one\n");
        let mut copies = place.copies();
        let done = turn(&mut copies, || {
            place.write("a", "two\n");
            place.write("b", "two\n");
        });
        let (after, into) = (place.all("project"), place.0.join("undone"));
        fs::create_dir_all(into.join("b")).expect("something in the way");
        let said = copies.undo(&done, false, &into);
        assert!(matches!(said, Err(NoState::Failed(_))), "{said:?}");
        assert_eq!(place.all("project"), after);
        assert!(!into.exists());
        // The turn can still be taken back.
        assert_eq!(undo(&place, &mut copies, &done).back, named(&["a", "b"]));
    }

    /// Where a store is full, the other one begins with every file, and the copies
    /// of the oldest turns go. The turns since go back: also one that began in one
    /// store and ended in the other, and a file that nobody had changed since the
    /// session began, which git ignores by now.
    #[test]
    fn the_oldest_copies_go_where_the_stores_are_full() {
        let place = Place::repository("full");
        place.write("a", "0\n");
        place.write("b", "0\n");
        let stores = || ["store", "store-2"].map(|name| place.0.join(name).exists());
        let mut copies = place.copies();
        copies.most.3 = 6 * BLOCK;
        let mut turns = Vec::new();
        for n in 1..=8 {
            turns.push(turn(&mut copies, || {
                place.write("a", &format!("{n}\n"));
                if n == 1 {
                    place.write(".gitignore", "b\n");
                }
            }));
            assert_eq!(turns[n - 1].changes.len(), if n == 1 { 2 } else { 1 });
            // Two files at first and two in the first turn, and one in each since.
            assert_eq!(stores(), [true, n > 3], "turn {n}");
        }
        turns.push(turn(&mut copies, || place.write("b", "1\n")));
        let mut goes = |turn: Turn| undo(&place, &mut copies, &turn);
        assert_eq!(goes(turns.pop().expect("one")).back, named(&["b"]));
        assert_eq!(place.all("project")["b"].1, b"0\n");
        for n in (4..=7).rev() {
            assert_eq!(goes(turns.pop().expect("one")).back, named(&["a"]));
            assert_eq!(place.all("project")["a"].1, format!("{n}\n").into_bytes());
        }
        let fourth = goes(turns.pop().expect("one"));
        assert_eq!(fourth.left, [("a".to_owned(), Stays::NoCopy)]);
        assert_eq!(place.all("project")["a"].1, b"4\n");
        copies.close();
        assert_eq!(stores(), [false, false]);
    }

    /// Where every file together is too much by the time that a store is full, no
    /// more states are taken, and that is said. The turns so far go back still.
    #[test]
    fn a_project_that_grew_too_large_keeps_the_copies_that_it_has() {
        let place = Place::plain("grew");
        place.write("0", "0123456789");
        let mut copies = place.copies();
        copies.most = (99, 99, 29, 3 * BLOCK);
        let first = turn(&mut copies, || place.write("1", "0123456789"));
        let second = turn(&mut copies, || place.write("1", "9876543210"));
        copies.begin().expect("nothing is new");
        place.write("2", "0123456789");
        let too_large = NoState::TooLarge(3);
        let ended = copies.end((&[], &Wrote::new()), Vec::new);
        assert_eq!(ended, Err(too_large.clone()));
        place.remove("2");
        assert_eq!(copies.begin(), Err(too_large));
        assert!(!place.0.join("store-2").exists());
        assert_eq!(undo(&place, &mut copies, &second).back, named(&["1"]));
        assert_eq!(place.all("project")["1"].1, b"0123456789");
        assert_eq!(undo(&place, &mut copies, &first).back, named(&["1"]));
        assert_eq!(place.all("project").len(), 1);
    }

    /// A file that git does not list, and one outside the project, are named where a
    /// call says that it wrote them. They stay at an undo, and nothing is said of
    /// one that is gone since. A second spelling of a file is that file.
    #[test]
    fn a_file_that_is_not_looked_at_is_named_by_the_call_that_wrote_it() {
        let place = Place::repository("unseen");
        place.write(".gitignore", ".env\n*.log\n");
        place.write(".env", "PORT=1\n");
        place.write("a", "one\n");
        let outside = place.0.join("elsewhere").to_string_lossy().into_owned();
        let mut copies = place.copies();
        let mut writes = |paths: &[&str]| {
            copies.begin().expect("a state");
            let from = SystemTime::now();
            for path in [".env", "a", "its.log", "../elsewhere"] {
                place.write(path, &format!("of {}\n", paths.len()));
            }
            let wrote = left(&place, paths);
            let done = copies.end((&[(from, SystemTime::now())], &wrote), Vec::new);
            let done = done.expect("a state");
            assert!(done.changes.iter().all(|change| !change.is_new()));
            let paths = done.changes.iter().map(|change| change.path.clone());
            (paths.collect::<Vec<_>>(), done)
        };
        let (paths, _) = writes(&[]);
        assert_eq!(paths, ["a"], "nobody says that the others were written");
        let (paths, done) = writes(&[".env", "A", "a", "never-there", "its.log", &outside]);
        assert_eq!(paths, [".env", outside.as_str(), "a", "its.log"]);
        place.remove("its.log");
        let back = undo(&place, &mut copies, &done);
        assert_eq!(back.back, named(&["a"]));
        let left = [
            (".env".to_owned(), Stays::Ignored),
            (outside, Stays::Outside),
        ];
        assert_eq!(back.left, left);
        assert_eq!(place.all("project")[".env"].1, b"of 6\n");
    }

    /// A file that somebody changed after the turn stays as it is, and so does
    /// one that they deleted, made again or gave other permissions. The other
    /// files go back.
    #[test]
    fn a_file_that_changed_since_the_turn_stays_and_is_named() {
        let place = Place::plain("since");
        for path in ["a", "b", "deleted", "own", "folder/a"] {
            place.write(path, "before\n");
        }
        place.write("taken", "before\n");
        let mut copies = place.copies();
        let done = turn(&mut copies, || {
            for path in ["a", "b", "deleted", "own", "new", "run", "folder/a"] {
                place.write(path, "the turn's\n");
            }
            place.remove("taken");
        });
        place.write("a", "the turn's\nand mine\n");
        place.remove("deleted");
        place.write("taken", "made again\n");
        place.write("new", "mine now\n");
        place.permit("run", 0o755);
        // The same file, but through a link to where the folder is now.
        let at = |path: &str| place.project().join(path);
        fs::rename(at("folder"), at("moved")).expect("renamed");
        symlink("moved", at("folder")).expect("a link");
        // Back by hand already, and touched without a change.
        place.write("own", "before\n");
        fs::File::open(at("b"))
            .and_then(|file| file.set_modified(long_ago().0))
            .expect("a file");
        let back = undo(&place, &mut copies, &done);
        let since = |path: &str| (path.to_owned(), Stays::ChangedSince);
        assert_eq!(
            back.left,
            ["a", "deleted", "folder/a", "new", "run", "taken"].map(since)
        );
        assert_eq!(back.back, named(&["b"]));
        let text = |path: &str| fs::read_to_string(at(path)).ok();
        assert_eq!(text("a").as_deref(), Some("the turn's\nand mine\n"));
        assert_eq!(text("moved/a").as_deref(), Some("the turn's\n"));
        assert_eq!(text("b").as_deref(), Some("before\n"));
        assert_eq!(text("own").as_deref(), Some("before\n"));
        assert_eq!(text("deleted"), None);
        assert_eq!(text("taken").as_deref(), Some("made again\n"));
        assert_eq!(text("new").as_deref(), Some("mine now\n"));
    }

    /// A person's own work while the turn runs is not the turn's: a file that
    /// was last changed while none of its calls ran is neither put back nor
    /// deleted.
    #[test]
    fn a_file_that_changed_while_no_call_ran_is_not_the_turns() {
        let place = Place::plain("beside");
        place.write("a", "before\n");
        place.write("taken", "before\n");
        let mut copies = place.copies();
        copies.begin().expect("a state");
        place.write("a", "mine\n");
        place.write("notes", "mine\n");
        place.remove("taken");
        let done = copies.end((&[long_ago()], &Wrote::new()), Vec::new);
        let done = done.expect("a state");
        let turns: Vec<&str> = done
            .changes
            .iter()
            .filter(|change| change.is_the_turns())
            .map(|change| change.path.as_str())
            .collect();
        // Nothing says who took a file away, and it loses nothing to come back.
        assert_eq!(turns, ["taken"]);
        let back = undo(&place, &mut copies, &done);
        let not = |path: &str| (path.to_owned(), Stays::NotTheTurns);
        assert_eq!(back.left, ["a", "notes"].map(not));
        assert_eq!(back.back, named(&["taken"]));
        assert_eq!(place.all("project").len(), 3);
        // With no call at all, nothing is the turn's.
        copies.begin().expect("a state");
        place.write("notes", "more\n");
        let done = copies.end((&[], &Wrote::new()), Vec::new);
        let done = done.expect("a state");
        assert!(!done.changes[0].is_the_turns());
        // Nor is what a command of the person's may have changed.
        copies.begin().expect("a state");
        let from = SystemTime::now();
        place.write("notes", "and more\n");
        let both = vec![(from, SystemTime::now())];
        let done = copies.end((&both.clone(), &Wrote::new()), || both);
        let done = done.expect("a state");
        assert!(!done.changes[0].is_the_turns());
        assert!(!done.changes[0].is_new() && done.changes.len() == 1);
    }

    /// What somebody changed between two calls stays, whatever a later one did to
    /// the file: it wrote it again, or gave it or its folder another name. So does
    /// what they changed in a file that the turn had made, and a file that they made
    /// themselves. One that a later call deleted is as it was before the turn: their
    /// change is gone already. And one that they only opened goes back.
    #[test]
    fn what_somebody_changed_between_two_calls_stays() {
        let place = Place::plain("between");
        for path in [
            "a", "b", "deleted", "named", "opened", "src/a", "src/b", "turns",
        ] {
            place.write(path, "before\n");
        }
        let mut copies = place.copies();
        let mut calls = Calls::begin(&place, &mut copies);
        let at = |path: &str| place.project().join(path);
        for path in ["last", "made", "made too"] {
            calls.writes(path, "the turn's\n");
        }
        calls.runs(|| {
            for path in ["a", "turns"] {
                place.write(path, "the turn's\n");
            }
        });
        for path in ["a", "b", "deleted", "made", "named", "new", "src/a"] {
            place.write(path, "mine\n");
        }
        place.permit("opened", 0o644);
        calls.writes("a", "mine too\n");
        calls.runs(|| {
            for path in ["b", "made", "made too", "new", "opened"] {
                place.write(path, "mine too\n");
            }
            place.write("turns", "the turn's again\n");
            place.remove("deleted");
            fs::rename(at("named"), at("other")).expect("renamed");
            fs::rename(at("src"), at("lib")).expect("renamed");
        });
        place.write("last", "mine\n");
        let done = calls.ends();
        let not: Vec<_> = (done.changes.iter().filter(|change| !change.is_the_turns()))
            .map(|change| change.path.as_str())
            .collect();
        assert_eq!(not, ["lib/a"]);
        let back = undo(&place, &mut copies, &done);
        let left = |path: &str, why| (path.to_owned(), why);
        assert_eq!(
            back.left,
            [
                left("a", Stays::ChangedMeanwhile),
                left("b", Stays::ChangedMeanwhile),
                left("last", Stays::ChangedMeanwhile),
                left("lib/a", Stays::NotTheTurns),
                left("made", Stays::ChangedMeanwhile),
                left("new", Stays::ChangedMeanwhile),
                left("other", Stays::ChangedMeanwhile),
            ]
        );
        let all = place.all("project");
        for path in ["a", "b", "made", "new"] {
            assert_eq!(all[path].1, b"mine too\n", "{path}");
        }
        for path in ["last", "lib/a", "other"] {
            assert_eq!(all[path].1, b"mine\n", "{path}");
        }
        for path in ["deleted", "named", "opened", "src/a", "src/b", "turns"] {
            assert_eq!(all[path].1, b"before\n", "{path}");
        }
        assert!(!all.contains_key("lib/b") && !all.contains_key("made too"));
        // It holds for that turn alone.
        let next = turn(&mut copies, || place.write("a", "the next turn's\n"));
        assert_eq!(undo(&place, &mut copies, &next).back, named(&["a"]));
    }

    /// Of the files that go back, a turn says which changed while a command ran: a
    /// person may have saved them then. So it does of one that an `edit` wrote as well,
    /// before that or after it. It is not said of one that nothing but `edit`s changed,
    /// nor of one that is gone, which loses nothing by it.
    #[test]
    fn a_turn_says_which_files_a_command_may_have_changed() {
        let place = Place::plain("command");
        for path in ["before", "edited", "gone", "mine", "ran", "since"] {
            place.write(path, "before\n");
        }
        let mut copies = place.copies();
        let mut calls = Calls::begin(&place, &mut copies);
        place.write("mine", "mine\n");
        for path in ["edited", "new", "since"] {
            calls.writes(path, "after\n");
        }
        calls.runs(|| {
            for path in ["before", "made", "ran", "since"] {
                place.write(path, "while it ran\n");
            }
            place.remove("gone");
        });
        for path in ["before", "edited", "made", "new"] {
            calls.writes(path, "after it\n");
        }
        let done = calls.ends();
        let said = done.changes.iter().filter(|change| change.by_command);
        let said: Vec<&str> = said.map(|change| change.path.as_str()).collect();
        assert_eq!(said, ["before", "made", "ran", "since"]);
        assert_eq!(done.changes.len(), 8);
    }

    /// Where a turn left the project on another branch, every file stays, and that is
    /// said: what differs there is the branch's. So it is at a commit on no branch. A
    /// commit on the same branch stays, and the files go back: one on top of the one
    /// before, one made anew, an older one after a reset, and the project's first. So
    /// they do on a branch that the turn made itself, with a commit or without one.
    #[test]
    fn a_turn_that_went_to_another_branch_leaves_the_files_there() {
        let place = Place::repository("elsewhere");
        place.write("a", "one\n");
        place.commit();
        place.git(&["branch", "other"]);
        for text in ["two\n", "three\n"] {
            place.write("a", text);
            place.commit();
        }
        let mut copies = place.copies();
        for moves in [
            &["commit", "-q", "--allow-empty", "-m", "on top"][..],
            &["commit", "-q", "--amend", "--allow-empty", "-m", "anew"],
            &["reset", "-q", "--hard", "HEAD~2"],
        ] {
            let before = place.all("project");
            let done = turn(&mut copies, || {
                place.git(moves);
                place.write("a", &format!("{moves:?}\n"));
            });
            assert!(done.commit.is_some());
            let ahead = copies.ahead(&done).expect("it would go back");
            assert_eq!(ahead.by_command, named(&["a"]), "a command did it");
            assert_eq!(undo(&place, &mut copies, &done).back, named(&["a"]));
            assert_eq!(place.all("project"), before, "{moves:?}");
        }
        for (moves, why) in [
            (&["checkout", "-q", "other"][..], Some("other")),
            (&["checkout", "-q", "--detach", "HEAD@{1}"][..], None),
        ] {
            place.git(&["checkout", "-q", "--", "."]);
            let done = turn(&mut copies, || {
                place.git(moves);
                place.write("new", &format!("{moves:?}\n"));
            });
            assert!(done.changes.iter().all(|change| !change.by_command));
            let why = NoState::Elsewhere(why.map(str::to_owned));
            assert_eq!(copies.ahead(&done), Err(why.clone()));
            let (before, into) = (place.all("project"), place.0.join("undone"));
            assert_eq!(copies.undo(&done, false, &into), Err(why));
            assert_eq!(place.all("project"), before, "{moves:?}");
            assert!(!into.exists());
        }
        for (branch, commits) in [("feature", true), ("without", false)] {
            let before = place.all("project");
            let done = turn(&mut copies, || {
                place.git(&["checkout", "-q", "-b", branch]);
                place.write("a", &format!("{branch}\n"));
                if commits {
                    place.commit();
                }
            });
            assert_eq!(done.commit.is_some(), commits);
            assert_eq!(
                copies.ahead(&done).expect("it goes").by_command,
                named(&["a"])
            );
            assert_eq!(undo(&place, &mut copies, &done).back, named(&["a"]));
            assert_eq!(place.all("project"), before, "{branch}");
        }
        let place = Place::repository("first");
        place.write("a", "one\n");
        let mut copies = place.copies();
        let done = turn(&mut copies, || {
            place.write("a", "two\n");
            place.commit();
        });
        assert!(done.commit.is_some());
        assert_eq!(undo(&place, &mut copies, &done).back, named(&["a"]));
    }

    /// A branch that was not there as the turn began can hold the work of others all the
    /// same: a colleague's that was fetched and is checked out for the first time, or one
    /// from an older commit. Every file stays there, also where the turn commits on it. A
    /// new branch on top of the commit that the turn began at is the turn's own.
    #[test]
    fn a_new_branch_with_the_work_of_others_leaves_the_files_there() {
        let place = Place::repository("theirs");
        let older = |text: &str| {
            place.write("a", text);
            place.git(&["add", "-A"]);
            place.git_at(long_ago().0, &["commit", "-q", "-m", text]);
        };
        older("one\n");
        place.git(&["tag", "old"]);
        older("a colleague's\n");
        place.git(&["update-ref", "refs/remotes/origin/theirs", "HEAD"]);
        place.git(&["reset", "-q", "--hard", "old"]);
        older("two\n");
        place.git(&["tag", "now"]);
        let mut copies = place.copies();
        for (from, commits, own) in [
            ("origin/theirs", false, false),
            ("origin/theirs", true, false),
            ("old", false, false),
            ("old", true, false),
            ("now", true, true),
        ] {
            let done = turn(&mut copies, || {
                place.git(&["checkout", "-q", "-b", "new", from]);
                if commits {
                    place.write("a", "the turn's\n");
                    place.commit();
                }
            });
            let ahead = copies.ahead(&done);
            if own {
                assert_eq!(ahead.expect("it goes back").by_command, named(&["a"]));
            } else {
                let why = NoState::Elsewhere(Some("new".to_owned()));
                assert_eq!(ahead, Err(why), "{from} {commits}");
            }
            place.git(&["checkout", "-q", "-"]);
            place.git(&["branch", "-q", "-D", "new"]);
        }
        // One that was there is not the turn's, though it began at the same commit.
        place.git(&["branch", "there"]);
        let done = turn(&mut copies, || {
            place.git(&["checkout", "-q", "there"]);
            place.write("a", "the turn's\n");
            place.commit();
        });
        let why = NoState::Elsewhere(Some("there".to_owned()));
        assert_eq!(copies.ahead(&done), Err(why));
    }

    /// Before an undo it can be asked what it would do, and nothing is done by that.
    /// Of the files that a command may not have changed alone, a person can want that
    /// they stay. The others go back then.
    #[test]
    fn what_an_undo_would_do_is_known_before_it() {
        let place = Place::repository("ahead");
        place.write(".gitignore", ".env\n");
        for path in [".env", "edited", "gone", "ran", "since"] {
            place.write(path, "before\n");
        }
        let mut copies = place.copies();
        let changes = |wrote: &[&str], copies: &mut Copies| {
            copies.begin().expect("a state");
            let from = SystemTime::now();
            for path in [".env", "edited", "made", "ran", "since"] {
                place.write(path, "after\n");
            }
            place.remove("gone");
            let call = (from, SystemTime::now());
            let wrote = left(&place, wrote);
            copies.end((&[call], &wrote), Vec::new).expect("a state")
        };
        let done = changes(&[".env", "edited"], &mut copies);
        place.write("since", "mine\n");
        let after = place.all("project");
        let ahead = copies.ahead(&done).expect("some would go back");
        let left = [
            (".env".to_owned(), Stays::Ignored),
            ("since".to_owned(), Stays::ChangedSince),
        ];
        assert_eq!((ahead.goes, ahead.left), (true, left.to_vec()));
        assert_eq!(ahead.by_command, named(&["made", "ran"]));
        assert_eq!(place.all("project"), after);
        let back = copies.undo(&done, true, &place.0.join("undone"));
        let back = back.expect("some go back");
        assert_eq!(back.back, named(&["edited", "gone"]));
        let stay = |path: &str| (path.to_owned(), Stays::AsAsked);
        assert_eq!(back.left[1..3], ["made", "ran"].map(stay));
        for path in ["made", "ran"] {
            assert_eq!(place.all("project")[path].1, b"after\n");
        }
        // What the turn did not change is no file of its that stays.
        copies.begin().expect("a state");
        place.write("ran", "mine\n");
        let done = copies.end((&[long_ago()], &Wrote::new()), Vec::new);
        let done = done.expect("a state");
        assert_eq!(copies.ahead(&done), Ok(Ahead::default()));
        assert_eq!(undo(&place, &mut copies, &done).left.len(), 1);
    }

    /// A turn that did not wait for the first copy cannot be taken back, and that is
    /// said. The next one can. Why there is no copy at all is said before that.
    #[test]
    fn a_turn_that_did_not_wait_for_the_copy_cannot_go_back() {
        let place = Place::plain("late");
        place.write("a", "one\n");
        let mut copies = place.copies();
        let late = |copies: &mut Copies| {
            let _ = copies.begin();
            copies.too_late();
            place.write("a", "two\n");
            copies.end((&[long_ago()], &Wrote::new()), Vec::new)
        };
        assert_eq!(late(&mut copies), Err(NoState::Late));
        let done = turn(&mut copies, || place.write("a", "three\n"));
        assert_eq!(undo(&place, &mut copies, &done).back, named(&["a"]));
        assert_eq!(place.all("project")["a"].1, b"two\n");
        copies.most.0 = 0;
        assert_eq!(late(&mut copies), Err(NoState::TooLarge(1)));
    }

    /// A git of the copies does not start while another program is being started: one
    /// that runs on could hold what it reads and writes open.
    #[test]
    fn a_git_of_the_copies_waits_until_another_program_has_started() {
        let place = Place::plain("one");
        let copies = place.copies();
        let over = std::sync::atomic::AtomicBool::new(false);
        let (begins, begun) = std::sync::mpsc::channel();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                isolation::one_at_a_time(|| {
                    begins.send(()).expect("the test waits");
                    std::thread::sleep(Duration::from_millis(80));
                    over.store(true, std::sync::atomic::Ordering::SeqCst);
                });
            });
            begun.recv().expect("the first one starts");
            copies.git(&["version"]).run(b"").expect("git runs");
            assert!(over.load(std::sync::atomic::Ordering::SeqCst));
        });
    }

    /// A program in git's place, which does what `script` says first.
    fn stand_in(place: &Place, script: &str) -> &'static str {
        let at = place.0.join("git");
        let script = format!("#!/bin/sh\n{script}\nexec git \"$@\"\n");
        // Another program writes it. Linux runs no file that is open for writing, and
        // a test beside this one can hold what this program opens.
        let writes = "printf '%s' \"$1\" > \"$0\" && chmod 755 \"$0\"";
        let written = Command::new("sh")
            .args(["-c", writes])
            .arg(&at)
            .arg(script)
            .status();
        assert!(written.expect("sh runs").success());
        String::leak(at.to_string_lossy().into_owned())
    }

    /// What a file was is there whole before it takes its place. Where a disk has no room
    /// for one of them, all of them stay as they are, and nothing is left behind, also
    /// where git does not say that it could not write it. Here no file may get longer
    /// than 4 KB, or 8: `ulimit` counts in blocks of either size. A file that somebody
    /// saves meanwhile stays, and the others go back.
    #[test]
    fn where_one_text_cannot_be_written_no_file_is_touched() {
        let place = Place::repository("no-room");
        let long = "a line of the file, as it was\n".repeat(4_000);
        place.write("a", "one\n");
        place.write("long", &long);
        let mut copies = place.copies();
        let done = turn(&mut copies, || {
            place.write("a", "two\n");
            place.write("long", "short\n");
            place.write("new", "new\n");
        });
        let writes = |does: &str| {
            let does = format!("case \" $* \" in *\" checkout-index \"*) {does} ;; esac");
            stand_in(&place, &does)
        };
        let full = "ulimit -f 8; trap '' XFSZ;";
        let (before, into) = (place.all("project"), place.0.join("undone"));
        for says in ["", "git \"$@\"; exit 0"] {
            copies.program = writes(&format!("{full} {says}"));
            let said = copies.undo(&done, false, &into);
            let why = "long could not be written, maybe because the disk is full";
            assert_eq!(said, Err(NoState::Failed(why.to_owned())));
            assert_eq!(place.all("project"), before);
            assert!(!into.exists());
        }
        copies.program = writes("git \"$@\" && echo mine > a; exit 0");
        let back = copies.undo(&done, false, &into).expect("two go back");
        assert_eq!(back.back, named(&["long", "new"]));
        assert_eq!(back.left, [("a".to_owned(), Stays::ChangedSince)]);
        let all = place.all("project");
        assert_eq!(
            (&*all["a"].1, &*all["long"].1),
            (&b"mine\n"[..], long.as_bytes())
        );
        assert!(!all.contains_key("new"));
    }

    /// A file comes back where the turn left a folder that has nothing in it.
    #[test]
    fn a_file_comes_back_where_an_empty_folder_stands() {
        let place = Place::plain("empty");
        place.write("a", "one\n");
        let mut copies = place.copies();
        let done = turn(&mut copies, || {
            place.remove("a");
            fs::create_dir_all(place.project().join("a/deep")).expect("a folder");
        });
        assert_eq!(undo(&place, &mut copies, &done).back, named(&["a"]));
        assert_eq!(place.all("project")["a"].1, b"one\n");
    }

    /// One that cannot take its place stays as it is, and is named, and so does one that
    /// cannot be deleted. The others go back. Where none does, that is said of all, and
    /// there is no folder of copies.
    #[test]
    fn a_file_in_a_folder_that_takes_none_stays() {
        let place = Place::plain("shut");
        for path in ["a", "shut/b"] {
            place.write(path, "one\n");
        }
        let mut copies = place.copies();
        let done = turn(&mut copies, || {
            for path in ["a", "shut/b", "shut/new"] {
                place.write(path, "two\n");
            }
        });
        place.permit("shut", 0o555);
        // To root every folder is open.
        let open = fs::write(place.project().join("shut/probe"), "").is_ok();
        if !open {
            let back = undo(&place, &mut copies, &done);
            assert_eq!(back.back, named(&["a"]));
            let stays = |path: &str| (path.to_owned(), Stays::Unwritable);
            assert_eq!(back.left, ["shut/b", "shut/new"].map(stays));
            assert_eq!(place.all("project")["shut/b"].1, b"two\n");
            place.permit("shut", 0o755);
            let done = turn(&mut copies, || place.write("shut/b", "three\n"));
            place.permit("shut", 0o555);
            let into = place.0.join("none");
            let Err(NoState::Failed(why)) = copies.undo(&done, false, &into) else {
                panic!("it went back");
            };
            assert!(why.starts_with("shut/b: "), "{why}");
            assert!(!into.exists());
        }
        place.permit("shut", 0o755);
    }

    /// A call that did not wait can delete files while they are copied. git stops at
    /// one that is gone, and is not started once for each of them.
    #[test]
    fn files_that_go_while_they_are_copied_cost_no_git_each() {
        let place = Place::plain("vanish");
        place.write("there", "one\n");
        let runs = place.0.join("runs");
        let counted = stand_in(&place, &format!("echo >> '{}'", runs.display()));
        let mut copies = place.copies();
        copies.begin().expect("a state");
        copies.program = counted;
        let gone: Vec<String> = (0..200).map(|n| format!("gone/{n}")).collect();
        let mut paths: Vec<&str> = gone.iter().map(String::as_str).collect();
        paths.push("there");
        let blobs = copies.hashed(&paths).expect("the names");
        assert_eq!((blobs.len(), blobs.iter().flatten().count()), (201, 1));
        copies.add(paths).expect("the one that is there");
        let runs = fs::read_to_string(runs).expect("the runs");
        assert_eq!(runs.lines().count(), 4);
    }

    /// The stores go that a session left which was killed, and nothing else in the
    /// folder does: not the ones of a session that lives, not one that is just being
    /// made, and nothing with another name, as a trial of an earlier day had it.
    #[test]
    fn the_stores_that_nobody_holds_are_swept() {
        let place = Place::plain("swept");
        place.write("a", "0\n");
        let recording = place.0.join("recording");
        let others = [
            "files",
            "undo-5.git",
            "undo-copies-.git",
            "undo-copies-5",
            "undo-copies-5x.git",
        ];
        let dead = ["undo-copies-5.git", "undo-copies-5-2.git"];
        for name in others.iter().chain(&dead) {
            fs::create_dir_all(recording.join(name).join("objects")).expect("a folder");
        }
        fs::create_dir_all(recording.join("undo-copies-4.git")).expect("an empty one");
        fs::write(recording.join("undo-copies-6.git"), "a file\n").expect("a file");
        let there = || {
            let entries = fs::read_dir(&recording).expect("the folder").flatten();
            let names = entries.map(|entry| entry.file_name().to_string_lossy().into_owned());
            names.collect::<BTreeSet<String>>()
        };
        let mut copies = Copies::new(&store_in(&recording, 7), &place.project());
        copies.most.3 = BLOCK;
        turn(&mut copies, || place.write("a", "1\n"));
        sweep(&recording);
        let mut left: BTreeSet<String> = named(&others).into_iter().collect();
        left.extend(named(&["undo-copies-4.git", "undo-copies-6.git"]));
        let mut with_its_own = left.clone();
        with_its_own.extend(named(&["undo-copies-7.git", "undo-copies-7-2.git"]));
        assert_eq!(there(), with_its_own);
        // As its program ends, whatever ended it. Here that is a moment later: a
        // program that another test starts has what this one holds until it runs.
        drop(copies);
        for _ in 0..1_000 {
            sweep(&recording);
            if there() == left {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(there(), left);
        sweep(&place.0.join("no such folder"));
    }

    /// A person was asked about a call that writes a file, and saved that file
    /// meanwhile. An undo gives them back what they saved: over a file that was there,
    /// in a new one, in one that git ignores, and where the turn had written it before.
    /// Then it holds that text too, as they saved it. Where they saved nothing, the file
    /// is as it was before the turn. Without their yes it stays, as it always has.
    #[test]
    fn what_a_person_saved_while_they_were_asked_goes_back() {
        let place = Place::repository("asked");
        place.write(".gitignore", "env\n");
        for path in ["there", "twice", "left", "unasked", "env"] {
            place.write(path, "before\n");
        }
        let mut copies = place.copies();
        let mut calls = Calls::begin(&place, &mut copies);
        calls.may_write("there", Some("mine\n"), "the model's\n");
        calls.may_write("new", Some("mine\n"), "the model's\n");
        calls.may_write("env", Some("mine\n"), "the model's\n");
        calls.writes("twice", "the model's\n");
        calls.may_write("twice", Some("the model's\nmine\n"), "the model's, again\n");
        calls.writes("left", "the model's\n");
        calls.may_write("left", None, "the model's, again\n");
        place.write("unasked", "mine\n");
        calls.writes("unasked", "the model's\n");
        let done = calls.ends();
        // Their own lines are not the turn's.
        let lines = |path: &str| {
            let mut changes = done.changes.iter();
            changes.find(|change| change.path == path)?.lines
        };
        assert_eq!(
            [lines("there"), lines("twice")],
            [Some((1, 1)), Some((1, 2))]
        );
        let back = undo(&place, &mut copies, &done);
        assert_eq!(back.back, named(&["env", "left", "new", "there", "twice"]));
        let meanwhile = ("unasked".to_owned(), Stays::ChangedMeanwhile);
        assert_eq!(back.left, [meanwhile]);
        let holds =
            |path: &str| fs::read_to_string(place.project().join(path)).expect("it is there");
        for path in ["there", "new", "env"] {
            assert_eq!(holds(path), "mine\n", "{path}");
        }
        assert_eq!(holds("twice"), "the model's\nmine\n");
        assert_eq!(holds("left"), "before\n");
        assert_eq!(holds("unasked"), "the model's\n");
    }

    /// Linux can give the number of a file that is gone to a new one. What a person made
    /// while they were asked goes back all the same, though the state has two files with
    /// one number then, and a command gives the old one another name.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn a_new_file_with_the_number_of_an_old_one_is_another() {
        let place = Place::repository("number");
        place.write("old", "once\n");
        std::thread::sleep(BEFORE * 4);
        let mut copies = place.copies();
        let mut calls = Calls::begin(&place, &mut copies);
        calls.writes("old", "the model's\n");
        std::thread::sleep(BEFORE * 2);
        place.write("yours", "mine\n");
        let at = |path: &str| place.project().join(path);
        let yours = Looked::at(&at("yours")).expect("a file").stat;
        let one_number = |calls: &mut Calls| {
            let Some(Ok(began)) = &mut calls.copies.began else {
                panic!("no state");
            };
            let old = Arc::make_mut(&mut began.files).get_mut("old");
            let old = &mut old.expect("a file").stat;
            *old = old.numbered_as(yours);
        };
        one_number(&mut calls);
        calls.may_write("yours", None, "the model's\n");
        one_number(&mut calls);
        calls.runs(|| fs::rename(at("old"), at("renamed")).expect("renamed"));
        let done = calls.ends();
        let back = undo(&place, &mut copies, &done);
        let all = named(&["old", "renamed", "yours"]);
        assert_eq!((back.back, back.left), (all, Vec::new()));
        assert_eq!(place.all("project")["yours"].1, b"mine\n");
    }

    /// Nor is a person's new file the one that an edit had left, once a command has put
    /// another in the place of that one.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn a_new_file_with_the_number_that_an_edit_left_is_another() {
        let place = Place::repository("number-left");
        place.write("ours", "before\n");
        let mut copies = place.copies();
        let mut calls = Calls::begin(&place, &mut copies);
        calls.writes("ours", "the model's\n");
        let at = |path: &str| place.project().join(path);
        calls.runs(|| {
            place.write("beside", "the model's, and a command's\n");
            fs::rename(at("beside"), at("ours")).expect("renamed");
        });
        std::thread::sleep(BEFORE * 2);
        place.write("yours", "mine\n");
        let yours = Looked::at(&at("yours")).expect("a file").stat;
        let left = calls.wrote.get_mut("ours").expect("an edit wrote it");
        *left = left.numbered_as(yours);
        std::thread::sleep(BEFORE * 2);
        calls.runs(|| place.write("yours", "mine\nand a command's\n"));
        let done = calls.ends();
        let back = undo(&place, &mut copies, &done);
        assert_eq!(back.back, named(&["ours"]));
        let meanwhile = ("yours".to_owned(), Stays::ChangedMeanwhile);
        assert_eq!(back.left, [meanwhile]);
    }

    /// A file that the turn moved into the project from somewhere else is not
    /// deleted: it is held nowhere else. One that the turn gave another name
    /// within the project is, and stands under its first name again.
    #[test]
    fn a_file_that_the_turn_did_not_make_is_not_deleted() {
        let place = Place::repository("older");
        place.write("name.rs", "code\n");
        place.write(".gitignore", ".env\n");
        place.write(".env", "a secret\n");
        fs::write(place.0.join("photo"), "the only one\n").expect("a file");
        std::thread::sleep(BEFORE * 4);
        let mut copies = place.copies();
        let done = turn(&mut copies, || {
            let at = |path: &str| place.project().join(path);
            fs::rename(place.0.join("photo"), at("photo")).expect("moved");
            fs::rename(at("name.rs"), at("other.rs")).expect("renamed");
            fs::write(at("other.rs"), "other code\n").expect("a file");
            // Ignored until now, so nobody took a copy of it.
            place.write(".gitignore", "");
            place.write(".env", "another secret\n");
        });
        let back = undo(&place, &mut copies, &done);
        let older = |path: &str| (path.to_owned(), Stays::Older);
        assert_eq!(back.left, [".env", "photo"].map(older));
        assert_eq!(back.back, named(&[".gitignore", "name.rs", "other.rs"]));
        let there: Vec<String> = place.all("project").into_keys().collect();
        assert_eq!(there, named(&[".env", ".gitignore", "name.rs", "photo"]));
    }

    /// An `edit` puts another file in the place of the one that it changes, and that
    /// one has an inode and a time of creation of its own. Where the first one came from
    /// is known all the same, however often it was edited, and whatever name a command
    /// gave it before that or since. One that the turn moved into the project stays. One
    /// that it unpacked or renamed goes back.
    #[test]
    fn where_a_file_came_from_is_known_after_it_was_edited() {
        for edits in [1, 2, 3] {
            let place = Place::repository("edited");
            for path in ["renamed", "edited", "both"] {
                place.write(path, "code\n");
            }
            fs::write(place.0.join("photo"), "the only one\n").expect("a file");
            std::thread::sleep(BEFORE * 4);
            let mut copies = place.copies();
            let at = |path: &str| place.project().join(path);
            let moves = |from: &str, to: &str| fs::rename(at(from), at(to)).expect("moved");
            let mut calls = Calls::begin(&place, &mut copies);
            calls.runs(|| {
                fs::rename(place.0.join("photo"), at("photo")).expect("moved");
                moves("renamed", "renamed-1");
                place.write("made", "made\n");
                place.write("unpacked", "unpacked\n");
                (fs::File::open(at("unpacked")))
                    .and_then(|file| file.set_modified(long_ago().0))
                    .expect("a file");
            });
            let all = ["both", "edited", "made", "photo", "renamed-1", "unpacked"];
            for n in 0..edits {
                for path in all {
                    calls.writes(path, &format!("edit {n}\n"));
                }
            }
            calls.runs(|| {
                for path in all {
                    moves(path, &format!("{path}-2"));
                }
            });
            calls.writes("both-2", "the last edit\n");
            calls.runs(|| moves("both-2", "both-3"));
            let done = calls.ends();
            let back = undo(&place, &mut copies, &done);
            assert_eq!(back.left, [("photo-2".to_owned(), Stays::Older)], "{edits}");
            let there: Vec<String> = place.all("project").into_keys().collect();
            assert_eq!(there, named(&["both", "edited", "photo-2", "renamed"]));
            // It holds for that turn alone: this file of the same name is the turn's.
            place.remove("photo-2");
            let next = turn(&mut copies, || place.write("photo", "another one\n"));
            assert_eq!(undo(&place, &mut copies, &next).back, named(&["photo"]));
        }
    }

    /// The text that a `write` puts beside a file, until it takes its place, is no file
    /// of the project's. A state does not have it, and nothing is said of it, whether it
    /// stands there as the turn begins or as it ends. An undo does nothing to it.
    #[test]
    fn what_a_write_puts_beside_a_file_is_no_file_of_the_project() {
        for kind in ["repository", "plain"] {
            let place = if kind == "plain" {
                Place::plain("a-write")
            } else {
                Place::repository("a-write")
            };
            let (first, second) = ("src/.diet-0123456789ab~", ".diet-ba9876543210~");
            // A person's own git may ignore every name that ends so.
            place.write(".gitignore", "!*~\n");
            place.write("src/a", "one\n");
            place.write(first, "half of it");
            let mut copies = place.copies();
            let done = turn(&mut copies, || {
                place.remove(first);
                place.write(second, "half of another");
                place.write("src/a", "two\n");
                place.write(".diet-notes~", "a person's own\n");
            });
            let names = done.changes.iter().map(|change| change.path.as_str());
            assert_eq!(names.collect::<Vec<_>>(), [".diet-notes~", "src/a"]);
            let back = undo(&place, &mut copies, &done);
            assert_eq!(
                (back.back, back.left),
                (named(&[".diet-notes~", "src/a"]), Vec::new())
            );
            let there: Vec<String> = place.all("project").into_keys().collect();
            let all = named(&[second, ".gitignore", "src", "src/a"]);
            assert_eq!(there, all, "{kind}");
        }
    }

    /// What a turn unpacks goes away again, whatever times it was packed with.
    #[test]
    fn what_a_turn_unpacked_is_deleted() {
        let place = Place::plain("unpacked");
        place.write("a", "one\n");
        std::thread::sleep(BEFORE * 4);
        let mut copies = place.copies();
        let done = turn(&mut copies, || {
            place.write("lib/b", "two\n");
            fs::File::open(place.project().join("lib/b"))
                .and_then(|file| file.set_modified(long_ago().0))
                .expect("a file");
        });
        let back = undo(&place, &mut copies, &done);
        assert_eq!((back.back, back.left), (named(&["lib/b"]), Vec::new()));
    }

    /// A file in a folder that the turn gave another name goes back under its
    /// first name, and is not there twice. Where it cannot, it stays where it
    /// is: it is nowhere else.
    #[test]
    fn a_folder_with_another_name_goes_back_under_its_first() {
        let place = Place::plain("renamed");
        place.write("src/a", "one\n");
        place.write("src/deep/b", "one\n");
        for path in ["src/a", "src/deep/b"] {
            fs::File::open(place.project().join(path))
                .and_then(|file| file.set_modified(long_ago().0))
                .expect("a file");
        }
        std::thread::sleep(BEFORE * 4);
        let before = place.all("project");
        let mut copies = place.copies();
        let rename = || {
            let at = |path: &str| place.project().join(path);
            fs::rename(at("src"), at("lib")).expect("renamed");
        };
        let done = turn(&mut copies, rename);
        let back = undo(&place, &mut copies, &done);
        assert_eq!((back.back.len(), back.left.len()), (4, 0));
        assert_eq!(place.all("project"), before);
        let done = turn(&mut copies, rename);
        place.write("src", "mine\n");
        let back = undo(&place, &mut copies, &done);
        assert_eq!((back.back.len(), back.left.len()), (0, 4), "{back:?}");
        assert_eq!(place.all("project")["lib/deep/b"].1, b"one\n");
    }

    /// Where the file system takes two spellings of a name for one, a file that
    /// the turn spells in another way is one file, and goes back whole.
    #[test]
    fn a_name_in_another_spelling_is_one_file() {
        let place = Place::repository("spelling");
        place.write("Read.me", "one\n");
        place.write("Folder/a", "one\n");
        place.commit();
        place.git(&["config", "core.ignorecase", "false"]);
        let before = place.all("project");
        let mut copies = place.copies();
        let done = turn(&mut copies, || {
            let at = |path: &str| place.project().join(path);
            fs::rename(at("Read.me"), at("READ.ME")).expect("renamed");
            fs::rename(at("Folder"), at("folder")).expect("renamed");
        });
        assert_eq!(done.changes.len(), 4, "{done:?}");
        let back = undo(&place, &mut copies, &done);
        assert_eq!(back.left, []);
        assert_eq!(place.all("project"), before);
    }

    /// What git ignores is not looked at, and a file that the turn makes git
    /// ignore is not taken for one that is gone.
    #[test]
    fn what_git_ignores_is_not_looked_at() {
        let place = Place::repository("ignored");
        place.write(".gitignore", "out\n");
        place.write("log.txt", "one\n");
        let mut copies = place.copies();
        let done = turn(&mut copies, || {
            place.write("out/a", "built\n");
            place.write(".gitignore", "out\nlog.txt\n");
        });
        let paths: Vec<&str> = done.changes.iter().map(|c| c.path.as_str()).collect();
        assert_eq!(paths, [".gitignore"]);
        let done = turn(&mut copies, || place.write("log.txt", "two\n"));
        assert_eq!(done.changes.len(), 1, "it is still looked at");
        undo(&place, &mut copies, &done);
        assert_eq!(place.all("project")["log.txt"].1, b"one\n");
    }

    /// One turn after another goes back, the last one first.
    #[test]
    fn two_turns_go_back_one_after_the_other() {
        let place = Place::plain("two");
        place.write("a", "one\n");
        let mut copies = place.copies();
        let first = turn(&mut copies, || {
            place.write("a", "two\n");
            place.write("b", "of the first\n");
        });
        let (between, mine) = (place.all("project"), "mine\n");
        let second = turn(&mut copies, || {
            place.write("a", "three\n");
            place.remove("b");
            place.write("c", "of the second\n");
        });
        undo(&place, &mut copies, &second);
        assert_eq!(place.all("project"), between);
        place.write("d", mine);
        let back = undo(&place, &mut copies, &first);
        assert_eq!((back.back.len(), back.left.len()), (2, 0));
        let all = place.all("project");
        assert_eq!(
            all.keys().map(String::as_str).collect::<Vec<_>>(),
            ["a", "d"]
        );
        assert_eq!(all["a"].1, b"one\n");
    }

    /// Where something stands that the turn did not leave there, a file does
    /// not go back over it: not a file in a new folder, not one that git
    /// ignores, and not what a link leads to.
    #[test]
    fn nothing_is_put_over_what_the_turn_did_not_leave() {
        let place = Place::repository("over");
        place.write(".gitignore", "*.ignored\n");
        for path in ["a", "b", "c/deep", "d/deep", "goes"] {
            place.write(path, "before\n");
        }
        fs::create_dir_all(place.0.join("elsewhere")).expect("a folder");
        let mut copies = place.copies();
        let done = turn(&mut copies, || {
            for path in ["a", "b", "c", "d", "goes"] {
                place.remove(path);
            }
        });
        place.write("a/mine", "mine\n");
        place.write("b/mine.ignored", "mine\n");
        symlink("../elsewhere", place.project().join("c")).expect("a link");
        place.write("d", "mine\n");
        let before = place.all("project");
        let back = undo(&place, &mut copies, &done);
        let over = |path: &str| (path.to_owned(), Stays::InTheWay);
        assert_eq!(back.back, named(&["goes"]));
        assert_eq!(back.left, ["a", "b", "c/deep", "d/deep"].map(over));
        let mut now = place.all("project");
        assert!(now.remove("goes").is_some());
        assert_eq!(now, before);
        assert!(place.all("elsewhere").is_empty());
    }

    /// The bytes of a file that the project's repository holds are not copied,
    /// and one that its filter or its line endings would change is.
    #[test]
    fn what_the_repository_holds_is_not_copied() {
        let place = Place::repository("borrowed");
        place.write(".gitattributes", "*.crlf text\n");
        for n in 0..=MANY.0 {
            place.write(&format!("kept/{n}.txt"), &format!("file {n}\n"));
        }
        place.write("lines.crlf", "one\r\ntwo\r\n");
        place.commit();
        place.write("open.txt", "not committed\n");
        // A file that is a moment old is read again at the next state.
        for path in [".gitattributes", "lines.crlf", "open.txt"] {
            fs::File::open(place.project().join(path))
                .and_then(|file| file.set_modified(long_ago().0))
                .expect("a file");
        }
        let own = place.repositorys_own();
        let mut copies = place.copies();
        let done = turn(&mut copies, || {
            place.remove("kept");
            place.write("lines.crlf", "one\n");
        });
        let held = copies
            .git(&[
                "cat-file",
                "--batch-all-objects",
                "--batch-check=%(objecttype)",
            ])
            .run(b"")
            .expect("the store");
        let held = String::from_utf8_lossy(&held.stdout);
        // The two files, and the one line that the turn wrote.
        assert_eq!(held.lines().filter(|kind| *kind == "blob").count(), 3);
        let back = undo(&place, &mut copies, &done);
        assert_eq!(back.back.len(), MANY.0 + 2);
        assert_eq!(place.all("project")["kept/7.txt"].1, b"file 7\n");
        assert_eq!(place.all("project")["lines.crlf"].1, b"one\r\ntwo\r\n");
        assert_eq!(place.repositorys_own(), own);
    }

    /// What the repository held and has lost since does not go back. The rest
    /// does.
    #[test]
    fn a_copy_that_is_gone_keeps_one_file_from_going_back() {
        let place = Place::repository("lost");
        for n in 0..=MANY.0 {
            place.write(&format!("kept/{n}.txt"), &format!("file {n}\n"));
        }
        place.commit();
        place.write("open.txt", "not committed\n");
        let mut copies = place.copies();
        let done = turn(&mut copies, || {
            place.write("kept/7.txt", "another\n");
            place.write("open.txt", "another\n");
        });
        fs::remove_dir_all(place.project().join(".git/objects")).expect("the objects");
        let back = undo(&place, &mut copies, &done);
        assert_eq!(back.back, named(&["open.txt"]));
        assert_eq!(back.left, [("kept/7.txt".to_owned(), Stays::NoCopy)]);
    }

    /// A file too large to copy, and one that cannot be read, keep no other
    /// from being looked at. An undo leaves them, and says so of one that is gone.
    #[test]
    fn a_file_with_no_copy_stays() {
        let place = Place::plain("large");
        let large = |name: &str, more: u64| {
            fs::File::create(place.project().join(name))
                .and_then(|file| file.set_len(SNAPSHOT_MAX_BYTES + more))
                .expect("a large file");
        };
        large("large", 1);
        large("taken", 1);
        for path in ["closed", "shut"] {
            place.write(path, "nobody reads it\n");
            place.permit(path, 0o000);
        }
        // Root reads all the same.
        let read = fs::read(place.project().join("shut")).is_ok();
        place.write("a", "one\n");
        let mut copies = place.copies();
        let done = turn(&mut copies, || {
            large("large", 2);
            large("made", 1);
            place.remove("taken");
            place.remove("shut");
            place.write("a", "two\n");
        });
        let back = undo(&place, &mut copies, &done);
        let left = |path: &str| (path.to_owned(), Stays::NoCopy);
        let mut stay = vec!["large", "made", "shut", "taken"];
        stay.retain(|path| !(read && *path == "shut"));
        assert_eq!(back.left, stay.into_iter().map(left).collect::<Vec<_>>());
        assert_eq!(back.back, named(if read { &["a", "shut"] } else { &["a"] }));
        place.permit("closed", 0o600);
    }

    /// A project folder within a repository: its own files, by the rules of the
    /// whole repository. And a commit that the turn made stays.
    #[test]
    fn a_folder_of_a_repository_is_a_project_too() {
        let place = Place::repository("within");
        place.write(".gitignore", "ignored\n");
        place.write("package/a", "one\n");
        place.write("elsewhere", "one\n");
        place.commit();
        let mut copies = Copies::new(&place.0.join("store"), &place.project().join("package"));
        let done = turn(&mut copies, || {
            place.write("package/a", "two\n");
            place.write("package/ignored", "two\n");
            place.write("elsewhere", "two\n");
            place.commit();
        });
        let paths: Vec<&str> = done.changes.iter().map(|c| c.path.as_str()).collect();
        assert_eq!(paths, ["a"]);
        let head = git_reading(&place.project(), &["rev-parse", "HEAD"]).expect("it runs");
        assert_eq!(done.commit, Some(line(&head)));
        undo(&place, &mut copies, &done);
        assert_eq!(place.all("project")["package/a"].1, b"one\n");
        assert_eq!(place.all("project")["elsewhere"].1, b"two\n");
    }

    /// A name may hold a quote, a line break or a letter that is not ASCII.
    #[test]
    fn any_name_goes_back() {
        let place = Place::repository("names");
        let names = [
            "a\nb",
            "a*",
            "\"quoted\"",
            "sp ace",
            "back\\slash",
            "é",
            "-dash",
            "tab\t",
        ];
        for name in names {
            place.write(name, "before\n");
        }
        for n in 0..MANY.0 {
            place.write(&format!("more/{n}"), &format!("{n}\n"));
        }
        let mut copies = place.copies();
        let before = place.all("project");
        copies.begin().expect("a state");
        let packs = fs::read_dir(place.0.join("store/objects/pack")).into_iter();
        let packs = packs.flatten().flatten().map(|file| file.path());
        let packs = packs.filter(|file| file.extension().is_some_and(|end| end == "pack"));
        assert_eq!(
            packs.count(),
            usize::from(copies.packs),
            "many files, one pack"
        );
        let done = turn(&mut copies, || {
            for name in names {
                place.write(name, &format!("after {name}\n"));
            }
        });
        let all: Vec<&Change> = done.changes.iter().collect();
        let one: Vec<&Change> = all.iter().copied().filter(|c| c.path == "a*").collect();
        let given = copies.lines(&done, &one).expect("the lines");
        assert!(given["a*"].contains("+after a*"), "{given:?}");
        let given = copies.lines(&done, &all).expect("the lines");
        assert_eq!(given.len(), names.len());
        assert!(given.iter().all(|(name, lines)| {
            let first = name.lines().next().unwrap_or_default();
            lines.contains(&format!("+after {first}"))
        }));
        let back = undo(&place, &mut copies, &done);
        assert_eq!((back.back.len(), back.left.len()), (names.len(), 0));
        assert_eq!(place.all("project"), before);
    }

    /// Where the states cannot be taken, that is said, and nothing is looked at
    /// again: with no git, with too many files, and with too much to copy.
    #[test]
    fn where_no_state_is_taken_that_is_said() {
        let place = Place::plain("without");
        for n in 0..4 {
            place.write(&format!("{n}"), "0123456789");
        }
        let mut copies = place.copies();
        copies.program = "no-such-git";
        assert_eq!(copies.begin(), Err(NoState::NoGit));
        for (most, files) in [((3, 9, 99), 4), ((9, 3, 99), 4), ((9, 9, 39), 4)] {
            let _ = fs::remove_dir_all(place.0.join("store"));
            let mut copies = place.copies();
            (copies.most.0, copies.most.1, copies.most.2) = most;
            assert_eq!(copies.begin(), Err(NoState::TooLarge(files)));
            place.remove("0");
            assert_eq!(copies.begin(), Err(NoState::TooLarge(files)));
            let ended = copies.end((&[], &Wrote::new()), Vec::new);
            assert_eq!(ended, Err(NoState::TooLarge(files)));
            assert!(!place.0.join("store").exists());
            place.write("0", "0123456789");
        }
        // A state that is too much to copy later on takes the earlier turns
        // nothing.
        let _ = fs::remove_dir_all(place.0.join("store"));
        let mut copies = place.copies();
        copies.most = (99, 6, 99, MOST_KEPT);
        let done = turn(&mut copies, || place.write("0", "1"));
        for n in 10..20 {
            place.write(&format!("{n}"), "0");
        }
        assert!(matches!(copies.begin(), Err(NoState::TooLarge(_))));
        let back = undo(&place, &mut copies, &done);
        assert_eq!(back.back, named(&["0"]));
        // And with the log in the project, there is none.
        let mut copies = Copies::new(&place.project().join("store"), &place.project());
        assert!(matches!(copies.begin(), Err(NoState::Failed(_))));
        assert_eq!(place.all("project").len(), 14);
    }

    /// A file that stays, since what it was cannot come back, keeps another
    /// from going back over it.
    #[test]
    fn a_file_that_stays_is_in_the_way_of_another() {
        let place = Place::plain("chain");
        place.write("a", "one\n");
        place.write("place", "two\n");
        let mut copies = place.copies();
        let done = turn(&mut copies, || {
            let at = |path: &str| place.project().join(path);
            place.remove("place");
            fs::create_dir_all(at("place")).expect("a folder");
            fs::rename(at("a"), at("place/a")).expect("moved");
        });
        place.write("a/mine", "mine\n");
        let before = place.all("project");
        let back = undo(&place, &mut copies, &done);
        let over = |path: &str| (path.to_owned(), Stays::InTheWay);
        assert_eq!(
            (back.back, back.left),
            (Vec::new(), ["a", "place", "place/a"].map(over).to_vec())
        );
        assert_eq!(place.all("project"), before);
    }
}
