//! The levers: every key a regimen may bind, declared where it is read.
//!
//! A lever is one setting of a session that a regimen can change. A module
//! that reads a regimen key declares it in a [`levers!`] block: the key's
//! constant, and a doc comment that says what the lever does and why it
//! exists. The block also builds that module's `LEVERS` list, and [`GROUPS`]
//! names each list. So the comment beside the code is the one description of
//! a lever, and `diet-drive levers` prints all of them.
//!
//! A lever is live when a regimen in the tree binds it. `diet-drive levers
//! --in FILE...` says which of the given regimens bind each lever, which
//! levers none of them binds, and which of their keys no module declares.

use crate::formats::regimen::{Regimen, Value};

/// One key a regimen may bind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lever {
    /// The key, as a regimen writes it.
    pub key: &'static str,
    /// The doc comment on the key's constant.
    pub doc: &'static str,
    /// The module that declares it.
    pub module: &'static str,
    /// The source file that declares it.
    pub file: &'static str,
}

impl Lever {
    /// The first paragraph of the doc comment, on one line.
    #[must_use]
    pub fn summary(&self) -> String {
        self.doc
            .lines()
            .map(str::trim)
            .take_while(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Declares a module's regimen keys.
///
/// Each entry is a doc comment, a visibility, a constant's name and the key.
/// The macro defines each constant as a `&str`, and a `pub const LEVERS`
/// that lists them with their doc comments. Add the module's list to
/// [`GROUPS`].
macro_rules! levers {
    ($( $(#[doc = $doc:literal])* $vis:vis $name:ident = $key:literal; )+) => {
        $( $(#[doc = $doc])* $vis const $name: &str = $key; )+

        /// The regimen keys this module declares (`crate::levers`).
        pub const LEVERS: &[$crate::levers::Lever] = &[
            $( $crate::levers::Lever {
                key: $key,
                doc: concat!($($doc, "\n"),*),
                module: module_path!(),
                file: file!(),
            }, )+
        ];
    };
}

/// Every module's list of levers.
pub const GROUPS: &[&[Lever]] = &[
    crate::dedupe::LEVERS,
    crate::drive::archive::LEVERS,
    crate::drive::call_changes::LEVERS,
    crate::drive::edit_requires_shown::LEVERS,
    crate::drive::hosted::LEVERS,
    crate::drive::instructions::LEVERS,
    crate::drive::prune::LEVERS,
    crate::drive::regimen::LEVERS,
    crate::drive::scenario::LEVERS,
    crate::drive::served::LEVERS,
    crate::drive::session::LEVERS,
    crate::drive::tool_loop::LEVERS,
    crate::drive::warrant_gate::LEVERS,
    crate::formats::regimen::LEVERS,
    crate::isolation::policy::LEVERS,
    crate::meditation::policy::LEVERS,
];

/// Every declared lever, in the order of [`GROUPS`].
pub fn all() -> impl Iterator<Item = &'static Lever> {
    GROUPS.iter().flat_map(|group| group.iter())
}

/// The lever declared under `key`. A key's old spelling finds the lever of
/// its new one (`formats::regimen::RENAMED_KEYS`).
#[must_use]
pub fn find(key: &str) -> Option<&'static Lever> {
    let key = crate::formats::regimen::RENAMED_KEYS
        .iter()
        .find(|(old, _)| *old == key)
        .map_or(key, |(_, new)| new);
    all().find(|lever| lever.key == key)
}

/// A regimen's value on one line, as a report shows it.
#[must_use]
pub fn shown(value: &Value) -> String {
    match value {
        Value::String(text) => format!("\"{text}\""),
        Value::Integer(n) => n.to_string(),
        Value::Float(decimal) => decimal.to_string(),
        Value::Boolean(flag) => flag.to_string(),
        Value::Array(items) => format!(
            "[{}]",
            items.iter().map(shown).collect::<Vec<_>>().join(", ")
        ),
        Value::Table(table) => format!(
            "{{{}}}",
            table
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// What a set of regimens binds, lever by lever.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Bound {
    /// For each declared lever that a regimen binds: the key, then each
    /// regimen's name and its value.
    pub bound: Vec<(&'static str, Vec<(String, String)>)>,
    /// The declared levers that no regimen binds.
    pub unbound: Vec<&'static str>,
    /// The keys a regimen binds that no module declares, each with the
    /// regimen's name.
    pub undeclared: Vec<(String, String)>,
}

/// Sorts the keys of `regimens`, each given with a name, against the
/// declared levers.
#[must_use]
pub fn bound<'a>(regimens: impl IntoIterator<Item = (&'a str, &'a Regimen)>) -> Bound {
    let mut by_key: std::collections::BTreeMap<&'static str, Vec<(String, String)>> =
        std::collections::BTreeMap::new();
    let mut undeclared = Vec::new();
    for (name, regimen) in regimens {
        for (key, value) in regimen {
            match find(key) {
                Some(lever) => by_key
                    .entry(lever.key)
                    .or_default()
                    .push((name.to_owned(), shown(value))),
                None => undeclared.push((key.to_owned(), name.to_owned())),
            }
        }
    }
    let unbound = all()
        .map(|lever| lever.key)
        .filter(|key| !by_key.contains_key(key))
        .collect();
    Bound {
        bound: by_key.into_iter().collect(),
        unbound,
        undeclared,
    }
}

/// Every declared lever, one to a line: the key, the file that declares it
/// and the first paragraph of its doc comment.
#[must_use]
pub fn listing() -> String {
    let mut levers: Vec<&Lever> = all().collect();
    levers.sort_by_key(|lever| lever.key);
    let mut out = String::new();
    for lever in levers {
        out.push_str(lever.key);
        out.push_str("\n    ");
        out.push_str(lever.file);
        out.push_str("\n    ");
        out.push_str(&lever.summary());
        out.push('\n');
    }
    out
}

impl Bound {
    /// The three lists as text: the levers bound, with each regimen and its
    /// value; the levers that no regimen binds; and the keys that no module
    /// declares.
    #[must_use]
    pub fn report(&self) -> String {
        let mut out = String::new();
        out.push_str("bound:\n");
        for (key, by) in &self.bound {
            out.push_str("  ");
            out.push_str(key);
            out.push('\n');
            for (name, value) in by {
                out.push_str("      ");
                out.push_str(value);
                out.push_str("  ");
                out.push_str(name);
                out.push('\n');
            }
        }
        out.push_str("bound by none of these:\n");
        for key in &self.unbound {
            out.push_str("  ");
            out.push_str(key);
            out.push('\n');
        }
        out.push_str("declared by no module:\n");
        for (key, name) in &self.undeclared {
            out.push_str("  ");
            out.push_str(key);
            out.push_str("  ");
            out.push_str(name);
            out.push('\n');
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    use super::{all, bound, find};
    use crate::formats::regimen::{self, Value};

    #[test]
    fn a_key_is_declared_once() {
        let mut seen = BTreeSet::new();
        for lever in all() {
            assert!(
                seen.insert(lever.key),
                "`{}` is declared twice; the second is in {}",
                lever.key,
                lever.file
            );
        }
    }

    #[test]
    fn every_lever_says_what_it_does() {
        for lever in all() {
            assert!(
                !lever.summary().is_empty(),
                "`{}` in {} has no doc comment",
                lever.key,
                lever.file
            );
        }
    }

    #[test]
    fn an_old_spelling_finds_the_lever_of_its_new_one() {
        assert_eq!(
            find("seam_tail_tokens").map(|lever| lever.key),
            Some("meditation_tail_tokens")
        );
        assert!(find("no_such_key").is_none());
    }

    /// Every `.toml` file under `dir`, at any depth.
    fn tomls(dir: &Path, into: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                tomls(&path, into);
            } else if path.extension().is_some_and(|ext| ext == "toml") {
                into.push(path);
            }
        }
    }

    /// The regimens this crate ships: the driver's own and the scenarios'.
    /// A file is a regimen when it binds `arm` to a string. A file that the
    /// regimen grammar refuses is another kind of document.
    fn shipped() -> Vec<(String, regimen::Regimen)> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut paths = Vec::new();
        tomls(&root.join("drive"), &mut paths);
        tomls(&root.join("scenarios"), &mut paths);
        paths.sort();
        paths
            .into_iter()
            .filter_map(|path| {
                let text = std::fs::read_to_string(&path).ok()?;
                let regimen = regimen::parse(&text).ok()?;
                matches!(regimen.get("arm"), Some(Value::String(_))).then(|| {
                    let name = path.strip_prefix(root).unwrap_or(&path);
                    (name.display().to_string(), regimen)
                })
            })
            .collect()
    }

    #[test]
    fn every_key_a_shipped_regimen_binds_is_declared() {
        let shipped = shipped();
        assert!(
            shipped.len() >= 20,
            "found {} shipped regimens; the search is broken",
            shipped.len()
        );
        let sorted = bound(
            shipped
                .iter()
                .map(|(name, regimen)| (name.as_str(), regimen)),
        );
        assert!(
            sorted.undeclared.is_empty(),
            "a shipped regimen binds a key that no `levers!` block declares: {:?}",
            sorted.undeclared
        );
    }
}
