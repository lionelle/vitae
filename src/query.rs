//! Reading entries back out: `vitae list` / `vitae query` and the MCP
//! `query` tool.

use serde::Serialize;

use crate::model::{Cv, EntryView, Section};

/// Which entries to keep.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    /// Keep entries dated in this year or later, and ongoing ones (undated
    /// entries are dropped).
    pub since: Option<i32>,
    /// Keep entries with this text, ignoring case, in any field.
    pub text: Option<String>,
}

/// One section and how many entries it holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SectionSummary {
    /// The section's name.
    pub section: String,
    /// The heading of a user-defined section.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// How many entries it holds.
    pub entries: usize,
}

/// The entries of `section` that pass `filter`, in file order.
#[must_use]
pub fn query(cv: &Cv, section: &Section, filter: &Filter) -> Vec<EntryView> {
    let needle = filter.text.as_deref().map(str::to_lowercase);
    cv.views(section)
        .into_iter()
        .filter(|view| {
            filter
                .since
                .is_none_or(|since| view.current || view.date.is_some_and(|d| d.year() >= since))
        })
        .filter(|view| {
            needle
                .as_deref()
                .is_none_or(|needle| mentions(&view.entry, needle))
        })
        .collect()
}

/// Every section in `cv` with its entry count.
#[must_use]
pub fn overview(cv: &Cv) -> Vec<SectionSummary> {
    Section::all(cv)
        .iter()
        .map(|section| SectionSummary {
            section: section.name().to_owned(),
            title: match section {
                Section::Custom(name) => cv
                    .custom
                    .iter()
                    .find(|s| &s.name == name)
                    .map(|s| s.title.clone()),
                _ => None,
            },
            entries: cv.views(section).len(),
        })
        .collect()
}

/// Whether any string in `value` contains `needle` (already lowercase).
fn mentions(value: &serde_json::Value, needle: &str) -> bool {
    match value {
        serde_json::Value::String(text) => text.to_lowercase().contains(needle),
        serde_json::Value::Array(items) => items.iter().any(|item| mentions(item, needle)),
        serde_json::Value::Object(fields) => fields.values().any(|field| mentions(field, needle)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::presentations::{Presentations, Talk};

    /// A talk with this title and date.
    fn talk(title: &str, date: &str) -> Talk {
        Talk {
            id: crate::id::base(title, None),
            kind: "Keynote".into(),
            speakers: None,
            title: title.into(),
            quoted: false,
            event: "Example Conf".into(),
            date: crate::date::Date::parse(date).unwrap(),
            when: None,
            short: None,
        }
    }

    /// A CV with three talks.
    fn cv() -> Cv {
        let talks = vec![
            talk("Spacing", "2026-03"),
            talk("Retrieval", "2022"),
            talk("Old News", "2015"),
        ];
        Cv {
            presentations: Presentations { note: None, talks },
            ..Cv::default()
        }
    }

    /// The ids `filter` keeps from the talks.
    fn ids(filter: &Filter) -> Vec<String> {
        query(&cv(), &Section::Presentations, filter)
            .into_iter()
            .map(|v| v.id)
            .collect()
    }

    #[test]
    fn test_query_without_filter_keeps_file_order() {
        assert_eq!(
            ids(&Filter::default()),
            ["spacing", "retrieval", "old-news"]
        );
    }

    #[test]
    fn test_query_since_is_inclusive() {
        assert_eq!(
            ids(&Filter {
                since: Some(2022),
                text: None
            }),
            ["spacing", "retrieval"]
        );
        assert_eq!(
            ids(&Filter {
                since: Some(2030),
                text: None
            }),
            Vec::<String>::new()
        );
    }

    #[test]
    fn test_query_text_ignores_case_and_searches_every_field() {
        assert_eq!(
            ids(&Filter {
                since: None,
                text: Some("NEWS".into())
            }),
            ["old-news"]
        );
        assert_eq!(
            ids(&Filter {
                since: None,
                text: Some("example conf".into())
            })
            .len(),
            3
        );
        let both = Filter {
            since: Some(2020),
            text: Some("example".into()),
        };
        assert_eq!(ids(&both), ["spacing", "retrieval"]);
    }

    #[test]
    fn test_query_since_keeps_ongoing_positions() {
        let position: crate::model::Position =
            serde_norway::from_str("id: p\ntitle: T\norg: O\nstart: 2015\n").unwrap();
        let ended = crate::model::Position {
            id: "q".into(),
            end: Some(crate::date::Date::Year(2016)),
            ..position.clone()
        };
        let cv = Cv {
            employment: vec![position, ended],
            ..Cv::default()
        };
        let found = query(
            &cv,
            &Section::Employment,
            &Filter {
                since: Some(2024),
                text: None,
            },
        );
        let ids: Vec<&str> = found.iter().map(|v| v.id.as_str()).collect();
        assert_eq!(ids, ["p"]);
    }

    #[test]
    fn test_query_since_drops_undated_entries() {
        let cv = Cv::default();
        let found = query(
            &cv,
            &Section::Advising,
            &Filter {
                since: Some(2000),
                text: None,
            },
        );
        assert_eq!(found, []);
    }

    #[test]
    fn test_mentions_walks_nested_values() {
        let value = serde_json::json!({"a": [1, {"b": "Deep Text"}], "c": true});
        assert!(mentions(&value, "deep"));
        assert!(!mentions(&value, "true"));
    }

    #[test]
    fn test_overview_counts_every_section() {
        let summary = overview(&cv());
        let talks = summary
            .iter()
            .find(|s| s.section == "presentations")
            .unwrap();
        assert_eq!(talks.entries, 3);
        assert_eq!(summary.len(), 9);
        assert!(summary.iter().all(|s| s.title.is_none()));
    }
}
