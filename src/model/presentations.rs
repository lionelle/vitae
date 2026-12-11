//! `presentations.yml`: invited lectures, talks and panels, newest first.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Entry, check_ids, is_false};
use crate::date::Date;
use crate::id;
use crate::problem::{Checker, Problem};

/// The file this module maps.
pub const FILE: &str = "presentations.yml";

/// The presentations file: talks, plus a note the long CV prints after them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Presentations {
    /// A closing note (`I also present four or five times a year to …`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The talks, newest first.
    #[serde(default)]
    pub talks: Vec<Talk>,
}

/// A talk, lecture or panel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Talk {
    /// Stable id, assigned by vitae.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// What kind (`Invited Presentation`, `Panelist`, `Opening Keynote`).
    #[serde(rename = "type")]
    pub kind: String,
    /// The speakers as the CV lists them (`Example, Ada and Chen, Dana`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speakers: Option<String>,
    /// The title.
    pub title: String,
    /// Put the title in quotation marks.
    #[serde(default, skip_serializing_if = "is_false")]
    pub quoted: bool,
    /// The event, with organiser and place.
    pub event: String,
    /// When, for ordering and the short CV's recent-years rule.
    pub date: Date,
    /// How the date reads, when it should read differently (`November 7-9, 2024`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    /// `true` forces it into the short CV, `false` out; otherwise recent talks are in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub short: Option<bool>,
}

impl Presentations {
    /// Records everything wrong with the talks in `found`.
    pub fn check(&self, found: &mut Vec<Problem>) {
        let mut check = Checker::new(FILE, found);
        for talk in &self.talks {
            check.non_empty(&talk.id, "type", &talk.kind);
            check.non_empty(&talk.id, "title", &talk.title);
            check.non_empty(&talk.id, "event", &talk.event);
        }
        check_ids(FILE, &self.talks, found);
    }
}

impl Entry for Talk {
    fn id(&self) -> &str {
        &self.id
    }
    fn set_id(&mut self, id: String) {
        self.id = id;
    }
    fn id_base(&self) -> String {
        id::base(&self.title, Some(self.date.year()))
    }
    fn summary(&self) -> String {
        format!("{}: {}, {}", self.kind, self.title, self.event)
    }
    fn date(&self) -> Option<Date> {
        Some(self.date)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A note and one talk.
    const YAML: &str = "\
note: I also give workshops.
talks:
- type: Keynote
  speakers: Example, Ada
  title: On Examples
  quoted: true
  event: Example Conf
  date: 2026-03-15
";

    #[test]
    fn test_presentations_parse_and_round_trip() {
        let file: Presentations = serde_norway::from_str(YAML).unwrap();
        assert!(file.talks[0].quoted);
        assert_eq!(serde_norway::to_string(&file).unwrap(), YAML);
    }

    #[test]
    fn test_talk_entry_methods() {
        let file: Presentations = serde_norway::from_str(YAML).unwrap();
        let talk = &file.talks[0];
        assert_eq!(talk.id_base(), "examples-2026");
        assert_eq!(talk.summary(), "Keynote: On Examples, Example Conf");
        assert_eq!(talk.date().map(Date::year), Some(2026));
    }

    #[test]
    fn test_presentations_default_is_empty_and_talks_optional() {
        let file: Presentations = serde_norway::from_str("note: hi\n").unwrap();
        assert_eq!(file.talks, []);
    }

    #[test]
    fn test_check_flags_blank_event() {
        let mut file: Presentations = serde_norway::from_str(YAML).unwrap();
        file.talks[0].event = String::new();
        let mut found = Vec::new();
        file.check(&mut found);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].field.as_deref(), Some("event"));
    }
}
