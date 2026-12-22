//! A person's own slash commands (`GET /slash-commands`): the Markdown files
//! that `OpenCode` 2 reads, so that a person who comes from it finds theirs.
//! The page puts a command's text in the ask box, and the person sends it as
//! any message.
//!
//! Read as `OpenCode` 2 reads them at the baseline's commit, `v2.0.32`
//! (`oc:packages/core/src/config/plugin/command.ts:178-223`,
//! `config/discovery.ts:78-160`, `config/markdown.ts`):
//!
//! * **Where:** every `*.md` under `commands/`, or `command/` as it was once
//!   spelled, in the person's own `~/.config/opencode` and in the project's
//!   `.opencode`. A command is named by its path there, without `.md`:
//!   `commands/team/review.md` is `/team/review`.
//! * **Of two with one name** the project's stands over the person's own, a
//!   nearer folder's over the one of a folder above it, and `commands/` over
//!   `command/`.
//! * **A file's head,** the fields between a first line of `---` and the next
//!   one, may give a `description`. The other fields name an agent, a model
//!   or a session apart, which are not here, and are not read.
//!
//! It differs in three things. A project's folders are walked up to its git
//! root, as its instruction files are ([`super::instructions::folders`]), and
//! not to the root of the disk. A file of the project's that leads out of it
//! is left out, since what stands there is not the project's. And the
//! commands that an `opencode.json` holds are not read.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use super::tool_loop::cwd_label;

/// The longest file that is read, in bytes.
const LONGEST: u64 = 64 * 1024;

/// One command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slash {
    /// What it is for, in its file's own words.
    pub description: Option<String>,
    /// What it puts in the ask box, its placeholders as written.
    pub text: String,
    /// Whether the project holds it, and not the person's own folder.
    pub project: bool,
}

/// What the folders hold.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Held {
    /// The commands, by name.
    pub commands: BTreeMap<String, Slash>,
    /// The files that did not read, each with why.
    pub left_out: Vec<(String, String)>,
}

/// The person's own folder: `OPENCODE_CONFIG_DIR`, or `opencode` under
/// `XDG_CONFIG_HOME`, or `~/.config/opencode`.
#[must_use]
pub fn persons() -> Option<PathBuf> {
    std::env::var_os("OPENCODE_CONFIG_DIR")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| Some(crate::meditation::library::config_home()?.join("opencode")))
}

/// The commands of a `person`'s own folder and of a `project`, read now. A
/// folder that is not there holds none. HOME shortens the paths it names.
#[must_use]
pub fn read(person: Option<&Path>, project: Option<&Path>, home: Option<&Path>) -> Held {
    let mut held = Held::default();
    if let Some(person) = person {
        held.add(person, &cwd_label(person, home), None);
    }
    let folders = project.map_or_else(Vec::new, |project| {
        super::instructions::folders(project, home)
    });
    if let Some(root) = folders.last() {
        for (up, folder) in folders.iter().enumerate().rev() {
            held.add(
                &folder.join(".opencode"),
                &format!("{}.opencode", "../".repeat(up)),
                Some(root),
            );
        }
    }
    held
}

impl Held {
    /// The commands under `folder`, which a person knows as `label`; of the
    /// project at `project`, when it is one of its folders.
    fn add(&mut self, folder: &Path, label: &str, project: Option<&Path>) {
        for spelling in ["command", "commands"] {
            let folder = folder.join(spelling);
            let mut files = Vec::new();
            markdown(&folder, &mut HashSet::new(), &mut files);
            files.sort();
            for file in files {
                let within = file.strip_prefix(&folder).unwrap_or(&file);
                match command(&file, project) {
                    Ok(command) => {
                        let name = within.with_extension("").to_string_lossy().into_owned();
                        self.commands.insert(name, command);
                    }
                    Err(why) => {
                        let file = format!("{label}/{spelling}/{}", within.display());
                        self.left_out.push((file, why));
                    }
                }
            }
        }
    }
}

/// Every `*.md` under `folder`, through links, each folder once; and a folder
/// that is there and cannot be read, in place of what it holds.
fn markdown(folder: &Path, seen: &mut HashSet<PathBuf>, files: &mut Vec<PathBuf>) {
    let Ok(real) = folder.canonicalize() else {
        return;
    };
    if !seen.insert(real) {
        return;
    }
    let Ok(entries) = std::fs::read_dir(folder) else {
        return files.push(folder.to_path_buf());
    };
    for path in entries.flatten().map(|entry| entry.path()) {
        if path.is_dir() {
            markdown(&path, seen, files);
        } else if path.extension().is_some_and(|extension| extension == "md") {
            files.push(path);
        }
    }
}

/// The command that `file` holds, or why it does not read.
fn command(file: &Path, project: Option<&Path>) -> Result<Slash, String> {
    let said = |why: std::io::Error| why.to_string();
    if let Some(project) = project
        && !file.canonicalize().map_err(said)?.starts_with(project)
    {
        return Err("it leads out of the project".to_owned());
    }
    let about = file.metadata().map_err(said)?;
    if about.is_dir() {
        return Err("the folder cannot be read".to_owned());
    }
    if !about.is_file() {
        return Err("it is not a file".to_owned());
    }
    if about.len() > LONGEST {
        return Err(format!("it is longer than {} KB", LONGEST / 1024));
    }
    let whole = String::from_utf8(std::fs::read(file).map_err(said)?);
    let whole = whole.map_err(|_| "it is not text".to_owned())?;
    let (description, text) = parted(&whole)?;
    Ok(Slash {
        description,
        text: text.trim().to_owned(),
        project: project.is_some(),
    })
}

/// A file's description, and the text after its head.
fn parted(whole: &str) -> Result<(Option<String>, &str), String> {
    let whole = whole.trim_start_matches('\u{feff}');
    let Some(head) = whole
        .strip_prefix("---\n")
        .or_else(|| whole.strip_prefix("---\r\n"))
    else {
        return Ok((None, whole));
    };
    let mut end = 0;
    for line in head.split_inclusive('\n') {
        if line.trim_end() == "---" {
            return Ok((description(&head[..end]), &head[end + line.len()..]));
        }
        end += line.len();
    }
    Err("its head begins with a line of --- and no such line ends it".to_owned())
}

/// The `description` of a file's head, on one line: a YAML string as a person
/// writes one, plain, quoted, or a block below its name.
fn description(head: &str) -> Option<String> {
    let mut lines = head.lines();
    let first = lines
        .find_map(|line| line.strip_prefix("description:"))?
        .trim();
    let block = first.starts_with(['|', '>']);
    let value: Vec<&str> = (!block)
        .then_some(first)
        .into_iter()
        .chain(
            lines
                .take_while(|line| line.starts_with([' ', '\t']))
                .map(str::trim),
        )
        .filter(|part| !part.is_empty())
        .collect();
    let value = value.join(" ");
    let within = |quote: char| value.strip_prefix(quote)?.strip_suffix(quote);
    let value = if block {
        value
    } else if let Some(quoted) = within('"') {
        quoted.replace("\\\"", "\"").replace("\\\\", "\\")
    } else if let Some(quoted) = within('\'') {
        quoted.replace("''", "'")
    } else {
        value
            .split(" #")
            .next()
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    (!value.is_empty()).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::{Held, Slash, parted, read};
    use crate::drive::tool_loop::tests::scratch;
    use std::path::{Path, PathBuf};

    fn write(at: &Path, text: &str) {
        std::fs::create_dir_all(at.parent().expect("a folder")).expect("a dir");
        std::fs::write(at, text).expect("written");
    }

    /// A tree with a person's home and, in it, a project with its git root.
    fn homes(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let home = scratch(name).canonicalize().expect("a real path");
        let project = home.join("projects/my-app");
        std::fs::create_dir_all(project.join(".git")).expect("a git dir");
        (home.clone(), home.join(".config/opencode"), project)
    }

    fn texts(held: &Held) -> Vec<(&str, &str)> {
        held.commands
            .iter()
            .map(|(name, command)| (name.as_str(), command.text.as_str()))
            .collect()
    }

    /// A person's commands and a project's are found in both spellings of
    /// their folder, named by their path there; a folder that is not there
    /// holds none, and is no error.
    #[test]
    fn a_persons_commands_and_a_projects_are_the_files_that_opencode_reads() {
        let (home, person, project) = homes("slash-both");
        assert_eq!(
            read(Some(&person), Some(&project), Some(&home)),
            Held::default()
        );
        assert_eq!(read(None, None, None), Held::default());
        write(&person.join("commands/commit.md"), "Commit it.\n");
        write(&person.join("command/old.md"), "The old spelling.");
        write(
            &project.join(".opencode/commands/team/review.md"),
            "---\ndescription: Review the diff\nagent: plan\nmodel: a/b#high\n---\n\nReview $1.\n",
        );
        write(&project.join(".opencode/commands/notes.txt"), "no command");
        let held = read(Some(&person), Some(&project), Some(&home));
        assert_eq!(
            texts(&held),
            [
                ("commit", "Commit it."),
                ("old", "The old spelling."),
                ("team/review", "Review $1.")
            ]
        );
        assert_eq!(
            held.commands["team/review"],
            Slash {
                description: Some("Review the diff".to_owned()),
                text: "Review $1.".to_owned(),
                project: true,
            }
        );
        assert!(!held.commands["commit"].project);
        assert!(held.left_out.is_empty(), "{:?}", held.left_out);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// Of two commands with one name the project's stands over the person's
    /// own, and a nearer folder's over one above it. A folder above the
    /// project's git root is not the project's.
    #[test]
    fn the_nearest_of_two_commands_with_one_name_stands() {
        let (home, person, project) = homes("slash-nearest");
        write(
            &home.join("projects/.opencode/commands/far.md"),
            "not the project's",
        );
        write(&person.join("commands/review.md"), "the person's");
        let within = project.join("packages/page");
        std::fs::create_dir_all(&within).expect("a dir");
        let review = |folder: &Path| {
            texts(&read(Some(&person), Some(folder), Some(&home)))[0]
                .1
                .to_owned()
        };
        assert_eq!(review(&within), "the person's");
        write(
            &project.join(".opencode/command/review.md"),
            "the project's, as once spelled",
        );
        assert_eq!(review(&within), "the project's, as once spelled");
        write(
            &project.join(".opencode/commands/review.md"),
            "the project's",
        );
        assert_eq!(review(&within), "the project's");
        write(&within.join(".opencode/commands/review.md"), "the nearest");
        assert_eq!(review(&within), "the nearest");
        assert_eq!(review(&project), "the project's");
        let _ = std::fs::remove_dir_all(&home);
    }

    /// Each file that does not read is left out and named, with why, and the
    /// others stand. A file of the project's that leads out of it is one; the
    /// person's own may lead anywhere, as a person keeps such files.
    #[cfg(unix)]
    #[test]
    fn a_file_that_does_not_read_is_left_out_and_named() {
        use std::os::unix::fs::{PermissionsExt as _, symlink};
        let (home, person, project) = homes("slash-left-out");
        let commands = project.join(".opencode/commands");
        write(&commands.join("good.md"), "Good.");
        write(&commands.join("headless.md"), "---\ndescription: no end\n");
        write(&commands.join("long.md"), &"x".repeat(64 * 1024 + 1));
        std::fs::write(commands.join("bytes.md"), [0xff, 0xfe]).expect("written");
        write(&home.join("secret"), "a key");
        symlink(home.join("secret"), commands.join("out.md")).expect("a link");
        symlink(home.join("nowhere"), commands.join("nowhere.md")).expect("a link");
        // A folder that leads back to itself is read once.
        symlink(&commands, commands.join("again")).expect("a link");
        let shut = commands.join("shut");
        std::fs::create_dir_all(&shut).expect("a dir");
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o000)).expect("chmod");
        std::fs::create_dir_all(person.join("commands")).expect("a dir");
        symlink(home.join("secret"), person.join("commands/mine.md")).expect("a link");
        let held = read(Some(&person), Some(&project), Some(&home));
        assert_eq!(texts(&held), [("good", "Good."), ("mine", "a key")]);
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        let left = |name: &str| {
            let file = format!(".opencode/commands/{name}");
            let found = held.left_out.iter().find(|(left, _)| *left == file);
            found.map(|(_, why)| why.as_str())
        };
        assert_eq!(left("bytes.md"), Some("it is not text"));
        assert_eq!(
            left("headless.md"),
            Some("its head begins with a line of --- and no such line ends it")
        );
        assert_eq!(left("long.md"), Some("it is longer than 64 KB"));
        assert!(left("nowhere.md").is_some());
        assert_eq!(left("out.md"), Some("it leads out of the project"));
        assert_eq!(left("shut"), Some("the folder cannot be read"));
        assert_eq!(held.left_out.len(), 6, "{:?}", held.left_out);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A head's description, however a person writes a string in YAML, on one
    /// line; the other fields are passed over.
    #[test]
    fn a_heads_description_reads_as_a_person_writes_it() {
        for (head, description) in [
            (
                "description: Review the diff: all of it",
                Some("Review the diff: all of it"),
            ),
            (
                "agent: plan\ndescription: Review it # for now\nmodel: a/b",
                Some("Review it"),
            ),
            ("description: \"Say \\\"no\\\"\"", Some("Say \"no\"")),
            ("description: 'It''s this'", Some("It's this")),
            (
                "description: >-\n  Review\n  the diff\nagent: plan",
                Some("Review the diff"),
            ),
            ("description: Review\n  the diff", Some("Review the diff")),
            ("description:", None),
            ("agent: plan", None),
        ] {
            for end in ["\n", "\r\n"] {
                let file = format!("---\n{head}\n---\nThe text.\n").replace('\n', end);
                let (read, text) = parted(&file).expect("it reads");
                assert_eq!(read.as_deref(), description, "{head}");
                assert_eq!(text.trim(), "The text.", "{head}");
            }
        }
        // A line of dashes within a text begins no head.
        assert_eq!(parted("One.\n---\nTwo."), Ok((None, "One.\n---\nTwo.")));
        assert_eq!(parted("---- four"), Ok((None, "---- four")));
    }
}
