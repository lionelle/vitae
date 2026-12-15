//! `employment.yml`: positions, in the order the CV lists them.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Entry, check_range, entry_id, span_date};
use crate::date::{Date, Span};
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
    // Read under its old name `site` too (`vitae fmt` rewrites it), which
    // every other section now uses for "in the export or not".
    #[serde(default, alias = "site", skip_serializing_if = "Option::is_none")]
    pub site_role: Option<SiteRole>,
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
        let site = position.site_role.as_ref().map(|role| role.url.as_str());
        check.site_link(&position.id, "site_role.url", site);
    }
    check.unique_ids("id", positions.iter().map(Entry::id));
}

impl Entry for Position {
    entry_id!(id);
    fn id_base(&self) -> String {
        id::base(&self.title, Some(self.start.year()))
    }
    fn summary(&self) -> String {
        format!(
            "{}, {} ({})",
            self.title,
            self.org,
            crate::date::span_label(self.start, self.end)
        )
    }
    fn date(&self) -> Option<Date> {
        Some(span_date(self.start, self.end))
    }
    fn ongoing(&self) -> bool {
        self.is_current()
    }
    /// Its start to its end, open while current.
    fn spans(&self) -> Vec<Span> {
        vec![Span {
            start: self.start,
            end: self.end,
        }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_check_refuses_a_site_role_url_off_the_site() {
        let role = |url: &str| {
            format!(
                "- {{title: T, org: O, start: 2020, site_role: {{title: t, org: o, url: '{url}'}}}}\n"
            )
        };
        for (url, problems) in [
            ("/teaching/", 0),
            ("https://a.org", 0),
            ("run:/bin/sh", 1),
            ("/\\evil.example", 1),
        ] {
            let positions: Vec<Position> = serde_norway::from_str(&role(url)).unwrap();
            let mut found = Vec::new();
            check(&positions, &mut found);
            assert_eq!(found.len(), problems, "{url}: {found:?}");
            assert!(
                found
                    .iter()
                    .all(|p| p.field.as_deref() == Some("site_role.url"))
            );
        }
    }

    /// Two positions, one current.
    const YAML: &str = "\
- title: Teaching Professor
  org: Example University
  start: 2022
  site_role:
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
            "Teaching Professor, Example University (2022 – Current)"
        );
        assert_eq!(
            positions[1].summary(),
            "Instructor, Old College (2018 – 2022)"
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
    fn test_position_rejects_unknown_site_role_field() {
        let yaml = "title: T\norg: O\nstart: 2020\nsite_role: {title: a, org: b, link: c}\n";
        assert!(serde_norway::from_str::<Position>(yaml).is_err());
    }

    #[test]
    fn test_position_rejects_site_and_site_role_together() {
        let both = "title: T\norg: O\nstart: 2020\nsite: {title: a, org: b, url: c}\n\
                    site_role: {title: a, org: b, url: c}\n";
        let err = serde_norway::from_str::<Position>(both)
            .unwrap_err()
            .to_string();
        assert!(err.contains("duplicate field `site_role`"), "{err}");
    }

    #[test]
    fn test_site_role_reads_old_name_and_writes_new_one() {
        let old = "title: T\norg: O\nstart: 2020\nsite: {title: Prof, org: U, url: /u/}\n";
        let position: Position = serde_norway::from_str(old).unwrap();
        assert_eq!(position.site_role.as_ref().unwrap().title, "Prof");
        let written = serde_norway::to_string(&position).unwrap();
        assert!(
            written.contains("site_role:") && !written.contains("\nsite:"),
            "{written}"
        );
    }

    #[test]
    fn test_spans_run_from_start_open_while_current() {
        let positions: Vec<Position> = serde_norway::from_str(YAML).unwrap();
        let span = crate::testing::years;
        assert_eq!(positions[0].spans(), [span(2022, None)]);
        assert_eq!(positions[1].spans(), [span(2018, Some(2022))]);
    }
}
