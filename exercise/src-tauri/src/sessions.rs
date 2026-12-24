//! The kept sessions: what `diet-drive sessions` prints of their logs, and what
//! the page is told of each. Nothing here opens a window or starts a process.
//!
//! The page knows a session by an id, and gets no path of the app's own. What it
//! gives back is looked for among the sessions that the list had, so it can name
//! nothing else.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::setup;

/// A session's log, in the folder of its start ([`setup::session_folder`]).
pub const LOG: &str = "session.log";

/// A kept session, as its log says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Old {
    /// The name of its folder, which is what the page names it by.
    pub id: String,
    /// Its own folder: its log, its record and its pictures.
    pub folder: PathBuf,
    /// The project folder that it worked in, when its log says.
    pub project: Option<String>,
    /// When it began, in milliseconds since the Unix epoch.
    pub began: u64,
    model: String,
    turns: u64,
    /// The first words of its first ask; none when nothing was asked.
    ask: Option<String>,
    /// When the session began that this one goes on from, when it goes on from
    /// one.
    pub from: Option<u64>,
    /// Why no session could go on from it when it was listed, as a sentence.
    pub why_not: Option<String>,
}

/// `diet-drive sessions`' arguments for the sessions whose folders are in DIR.
pub fn args(dir: &Path) -> Vec<String> {
    vec!["sessions".to_owned(), dir.to_string_lossy().into_owned()]
}

/// The sessions in DIR, in the order of the lines that `diet-drive sessions`
/// PRINTED: newest first.
///
/// # Errors
///
/// The sentence that it gave when it could not list them.
pub fn listed(dir: &Path, printed: &[Vec<u8>]) -> Result<Vec<Old>, String> {
    if let Some(why) = printed.iter().find_map(|line| setup::refusal(line)) {
        return Err(why);
    }
    Ok(printed.iter().filter_map(|line| old(dir, line)).collect())
}

/// The session that LINE is about; none for a log that is not where a start of
/// this app's puts one.
fn old(dir: &Path, line: &[u8]) -> Option<Old> {
    let line: Value = serde_json::from_slice(line).ok()?;
    let text = |key: &str| line.get(key).and_then(Value::as_str).map(str::to_owned);
    let log = PathBuf::from(text("log")?);
    let folder = log.parent()?.to_owned();
    let id = folder.file_name()?.to_str()?.to_owned();
    if log != dir.join(&id).join(LOG) {
        return None;
    }
    let project = text("worktree");
    Some(Old {
        id,
        folder,
        // `diet-drive` knows whether a log can be gone on with, and leaves the
        // folder to be looked for here.
        why_not: text("why_not").or_else(|| stuck_in(project.as_deref())),
        project,
        began: line.get("opened")?.as_u64()?,
        model: text("model")?,
        turns: line.get("turns")?.as_u64()?,
        ask: text("ask"),
        from: line.get("from").and_then(Value::as_u64),
    })
}

/// Why no session can go on in the project folder PROJECT, as a sentence. None
/// when one can.
fn stuck_in(project: Option<&str>) -> Option<String> {
    let Some(project) = project else {
        return Some("Its log does not say which project folder it worked in.".to_owned());
    };
    let gone = !Path::new(project).is_dir();
    gone.then(|| format!("Its project folder {project} is not there."))
}

impl Old {
    /// Whether anything was asked in it. The list shows no other, but for the one
    /// that runs (`src/ui/Sessions.tsx`).
    pub fn was_asked(&self) -> bool {
        self.ask.is_some()
    }

    /// The project folder that a session which goes on from this one works in: its
    /// own.
    ///
    /// # Errors
    ///
    /// Why none can go on from it now, as a sentence.
    pub fn goes_on_in(&self) -> Result<&str, String> {
        let project = self.project.as_deref();
        match self.why_not.clone().or_else(|| stuck_in(project)) {
            Some(why) => Err(why),
            None => Ok(project.unwrap_or_default()),
        }
    }

    /// What the page is told of it. RUNNING marks the session that runs now.
    pub fn told(&self, running: bool) -> Value {
        json!({
            "id": self.id,
            "folder": self.project,
            "began": self.began,
            "model": self.model,
            "turns": self.turns,
            "ask": self.ask,
            "from": self.from,
            "whyNot": self.why_not,
            "running": running,
        })
    }

    /// Its log.
    pub fn log(&self) -> PathBuf {
        self.folder.join(LOG)
    }

    /// Where its picture with the digest SHA256 is, beside its log. None for a
    /// name that is no digest.
    pub fn picture(&self, sha256: &str) -> Option<PathBuf> {
        let hex = |byte: u8| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f');
        let digest = sha256.len() == 64 && sha256.bytes().all(hex);
        digest.then(|| self.folder.join("files").join(sha256))
    }
}

/// A session of a test's, whose folder is ID.
#[cfg(test)]
pub fn of_a_test(id: &str) -> Old {
    Old {
        id: id.to_owned(),
        folder: Path::new("/data/sessions").join(id),
        project: Some("/projects/my-app".to_owned()),
        began: 1_790_998_444_960,
        model: "my-model".to_owned(),
        turns: 12,
        ask: Some("Fix the parser.".to_owned()),
        from: None,
        why_not: None,
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Old, args, listed, of_a_test};

    /// The line that `diet-drive sessions` prints for the log at LOG.
    fn line(log: &str) -> Vec<u8> {
        serde_json::json!({
            "log": log,
            "opened": 1_790_998_444_960_u64,
            "from": null,
            "worktree": "/projects/my-app",
            "model": "my-model",
            "ask": "Fix the parser.",
            "turns": 12,
            "resumes": true,
            "why_not": null,
        })
        .to_string()
        .into_bytes()
    }

    /// The contract with the engine: what it is asked, and what is read of each
    /// line that it prints.
    #[test]
    fn the_kept_sessions_are_the_lines_that_diet_drive_prints() {
        let dir = Path::new("/data/sessions");
        assert_eq!(args(dir), ["sessions", "/data/sessions"]);
        let printed = [
            line("/data/sessions/two/session.log"),
            line("/data/sessions/one/session.log"),
        ];
        let old = listed(dir, &printed).expect("listed");
        let there = |id| Old {
            why_not: Some("Its project folder /projects/my-app is not there.".to_owned()),
            ..of_a_test(id)
        };
        assert_eq!(old, [there("two"), there("one")]);
        assert_eq!(
            old[0].told(true),
            serde_json::json!({
                "id": "two",
                "folder": "/projects/my-app",
                "began": 1_790_998_444_960_u64,
                "model": "my-model",
                "turns": 12,
                "ask": "Fix the parser.",
                "from": null,
                "whyNot": "Its project folder /projects/my-app is not there.",
                "running": true,
            })
        );
        assert_eq!(listed(dir, &[]), Ok(Vec::new()));
        let refused = br#"{"ok": false, "error": "/data/sessions cannot be read."}"#.to_vec();
        assert_eq!(
            listed(dir, &[refused]),
            Err("/data/sessions cannot be read.".to_owned())
        );
    }

    /// The page gives back an id. It is the name of a folder that a start of this
    /// app's made, so a log that lies anywhere else has none.
    #[test]
    fn a_log_that_is_not_where_a_start_puts_one_is_left_out() {
        let dir = Path::new("/data/sessions");
        for elsewhere in [
            "/data/sessions/session.log",
            "/data/sessions/one/another.log",
            "/data/sessions/one/two/session.log",
            "/projects/my-app/session.log",
        ] {
            assert_eq!(listed(dir, &[line(elsewhere)]), Ok(vec![]), "{elsewhere}");
        }
        assert_eq!(listed(dir, &[b"no JSON".to_vec()]), Ok(vec![]));
    }

    /// A session goes on in the project folder of the one before it. The engine
    /// knows whether it can, and the shell whether the folder is still there.
    #[test]
    fn a_session_goes_on_in_its_own_folder_or_says_why_it_cannot() {
        let listed_with = |worktree: serde_json::Value, why_not: serde_json::Value| {
            let line = line("/data/sessions/one/session.log");
            let mut line: serde_json::Value = serde_json::from_slice(&line).expect("a line");
            line["worktree"] = worktree;
            line["why_not"] = why_not;
            line["from"] = 1_790_000_000_000_u64.into();
            let printed = [line.to_string().into_bytes()];
            let listed = listed(Path::new("/data/sessions"), &printed).expect("listed");
            listed[0].clone()
        };
        let none = || serde_json::Value::Null;
        let here = std::env::temp_dir().to_string_lossy().into_owned();
        let old = listed_with(here.clone().into(), none());
        assert_eq!(old.goes_on_in(), Ok(here.as_str()));
        assert_eq!(old.told(false)["whyNot"], none());
        assert_eq!(old.told(false)["from"], 1_790_000_000_000_u64);
        for (worktree, why_not, why) in [
            ("/nowhere".into(), none(), "/nowhere is not there"),
            (none(), none(), "does not say which project folder"),
            (here.into(), "A newer version wrote it.".into(), "A newer"),
        ] {
            let old = listed_with(worktree, why_not);
            let said = old.goes_on_in().expect_err(why);
            assert!(said.contains(why), "{said}");
            assert_eq!(old.told(false)["whyNot"], said);
        }
        // Looked for again at the start: the folder may have gone since.
        let gone = Old {
            project: Some("/nowhere".to_owned()),
            ..of_a_test("one")
        };
        assert!(gone.goes_on_in().is_err());
    }

    #[test]
    fn a_picture_is_named_by_its_digest_and_by_nothing_else() {
        let old = of_a_test("one");
        let digest = "0123456789abcdef".repeat(4);
        assert_eq!(
            old.picture(&digest),
            Some(Path::new("/data/sessions/one/files").join(&digest))
        );
        let long = format!("../../{digest}");
        for refused in ["", "..", "../session.log", &long, &digest.to_uppercase()] {
            assert_eq!(old.picture(refused), None, "{refused}");
        }
    }
}
