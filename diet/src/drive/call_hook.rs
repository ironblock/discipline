//! The call hook: where a lever acts around one tool call.
//!
//! The session's loop runs a call and knows nothing of the levers that watch
//! it. A lever that acts on a call implements [`CallHook`] in its own file,
//! and [`HOOKS`] names it. The loop calls every hook the regimen turned on:
//! just before a `bash`, `edit` or `write` call runs, and again with the
//! text the model is shown of its result. A hook may refuse an `edit` or a
//! `write` before it runs.
//!
//! To add such a lever, write its file and add one line to [`HOOKS`] (and
//! its keys to `crate::levers::GROUPS`). To remove one, delete both.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::standard::Done;
use crate::formats::regimen::Regimen;

/// What a hook is given of an `edit` or `write` call that is about to run.
pub struct Starting<'a> {
    /// The tool called: `edit` or `write`.
    pub tool: &'a str,
    /// The file the call names. `None` when its arguments name none.
    pub file: Option<&'a str>,
    /// The files whose text the context shows, each by its key
    /// ([`super::call_changes::Keys`]). Worked out only when a hook asks.
    pub shown_files: &'a dyn Fn() -> BTreeSet<PathBuf>,
}

impl std::fmt::Debug for Starting<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Starting")
            .field("tool", &self.tool)
            .field("file", &self.file)
            .finish_non_exhaustive()
    }
}

/// What a hook is given once a call's result is shaped.
pub struct Finished<'a> {
    /// The file an `edit` or `write` call names, and whether the call wrote
    /// it. `None` for a `bash` call.
    pub named: Option<(&'a str, bool)>,
    /// The files whose text the context shows, each by its key
    /// ([`super::call_changes::Keys`]). Worked out only when a hook asks.
    pub shown_files: &'a dyn Fn() -> BTreeSet<PathBuf>,
}

impl std::fmt::Debug for Finished<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Finished")
            .field("named", &self.named)
            .finish_non_exhaustive()
    }
}

/// A lever's part in one tool call. Every method has a default that does
/// nothing, so a hook writes only the ones it needs.
pub trait CallHook: std::fmt::Debug + Send + Sync {
    /// Just before a `bash`, `edit` or `write` call runs, after any prompt
    /// to the user.
    fn before(&self) {}

    /// Whether the hook refuses an `edit` or `write` call, asked after
    /// [`CallHook::before`], and before the prompt to the user too, where one
    /// comes. A refused call does not run: the model is shown
    /// what the hook returns in place of its result, and
    /// [`CallHook::after`] is given that text. The first hook that refuses
    /// decides.
    fn refuses(&self, starting: &Starting<'_>) -> Option<Done> {
        let _ = starting;
        None
    }

    /// The text the model is shown of the call's result. The hook returns
    /// it, changed or not.
    fn after(&self, finished: &Finished<'_>, shown: String) -> String {
        let _ = finished;
        shown
    }

    /// The same, for a call that returned while it still runs in the
    /// background.
    fn still_running(&self, shown: String) -> String {
        shown
    }
}

/// Builds a lever's hook over a worktree, when the regimen turns it on.
pub type Build = fn(&Regimen, &Path) -> Result<Option<Box<dyn CallHook>>, String>;

/// A lever that is a call hook.
#[derive(Debug, Clone, Copy)]
pub struct HookLever {
    /// The lever's regimen key.
    pub key: &'static str,
    /// The start row's word for the state the regimen declares.
    ///
    /// # Errors
    ///
    /// A value that serve refuses at start.
    pub word: fn(&Regimen) -> Result<&'static str, String>,
    /// The hook over a worktree, when the regimen turns the lever on.
    ///
    /// # Errors
    ///
    /// A value that serve refuses at start.
    pub hook: Build,
}

/// Every lever that is a call hook, in the order the loop calls them.
pub const HOOKS: &[HookLever] = &[super::call_changes::HOOK, super::edit_requires_shown::HOOK];

/// Refuses a regimen that gives a call hook's lever a value it does not
/// take.
///
/// # Errors
///
/// The lever's own words for the value.
pub fn check(regimen: &Regimen) -> Result<(), String> {
    for lever in HOOKS {
        (lever.word)(regimen)?;
    }
    Ok(())
}

/// The hooks `regimen` turns on, over `worktree`.
///
/// # Errors
///
/// As [`check`].
pub fn hooks(regimen: &Regimen, worktree: &Path) -> Result<Vec<Box<dyn CallHook>>, String> {
    let mut on = Vec::new();
    for lever in HOOKS {
        if let Some(hook) = (lever.hook)(regimen, worktree)? {
            on.push(hook);
        }
    }
    Ok(on)
}
