//! The `PATH` that the sidecar starts with, for an app opened from the Finder.
//!
//! The system gives such an app a `PATH` of its own four folders, and `serve`
//! gives the model's commands the `PATH` that it was started with. So `node`,
//! `cargo` or `gh` from Homebrew or a version manager would not be found, and
//! the model could not run a project's tests. A person sets their `PATH` in
//! their shell's files, so the shell is asked for it, and for nothing else. An
//! app started from a terminal has the terminal's `PATH`, and keeps it.

use std::io::{BufRead as _, BufReader};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::mpsc::channel;
use std::time::Duration;

/// The folders that the system gives an app.
const SYSTEM: [&str; 4] = ["/usr/bin", "/bin", "/usr/sbin", "/sbin"];

/// Where Homebrew puts its commands, on Apple silicon and on Intel.
const HOMEBREW: [&str; 2] = ["/opt/homebrew/bin", "/usr/local/bin"];

/// Stands before and after the `PATH` in what the shell prints, since a
/// person's files may print anything around it.
const MARK: &str = "=exercise-path=";

/// How long the shell may take over the person's files.
const WAIT: Duration = Duration::from_secs(5);

/// The `PATH` for the sidecar, found once: the person's shell's, or, when the
/// shell does not say, the app's own with Homebrew's folders. None when the
/// app's own is not the system's alone, and will do as it is.
pub fn login_path() -> Option<&'static str> {
    static PATH: OnceLock<Option<String>> = OnceLock::new();
    PATH.get_or_init(|| {
        let own = std::env::var("PATH").unwrap_or_default();
        let shell = std::env::var("SHELL").ok();
        path_for(&own, || path_of(&shell?, WAIT))
    })
    .as_deref()
}

/// [`login_path`], from the app's OWN `PATH` and what the shell answers when it
/// is ASKED.
fn path_for(own: &str, asked: impl FnOnce() -> Option<String>) -> Option<String> {
    let mut folders = own.split(':').filter(|folder| !folder.is_empty());
    folders.all(|folder| SYSTEM.contains(&folder)).then(|| {
        asked().unwrap_or_else(|| {
            let folders = HOMEBREW.iter().copied().chain([own]);
            folders
                .filter(|folder| !folder.is_empty())
                .collect::<Vec<_>>()
                .join(":")
        })
    })
}

/// The `PATH` that SHELL has once it has read what it reads at a login and at a
/// prompt, the two places where people set it. None when it has not said so
/// within WAIT. It has no terminal, so nothing in the files can wait for a key.
fn path_of(shell: &str, wait: Duration) -> Option<String> {
    let print = format!("printf '\\n%s%s%s\\n' '{MARK}' \"$PATH\" '{MARK}'");
    let mut asked = Command::new(shell)
        .args(["-l", "-i", "-c", &print])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let said = BufReader::new(asked.stdout.take()?);
    let (tell, told) = channel();
    std::thread::spawn(move || {
        let mut lines = said.split(b'\n').map_while(Result::ok);
        if let Some(path) = lines.find_map(|line| marked(&String::from_utf8_lossy(&line))) {
            let _ = tell.send(path);
        }
    });
    let path = told.recv_timeout(wait).ok();
    // It has said what it was asked, or it never will.
    let _ = asked.kill();
    let _ = asked.wait();
    path
}

/// What stands between the two marks in LINE.
fn marked(line: &str) -> Option<String> {
    let (_, from) = line.split_once(MARK)?;
    let (path, _) = from.split_once(MARK)?;
    (!path.is_empty()).then(|| path.to_owned())
}

#[cfg(test)]
mod tests {
    use super::{marked, path_for};

    const BARE: &str = "/usr/bin:/bin:/usr/sbin:/sbin";

    #[test]
    fn the_path_is_what_stands_between_the_marks() {
        let mark = super::MARK;
        let path = "/opt/tools/bin:/usr/bin";
        assert_eq!(
            marked(&format!("{mark}{path}{mark}")).as_deref(),
            Some(path)
        );
        assert_eq!(
            marked(&format!("> {mark}{path}{mark} done")).as_deref(),
            Some(path)
        );
        for not_said in [
            "PATH=/opt/tools/bin".to_owned(),
            format!("{mark}{path}"),
            format!("{mark}{mark}"),
            String::new(),
        ] {
            assert_eq!(marked(&not_said), None, "{not_said:?}");
        }
    }

    #[test]
    fn an_app_opened_from_the_finder_takes_the_shells_path_or_adds_homebrews() {
        let theirs = || Some("/opt/tools/bin:/usr/bin".to_owned());
        assert_eq!(path_for(BARE, theirs), theirs());
        assert_eq!(path_for("", theirs), theirs());
        assert_eq!(
            path_for(BARE, || None),
            Some(format!("/opt/homebrew/bin:/usr/local/bin:{BARE}"))
        );
        assert_eq!(
            path_for("", || None).as_deref(),
            Some("/opt/homebrew/bin:/usr/local/bin")
        );
    }

    #[test]
    fn an_app_started_from_a_terminal_keeps_its_path() {
        let terminal = format!("/projects/my-app/.venv/bin:{BARE}");
        assert_eq!(path_for(&terminal, || unreachable!("asked")), None);
    }

    #[cfg(unix)]
    mod shells {
        use std::os::unix::fs::PermissionsExt as _;
        use std::time::{Duration, Instant};

        use super::super::path_of;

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
            let noise = "echo Welcome back; echo PATH=/no; printf 'no line end'; \
                         PATH=/opt/tools/bin:$PATH";
            let path = shell("noisy", noise);
            let found = path_of(&path.to_string_lossy(), Duration::from_secs(20));
            let _ = std::fs::remove_file(path);
            let found = found.expect("a PATH");
            assert!(found.starts_with("/opt/tools/bin:"), "{found}");
        }

        #[test]
        fn a_shell_that_does_not_answer_is_given_up() {
            assert_eq!(path_of("/nowhere/shell", Duration::from_secs(20)), None);
            let path = shell("hung", "exec sleep 30");
            let began = Instant::now();
            let found = path_of(&path.to_string_lossy(), Duration::from_millis(200));
            let _ = std::fs::remove_file(path);
            assert_eq!(found, None);
            assert!(began.elapsed() < Duration::from_secs(20));
        }
    }
}
