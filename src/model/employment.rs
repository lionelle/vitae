//! `employment.yml`: positions, in the order the CV lists them.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Entry, check_ids, check_range};
use crate::date::Date;
use crate::id;
use crate::problem::{Checker, Problem};

/// The file this module maps.
pub const FILE: &str = "employment.yml";

/// A position. One with no `end` is current.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Position {
    /// Stable id, assigned by vitae.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// Job title(s).
    pub title: String,
    /// The organisation.
    pub org: String,
    /// The unit within it (college, department, centre).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// Where (`Boston, MA (remote)`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    /// When it started.
    pub start: Date,
    /// When it ended; leave out while current.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<Date>,
    /// `true` forces it into the short CV, `false` out; otherwise only current
    /// positions are in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub short: Option<bool>,
    /// Puts the position in the website's list of roles.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<SiteRole>,
    /// What the job involved; the short CV keeps the first three.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bullets: Vec<String>,
}

/// How a position reads in the website's roles list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SiteRole {
    /// The title to show.
    pub title: String,
    /// The organisation to show.
    pub org: String,
    /// Where the role links to.
    pub url: String,
}

impl Position {
    /// Whether the position has not ended.
    #[must_use]
    pub fn is_current(&self) -> bool {
        self.end.is_none()
    }
}

/// Records everything wrong with `positions` in `found`.
pub fn check(positions: &[Position], found: &mut Vec<Problem>) {
    let mut check = Checker::new(FILE, found);
    for position in positions {
        check.non_empty(&position.id, "title", &position.title);
        check.non_empty(&position.id, "org", &position.org);
        check_range(&mut check, &position.id, position.start, position.end);
    }
    check_ids(FILE, positions, found);
}

impl Entry for Position {
    fn id(&self) -> &str {
        &self.id
    }
    fn set_id(&mut self, id: String) {
        self.id = id;
    }
    fn id_base(&self) -> String {
        id::base(&self.title, Some(self.start.year()))
    }
    fn summary(&self) -> String {
        let end = self
            .end
            .map_or_else(|| "current".to_owned(), |end| end.to_string());
        format!("{}, {} ({}–{end})", self.title, self.org, self.start)
    }
    fn date(&self) -> Option<Date> {
        Some(self.end.unwrap_or(self.start))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two positions, one current.
    const YAML: &str = "\
- title: Teaching Professor
  org: Example University
  start: 2022
  site:
    title: Professor
    org: Example
    url: /x/
- title: Instructor
  org: Old College
  start: 2018
  end: 2022
  short: false
  bullets:
  - Taught
";

    #[test]
    fn test_positions_parse_and_round_trip() {
        let positions: Vec<Position> = serde_norway::from_str(YAML).unwrap();
        assert!(positions[0].is_current() && !positions[1].is_current());
        assert_eq!(serde_norway::to_string(&positions).unwrap(), YAML);
    }

    #[test]
    fn test_position_entry_methods() {
        let positions: Vec<Position> = serde_norway::from_str(YAML).unwrap();
        assert_eq!(positions[0].id_base(), "teaching-professor-2022");
        assert_eq!(
            positions[0].summary(),
            "Teaching Professor, Example University (2022–current)"
        );
        assert_eq!(
            positions[1].summary(),
            "Instructor, Old College (2018–2022)"
        );
        assert_eq!(positions[1].date(), Some(Date::Year(2022)));
        assert_eq!(positions[0].date(), Some(Date::Year(2022)));
    }

    #[test]
    fn test_check_flags_end_before_start_and_blank_org() {
        let mut positions: Vec<Position> = serde_norway::from_str(YAML).unwrap();
        positions[1].end = Some(Date::Year(2017));
        positions[0].org = String::new();
        let mut found = Vec::new();
        check(&positions, &mut found);
        let fields: Vec<_> = found.iter().map(|p| p.field.as_deref()).collect();
        assert_eq!(fields, [Some("org"), Some("end")]);
    }

    #[test]
    fn test_position_rejects_unknown_site_field() {
        let yaml = "title: T\norg: O\nstart: 2020\nsite: {title: a, org: b, link: c}\n";
        assert!(serde_norway::from_str::<Position>(yaml).is_err());
    }
}
