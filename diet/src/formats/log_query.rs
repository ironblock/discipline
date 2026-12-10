//! Finding lines in a log (#757): `diet log find <log> key=value key~text`,
//! so every seq a run's README cites comes from a query, not from ad-hoc
//! `jq` or a script that reads the format a second way.
//!
//! A filter names a key of the line as [`super::log::project`] writes it --
//! the log's own spelling, so what it finds is what the file says -- a
//! dotted path reaching into an object (`entry.id`). `key=value` holds when
//! the key's value is exactly `value`: a string as written, any other value
//! as its JSON text. `key~text` holds when that text contains `text`.
//! Every filter must hold.

use super::record::json::Value;

/// One filter of a query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Filter {
    /// `key=value`: the key's value is exactly this.
    Is(String, String),
    /// `key~text`: the key's value contains this.
    Holds(String, String),
}

impl Filter {
    /// A filter from its spelling on the command line.
    ///
    /// # Errors
    ///
    /// A spelling with neither `=` nor `~`, or no key before it.
    pub fn parse(spelled: &str) -> Result<Self, String> {
        let at = spelled
            .find(['=', '~'])
            .ok_or_else(|| format!("`{spelled}` is no filter: write key=value or key~text"))?;
        let (key, rest) = spelled.split_at(at);
        if key.is_empty() {
            return Err(format!("`{spelled}` names no key"));
        }
        let value = rest[1..].to_owned();
        Ok(if rest.starts_with('=') {
            Self::Is(key.to_owned(), value)
        } else {
            Self::Holds(key.to_owned(), value)
        })
    }

    /// Whether `line` -- one projected event -- passes.
    #[must_use]
    pub fn passes(&self, line: &Value) -> bool {
        let (Self::Is(key, _) | Self::Holds(key, _)) = self;
        let Some(found) = key.split('.').try_fold(line, |value, part| match value {
            Value::Object(members) => members.get(part),
            _ => None,
        }) else {
            return false;
        };
        let text = match found {
            Value::String(text) => text.clone(),
            other => {
                let mut out = String::new();
                super::record::json::render(other, &mut out);
                out
            }
        };
        match self {
            Self::Is(_, value) => text == *value,
            Self::Holds(_, value) => text.contains(value.as_str()),
        }
    }
}

/// Every line of the log `source` that passes every filter, in order, as
/// the log's projection writes it.
///
/// # Errors
///
/// When `source` is not a log this reader reads.
pub fn find(source: &str, filters: &[Filter]) -> Result<Vec<Value>, String> {
    let projected = super::log::project(source)?;
    let Value::Object(mut projected) = projected else {
        return Err("a log projects to an object".to_owned());
    };
    let Some(Value::Array(events)) = projected.remove("events") else {
        return Err("a log projects its events".to_owned());
    };
    Ok(events
        .into_iter()
        .filter(|line| filters.iter().all(|filter| filter.passes(line)))
        .collect())
}

/// [`find`], with each filter as it is spelled -- `key=value` or `key~text`:
/// the one matcher `diet log find` and a scenario's expectations both call
/// (#757, #760).
///
/// # Errors
///
/// A term that is no filter, or a `source` that is not a log this reader
/// reads.
pub fn find_terms<T: AsRef<str>>(source: &str, terms: &[T]) -> Result<Vec<Value>, String> {
    let filters = terms
        .iter()
        .map(|term| Filter::parse(term.as_ref()))
        .collect::<Result<Vec<_>, _>>()?;
    find(source, &filters)
}

#[cfg(test)]
mod tests {
    use super::{Filter, find, find_terms};
    use crate::formats::record::json::Value;

    fn seqs(lines: &[Value]) -> Vec<i64> {
        lines
            .iter()
            .filter_map(|line| match line {
                Value::Object(members) => match members.get("seq") {
                    Some(Value::Integer(seq)) => Some(*seq),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }

    /// A log with a flag, two refused patches and a held meditation.
    const LOG: &str = include_str!(
        "../../formats/log/fixtures/valid/a-v8-meditation-held-for-the-operator-then-refilled-anyway.jsonl"
    );

    /// #757: the seqs a report cites come back from queries: the patches
    /// refused for one reason, the flag, the held meditation, the refill.
    #[test]
    fn a_query_finds_the_seqs_a_report_cites() {
        let refused = find(
            LOG,
            &[
                Filter::parse("kind=patch.refused").expect("a filter"),
                Filter::parse("reason~operator").expect("a filter"),
            ],
        )
        .expect("the log reads");
        assert_eq!(seqs(&refused), [14, 15]);
        let one = |filter: &str| {
            seqs(&find(LOG, &[Filter::parse(filter).expect("a filter")]).expect("it reads"))
        };
        assert_eq!(one("kind=flag"), [13]);
        assert_eq!(one("kind=meditation.held"), [16]);
        assert_eq!(one("refilled_anyway=true"), [17]);
        assert_eq!(one("entry.id=d2"), [12], "a key inside an object");
    }

    #[test]
    fn terms_as_spelled_find_what_their_filters_do() {
        let terms = ["kind=patch.refused", "reason~operator"];
        let filters: Vec<Filter> = terms
            .iter()
            .map(|term| Filter::parse(term).expect("a filter"))
            .collect();
        assert_eq!(
            find_terms(LOG, &terms),
            find(LOG, &filters),
            "one matcher, two spellings of its input"
        );
        assert!(
            find_terms(LOG, &["kind"]).is_err(),
            "a term that is no filter"
        );
    }

    #[test]
    fn a_filter_reads_its_spelling_or_says_why_not() {
        assert_eq!(
            Filter::parse("kind=fork"),
            Ok(Filter::Is("kind".to_owned(), "fork".to_owned()))
        );
        assert_eq!(
            Filter::parse("entry.id~t1"),
            Ok(Filter::Holds("entry.id".to_owned(), "t1".to_owned()))
        );
        assert!(Filter::parse("kind").is_err());
        assert!(Filter::parse("=fork").is_err());
    }
}
