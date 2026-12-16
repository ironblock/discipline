//! The two tools a meditation's record step answers through
//! (`meditation_interview`): `revise_record`, which changes the record the
//! step shows in one call -- the lines it keeps, the lines it drops, the
//! plan -- and `confirm_record`, which says the record holds what the model
//! needs and ends the step.
//!
//! Each definition is one JSON object under `diet/dogma/record/`: its name,
//! its description and its parameters' schema. A request sends the words as
//! pinned, read into the client's own shape ([`definitions`]), so the
//! schema's objects go out with their keys in sorted order, not in the
//! file's. The files are pinned in `MANIFEST.tsv` as `record/<name>`, as the
//! refutation tool is pinned (`super::refutation`).

use super::digest;

/// `revise_record`'s definition, exactly as pinned.
pub const REVISE: &str = include_str!("../../dogma/record/revise_record.json");

/// `confirm_record`'s definition, exactly as pinned.
pub const CONFIRM: &str = include_str!("../../dogma/record/confirm_record.json");

/// `revise_record`'s name, as its definition gives it.
pub const REVISE_NAME: &str = "revise_record";

/// `confirm_record`'s name, as its definition gives it.
pub const CONFIRM_NAME: &str = "confirm_record";

/// Each tool's name and definition, in the order a request declares them.
const TOOLS: [(&str, &str); 2] = [(REVISE_NAME, REVISE), (CONFIRM_NAME, CONFIRM)];

/// Whether `name` is one of the two tools.
#[must_use]
pub fn is_one(name: &str) -> bool {
    TOOLS.iter().any(|(tool, _)| *tool == name)
}

/// The definitions' manifest lines, as `MANIFEST.tsv` writes them, in its
/// order.
#[must_use]
pub fn manifest_lines() -> String {
    let mut lines: Vec<String> = TOOLS
        .iter()
        .map(|(name, text)| format!("record/{name}\t{}\t{}\n", digest(text), text.len()))
        .collect();
    lines.sort();
    lines.concat()
}

/// The definitions as a request declares them: `revise_record`, then
/// `confirm_record`.
///
/// # Panics
///
/// If a pinned definition does not read, which this module's tests hold
/// they always do.
#[must_use]
pub fn definitions() -> Vec<crate::client::shape::ToolDefinition> {
    use crate::formats::record::json::Value;
    TOOLS
        .iter()
        .map(|(_, pinned)| {
            let mut members = crate::formats::record::json::line(pinned.trim_end())
                .expect("the pinned definition reads");
            let text = |value: Option<Value>| match value {
                Some(Value::String(text)) => text,
                other => panic!("the pinned definition's text is a string: {other:?}"),
            };
            crate::client::shape::ToolDefinition {
                name: text(members.remove("name")),
                description: Some(text(members.remove("description"))),
                schema: members
                    .remove("parameters")
                    .expect("the pinned definition has parameters"),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{CONFIRM_NAME, REVISE_NAME, definitions, is_one, manifest_lines};
    use crate::dogma::MANIFEST;

    /// The definitions match their manifest lines, and the manifest pins no
    /// other `record/` file.
    #[test]
    fn the_definitions_match_their_manifest_lines_and_nothing_else_does() {
        let pinned: Vec<String> = MANIFEST
            .lines()
            .filter(|line| line.starts_with("record/"))
            .map(|line| format!("{line}\n"))
            .collect();
        assert_eq!(pinned.concat(), manifest_lines());
    }

    /// Every file on disk under `record/` is one of the definitions.
    #[test]
    fn the_definitions_are_the_only_files() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("dogma/record");
        let mut files: Vec<String> = std::fs::read_dir(&dir)
            .expect("the directory")
            .map(|entry| {
                entry
                    .expect("an entry")
                    .file_name()
                    .into_string()
                    .expect("a name")
            })
            .collect();
        files.sort();
        assert_eq!(files, ["confirm_record.json", "revise_record.json"]);
    }

    /// They read: `revise_record` first, its three parts each optional --
    /// lines kept, each a `found`, a `see` and a `then`, as many as the call
    /// writes; the numbers dropped; at most twelve lines of plan -- and
    /// `confirm_record` with no parameter.
    #[test]
    fn the_definitions_read() {
        use crate::formats::record::json::Value;
        let tools = definitions();
        let names: Vec<&str> = tools.iter().map(|tool| tool.name.as_str()).collect();
        assert_eq!(names, [REVISE_NAME, CONFIRM_NAME]);
        assert!(names.iter().all(|name| is_one(name)));
        assert!(!is_one("update_record"));
        assert!(tools.iter().all(|tool| {
            tool.description
                .as_ref()
                .is_some_and(|text| !text.is_empty())
        }));
        let object = |value: &Value| match value {
            Value::Object(members) => members.clone(),
            other => panic!("not an object: {other:?}"),
        };
        let revise = object(&tools[0].schema);
        assert_eq!(revise.get("required"), None);
        let properties = object(revise.get("properties").expect("its parameters"));
        let keys: Vec<&str> = properties.keys().map(String::as_str).collect();
        assert_eq!(keys, ["drop", "keep", "plan"]);
        let keep = object(&properties["keep"]);
        assert_eq!(keep.get("maxItems"), None);
        let line = object(keep.get("items").expect("a kept line's shape"));
        let fields = object(line.get("properties").expect("its fields"));
        let fields: Vec<&str> = fields.keys().map(String::as_str).collect();
        assert_eq!(fields, ["found", "see", "then"]);
        let plan = object(&properties["plan"]);
        assert_eq!(plan.get("maxItems"), Some(&Value::Integer(12)));
        let confirm = object(&tools[1].schema);
        assert_eq!(
            confirm.get("properties"),
            Some(&Value::Object(std::collections::BTreeMap::new()))
        );
    }
}
