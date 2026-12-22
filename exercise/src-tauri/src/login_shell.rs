//! What the sidecar's environment takes from a person's own shell, for an app
//! opened from the Finder: `PATH`, and the proxy that a server is reached by.
//!
//! The system gives such an app a `PATH` of its own four folders, and `serve`
//! gives the model's commands the `PATH` that it was started with. So `node`,
//! `cargo` or `gh` from Homebrew or a version manager would not be found, and
//! the model could not run a project's tests. It gives no proxy either, and
//! `diet-drive` reaches an https server through the one that `HTTPS_PROXY`
//! names. A person sets both in their shell's files, so the shell is asked for
//! them, and for nothing else. An app started from a terminal has the
//! terminal's, and keeps them.
//!
//! A proxy's address may hold a password. It goes into `diet-drive`'s
//! environment, and nothing here prints it or names it to the page.

use std::io::Read as _;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

/// The folders that the system gives an app.
const SYSTEM: [&str; 4] = ["/usr/bin", "/bin", "/usr/sbin", "/sbin"];

/// Where Homebrew puts its commands, on Apple silicon and on Intel.
const HOMEBREW: [&str; 2] = ["/opt/homebrew/bin", "/usr/local/bin"];

/// The names that say how a server is reached, each in its two spellings, as
/// `diet-drive` reads them.
const PROXIES: [[&str; 2]; 2] = [["HTTPS_PROXY", "https_proxy"], ["NO_PROXY", "no_proxy"]];

/// Stands before and after each value that the shell prints, since a person's
/// files may print anything around it.
const MARK: &str = "=exercise=";

/// How long the shell may take over the person's files.
const WAIT: Duration = Duration::from_secs(5);

/// A name of the environment, and its value.
type Named = (&'static str, String);

/// What the sidecar's environment is given beside the app's own, found once:
/// nothing, when the app's own `PATH` is not the system's alone.
pub fn env() -> &'static [Named] {
    static FOUND: OnceLock<Vec<Named>> = OnceLock::new();
    FOUND.get_or_init(|| {
        let own = |name: &str| std::env::var(name).ok();
        beside(own, || ask(&own("SHELL").unwrap_or_default(), WAIT))
    })
}

/// [`env`], from the app's OWN environment and what the shell says when it is
/// ASKED. When it does not say its `PATH`, the app's has Homebrew's folders
/// added. A proxy that the app's own environment names, in either spelling, is
/// not the shell's to change.
fn beside(own: impl Fn(&str) -> Option<String>, asked: impl FnOnce() -> Vec<Named>) -> Vec<Named> {
    let path = own("PATH").unwrap_or_default();
    let mut folders = path.split(':').filter(|folder| !folder.is_empty());
    if !folders.all(|folder| SYSTEM.contains(&folder)) {
        return Vec::new();
    }
    let mut given = asked();
    for spellings in PROXIES {
        if spellings.iter().any(|name| own(name).is_some()) {
            given.retain(|(name, _)| !spellings.contains(name));
        }
    }
    if !given.iter().any(|(name, _)| *name == "PATH") {
        let folders = HOMEBREW.into_iter().chain([path.as_str()]);
        let folders: Vec<_> = folders.filter(|folder| !folder.is_empty()).collect();
        given.push(("PATH", folders.join(":")));
    }
    given
}

/// Every name that the shell is asked for.
fn names() -> impl Iterator<Item = &'static str> {
    std::iter::once("PATH").chain(PROXIES.into_iter().flatten())
}

/// What SHELL has once it has read what it reads at a login and at a prompt,
/// the two places where people set these; as much of it as it has said within
/// WAIT. It has no terminal, so nothing in the files can wait for a key.
fn ask(shell: &str, wait: Duration) -> Vec<Named> {
    // `printenv` rather than the shell's own `$NAME`: every shell runs it alike,
    // and it knows what a program that the shell starts would be given.
    let print: String = names()
        .map(|name| {
            format!("printf '\\n{MARK}{name}='; /usr/bin/printenv {name}; printf '{MARK}\\n'; ")
        })
        .collect();
    let asked = Command::new(shell)
        .args(["-l", "-i", "-c", &print])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut asked) = asked else {
        return Vec::new();
    };
    let (tell, told) = channel();
    if let Some(mut out) = asked.stdout.take() {
        std::thread::spawn(move || {
            let mut chunk = [0_u8; 4096];
            while let Ok(read) = out.read(&mut chunk) {
                if read == 0 || tell.send(chunk[..read].to_vec()).is_err() {
                    break;
                }
            }
        });
    }
    let deadline = Instant::now() + wait;
    let mut said = Vec::new();
    let whole =
        |said: &[u8]| String::from_utf8_lossy(said).matches(MARK).count() >= 2 * names().count();
    while !whole(&said) {
        let left = deadline.saturating_duration_since(Instant::now());
        match told.recv_timeout(left) {
            Ok(chunk) => said.extend(chunk),
            // The time is over, or the shell is.
            Err(_) => break,
        }
    }
    let _ = asked.kill();
    let _ = asked.wait();
    read(&String::from_utf8_lossy(&said))
}

/// The values that stand between marks in what the shell SAID. A name that it
/// does not have, or did not come to, is left out.
fn read(said: &str) -> Vec<Named> {
    names()
        .filter_map(|name| {
            let (_, from) = said.split_once(&format!("{MARK}{name}="))?;
            let (value, _) = from.split_once(MARK)?;
            let value = value.trim_end_matches('\n');
            (!value.is_empty()).then(|| (name, value.to_owned()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{MARK, Named, beside, read};

    const BARE: &str = "/usr/bin:/bin:/usr/sbin:/sbin";

    /// An environment that holds VARIABLES alone.
    fn holding(variables: &'static [(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        move |name| {
            let found = variables.iter().find(|(named, _)| *named == name);
            found.map(|(_, value)| (*value).to_owned())
        }
    }

    /// NAMED, as the shell says it.
    fn said(named: &[(&'static str, &str)]) -> Vec<Named> {
        named
            .iter()
            .map(|(name, value)| (*name, (*value).to_owned()))
            .collect()
    }

    #[test]
    fn each_value_is_what_stands_between_its_marks() {
        let mark = |name: &str, value: &str| format!("\n{MARK}{name}={value}{MARK}\n");
        let path = "/opt/tools/bin:/usr/bin";
        let printed = format!(
            "Welcome back\nPATH=/no{}{}{}more news",
            mark("PATH", &format!("{path}\n")),
            mark("HTTPS_PROXY", ""),
            mark("no_proxy", "localhost,.example\n"),
        );
        assert_eq!(
            read(&printed),
            said(&[("PATH", path), ("no_proxy", "localhost,.example")])
        );
        // One that was cut short is not said.
        assert_eq!(read(&format!("{MARK}PATH=/opt/tools/b")), []);
        assert_eq!(read("PATH=/opt/tools/bin"), []);
    }

    #[test]
    fn an_app_opened_from_the_finder_takes_the_shells_path_or_adds_homebrews() {
        for own in [&[("PATH", BARE)][..], &[]] {
            let theirs = || said(&[("PATH", "/opt/tools/bin:/usr/bin")]);
            assert_eq!(beside(holding(own), theirs), theirs());
        }
        assert_eq!(
            beside(holding(&[("PATH", BARE)]), Vec::new),
            said(&[(
                "PATH",
                "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin"
            )])
        );
        assert_eq!(
            beside(holding(&[]), Vec::new),
            said(&[("PATH", "/opt/homebrew/bin:/usr/local/bin")])
        );
    }

    #[test]
    fn a_proxy_is_the_shells_unless_the_app_was_given_one() {
        let shell = || {
            said(&[
                ("PATH", "/opt/tools/bin"),
                ("https_proxy", "http://HOST:3128"),
                ("NO_PROXY", "localhost"),
            ])
        };
        assert_eq!(beside(holding(&[("PATH", BARE)]), shell), shell());
        // In either spelling: `diet-drive` reads the lower-case one first.
        let own = holding(&[("PATH", BARE), ("HTTPS_PROXY", "http://HOST:8080")]);
        assert_eq!(
            beside(own, shell),
            said(&[("PATH", "/opt/tools/bin"), ("NO_PROXY", "localhost")])
        );
    }

    #[test]
    fn an_app_started_from_a_terminal_keeps_its_environment() {
        let terminal = holding(&[("PATH", "/projects/my-app/.venv/bin:/usr/bin")]);
        assert_eq!(beside(terminal, || unreachable!("asked")), []);
    }

    #[cfg(unix)]
    mod shells {
        use std::os::unix::fs::PermissionsExt as _;
        use std::time::{Duration, Instant};

        use super::super::ask;

        /// A program named NAME that stands for a person's shell: it does SCRIPT
        /// first, as its files would, then runs what it is given.
        fn shell(name: &str, script: &str) -> std::path::PathBuf {
            let path = std::env::temp_dir().join(format!("exercise-{name}-{}", std::process::id()));
            let text = format!("#!/bin/sh\n{script}\nshift 3\neval \"$1\"\n");
            std::fs::write(&path, text).expect("written");
            let runs = std::fs::Permissions::from_mode(0o700);
            std::fs::set_permissions(&path, runs).expect("runs");
            path
        }

        #[test]
        fn a_shell_is_heard_whatever_its_files_print() {
            let files = "echo Welcome back; echo PATH=/no; printf 'no line end'\n\
                         export PATH=/opt/tools/bin:$PATH HTTPS_PROXY=http://HOST:3128\n\
                         unset https_proxy NO_PROXY no_proxy; SECRET=kept";
            let path = shell("noisy", files);
            let found = ask(&path.to_string_lossy(), Duration::from_secs(20));
            let _ = std::fs::remove_file(path);
            let [("PATH", path), ("HTTPS_PROXY", proxy)] = &found[..] else {
                panic!("{found:?}");
            };
            assert!(path.starts_with("/opt/tools/bin:"), "{path}");
            assert_eq!(proxy, "http://HOST:3128");
        }

        #[test]
        fn a_shell_that_does_not_answer_is_given_up() {
            assert_eq!(ask("/nowhere/shell", Duration::from_secs(20)), []);
            let path = shell("hung", "exec sleep 30");
            let began = Instant::now();
            let found = ask(&path.to_string_lossy(), Duration::from_millis(200));
            let _ = std::fs::remove_file(path);
            assert_eq!(found, []);
            assert!(began.elapsed() < Duration::from_secs(20));
        }
    }
}
