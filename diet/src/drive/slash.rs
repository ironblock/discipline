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
//! It differs in four things:
//!
//! * A project's folders are walked up to its git root, as its instruction
//!   files are ([`super::instructions::folders`]), and not to the root of the
//!   disk.
//! * What leads out of the project through a link is left out, a file or a
//!   folder, since what stands there is not the project's.
//! * A file that holds a character that does not show is left out
//!   ([`unseen`]). A person reads a command's text before they send it, and
//!   would send what they cannot see.
//! * The commands that an `opencode.json` holds are not read.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use super::tool_loop::cwd_label;

/// The longest file that is read, in bytes.
const LONGEST: u64 = 64 * 1024;

/// The most that is read of one folder of a person's or of a project's: the
/// entries looked at, and the bytes of the files among them.
const MOST: (usize, u64) = (2_000, 1024 * 1024);

/// Said of a folder that holds more than that.
const HOLDS_MORE: &str = "it holds more than is read here, so some of its commands are missing";

/// The most letters of a description that the list shows.
const DESCRIBED: usize = 200;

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
    /// The files and folders that were left out, each with why.
    pub left_out: Vec<(String, String)>,
}

/// The variable that names the person's own folder.
pub const FOLDER: &str = "OPENCODE_CONFIG_DIR";

/// The person's own folder: what [`FOLDER`] names, or `opencode` under
/// `XDG_CONFIG_HOME`, or `~/.config/opencode`.
#[must_use]
pub fn persons() -> Option<PathBuf> {
    std::env::var_os(FOLDER)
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
        let (mut entries, mut bytes) = MOST;
        for spelling in ["command", "commands"] {
            let folder = folder.join(spelling);
            let named = |at: &Path| {
                let within = at.strip_prefix(&folder).unwrap_or(at);
                shown(&format!("{label}/{spelling}/{}", within.display()))
            };
            let mut found = Found {
                project,
                seen: HashSet::new(),
                entries,
                full: false,
                files: Vec::new(),
                left_out: Vec::new(),
            };
            found.walk(&folder);
            entries = found.entries;
            for (at, why) in found.left_out {
                self.left_out.push((named(&at), why));
            }
            for file in found.files {
                if bytes == 0 {
                    self.left_out.push((named(&folder), HOLDS_MORE.to_owned()));
                    break;
                }
                let within = file.strip_prefix(&folder).unwrap_or(&file);
                let name = within.with_extension("").to_string_lossy().into_owned();
                match command(&file, &name, project, &mut bytes) {
                    Ok(command) => {
                        self.commands.insert(name, command);
                    }
                    Err(why) => self.left_out.push((named(&file), why)),
                }
            }
        }
    }
}

/// What stands under one folder of commands.
struct Found<'a> {
    /// The project's root, when the folder is one of its own.
    project: Option<&'a Path>,
    seen: HashSet<PathBuf>,
    /// How many entries may still be looked at, and whether there were more.
    entries: usize,
    full: bool,
    files: Vec<PathBuf>,
    left_out: Vec<(PathBuf, String)>,
}

impl Found<'_> {
    /// Every `*.md` under `folder`, through links, each folder once, and the
    /// folder's own files before those of the folders in it, whose place no
    /// large folder takes then. What is there and cannot be read, or leads
    /// out of the project, is left out. A `.git` holds no commands.
    fn walk(&mut self, folder: &Path) {
        let Ok(real) = folder.canonicalize() else {
            return;
        };
        let mut left_out = |why: &str| self.left_out.push((folder.to_path_buf(), why.to_owned()));
        if self.project.is_some_and(|root| !real.starts_with(root)) {
            return left_out(LEADS_OUT);
        }
        if self.seen.contains(&real) {
            return;
        }
        let Ok(entries) = std::fs::read_dir(folder) else {
            return left_out("the folder cannot be read");
        };
        self.seen.insert(real);
        let entries = entries.flatten().map(|entry| entry.path());
        let mut entries: Vec<PathBuf> = entries.take(self.entries + 1).collect();
        if entries.len() > self.entries {
            entries.truncate(self.entries);
            self.full = true;
            left_out(HOLDS_MORE);
        }
        self.entries -= entries.len();
        entries.sort();
        let (folders, files): (Vec<_>, Vec<_>) =
            entries.into_iter().partition(|path| path.is_dir());
        let markdown = |path: &PathBuf| path.extension().is_some_and(|it| it == "md");
        self.files.extend(files.into_iter().filter(markdown));
        for folder in folders {
            if !self.full && !folder.ends_with(".git") {
                self.walk(&folder);
            }
        }
    }
}

/// Said of what is reached through a link out of the project.
const LEADS_OUT: &str = "it leads out of the project";

/// The command `name` that `file` holds, or why it is left out. `bytes`, what
/// may still be read, is less by the file's.
fn command(
    file: &Path,
    name: &str,
    project: Option<&Path>,
    bytes: &mut u64,
) -> Result<Slash, String> {
    let said = |why: std::io::Error| why.to_string();
    if let Some(project) = project
        && !file.canonicalize().map_err(said)?.starts_with(project)
    {
        return Err(LEADS_OUT.to_owned());
    }
    let about = file.metadata().map_err(said)?;
    if !about.is_file() {
        return Err("it is not a file".to_owned());
    }
    if about.len() > LONGEST {
        return Err(format!("it is longer than {} KB", LONGEST / 1024));
    }
    *bytes = bytes.saturating_sub(about.len());
    let whole = String::from_utf8(std::fs::read(file).map_err(said)?);
    let whole = whole.map_err(|_| "it is not text".to_owned())?;
    let (description, text) = parted(&whole)?;
    let text = text.trim();
    let read = [name, description.as_deref().unwrap_or_default(), text];
    if let Some(unseen) = read.iter().find_map(|part| unseen(part)) {
        return Err(format!(
            "it holds a character that does not show, U+{:04X}",
            u32::from(unseen)
        ));
    }
    Ok(Slash {
        description: description.map(|text| cut(&text)),
        text: text.to_owned(),
        project: project.is_some(),
    })
}

/// `description` as the list shows it.
fn cut(description: &str) -> String {
    match description.char_indices().nth(DESCRIBED) {
        Some((end, _)) => format!("{}…", &description[..end]),
        None => description.to_owned(),
    }
}

/// The characters that draw nothing: all that Unicode calls
/// default-ignorable. In ranges, each by its first and its last, as Unicode
/// 18.0 has the property `Default_Ignorable_Code_Point`.
const IGNORABLE: [(char, char); 17] = [
    ('\u{ad}', '\u{ad}'),
    ('\u{34f}', '\u{34f}'),
    ('\u{61c}', '\u{61c}'),
    ('\u{115f}', '\u{1160}'),
    ('\u{17b4}', '\u{17b5}'),
    ('\u{180b}', '\u{180f}'),
    ('\u{200b}', '\u{200f}'),
    ('\u{202a}', '\u{202e}'),
    ('\u{2060}', '\u{206f}'),
    ('\u{3164}', '\u{3164}'),
    ('\u{fe00}', '\u{fe0f}'),
    ('\u{feff}', '\u{feff}'),
    ('\u{ffa0}', '\u{ffa0}'),
    ('\u{fff0}', '\u{fff8}'),
    ('\u{1bca0}', '\u{1bca3}'),
    ('\u{1d173}', '\u{1d17a}'),
    ('\u{e0000}', '\u{e0fff}'),
];

/// Those of [`IGNORABLE`] that ordinary text needs. Persian is written with
/// the first, many an emoji is joined by the second, and the other two choose
/// between a character's plain picture and its coloured one.
const NEEDED: [char; 4] = ['\u{200c}', '\u{200d}', '\u{fe0e}', '\u{fe0f}'];

/// The most of [`NEEDED`] that stand side by side in ordinary text. A longer
/// row of them could spell a text that nobody sees.
const SIDE_BY_SIDE: usize = 2;

/// The first character of `text` that would go to the model and does not show
/// in the ask box: one of [`IGNORABLE`], but for the [`NEEDED`] up to
/// [`SIDE_BY_SIDE`]; or a control character other than a line break, a tab
/// and a carriage return. The tag characters among them say the ASCII letters
/// unseen, and the marks of direction make a text read as another.
pub(super) fn unseen(text: &str) -> Option<char> {
    let mut row = 0;
    text.chars().find(|c| {
        row = if NEEDED.contains(c) { row + 1 } else { 0 };
        let ignorable = |(first, last): &(char, char)| (first..=last).contains(&c);
        match row {
            0 if c.is_control() => !matches!(c, '\n' | '\t' | '\r'),
            0 => !c.is_ascii() && IGNORABLE.iter().any(ignorable),
            row => row > SIDE_BY_SIDE,
        }
    })
}

/// `label` with each character that does not show written out.
fn shown(label: &str) -> String {
    let written = |c: char| {
        if c.is_control() || unseen(c.encode_utf8(&mut [0; 4])).is_some() {
            c.escape_unicode().to_string()
        } else {
            c.to_string()
        }
    };
    label.chars().map(written).collect()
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
    use super::{Held, IGNORABLE, Slash, parted, read};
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
        // A folder that leads back to itself is read once, and one that leads
        // out of the project is not walked.
        symlink(&commands, commands.join("again")).expect("a link");
        write(&home.join("other/theirs.md"), "Another project's.");
        symlink(home.join("other"), commands.join("other")).expect("a link");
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
        assert_eq!(left("other"), Some("it leads out of the project"));
        assert_eq!(left("shut"), Some("the folder cannot be read"));
        assert_eq!(held.left_out.len(), 7, "{:?}", held.left_out);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A person sees all of a command's text before they send it: a file with
    /// a character that does not show, in its text, its description or its
    /// name, is left out, a person's own as a project's, and its line names
    /// the character. What Persian and many an emoji need is no such thing,
    /// until three of it stand side by side. Nor is a line break, a tab or a
    /// mark at the start of the file.
    #[test]
    fn a_file_that_holds_what_does_not_show_is_left_out() {
        let (home, person, project) = homes("slash-unseen");
        let commands = project.join(".opencode/commands");
        let hidden = [
            "\u{e0001}",
            "\u{e0054}",
            "\u{e007f}",
            "\u{e0080}",
            "\u{e01ef}",
            "\u{e0fff}",
            "\u{202a}",
            "\u{202e}",
            "\u{2066}",
            "\u{2069}",
            "\u{200e}",
            "\u{200f}",
            "\u{61c}",
            "\u{200b}",
            "\u{2060}",
            "\u{2064}",
            "\u{206a}",
            "\u{206f}",
            "\u{feff}",
            "\u{ad}",
            "\u{34f}",
            "\u{fe00}",
            "\u{fe0d}",
            "\u{115f}",
            "\u{180f}",
            "\u{3164}",
            "\u{ffa0}",
            "\u{fff8}",
            "\u{1bca0}",
            "\u{1d17a}",
            "\0",
            "\u{1b}",
            "\u{7f}",
            "\u{85}",
            "\u{200d}\u{200d}\u{200d}",
            "\u{fe0f}\u{200c}\u{fe0e}",
        ];
        for (n, unseen) in hidden.into_iter().enumerate() {
            write(
                &commands.join(format!("{n}.md")),
                &format!("Explain{unseen} it."),
            );
        }
        write(
            &commands.join("told.md"),
            "---\ndescription: Explain\u{200b} it\n---\nExplain it.",
        );
        write(&commands.join("na\u{202e}me.md"), "Explain it.");
        write(&person.join("commands/own.md"), "Explain it.\u{e0054}");
        let shown = "\u{645}\u{6cc}\u{200c}\u{62e}\u{648}\u{627}\u{647}\u{645} \
                     \u{1f469}\u{200d}\u{1f4bb} \u{2764}\u{fe0f}\u{200d}\u{1f525} \
                     \u{260e}\u{fe0e}\r\n\tCaf\u{e9}.";
        write(&commands.join("fine.md"), &format!("\u{feff}{shown}"));
        let held = read(Some(&person), Some(&project), Some(&home));
        assert_eq!(texts(&held), [("fine", shown)]);
        assert_eq!(held.left_out.len(), 39, "{:?}", held.left_out);
        let named = |file: &str, code: &str| {
            let why = format!("it holds a character that does not show, U+{code}");
            held.left_out.contains(&(file.to_owned(), why))
        };
        assert!(named("~/.config/opencode/commands/own.md", "E0054"));
        assert!(named(".opencode/commands/told.md", "200B"));
        assert!(named(".opencode/commands/na\\u{202e}me.md", "202E"));
        assert!(named(".opencode/commands/31.md", "001B"));
        assert!(named(".opencode/commands/34.md", "200D"));
        let _ = std::fs::remove_dir_all(&home);
    }

    /// The table holds as many characters as Unicode's own list counts, in
    /// order and each once.
    #[test]
    fn the_table_of_what_draws_nothing_is_whole() {
        let size = |(first, last): &(char, char)| u32::from(*last) - u32::from(*first) + 1;
        assert_eq!(IGNORABLE.iter().map(size).sum::<u32>(), 4_174);
        assert!(IGNORABLE.windows(2).all(|two| two[0].1 < two[1].0));
    }

    /// A folder's own commands are read before those of the folders in it,
    /// so that no large one takes their place, and nothing of its `.git` is.
    #[test]
    fn a_folders_own_commands_come_before_those_of_the_folders_in_it() {
        let (home, _, project) = homes("slash-order");
        let commands = project.join(".opencode/commands");
        for n in 0..2_001 {
            write(&commands.join(format!("a-set/{n}.md")), "One of many.");
        }
        write(&commands.join(".git/notes.md"), "Not a command.");
        write(&commands.join("a.md"), "Its own.");
        write(&commands.join("z.md"), "Its own.");
        let held = read(None, Some(&project), Some(&home));
        let own = |name: &str| held.commands.contains_key(name);
        assert!(own("a") && own("z") && !own(".git/notes"));
        let [(folder, why)] = held.left_out.as_slice() else {
            panic!("one line: {:?}", held.left_out);
        };
        assert_eq!(folder, ".opencode/commands/a-set");
        assert_eq!(why, super::HOLDS_MORE);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// Only so much of a folder is read, however much a project puts there,
    /// and one line says that commands are missing. The person's own are read
    /// all the same.
    #[test]
    fn a_folder_that_holds_too_much_is_read_in_part() {
        for (files, size) in [(2_001, 1), (40, 60_000)] {
            let (home, person, project) = homes("slash-much");
            let commands = project.join(".opencode/commands");
            for n in 0..files {
                write(
                    &commands.join(format!("{}/{n}.md", n % 7)),
                    &"x".repeat(size),
                );
            }
            write(&person.join("commands/own.md"), "Mine.");
            let held = read(Some(&person), Some(&project), Some(&home));
            assert!(held.commands.contains_key("own"));
            assert!(held.commands.len() < files, "{}", held.commands.len());
            let texts: usize = held.commands.values().map(|c| c.text.len()).sum();
            assert!(texts < 1_200_000, "{texts}");
            let [(folder, why)] = held.left_out.as_slice() else {
                panic!("one line: {:?}", held.left_out);
            };
            assert!(folder.starts_with(".opencode/commands"), "{folder}");
            assert_eq!(why, super::HOLDS_MORE);
            let _ = std::fs::remove_dir_all(&home);
        }
    }

    /// A long description is cut, since the list shows a line of it.
    #[test]
    fn a_long_description_is_cut() {
        let (home, _, project) = homes("slash-long");
        let long = "\u{e9}".repeat(300);
        write(
            &project.join(".opencode/commands/long.md"),
            &format!("---\ndescription: {long}\n---\nIt."),
        );
        let held = read(None, Some(&project), Some(&home));
        let cut = held.commands["long"].description.as_deref();
        assert_eq!(cut, Some(format!("{}…", "\u{e9}".repeat(200)).as_str()));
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
