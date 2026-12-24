//! What a person means by the letters they type after `@` in the ask box: the
//! project's files and folders whose path is like them, the best first
//! (`GET /paths`).
//!
//! The files are the ones the project's own ignore rules leave
//! ([`super::standard::project_files`]), and the folders are the ones that
//! hold them. The whole project is read at once and kept, since each letter
//! asks again. It is read on a thread of its own, since a large one on a slow
//! disk takes longer than a person waits for a letter: an answer waits a
//! moment for the reading, and then holds what the one before it read, or
//! says that there is none yet.

use std::cmp::Reverse;
use std::collections::HashSet;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::slash::unseen;
use crate::client::vocabulary;

/// The most paths one answer holds.
pub const MOST: usize = 50;

/// How long a reading is kept before a letter begins the next one: over the
/// letters of one name, and not much longer, since a session writes files.
const KEPT: Duration = Duration::from_secs(5);

/// How long an answer waits for a reading.
const PATIENCE: Duration = Duration::from_secs(1);

/// What a reading listed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listed {
    /// The project's files, each by its path from the project's folder.
    pub files: Vec<String>,
    /// Whether it did not list them all.
    pub cut: bool,
}

/// What one answer holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    /// The paths, best first.
    pub paths: Vec<String>,
    /// Why files may be missing from them.
    pub missing: Option<Missing>,
}

vocabulary! {
    /// Why files may be missing from an answer.
    Missing {
        /// The first reading still goes on.
        Reading => "reading",
        /// The last reading did not list every file.
        Cut => "cut",
    }
}

/// The project's files and folders, as last read.
#[derive(Debug, Default)]
pub struct Paths {
    held: Mutex<Held>,
    read: Condvar,
}

#[derive(Debug, Default)]
struct Held {
    paths: Vec<Named>,
    cut: bool,
    /// When the last reading ended; `None` before the first, and after one
    /// that failed.
    at: Option<Instant>,
    failed: Option<String>,
    /// Whether one goes on now.
    reading: bool,
}

/// One path from the project's folder, a folder's with a slash at its end.
#[derive(Debug)]
struct Named {
    /// As it is on the disk.
    path: String,
    /// The same in lower case, as it is matched.
    lowered: String,
    /// Where its own name begins in `lowered`.
    name: usize,
}

impl Named {
    fn new(path: &str) -> Self {
        let lowered = path.to_lowercase();
        let name = lowered
            .strip_suffix('/')
            .unwrap_or(&lowered)
            .rfind('/')
            .map_or(0, |slash| slash + 1);
        Self {
            path: path.to_owned(),
            lowered,
            name,
        }
    }

    /// How well this path is like `typed`, in lower case: every letter of
    /// it, in their order. More is better: letters that stand together over
    /// letters that do not, and either in the path's own name over anywhere
    /// in the path.
    fn like(&self, typed: &str) -> Option<u8> {
        let name = &self.lowered[self.name..];
        [
            self.lowered.contains(typed),
            in_order(name, typed),
            name.contains(typed),
        ]
        .iter()
        .rposition(|like| *like)
        .map_or_else(
            || in_order(&self.lowered, typed).then_some(0),
            |rank| u8::try_from(rank + 1).ok(),
        )
    }
}

/// Whether `text` holds every letter of `typed`, in their order.
fn in_order(text: &str, typed: &str) -> bool {
    let mut letters = text.chars();
    typed.chars().all(|typed| letters.any(|held| held == typed))
}

impl Paths {
    /// The paths like what a person `typed`, the best [`MOST`] of them, best
    /// first: by how well they are like it, then the shorter one. `typed` is
    /// one text in each form that a name may be stored in: a file that a Mac
    /// app named holds an accent as a letter of its own.
    ///
    /// `read` lists the project's files. It runs on a thread of its own when
    /// none were read yet, or a while ago. The letter that begins a reading
    /// waits for it, for [`PATIENCE`], and so does each one before the first
    /// reading ends. Any other is answered from the reading before.
    ///
    /// # Errors
    ///
    /// What `read` said when it could not. Nothing is kept then.
    pub fn like(
        self: &Arc<Self>,
        typed: &[String],
        read: impl FnOnce() -> Result<Listed, String> + Send + 'static,
    ) -> Result<Found, String> {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        let due = !held.reading && held.at.is_none_or(|at| at.elapsed() >= KEPT);
        if due {
            held.reading = true;
            let paths = Arc::clone(self);
            let begun = std::thread::Builder::new()
                .name("diet-paths".to_owned())
                .spawn(move || paths.hold(read()));
            if let Err(why) = begun {
                held.reading = false;
                held.failed = Some(why.to_string());
            }
        }
        if due || held.at.is_none() {
            let goes_on = |held: &mut Held| held.reading;
            let waited = self.read.wait_timeout_while(held, PATIENCE, goes_on);
            held = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
        if let Some(why) = &held.failed {
            return Err(why.clone());
        }
        Ok(Found {
            paths: best(&held.paths, typed),
            missing: match (held.at, held.cut) {
                (None, _) => Some(Missing::Reading),
                (Some(_), true) => Some(Missing::Cut),
                (Some(_), false) => None,
            },
        })
    }

    /// Hold what a reading came to, in place of the one before. A file whose
    /// name holds a character that does not show is left out: the name goes
    /// into a message, and a person must see all of what they send.
    fn hold(&self, read: Result<Listed, String>) {
        let read = read.map(|mut listed| {
            listed.files.retain(|file| unseen(file).is_none());
            (with_folders(&listed.files), listed.cut)
        });
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        *held = match read {
            Ok((paths, cut)) => Held {
                paths,
                cut,
                at: Some(Instant::now()),
                ..Held::default()
            },
            Err(why) => Held {
                failed: Some(why),
                ..Held::default()
            },
        };
        drop(held);
        self.read.notify_all();
    }
}

/// The best [`MOST`] of `paths` for what was `typed`, best first.
fn best(paths: &[Named], typed: &[String]) -> Vec<String> {
    let typed: Vec<String> = typed.iter().map(|form| form.to_lowercase()).collect();
    let mut found: Vec<_> = paths
        .iter()
        .filter_map(|path| {
            let like = typed.iter().filter_map(|form| path.like(form)).max()?;
            Some((Reverse(like), path.path.len(), &path.path))
        })
        .collect();
    if found.len() > MOST {
        found.select_nth_unstable(MOST);
        found.truncate(MOST);
    }
    found.sort_unstable();
    found.into_iter().map(|(.., path)| path.clone()).collect()
}

/// `files`, and every folder that holds one of them.
fn with_folders(files: &[String]) -> Vec<Named> {
    let mut folders: HashSet<&str> = HashSet::new();
    for file in files {
        let mut within = file.as_str();
        // Up from the file, to the first folder another file already named.
        while let Some((above, _)) = within.rsplit_once('/') {
            if !folders.insert(&file[..=above.len()]) {
                break;
            }
            within = above;
        }
    }
    files
        .iter()
        .map(String::as_str)
        .chain(folders)
        .map(Named::new)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Found, Listed, MOST, Missing, Paths};
    use std::sync::Arc;
    use std::sync::mpsc::channel;

    fn listed(files: &[&str]) -> Listed {
        Listed {
            files: files.iter().map(|file| (*file).to_owned()).collect(),
            cut: false,
        }
    }

    /// `typed`, as the page sends it.
    fn typed(text: &str) -> Vec<String> {
        vec![text.to_owned()]
    }

    /// What `typed` finds among `files`, which were read before.
    fn found_among(files: &[&str], typed: &[String]) -> Vec<String> {
        let paths = Arc::new(Paths::default());
        paths.hold(Ok(listed(files)));
        let found = paths.like(typed, || panic!("they were read"));
        found.expect("the files are read").paths
    }

    /// What `text` finds among `files`.
    fn found(files: &[&str], text: &str) -> Vec<String> {
        found_among(files, &typed(text))
    }

    /// What `ask` is answered once a reading has ended. An answer waits a
    /// second for it, and a busy machine can take longer.
    fn answered(ask: impl Fn() -> Result<Found, String>) -> Found {
        loop {
            let found = ask().expect("it is read");
            if found.missing != Some(Missing::Reading) {
                return found;
            }
        }
    }

    /// Letters match in their order, whatever stands between them and in
    /// either case. A path whose own name holds them comes before one that
    /// holds them only in its folders, and of two alike the shorter comes
    /// first.
    #[test]
    fn the_letters_match_in_their_order_and_a_files_own_name_comes_first() {
        let files = [
            "serve/readme.md",
            "src/drive/serve.rs",
            "src/ui/Observer.tsx",
            "src/s/e/r/v/e.rs",
            "docs/evres.md",
        ];
        assert_eq!(
            found(&files, "Serve"),
            [
                "serve/",
                "src/drive/serve.rs",
                "src/ui/Observer.tsx",
                "serve/readme.md",
                "src/s/e/r/v/e.rs",
            ]
        );
        assert_eq!(found(&files, "ui/obs"), ["src/ui/Observer.tsx"]);
        assert!(found(&files, "zz").is_empty());
    }

    /// Every folder that holds a file is offered, once, with a slash at its
    /// end. With nothing typed yet, the shortest paths come first.
    #[test]
    fn the_folders_that_hold_the_files_are_offered_with_a_slash() {
        let files = ["a/b/c.rs", "a/b/d.rs", "a/e.rs", "f.rs"];
        assert_eq!(
            found(&files, ""),
            ["a/", "a/b/", "f.rs", "a/e.rs", "a/b/c.rs", "a/b/d.rs"]
        );
        assert_eq!(found(&files, "b"), ["a/b/", "a/b/c.rs", "a/b/d.rs"]);
    }

    /// The best fifty are the fifty that a whole sort would put first.
    #[test]
    fn at_most_fifty_are_answered_and_they_are_the_best() {
        let files: Vec<String> = (0..2_000)
            .map(|n| format!("notes/{n}/of-day-{n}.md"))
            .collect();
        let named: Vec<&str> = files.iter().map(String::as_str).collect();
        let best = found(&named, "day");
        assert_eq!(best.len(), MOST);
        assert_eq!(best[..2], ["notes/0/of-day-0.md", "notes/1/of-day-1.md"]);
        assert_eq!(best[9], "notes/9/of-day-9.md");
        assert_eq!(best[49], "notes/49/of-day-49.md");
    }

    /// An accent finds the file however its name is stored: as one letter, or
    /// as a letter and a mark, as a Mac app stores it. The path is answered
    /// as it is on the disk.
    #[test]
    fn an_accent_finds_a_file_however_its_name_is_stored() {
        let (one, two) = ("caf\u{e9}.md", "cafe\u{301}.txt");
        let forms = ["Caf\u{e9}".to_owned(), "Cafe\u{301}".to_owned()];
        assert_eq!(found_among(&[one, two, "cave.md"], &forms), [one, two]);
    }

    /// A path goes into a message, so one that holds what a person cannot see
    /// is not offered, and neither is what stands in such a folder. The
    /// joiners that Persian and many an emoji need are seen in what they join.
    #[test]
    fn a_name_that_holds_what_does_not_show_is_not_offered() {
        let files = [
            "src/main.rs\u{e0054}\u{e0068}",
            "src/gpj.\u{202e}sr.main",
            "src/main\u{200f}.rs",
            "src/main\u{200d}\u{200d}\u{200d}.rs",
            "src\u{200b}/main.rs",
            "src/main\u{200c}.rs",
        ];
        assert_eq!(found(&files, "main"), ["src/main\u{200c}.rs"]);
        assert_eq!(found(&files, "src/"), ["src/", "src/main\u{200c}.rs"]);
    }

    /// The project is read once for the letters of one name. A read that
    /// failed is not kept, so the next letter reads again.
    #[test]
    fn the_project_is_read_once_for_several_letters() {
        let paths = Arc::new(Paths::default());
        assert_eq!(
            paths.like(&typed("m"), || Err("no such folder".to_owned())),
            Err("no such folder".to_owned())
        );
        let (read, reads) = channel();
        for text in ["m", "ma", "mai", "main"] {
            let found = answered(|| {
                let read = read.clone();
                paths.like(&typed(text), move || {
                    read.send(()).expect("counted");
                    Ok(listed(&["src/main.rs"]))
                })
            });
            let paths = vec!["src/main.rs".to_owned()];
            let missing = None;
            assert_eq!(found, Found { paths, missing });
        }
        assert_eq!(reads.try_iter().count(), 1);
    }

    /// A reading that takes longer than a person waits goes on behind the
    /// answers, which say so, and none of them begins it again. Once it has
    /// ended, the next letter finds what it read.
    #[test]
    fn a_slow_reading_goes_on_behind_the_answers_that_say_so() {
        let paths = Arc::new(Paths::default());
        let (go, wait) = channel::<()>();
        // Were it waited for, this would never return: the go comes later.
        let found = paths.like(&typed("main"), move || {
            wait.recv().expect("the go");
            Ok(listed(&["src/main.rs"]))
        });
        let reading = Ok(Found {
            paths: Vec::new(),
            missing: Some(Missing::Reading),
        });
        assert_eq!(found, reading);
        let again = || -> Result<Listed, String> { panic!("read twice at once") };
        assert_eq!(paths.like(&typed("main"), again), reading);
        go.send(()).expect("it still reads");
        let found = answered(|| paths.like(&typed("main"), again));
        assert_eq!(found.paths, ["src/main.rs"]);
        assert_eq!(found.missing, None);
    }

    /// A reading that was stopped before its end says so in each answer,
    /// whether it finds a path or none.
    #[test]
    fn a_reading_that_was_cut_says_that_files_are_missing() {
        let paths = Arc::new(Paths::default());
        for (text, found) in [("main", 1), ("serve", 0)] {
            let answer = answered(|| {
                paths.like(&typed(text), || {
                    Ok(Listed {
                        cut: true,
                        ..listed(&["src/main.rs"])
                    })
                })
            });
            assert_eq!(answer.paths.len(), found);
            assert_eq!(answer.missing, Some(Missing::Cut));
        }
    }

    /// Files are read again after a while. The letter that begins the next
    /// reading waits for it, so it finds a new file; and when that reading is
    /// slow, the answers hold what the one before it read.
    #[test]
    fn an_older_reading_answers_while_the_next_one_goes_on() {
        let paths = Arc::new(Paths::default());
        let read = |files: &[&str]| {
            let files = listed(files);
            move || Ok(files)
        };
        let age = |paths: &Paths| {
            let mut held = paths.held.lock().expect("held");
            held.at = held.at.and_then(|at| at.checked_sub(super::KEPT));
        };
        let old = paths.like(&typed(""), read(&["old.rs"])).expect("read");
        assert_eq!(old.paths, ["old.rs"]);
        age(&paths);
        let new = paths.like(&typed("new"), read(&["old.rs", "new.rs"]));
        assert_eq!(new.expect("read").paths, ["new.rs"]);
        age(&paths);
        let (go, wait) = channel::<()>();
        let slow = paths.like(&typed("rs"), move || {
            wait.recv().expect("the go");
            Ok(listed(&["newest.rs"]))
        });
        let slow = slow.expect("the older reading");
        assert_eq!((slow.paths.len(), slow.missing), (2, None));
        go.send(()).expect("it still reads");
    }
}
