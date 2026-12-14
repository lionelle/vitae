//! `news.yml`: stories about your work, your students and your programs,
//! for a website's news page. The CVs leave them out unless `[cv] show`
//! names `news`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Entry, entry_id};
use crate::date::Date;
use crate::id;
use crate::problem::{Checker, Problem};

/// The file this module maps.
pub const FILE: &str = "news.yml";

/// A story, as a website's news page lists it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Story {
    /// Stable id, assigned by vitae.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// The headline.
    pub title: String,
    /// Where the story is: a web address.
    pub url: String,
    /// Who published it (`College News`).
    pub source: String,
    /// When it was published.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<Date>,
    /// How you are connected to it (`my student`, `co-author`, `profile`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
}

/// Records everything wrong with `stories` in `found`.
pub fn check(stories: &[Story], found: &mut Vec<Problem>) {
    let mut check = Checker::new(FILE, found);
    for story in stories {
        check.non_empty(&story.id, "title", &story.title);
        check.non_empty(&story.id, "source", &story.source);
        check.web_address(&story.id, "url", Some(&story.url));
    }
    check.unique_ids("id", stories.iter().map(Entry::id));
}

impl Entry for Story {
    entry_id!(id);
    fn id_base(&self) -> String {
        id::base(&self.title, self.date.map(Date::year))
    }
    fn summary(&self) -> String {
        match self.date {
            Some(date) => format!("{} ({}, {date})", self.title, self.source),
            None => format!("{} ({})", self.title, self.source),
        }
    }
    fn date(&self) -> Option<Date> {
        self.date
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A dated story with a tag, and an undated one.
    const YAML: &str = "\
- title: Students showcase their fall work
  url: https://news.example.edu/students-showcase/
  source: College News
  date: 2026-03
  tag: my student
- title: A new way to teach computer science
  url: https://example.org/a-new-way/
  source: Science Weekly
";

    /// The stories in [`YAML`].
    fn stories() -> Vec<Story> {
        serde_norway::from_str(YAML).unwrap()
    }

    /// The problems `check` finds in `stories`, as text.
    fn problems(stories: &[Story]) -> Vec<String> {
        let mut found = Vec::new();
        check(stories, &mut found);
        found.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn test_news_parse_and_round_trip() {
        assert_eq!(serde_norway::to_string(&stories()).unwrap(), YAML);
    }

    #[test]
    fn test_story_entry_methods() {
        let [dated, undated] = <[Story; 2]>::try_from(stories()).unwrap();
        assert_eq!(dated.id_base(), "students-showcase-their-fall-2026");
        assert_eq!(
            dated.summary(),
            "Students showcase their fall work (College News, 2026-03)"
        );
        assert_eq!(dated.date().map(Date::year), Some(2026));
        assert_eq!(undated.id_base(), "new-way-teach-computer");
        assert_eq!(
            undated.summary(),
            "A new way to teach computer science (Science Weekly)"
        );
        assert_eq!(undated.date(), None);
    }

    #[test]
    fn test_check_accepts_the_sample() {
        assert_eq!(problems(&stories()), Vec::<String>::new());
    }

    #[test]
    fn test_check_flags_blank_fields_and_unsafe_links() {
        let mut stories = stories();
        stories[0].title = " ".into();
        stories[0].source = String::new();
        stories[1].url = "javascript:alert(1)".into();
        let found = problems(&stories);
        assert_eq!(found.len(), 3, "{found:?}");
        assert!(found[0].contains("title: must not be empty"), "{found:?}");
        assert!(found[1].contains("source: must not be empty"), "{found:?}");
        assert!(found[2].contains("url:"), "{found:?}");
        stories[1].url = String::new();
        assert!(problems(&stories)[2].contains("url:"), "empty url");
    }
}
