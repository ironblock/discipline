//! What a Mac's `git` asks Xcode, asked before a session's commands do.
//!
//! On a Mac, `/usr/bin/git` only stands in for the real one, and so do `make`, `cc`
//! and some eighty others. Each asks Apple's `xcrun` where the real one is. Where Xcode
//! is chosen, `xcrun` asks `xcodebuild`. That takes one to four seconds, and in a
//! sandbox it can print a line that the model would read as the command's own.
//!
//! `xcrun` keeps each answer in the file `xcrun_db` in the temporary directory. A
//! session's directory is new, so every session would ask again. The drive keeps such a
//! file of its own, where no command can write, and a session begins with a copy. The
//! Mac's own file is not taken: it names every home directory that somebody asked from.

use std::io::Write as _;
use std::path::Path;
use std::process::Command;

use super::policy::Policy;

/// The file's name, which is also that of the variable that says where it is.
const FILE: &str = "xcrun_db";

/// What is asked for: `git`, and what builds begin with. Each of them answers
/// `--version` or refuses it, and does nothing else.
const TOOLS: [&str; 20] = [
    "git",
    "make",
    "cc",
    "c++",
    "clang",
    "clang++",
    "gcc",
    "g++",
    "python3",
    "swift",
    "ar",
    "ranlib",
    "ld",
    "strip",
    "nm",
    "libtool",
    "lipo",
    "install_name_tool",
    "otool",
    "dsymutil",
];

/// Give the session of `policy` the answers that are kept in the directory `kept`.
/// What is missing there is asked for beside the session, which waits for none of it.
pub fn answers_for(policy: &Policy, kept: &Path) {
    let Some(tmpdir) = &policy.tmpdir else {
        return;
    };
    let (kept, given) = (kept.join(FILE), Path::new(tmpdir).join(FILE));
    let _ = std::fs::copy(&kept, &given);
    let environment = super::passed(&policy.environment, std::env::vars_os());
    std::thread::spawn(move || {
        let _ = kept.parent().map(std::fs::create_dir_all);
        ask(&kept, &given, &|program, how| {
            let mut command = Command::new(Path::new("/usr/bin").join(program));
            command.env_clear().envs(environment.iter().cloned());
            command.env(FILE, &kept).arg(how).current_dir("/");
            let said = super::said_by(&mut command).ok()?;
            let said = said.status.success().then_some(said.stdout)?;
            String::from_utf8(said).ok()
        });
    });
}

/// Ask with `run` for each tool that the file `kept` has no answer for. The session's
/// file `given` gets each new answer at once.
fn ask(kept: &Path, given: &Path, run: &dyn Fn(&str, &str) -> Option<String>) {
    // Without Apple's tools, a stand-in opens a window that offers to install them.
    // This one says so without a window. And where Xcode is not chosen, no answer
    // takes long.
    let chosen = run("xcode-select", "-p").unwrap_or_default();
    let xcodebuild = Path::new(chosen.trim_end()).join("usr/bin/xcodebuild");
    if !xcodebuild.is_file() {
        return;
    }
    let read = || std::fs::read(kept).unwrap_or_default();
    let mut known = read();
    for tool in TOOLS {
        // An update of Xcode makes `xcrun` forget all of them as soon as it is asked
        // for one. So `git` is asked for each time.
        let key = format!("\0{tool}|");
        if tool != "git" && known.windows(key.len()).any(|at| at == key.as_bytes()) {
            continue;
        }
        let _ = run(tool, "--version");
        let now = read();
        if now != known {
            known = now;
            let _ = put(&known, given);
        }
    }
}

/// Put `known` in the place of the file `given`, in one step: a command may be reading
/// it. A command can also write beside it, so nothing that is there already is opened.
fn put(known: &[u8], given: &Path) -> std::io::Result<()> {
    let part = given.with_extension("new");
    let mut open = std::fs::OpenOptions::new();
    open.write(true)
        .create_new(true)
        .open(&part)?
        .write_all(known)?;
    std::fs::rename(part, given)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::path::PathBuf;

    /// A directory with an Xcode, a place for what is kept, and a session's own.
    struct Mac(PathBuf);

    impl Mac {
        fn make(name: &str) -> Self {
            let named = format!("diet-xcode-{name}-{}", std::process::id());
            let mac = Self(std::env::temp_dir().join(named));
            for dir in ["Xcode/usr/bin", "kept", "session"] {
                std::fs::create_dir_all(mac.0.join(dir)).expect("a folder");
            }
            std::fs::write(mac.0.join("Xcode/usr/bin/xcodebuild"), "").expect("a file");
            mac
        }

        /// What was run, in a session that begins now, with the folder CHOSEN.
        fn session(&self, chosen: Option<&str>) -> Vec<String> {
            let ran = RefCell::new(Vec::new());
            let run = |program: &str, how: &str| {
                ran.borrow_mut().push(format!("{program} {how}"));
                if program == "xcode-select" {
                    return chosen.map(|dir| format!("{}\n", self.0.join(dir).display()));
                }
                let mut kept = std::fs::read(self.kept()).unwrap_or_default();
                let key = format!("\0{program}|");
                if !String::from_utf8_lossy(&kept).contains(&key) {
                    kept.extend(format!("{key}|its place\0").bytes());
                    std::fs::write(self.kept(), kept).expect("kept");
                }
                None
            };
            ask(&self.kept(), &self.given(), &run);
            ran.into_inner()
        }

        fn kept(&self) -> PathBuf {
            self.0.join("kept").join(FILE)
        }

        fn given(&self) -> PathBuf {
            self.0.join("session").join(FILE)
        }
    }

    impl Drop for Mac {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The first session asks for all of them and has the answers. The next asks only
    /// for `git`, which would tell that Xcode is another one now.
    #[test]
    fn what_xcode_has_answered_is_not_asked_again() {
        let mac = Mac::make("asked");
        let ran = mac.session(Some("Xcode"));
        assert_eq!(ran.len(), 1 + TOOLS.len(), "{ran:?}");
        let kept = std::fs::read(mac.kept()).expect("kept");
        assert_eq!(std::fs::read(mac.given()).expect("given"), kept);
        assert_eq!(
            mac.session(Some("Xcode")),
            ["xcode-select -p", "git --version"]
        );
        std::fs::remove_file(mac.kept()).expect("Xcode is updated");
        assert_eq!(mac.session(Some("Xcode")).len(), 1 + TOOLS.len());
    }

    /// Where Apple's tools are not there, a stand-in would open a window. Where they
    /// are there without Xcode, they answer at once. Neither is asked.
    #[test]
    fn nothing_is_asked_where_xcode_is_not_chosen() {
        let mac = Mac::make("without");
        std::fs::create_dir_all(mac.0.join("CommandLineTools/usr/bin")).expect("a folder");
        for chosen in [None, Some("CommandLineTools")] {
            assert_eq!(mac.session(chosen), ["xcode-select -p"]);
        }
        assert!(!mac.given().exists());
    }

    /// A command of the session can put a link where the drive is about to write. What
    /// the link names stays as it is.
    #[test]
    fn a_link_in_the_session_is_not_followed() {
        let mac = Mac::make("link");
        let another = mac.0.join("another's");
        std::fs::write(&another, "its text").expect("a file");
        let part = mac.given().with_extension("new");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&another, &part).expect("a link");
        mac.session(Some("Xcode"));
        assert_eq!(std::fs::read(&another).expect("a file"), b"its text");
    }
}
