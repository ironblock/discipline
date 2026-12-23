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
//! UTF-8. A file over [`SNAPSHOT_MAX_BYTES`] is looked at and not copied. A file
//! that is not looked at does not go back. It is named all the same when an
//! `edit` or a `write` of the turn wrote it, as those say which file they write
//! ([`Stays::Ignored`], [`Stays::Outside`]).
//!
//! **What goes back:** a file that the turn changed, and that still is as the
//! turn left it. Every other file stays, and is named with why ([`Stays`]). A
//! person's own work must not be lost by an undo, and a person works on the
//! same files while the model does. So a file counts as the turn's only when
//! it was last changed while one of the turn's calls ran, by the times that
//! the file system keeps, and while no command of the person's own did.
//!
//! **What an undo takes away is not lost.** Nothing says who wrote a file while
//! a long command ran. So the store stays beside the log once an undo has put
//! a file back or taken one away, with a tree of the files as they were until
//! then ([`Back::as_left`]): `git --git-dir=STORE show TREE:PATH` prints a file
//! of it. A store that no undo used goes with its session ([`Copies::close`]).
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
use super::tool_loop::{GIT_FREE_CONFIG, git_reading};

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

/// When something ran: from when to when.
pub type Span = (SystemTime, SystemTime);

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
#[cfg(unix)]
fn permissions(meta: &std::fs::Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt as _;
    meta.permissions().mode() & 0o7777
}

/// How many names lead to a file.
#[cfg(unix)]
fn links(meta: &std::fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt as _;
    meta.nlink()
}

/// The same where there are none (the wasm build, which runs no turn).
#[cfg(not(unix))]
fn permissions(_: &std::fs::Metadata) -> u32 {
    0
}

#[cfg(not(unix))]
fn links(_: &std::fs::Metadata) -> u64 {
    1
}

/// Gives the file at `at` these permission bits.
#[cfg(unix)]
fn permit(at: &Path, permissions: u32) {
    use std::os::unix::fs::PermissionsExt as _;
    let _ = std::fs::set_permissions(at, std::fs::Permissions::from_mode(permissions));
}

#[cfg(not(unix))]
fn permit(_: &Path, _: u32) {}

/// The state of the project's files at one time.
#[derive(Debug, Clone)]
struct State {
    tree: String,
    files: Arc<BTreeMap<String, Looked>>,
    /// The commit that the project was at, in a repository that has one.
    commit: Option<String>,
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
    /// The commit that the project was at before, and the one after it, when
    /// they are not the same. An undo leaves it there.
    pub commit: Option<(Option<String>, Option<String>)>,
    /// The trees that hold the files as they were before the turn, and after.
    trees: (String, String),
}

/// What an undo did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Back {
    /// The files that are as they were before the turn.
    pub back: Vec<String>,
    /// The ones that stay as they are, and why.
    pub left: Vec<(String, Stays)>,
    /// Where a file went back or away: the tree that holds each as the turn had
    /// left it, in the store in use.
    pub as_left: Option<String>,
}

/// The session's copies of the project's files.
#[derive(Debug)]
pub struct Copies {
    /// The session's own git directory, and the one that it used before that.
    store: PathBuf,
    before: PathBuf,
    /// Whether the one before is there.
    two: bool,
    /// How many bytes the one in use has taken in.
    kept: u64,
    project: PathBuf,
    /// Where the project's repository keeps its objects, when it is in one.
    borrowed: Option<PathBuf>,
    /// The program that git is.
    program: &'static str,
    /// Each file as the last state that was taken has it.
    files: Arc<BTreeMap<String, Looked>>,
    /// The state that the running turn began with, or why there is none.
    began: Option<Result<State, NoState>>,
    /// Whether the store is there.
    opened: bool,
    /// Whether this git writes many files into one pack.
    packs: bool,
    /// Why no state is taken any more in this session.
    given_up: Option<NoState>,
    /// Each store that holds what an undo has taken away.
    used: BTreeSet<PathBuf>,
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
            store: store.to_path_buf(),
            before,
            two: false,
            kept: 0,
            project: project.to_path_buf(),
            borrowed: None,
            program: "git",
            files: Arc::default(),
            began: None,
            opened: false,
            packs: false,
            given_up: None,
            used: BTreeSet::new(),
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
        said
    }

    /// What the turn changed that [`Self::begin`] saw begin: `calls` says when
    /// each of its calls ran, and `wrote` names each file that an `edit` or a
    /// `write` of them wrote, from the project folder or whole. `theirs` says when a
    /// command of the person's did, and is asked once the state after the turn is
    /// taken, since one can run then.
    ///
    /// # Errors
    ///
    /// Why it cannot be said.
    pub fn end(
        &mut self,
        (calls, wrote): (&[Span], &BTreeSet<String>),
        theirs: impl FnOnce() -> Vec<Span>,
    ) -> Result<Turn, NoState> {
        let began = self
            .began
            .take()
            .ok_or_else(|| NoState::Failed("the turn's beginning was not seen".to_owned()))??;
        let ended = self.take()?;
        let theirs = theirs();
        let mut changes = self.differences(&began, &ended)?;
        let before: BTreeMap<(u64, u64), (&String, Stat)> = began
            .files
            .iter()
            .map(|(path, file)| (file.stat.inode(), (path, file.stat)))
            .collect();
        for change in &mut changes {
            let known = change
                .is
                .as_ref()
                .filter(|_| change.was.is_none())
                .and_then(|is| before.get(&is.looked.stat.inode()));
            change.moved_from = known
                .filter(|(path, _)| !ended.files.contains_key(*path))
                .map(|(path, _)| (*path).clone());
            let known = known.map(|(_, stat)| *stat);
            change.stays = judged(change, (calls, &theirs), (began.at, known));
        }
        self.count_lines(&began.tree, &ended.tree, &mut changes)?;
        changes.extend(self.unseen(wrote, [&began, &ended]));
        changes.sort_by(|a, b| a.path.cmp(&b.path));
        let commit = (began.commit != ended.commit).then_some((began.commit, ended.commit));
        Ok(Turn {
            changes,
            commit,
            trees: (began.tree, ended.tree),
        })
    }

    /// Each file that a call `wrote` and that none of `states` has, though it is
    /// there.
    fn unseen(&self, wrote: &BTreeSet<String>, states: [&State; 2]) -> Vec<Change> {
        // It may be one of theirs under another spelling of its name.
        let has = |state: &State, path: &str, is: &Looked| {
            state.files.contains_key(path)
                || (state.files.values()).any(|file| file.stat.inode() == is.stat.inode())
        };
        let mut out = Vec::new();
        for path in wrote {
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

    /// Puts the files back that `turn` changed, each that still is as the turn
    /// left it.
    ///
    /// # Errors
    ///
    /// What kept every file from going back. None has changed then.
    pub fn undo(&mut self, turn: &Turn) -> Result<Back, NoState> {
        let mut out = Back::default();
        let mut chosen: Vec<&Change> = Vec::new();
        let (unseen, changes): (Vec<&Change>, Vec<&Change>) =
            turn.changes.iter().partition(|change| change.is_unseen());
        out.left.extend(unseen.iter().filter_map(|change| {
            Looked::at(&self.project.join(&change.path))?;
            Some((change.path.clone(), change.stays?))
        }));
        for (change, now) in changes.iter().zip(self.now(&changes)?) {
            match now {
                Now::AsBefore => {}
                Now::Else => out.left.push((change.path.clone(), Stays::ChangedSince)),
                Now::AsLeft => match change.stays {
                    Some(why) => out.left.push((change.path.clone(), why)),
                    None => chosen.push(change),
                },
            }
        }
        let readable = self.readable(&chosen)?;
        chosen.retain(|change| {
            let was = change.was.as_ref().and_then(|was| was.blob.as_ref());
            let copied = was.is_none_or(|(_, blob)| readable.contains(blob));
            if !copied {
                out.left.push((change.path.clone(), Stays::NoCopy));
            }
            copied
        });
        out.left.extend(
            without_what_is_in_the_way(&self.project, &mut chosen)
                .into_iter()
                .map(|path| (path, Stays::InTheWay)),
        );
        if !chosen.is_empty() {
            self.used.insert(self.store.clone());
            let (as_left, failed) = self.put_back(&chosen)?;
            out.as_left = Some(as_left);
            for change in &chosen {
                if failed.contains(&change.path) {
                    out.left.push((change.path.clone(), Stays::Unwritable));
                } else {
                    out.back.push(change.path.clone());
                }
            }
        }
        out.left.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(out)
    }

    /// Deletes each store that holds nothing that an undo has taken away:
    /// nothing can go back after it.
    pub fn close(&self) {
        for store in [&self.store, &self.before] {
            if !self.used.contains(store) {
                let _ = std::fs::remove_dir_all(store);
            }
        }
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
        if !self.opened {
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
        if !whole && self.kept > 0 && self.kept + more > self.most.3 {
            return self.anew();
        }
        self.add(changed)?;
        self.kept += more;
        let tree = self.tree(&self.index())?;
        let commit = git_reading(&self.project, &["rev-parse", "-q", "--verify", "HEAD"])
            .filter(|said| said.status.success())
            .map(|said| line(&said));
        self.files = Arc::clone(&files);
        Ok(State {
            tree,
            files,
            commit,
            at,
        })
    }

    /// Takes the state whole into the other store, since the one in use is full.
    /// What the other held goes: the copies of the oldest turns.
    fn anew(&mut self) -> Result<State, NoState> {
        let kept = self.kept;
        std::mem::swap(&mut self.store, &mut self.before);
        let _ = std::fs::remove_dir_all(&self.store);
        self.used.remove(&self.store);
        (self.two, self.kept, self.opened) = (true, 0, false);
        let taken = self.taken(true);
        if let Err(why) = &taken {
            // The turns so far go back still, from the store that is full.
            let _ = std::fs::remove_dir_all(&self.store);
            std::mem::swap(&mut self.store, &mut self.before);
            (self.two, self.kept, self.opened) = (false, kept, true);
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
            (whole(&self.project), self.store.parent().and_then(whole))
            && beside.starts_with(project)
        {
            // The log is written while a turn runs, and would be the turn's.
            let why = "the session's own log is kept in the project folder";
            return Err(NoState::Failed(why.to_owned()));
        }
        let said = Command::new(self.program).arg("--version").output();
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
        self.git(&init).run(b"")?;
        let info = self.store.join("info");
        std::fs::create_dir_all(&info)
            .and_then(|()| std::fs::write(info.join("attributes"), ATTRIBUTES))
            .map_err(|why| NoState::Failed(format!("{}: {why}", info.display())))?;
        self.opened = true;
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
            paths.retain(|path| Some(*path) != stopped);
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
        }
        Ok(out)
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
                moved_from: None,
                stays: None,
            };
            out.insert(path.to_owned(), change);
        }
        // The ones that no tree holds.
        let large = |state: &State, path: &String| {
            state
                .files
                .get(path)
                .filter(|file| file.kind == Kind::Large)
                .cloned()
        };
        for path in from.files.keys().chain(to.files.keys()) {
            let (was, is) = (large(from, path), large(to, path));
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

    /// How each of `changes`' files stands now.
    fn now(&self, changes: &[&Change]) -> Result<Vec<Now>, NoState> {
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

    /// Writes what each of `changes` was, or deletes what was not there. Gives the
    /// tree that holds each as it was until now, and names the ones that could not
    /// be written. git looks once more whether a file is as the index has it, and
    /// touches none when one of them is not.
    fn put_back(&self, changes: &[&Change]) -> Result<(String, BTreeSet<String>), NoState> {
        let standing: Vec<&str> = changes
            .iter()
            .filter(|change| change.is.is_some())
            .map(|change| change.path.as_str())
            .collect();
        // A file whose times alone have changed is entered with the new ones.
        self.add(standing)?;
        let tree = self.tree(&self.index())?;
        let next = self.store.join("next");
        std::fs::copy(self.index(), &next)
            .map_err(|why| NoState::Failed(format!("{}: {why}", next.display())))?;
        let entries: Vec<String> = changes
            .iter()
            .map(
                |change| match change.was.as_ref().and_then(|was| was.blob.as_ref()) {
                    Some((mode, blob)) => format!("{mode} {blob}\t{}", change.path),
                    None => format!("0 {}\t{}", "0".repeat(tree.len()), change.path),
                },
            )
            .collect();
        let entries: Vec<&str> = entries.iter().map(String::as_str).collect();
        self.git(&["update-index", "-z", "--index-info"])
            .indexed(&next)
            .given(&entries)?;
        let next = self.tree(&next)?;
        let put = self
            .git(&["read-tree", "-m", "-u"])
            .argument(&tree)
            .argument(&next)
            .borrowing()
            .run(b"");
        // git knows of no permission but the one to run a file.
        for change in changes {
            let Some(was) = change.was.as_ref().map(|was| &was.looked) else {
                continue;
            };
            let at = self.project.join(&change.path);
            if let Some(is) = Looked::at(&at)
                && (was.kind, is.kind) == (Kind::File, Kind::File)
                && was.permissions != is.permissions
            {
                permit(&at, was.permissions);
            }
        }
        let Err(why) = put else {
            return Ok((tree, BTreeSet::new()));
        };
        let failed: BTreeSet<String> = changes
            .iter()
            .zip(self.now(changes)?)
            .filter(|(_, now)| *now != Now::AsBefore)
            .map(|(change, _)| change.path.clone())
            .collect();
        if failed.len() == changes.len() {
            return Err(why);
        }
        Ok((tree, failed))
    }

    /// The index of the last state that was taken.
    fn index(&self) -> PathBuf {
        self.store.join("index")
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
            .env("GIT_DIR", &self.store)
            .env("GIT_INDEX_FILE", self.index())
            .current_dir(&self.project)
            .args(GIT_FREE_CONFIG)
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
        let before = (self.copies.two).then(|| self.copies.before.join("objects"));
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
        let mut child = self
            .command
            .args(&self.arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|why| failed(&why))?;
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

/// Why `change`'s file stays at an undo, as far as that is known when the turn
/// has ended. `calls` and `theirs` say when the turn's calls ran and when the
/// person's own commands did. The turn began at `began`, and `known` is how the
/// same file stood then under another name, when it did.
fn judged(
    change: &Change,
    (calls, theirs): (&[Span], &[Span]),
    (began, known): (SystemTime, Option<Stat>),
) -> Option<Stays> {
    // Of a file that is gone nothing says who took it. To put it back loses
    // nothing.
    let is = change.is.as_ref()?;
    let stat = &is.looked.stat;
    let while_one_ran = |spans: &[Span]| {
        let mut stamps = stat.stamps().into_iter();
        stamps.any(|at| spans.iter().any(|(from, to)| ran(at, *from, *to)))
    };
    // In a folder that was given another name a file keeps its times.
    if known != Some(*stat) && (!while_one_ran(calls) || while_one_ran(theirs)) {
        return Some(Stays::NotTheTurns);
    }
    if is.blob.is_none() || change.was.as_ref().is_some_and(|was| was.blob.is_none()) {
        return Some(Stays::NoCopy);
    }
    // Moved here from a place that is not looked at. One that a turn unpacks
    // can say that it was made and last changed at one time long ago.
    let older = change.was.is_none()
        && known.is_none()
        && is.looked.created.is_some_and(|made| {
            made + BEFORE < began
                && made.duration_since(SystemTime::UNIX_EPOCH).ok() != Some(stat.stamps()[0])
        });
    older.then_some(Stays::Older)
}

/// The paths of `files` that are a second name for a file that is there under
/// another: where the file system holds two spellings of a name for one, the
/// listing can have both. The one on the disk is no second name.
fn second_names(project: &Path, files: &BTreeMap<String, Looked>) -> Vec<String> {
    let mut names: BTreeMap<(u64, u64), Vec<&String>> = BTreeMap::new();
    for (path, file) in files {
        if !file.linked {
            names.entry(file.stat.inode()).or_default().push(path);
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
            let done = Command::new("git")
                .args(["-c", "user.name=a", "-c", "user.email=a@example.com"])
                .args(arguments)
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
        /// its permissions, and its bytes or where it leads.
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
                        fs::read(&at).expect("a file")
                    };
                    let mode = meta.permissions().mode() & 0o7777;
                    let path = at.strip_prefix(&root).expect("under it");
                    out.insert(path.to_string_lossy().into_owned(), (mode, bytes));
                }
            }
            out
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
            .end((&[(from, SystemTime::now())], &BTreeSet::new()), Vec::new)
            .expect("a state")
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
            let back = copies.undo(&done).expect("the files go back");
            assert_eq!(place.all("project"), before, "{kind}");
            assert!(back.left.is_empty(), "{kind}: {back:?}");
            assert_eq!(back.back.len(), done.changes.len(), "{kind}");
            assert_eq!(own.then(|| place.repositorys_own()), repository, "{kind}");
            // Another turn after it goes on from there.
            let again = turn(&mut copies, || disturb(&place));
            assert_eq!(again.changes.len(), done.changes.len(), "{kind}");
            copies.undo(&again).expect("the files go back");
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

    /// What the turn had left can be read from the store after an undo, and the
    /// store of a session with no undo goes with it.
    #[test]
    fn what_an_undo_takes_away_is_not_lost() {
        let place = Place::plain("kept");
        place.write("a", "one\n");
        let mut copies = place.copies();
        let done = turn(&mut copies, || place.write("a", "two\n"));
        let back = copies.undo(&done).expect("the file goes back");
        copies.close();
        let store = place.0.join("store");
        let as_left = back.as_left.expect("a tree");
        let said = Command::new("git")
            .arg(format!("--git-dir={}", store.display()))
            .args(["show", &format!("{as_left}:a")])
            .output()
            .expect("git runs");
        assert_eq!(String::from_utf8_lossy(&said.stdout), "two\n", "{said:?}");
        let _ = fs::remove_dir_all(&store);
        let mut copies = place.copies();
        turn(&mut copies, || place.write("a", "three\n"));
        copies.close();
        assert!(!store.exists());
    }

    /// Where a store is full, the other one begins with every file, and the copies
    /// of the oldest turns go. The turns since go back: also one that began in one
    /// store and ended in the other, and a file that nobody had changed since the
    /// session began, which git ignores by now. At the end the store stays that
    /// holds what an undo took away.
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
        let mut goes = |turn: Turn| copies.undo(&turn).expect("it can be said");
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
        assert_eq!(stores(), [true, false]);

        let _ = fs::remove_dir_all(place.0.join("store"));
        // Git ignores `b` from the beginning now, so there are two files.
        let mut copies = place.copies();
        copies.most.3 = 3 * BLOCK;
        turn(&mut copies, || place.write("a", "of the first\n"));
        let second = turn(&mut copies, || place.write("a", "of the second\n"));
        assert_eq!(stores(), [true, true]);
        copies.undo(&second).expect("the file goes back");
        copies.close();
        assert_eq!(stores(), [false, true]);
    }

    /// Where every file together is too much by the time that a store is full, no
    /// more states are taken, and that is said. The turns so far go back still.
    #[test]
    fn a_project_that_grew_too_large_keeps_the_copies_that_it_has() {
        let place = Place::plain("grew");
        place.write("0", "0123456789");
        let mut copies = place.copies();
        copies.most = (99, 99, 30, 3 * BLOCK);
        let first = turn(&mut copies, || place.write("1", "0123456789"));
        let second = turn(&mut copies, || place.write("2", "0123456789"));
        copies.begin().expect("nothing is new");
        place.write("3", "0123456789");
        let too_large = NoState::TooLarge(4);
        let ended = copies.end((&[], &BTreeSet::new()), Vec::new);
        assert_eq!(ended, Err(too_large.clone()));
        place.remove("3");
        assert_eq!(copies.begin(), Err(too_large));
        assert!(!place.0.join("store-2").exists());
        for (turn, left) in [(second, 2), (first, 1)] {
            assert_eq!(copies.undo(&turn).expect("it goes back").back.len(), 1);
            assert_eq!(place.all("project").len(), left);
        }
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
            let wrote = paths.iter().map(|path| (*path).to_owned()).collect();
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
        let back = copies.undo(&done).expect("one goes back");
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
        let back = copies.undo(&done).expect("the files go back");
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
        let done = copies.end((&[long_ago()], &BTreeSet::new()), Vec::new);
        let done = done.expect("a state");
        let turns: Vec<&str> = done
            .changes
            .iter()
            .filter(|change| change.is_the_turns())
            .map(|change| change.path.as_str())
            .collect();
        // Nothing says who took a file away, and it loses nothing to come back.
        assert_eq!(turns, ["taken"]);
        let back = copies.undo(&done).expect("the files go back");
        let not = |path: &str| (path.to_owned(), Stays::NotTheTurns);
        assert_eq!(back.left, ["a", "notes"].map(not));
        assert_eq!(back.back, named(&["taken"]));
        assert_eq!(place.all("project").len(), 3);
        // With no call at all, nothing is the turn's.
        copies.begin().expect("a state");
        place.write("notes", "more\n");
        let done = copies.end((&[], &BTreeSet::new()), Vec::new);
        let done = done.expect("a state");
        assert!(!done.changes[0].is_the_turns());
        // Nor is what a command of the person's may have changed.
        copies.begin().expect("a state");
        let from = SystemTime::now();
        place.write("notes", "and more\n");
        let both = vec![(from, SystemTime::now())];
        let done = copies.end((&both.clone(), &BTreeSet::new()), || both);
        let done = done.expect("a state");
        assert!(!done.changes[0].is_the_turns());
        assert!(!done.changes[0].is_new() && done.changes.len() == 1);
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
        let back = copies.undo(&done).expect("the files go back");
        let older = |path: &str| (path.to_owned(), Stays::Older);
        assert_eq!(back.left, [".env", "photo"].map(older));
        assert_eq!(back.back, named(&[".gitignore", "name.rs", "other.rs"]));
        let there: Vec<String> = place.all("project").into_keys().collect();
        assert_eq!(there, named(&[".env", ".gitignore", "name.rs", "photo"]));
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
        let back = copies.undo(&done).expect("the files go back");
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
        let back = copies.undo(&done).expect("the files go back");
        assert_eq!((back.back.len(), back.left.len()), (4, 0));
        assert_eq!(place.all("project"), before);
        let done = turn(&mut copies, rename);
        place.write("src", "mine\n");
        let back = copies.undo(&done).expect("the files go back");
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
        let back = copies.undo(&done).expect("the files go back");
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
        copies.undo(&done).expect("the files go back");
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
        copies.undo(&second).expect("the files go back");
        assert_eq!(place.all("project"), between);
        place.write("d", mine);
        let back = copies.undo(&first).expect("the files go back");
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
        let back = copies.undo(&done).expect("one goes back");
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
        let back = copies.undo(&done).expect("the files go back");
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
        let back = copies.undo(&done).expect("one goes back");
        assert_eq!(back.back, named(&["open.txt"]));
        assert_eq!(back.left, [("kept/7.txt".to_owned(), Stays::NoCopy)]);
    }

    /// A file too large to copy, and one that cannot be read, keep no other
    /// from being looked at. An undo leaves them.
    #[test]
    fn a_file_with_no_copy_stays() {
        let place = Place::plain("large");
        let large = |name: &str, more: u64| {
            fs::File::create(place.project().join(name))
                .and_then(|file| file.set_len(SNAPSHOT_MAX_BYTES + more))
                .expect("a large file");
        };
        large("large", 1);
        place.write("closed", "nobody reads it\n");
        place.permit("closed", 0o000);
        place.write("a", "one\n");
        let mut copies = place.copies();
        let done = turn(&mut copies, || {
            large("large", 2);
            large("made", 1);
            place.write("a", "two\n");
        });
        let back = copies.undo(&done).expect("the files go back");
        let left = |path: &str| (path.to_owned(), Stays::NoCopy);
        assert_eq!(back.left, ["large", "made"].map(left));
        assert_eq!(back.back, named(&["a"]));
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
        let (was, is) = done.commit.clone().expect("the commit moved");
        assert!(was.is_some() && is.is_some() && was != is);
        copies.undo(&done).expect("the files go back");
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
        let back = copies.undo(&done).expect("the files go back");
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
            let ended = copies.end((&[], &BTreeSet::new()), Vec::new);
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
        let back = copies.undo(&done).expect("the file goes back");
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
        let back = copies.undo(&done).expect("nothing goes back");
        let over = |path: &str| (path.to_owned(), Stays::InTheWay);
        assert_eq!(
            (back.back, back.left),
            (Vec::new(), ["a", "place", "place/a"].map(over).to_vec())
        );
        assert_eq!(place.all("project"), before);
    }
}
