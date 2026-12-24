//! `scripts/in-own-temp.sh`, through which cargo runs each test program: it has a
//! temporary folder of its own, and that goes with it.

#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;

/// The script, for a temporary folder that is `shared`, running `sh -c SAYS`.
fn in_own_temp(shared: &Path, says: &str) -> Command {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../scripts/in-own-temp.sh");
    let mut command = Command::new(script);
    command
        .env("TMPDIR", shared)
        .args(["sh", "-c", says])
        .stdin(std::process::Stdio::null());
    command
}

fn held(dir: &Path) -> usize {
    std::fs::read_dir(dir).expect("the folder").count()
}

/// Whatever the program's end, its code comes through and its folder is gone.
/// Where the script was killed as well, the next one removes what is left.
#[test]
fn a_program_has_a_temporary_folder_that_goes_with_it() {
    let shared: PathBuf = std::env::temp_dir().join(format!("diet-shared-{}", std::process::id()));
    std::fs::create_dir_all(&shared).expect("a folder");
    let another = shared.join("another's");
    std::fs::create_dir(&another).expect("a folder");
    std::fs::write(another.join("file"), "").expect("a file");
    let leaves = "mkdir -p \"$TMPDIR/a/folder\" && [ \"$TMPDIR\" != \"$0\" ]";
    for (says, code) in [
        (format!("{leaves}; exit $?"), Some(0)),
        (format!("{leaves}; exit 7"), Some(7)),
        (format!("{leaves}; kill -KILL $$"), Some(128 + 9)),
    ] {
        let ran = in_own_temp(&shared, &says).arg(&shared).status();
        assert_eq!(ran.expect("it runs").code(), code, "{says}");
        assert_eq!(held(&shared), 1, "{says}");
    }
    let mut killed = in_own_temp(&shared, "touch \"$TMPDIR/left\"; echo it runs; sleep 1")
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("it runs");
    let mut said = [0; 7];
    let mut out = killed.stdout.take().expect("piped");
    std::io::Read::read_exact(&mut out, &mut said).expect("it says so");
    killed.kill().expect("killed");
    killed.wait().expect("waited for");
    // A link goes, and nothing behind it.
    let planted = shared.join(format!("diet-run-{}-link", killed.id()));
    std::os::unix::fs::symlink(&another, planted).expect("a link");
    assert_eq!(held(&shared), 3, "nobody removed it");
    let next = in_own_temp(&shared, "true").status().expect("it runs");
    assert!(next.success());
    assert_eq!(held(&shared), 1);
    assert_eq!(held(&another), 1, "it followed the link");
    let _ = std::fs::remove_dir_all(&shared);
}
