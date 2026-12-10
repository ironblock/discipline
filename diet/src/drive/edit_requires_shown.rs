//! An edit of a file the context does not show (#1150): with the lever on,
//! `edit` refuses a file whose text no `read`, `write` or `edit` result in
//! the context shows, before it runs. The model is shown the refusal as the
//! edit's own failure ([`super::standard::unshown`]).
//!
//! **A regimen switch, off by default** ([`EDIT_REQUIRES_SHOWN`]), named on
//! the start line. Only the standard tool surface has an `edit` to refuse,
//! so serve refuses the lever on any other surface.
//!
//! A file that is not there is let through: the edit reports that itself.
//! `write` over an existing file is not checked.

use std::path::{Path, PathBuf};

use super::call_hook::{CallHook, HookLever, Starting};
use super::standard::{self, Done};
use super::tool_loop::{TOOL_SURFACE, ToolSurface, tool_surface};
use crate::formats::regimen::{Regimen, Value};

levers! {
    /// Whether `edit` refuses a file whose text the context does not show
    /// (#1150): `on`, or `off`, the default. It exists because a model edits its
    /// files from memory after a refill.
    pub EDIT_REQUIRES_SHOWN = "edit_requires_shown";
}

/// Whether `edit` refuses a file whose text the context does not show
/// (#1150): `on`, or `off`, the default.
///
/// # Errors
///
/// When the key holds anything else, or the lever is on over a surface with
/// no `edit` tool: serve refuses it at start.
pub fn edit_requires_shown(regimen: &Regimen) -> Result<bool, String> {
    let on = match regimen.get(EDIT_REQUIRES_SHOWN) {
        None => false,
        Some(Value::String(word)) if word == "off" => false,
        Some(Value::String(word)) if word == "on" => true,
        Some(other) => {
            return Err(format!(
                "`{EDIT_REQUIRES_SHOWN}` is {other:?}: it is `on`, or `off`"
            ));
        }
    };
    if on && tool_surface(regimen)? != ToolSurface::Standard {
        return Err(format!(
            "`{EDIT_REQUIRES_SHOWN} = \"on\"` refuses `edit` calls, and this surface offers no \
             `edit` tool: give it `{TOOL_SURFACE} = \"standard\"`, or leave the lever off"
        ));
    }
    Ok(on)
}

/// The lever as a call hook ([`super::call_hook::HOOKS`]).
pub const HOOK: HookLever = HookLever {
    key: EDIT_REQUIRES_SHOWN,
    word,
    hook,
};

/// The start row's word for the lever: `on` or `off`.
fn word(regimen: &Regimen) -> Result<&'static str, String> {
    edit_requires_shown(regimen).map(|on| if on { "on" } else { "off" })
}

/// The hook over `worktree`, when the regimen turns the lever on.
fn hook(regimen: &Regimen, worktree: &Path) -> Result<Option<Box<dyn CallHook>>, String> {
    Ok(edit_requires_shown(regimen)?.then(|| Box::new(Shown::new(worktree)) as Box<dyn CallHook>))
}

/// The lever at work: an `edit` of a file the context does not show is
/// refused.
#[derive(Debug)]
pub struct Shown {
    worktree: PathBuf,
}

impl Shown {
    /// The hook over `worktree`.
    #[must_use]
    pub fn new(worktree: &Path) -> Self {
        Self {
            worktree: worktree.to_path_buf(),
        }
    }
}

impl CallHook for Shown {
    fn refuses(&self, starting: &Starting<'_>) -> Option<Done> {
        if starting.tool != standard::EDIT {
            return None;
        }
        let file = starting.file?;
        let key = super::call_changes::Keys::of(&self.worktree).key(file);
        // A file that is not there: the edit reports it.
        std::fs::symlink_metadata(&key).ok()?;
        (!(starting.shown_files)().contains(&key)).then(|| standard::unshown(file))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    use super::{Shown, edit_requires_shown};
    use crate::drive::call_hook::{CallHook, Starting};
    use crate::drive::standard::{self, Done};
    use crate::formats::regimen;

    fn read(text: &str) -> Result<bool, String> {
        edit_requires_shown(&regimen::parse(text).expect("a regimen"))
    }

    #[test]
    fn the_lever_is_on_or_off_and_needs_a_surface_with_edit() {
        assert_eq!(read(""), Ok(false));
        assert_eq!(read("edit_requires_shown = \"off\"\n"), Ok(false));
        assert_eq!(
            read("tool_surface = \"standard\"\nedit_requires_shown = \"on\"\n"),
            Ok(true)
        );
        assert!(read("edit_requires_shown = \"on\"\n").is_err());
        assert!(read("tool_surface = \"standard\"\nedit_requires_shown = \"yes\"\n").is_err());
    }

    #[test]
    fn an_edit_is_refused_only_for_a_file_that_is_there_and_not_shown() {
        let tree = std::env::temp_dir().join(format!(
            "discipline-edit-requires-shown-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&tree).expect("a directory");
        std::fs::write(tree.join("a.py"), "x = 1\n").expect("written");
        let hook = Shown::new(&tree);
        let key = crate::drive::call_changes::Keys::of(&tree).key("a.py");
        let nothing = || BTreeSet::<PathBuf>::new();
        let the_file = || BTreeSet::from([key.clone()]);
        let asked = |tool, file, shown_files: &dyn Fn() -> BTreeSet<PathBuf>| {
            hook.refuses(&Starting {
                tool,
                file,
                shown_files,
            })
        };

        let refused = asked(standard::EDIT, Some("a.py"), &nothing);
        assert!(matches!(refused, Some(Done::Failed(_))), "{refused:?}");
        assert_eq!(asked(standard::EDIT, Some("a.py"), &the_file), None);
        assert_eq!(asked(standard::WRITE, Some("a.py"), &nothing), None);
        assert_eq!(asked(standard::EDIT, Some("missing.py"), &nothing), None);
        assert_eq!(asked(standard::EDIT, None, &nothing), None);
        std::fs::remove_dir_all(&tree).ok();
    }
}
