//! How like one another two notes are: the TF-IDF cosine of their texts. The
//! refutation interview offers the live notes most like its trigger by it.
//!
//! **The cosine.** Tokens of the lowercased text (a word character and then
//! word characters, `.`, `-` or `/`, ending at a word boundary; or a lone word
//! character), sublinear term frequency, smoothed IDF, each vector
//! L2-normalised. IDF is fitted on the texts compared and nothing else. A
//! note's kind tag is not part of the text scored.
//!
//! **Which notes have a kind.** A note whose content opens with a kind's
//! canonical tag and `: `, as the lines route writes every note. The record
//! tools' route writes the field apart from the content.

use std::collections::BTreeMap;

use crate::formats::interview::FieldKind;

/// `content`'s kind and the text after its tag, when it opens with a kind's
/// canonical tag and `: `.
#[must_use]
pub fn kind_of(content: &str) -> Option<(&'static str, &str)> {
    let (tag, rest) = content.split_once(": ")?;
    FieldKind::ALL
        .iter()
        .map(|kind| kind.canonical_tag())
        .find(|canonical| *canonical == tag)
        .map(|canonical| (canonical, rest))
}

/// Whether `c` is a word character: alphanumeric or `_`.
fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `text`'s tokens, lowercased: at each word boundary that opens a word
/// character, the longest run of word characters, `.`, `-` and `/` that is at
/// least two long and ends at a word boundary; failing that, the lone word
/// character.
#[must_use]
pub fn tokens(text: &str) -> Vec<String> {
    let letters: Vec<char> = text.to_lowercase().chars().collect();
    let is_word = |at: usize| letters.get(at).copied().is_some_and(word);
    // A boundary between `at - 1` and `at`.
    let boundary = |at: usize| (at > 0 && is_word(at - 1)) != is_word(at);
    let mut out = Vec::new();
    let mut at = 0;
    while at < letters.len() {
        if !(is_word(at) && boundary(at)) {
            at += 1;
            continue;
        }
        let mut run = at + 1;
        while run < letters.len() && (word(letters[run]) || matches!(letters[run], '.' | '-' | '/'))
        {
            run += 1;
        }
        let end = (at + 2..=run)
            .rev()
            .find(|end| boundary(*end))
            .unwrap_or(at + 1);
        out.push(letters[at..end].iter().collect());
        at = end;
    }
    out
}

/// Each document's TF-IDF vector over `documents`: sublinear term frequency,
/// smoothed IDF, L2-normalised.
fn vectors(documents: &[Vec<String>]) -> Vec<BTreeMap<&str, f64>> {
    let mut frequency: BTreeMap<&str, f64> = BTreeMap::new();
    for document in documents {
        let mut seen: Vec<&str> = document.iter().map(String::as_str).collect();
        seen.sort_unstable();
        seen.dedup();
        for term in seen {
            *frequency.entry(term).or_default() += 1.0;
        }
    }
    let n = f64::from(u32::try_from(documents.len()).unwrap_or(u32::MAX));
    documents
        .iter()
        .map(|document| {
            let mut counts: BTreeMap<&str, f64> = BTreeMap::new();
            for term in document {
                *counts.entry(term.as_str()).or_default() += 1.0;
            }
            let mut vector: BTreeMap<&str, f64> = counts
                .into_iter()
                .map(|(term, count)| {
                    let idf = ((1.0 + n) / (1.0 + frequency[term])).ln() + 1.0;
                    (term, (1.0 + count.ln()) * idf)
                })
                .collect();
            let norm = vector.values().map(|v| v * v).sum::<f64>().sqrt();
            if norm > 0.0 {
                for value in vector.values_mut() {
                    *value /= norm;
                }
            }
            vector
        })
        .collect()
}

/// The cosine of every pair of `texts`, IDF fitted on `texts` alone.
#[must_use]
pub fn cosines(texts: &[&str]) -> Vec<Vec<f64>> {
    let documents: Vec<Vec<String>> = texts.iter().map(|text| tokens(text)).collect();
    let vectors = vectors(&documents);
    vectors
        .iter()
        .map(|a| {
            vectors
                .iter()
                .map(|b| {
                    a.iter()
                        // An empty sum is -0.0; plus 0.0, it is 0.
                        .filter_map(|(term, x)| b.get(term).map(|y| x * y))
                        .sum::<f64>()
                        + 0.0
                })
                .collect()
        })
        .collect()
}

/// Every entry of `held` with its cosine to `text`, IDF fitted on `held` and
/// `text`, nearest first; equals in `held`'s order.
#[must_use]
pub fn ranked<'a, T>(held: &'a [(T, &str)], text: &str) -> Vec<(&'a T, f64)> {
    let texts: Vec<&str> = held
        .iter()
        .map(|(_, held)| *held)
        .chain(std::iter::once(text))
        .collect();
    let Some(row) = cosines(&texts).pop() else {
        return Vec::new();
    };
    let mut ranked: Vec<(&T, f64)> = held.iter().map(|(id, _)| id).zip(row).collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    ranked
}

#[cfg(test)]
mod tests {
    use super::{cosines, kind_of, ranked, tokens};

    /// The tokens scikit-learn's `TfidfVectorizer` gives with this token
    /// pattern, measured on 1.9.1.
    #[test]
    fn the_tokens_are_scikit_learns() {
        assert_eq!(
            tokens("a.b x. foo./bar_baz -q I é1 ./x v1.2.3- tests/"),
            [
                "a.b",
                "x",
                "foo./bar_baz",
                "q",
                "i",
                "é1",
                "x",
                "v1.2.3",
                "tests"
            ]
        );
    }

    /// The cosines scikit-learn gives these three, to six decimals.
    #[test]
    fn the_cosines_are_scikit_learns() {
        let cosines = cosines(&[
            "The pnpm lockfile is stale: run `pnpm install` before tests in packages/core.",
            "Stale pnpm lockfile in packages/core -- run pnpm install first.",
            "Port 8080 is taken by another dev server.",
        ]);
        let six = |x: f64| format!("{x:.6}");
        assert_eq!(six(cosines[0][1]), "0.702073");
        assert_eq!(six(cosines[0][2]), "0.071204");
        assert_eq!(six(cosines[1][2]), "0.000000");
        assert_eq!(six(cosines[2][2]), "1.000000");
    }

    #[test]
    fn the_ranking_is_nearest_first() {
        let held = [
            ("far", "Port 8080 is taken by another dev server."),
            (
                "near",
                "The pnpm lockfile is stale: run `pnpm install` before tests in packages/core.",
            ),
        ];
        let text = "Stale pnpm lockfile in packages/core -- run pnpm install first.";
        let ids: Vec<&str> = ranked(&held, text).into_iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, ["near", "far"]);
        assert!(ranked::<&str>(&[], text).is_empty());
    }

    #[test]
    fn a_kind_is_a_canonical_tag_and_a_colon() {
        assert_eq!(kind_of("gotcha: x"), Some(("gotcha", "x")));
        assert_eq!(kind_of("plan_impact: y"), Some(("plan_impact", "y")));
        assert_eq!(kind_of("Gotcha: x"), None);
        assert_eq!(kind_of("no kind here"), None);
    }
}
