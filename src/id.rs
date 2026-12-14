//! Stable entry ids.
//!
//! Every entry carries an `id` so the CLI and MCP tools can name it. Ids are
//! made from the entry's own words plus its year (`reducing-systemic-barriers-2026`),
//! so they are readable and stay put when other entries change. A clash gets
//! `-2`, `-3`, ….

use std::collections::HashSet;
use std::fmt::Write as _;
use std::hash::BuildHasher;

/// Words left out of ids: they make ids longer without telling entries apart.
const STOPWORDS: [&str; 14] = [
    "a", "an", "and", "at", "by", "for", "from", "in", "of", "on", "or", "the", "to", "with",
];

/// The most words an id takes from its text.
const ID_WORDS: usize = 4;

/// The id used when an entry's text has no usable words at all.
const FALLBACK: &str = "entry";

/// The lowercase ASCII words of `text`: accents folded (`ü` → `u`), and
/// anything that is not a letter or digit treated as a break.
#[must_use]
pub fn words(text: &str) -> Vec<String> {
    deunicode::deunicode(text)
        .to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Whether `word` is one ids leave out.
#[must_use]
pub fn is_stopword(word: &str) -> bool {
    STOPWORDS.contains(&word)
}

/// The id an entry would get from `text` and `year` if nothing clashed.
///
/// Stopwords are dropped unless they are all there is.
#[must_use]
pub fn base(text: &str, year: Option<i32>) -> String {
    let all = words(text);
    let content: Vec<&str> = all
        .iter()
        .map(String::as_str)
        .filter(|w| !is_stopword(w))
        .take(ID_WORDS)
        .collect();
    let chosen = if content.is_empty() {
        all.iter().map(String::as_str).take(ID_WORDS).collect()
    } else {
        content
    };
    let mut id = if chosen.is_empty() {
        FALLBACK.to_owned()
    } else {
        chosen.join("-")
    };
    if let Some(year) = year {
        let _ = write!(id, "-{year}");
    }
    id
}

/// `base`, or `base-2`, `base-3`, … — the first one not in `taken`, which it
/// is then added to.
pub fn unique<S: BuildHasher>(base: &str, taken: &mut HashSet<String, S>) -> String {
    let mut candidate = base.to_owned();
    let mut n = 2;
    while taken.contains(&candidate) {
        candidate = format!("{base}-{n}");
        n += 1;
    }
    taken.insert(candidate.clone());
    candidate
}

/// Whether `name` is a slug: lowercase letters, digits and hyphens,
/// starting with a letter or digit. Section and template names are file
/// names, so they must be.
#[must_use]
pub fn is_slug(name: &str) -> bool {
    let mut chars = name.chars();
    let first_ok = chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    first_ok && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_slug_takes_lowercase_letters_digits_and_hyphens() {
        for good in ["a", "long", "my-cv", "2024-cv", "a-b-c"] {
            assert!(is_slug(good), "{good}");
        }
        for bad in ["", "-a", "Long", "a b", "a/b", "../x", "a_b", "café", "a."] {
            assert!(!is_slug(bad), "{bad}");
        }
    }

    #[test]
    fn test_words_folds_accents_and_splits_punctuation() {
        assert_eq!(
            words("Müller's CS 5001/5003!"),
            ["muller", "s", "cs", "5001", "5003"]
        );
        assert_eq!(words(""), Vec::<String>::new());
        assert_eq!(words("— … —"), Vec::<String>::new());
    }

    #[test]
    fn test_base_examples() {
        let cases = [
            (
                "Reducing Systemic Barriers using Curricular Analytics",
                Some(2026),
                "reducing-systemic-barriers-using-2026",
            ),
            ("The Art of the Deal", Some(1987), "art-deal-1987"),
            ("Of the", None, "of-the"),
            ("CS 5001/5003", None, "cs-5001-5003"),
            ("", Some(2020), "entry-2020"),
            ("???", None, "entry"),
        ];
        for (text, year, expected) in cases {
            assert_eq!(base(text, year), expected, "{text}");
        }
    }

    #[test]
    fn test_unique_suffixes_clashes_in_order() {
        let mut taken = HashSet::new();
        assert_eq!(unique("talk-2026", &mut taken), "talk-2026");
        assert_eq!(unique("talk-2026", &mut taken), "talk-2026-2");
        assert_eq!(unique("talk-2026", &mut taken), "talk-2026-3");
        assert_eq!(unique("other", &mut taken), "other");
        assert_eq!(taken.len(), 4);
    }

    #[test]
    fn test_is_stopword() {
        assert!(is_stopword("the"));
        assert!(!is_stopword("theory"));
    }
}
