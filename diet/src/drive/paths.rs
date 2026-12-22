//! What a person means by the letters they type after `@` in the ask box: the
//! project's files and folders whose path is like them, the best first
//! (`GET /paths`).
//!
//! The files are the ones the project's own ignore rules leave
//! ([`super::standard::project_files`]), and the folders are the ones that
//! hold them. The whole project is read once and kept for [`KEPT`], since
//! each letter asks again.

use std::cmp::Reverse;
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// The most paths one answer holds.
pub const MOST: usize = 50;

/// How long the project's files are kept after they were read: over the
/// letters of one name, and not much longer, since a session writes files.
const KEPT: Duration = Duration::from_secs(5);

/// The project's files and folders, as last read.
#[derive(Debug, Default)]
pub struct Paths {
    held: Option<(Instant, Vec<Named>)>,
}

/// One path from the project's folder, a folder's with a slash at its end.
#[derive(Debug)]
struct Named {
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
    /// The paths like `typed`, the best [`MOST`] of them, best first: by how
    /// well they are like it, then the shorter one. `read` lists the
    /// project's files, and is asked only when none are held.
    ///
    /// # Errors
    ///
    /// What `read` said when it could not. Nothing is kept then.
    pub fn like(
        &mut self,
        typed: &str,
        read: impl FnOnce() -> Result<Vec<String>, String>,
    ) -> Result<Vec<String>, String> {
        let fresh = |(read, _): &(Instant, _)| read.elapsed() < KEPT;
        if !self.held.as_ref().is_some_and(fresh) {
            self.held = None;
            let files = read()?;
            self.held = Some((Instant::now(), with_folders(&files)));
        }
        let held = self.held.as_ref().map_or(&[][..], |(_, paths)| paths);
        let typed = typed.to_lowercase();
        let mut found: Vec<_> = held
            .iter()
            .filter_map(|path| Some((Reverse(path.like(&typed)?), path.path.len(), &path.path)))
            .collect();
        if found.len() > MOST {
            found.select_nth_unstable(MOST);
            found.truncate(MOST);
        }
        found.sort_unstable();
        Ok(found.into_iter().map(|(.., path)| path.clone()).collect())
    }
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
    use super::{MOST, Paths};

    /// What `typed` finds among `files`.
    fn found(files: &[&str], typed: &str) -> Vec<String> {
        Paths::default()
            .like(typed, || {
                Ok(files.iter().map(|file| (*file).to_owned()).collect())
            })
            .expect("the files are read")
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

    /// The project is read once for the letters of one name. A read that
    /// failed is not kept, so the next letter reads again.
    #[test]
    fn the_project_is_read_once_for_several_letters() {
        let mut paths = Paths::default();
        let mut reads = 0;
        assert_eq!(
            paths.like("m", || Err("no such folder".to_owned())),
            Err("no such folder".to_owned())
        );
        for typed in ["m", "ma", "mai", "main"] {
            let found = paths.like(typed, || {
                reads += 1;
                Ok(vec!["src/main.rs".to_owned()])
            });
            assert_eq!(found, Ok(vec!["src/main.rs".to_owned()]));
        }
        assert_eq!(reads, 1);
    }
}
