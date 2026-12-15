//! `service.yml`: service roles, grouped by where they were held.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Entry, check_range, entry_id, span_date};
use crate::date::{Date, Span};
use crate::id;
use crate::problem::{Checker, Problem};

/// The file this module maps.
pub const FILE: &str = "service.yml";

/// Roles held at one place, in the order the CV lists them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ServiceGroup {
    /// Where (`Example University`, `Community`).
    pub group: String,
    /// The roles held there.
    #[serde(default)]
    pub roles: Vec<Role>,
}

/// A service role. One with no `end` is current.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Role {
    /// Stable id, assigned by vitae.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// The committee or body.
    pub name: String,
    /// Its level (`University`, `College`, `Department`, `Community`).
    pub level: String,
    /// The role held, if not plain membership (`Chair`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// When it started.
    pub start: Date,
    /// When it ended; leave out while current.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<Date>,
    /// `false` leaves the role out of `vitae export` (and off the website).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<bool>,
    /// `true` forces it into the short CV, `false` out; otherwise current roles are in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub short: Option<bool>,
    /// Details; on the long CV, and on the website only with `[site]
    /// service_notes`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

impl Role {
    /// Whether the role is on the website (in `vitae export`).
    #[must_use]
    pub fn on_site(&self) -> bool {
        self.site != Some(false)
    }

    /// Whether the role has not ended.
    #[must_use]
    pub fn is_current(&self) -> bool {
        self.end.is_none()
    }
}

/// Every role in every group, in file order.
pub fn roles(groups: &[ServiceGroup]) -> impl Iterator<Item = &Role> {
    groups.iter().flat_map(|group| &group.roles)
}

/// Every role in every group, in file order, for changing.
pub fn roles_mut(groups: &mut [ServiceGroup]) -> impl Iterator<Item = &mut Role> {
    groups.iter_mut().flat_map(|group| &mut group.roles)
}

/// Records everything wrong with `groups` in `found`. Role ids are unique
/// across all groups.
pub fn check(groups: &[ServiceGroup], found: &mut Vec<Problem>) {
    let mut check = Checker::new(FILE, found);
    for (i, group) in groups.iter().enumerate() {
        check.non_empty("", &format!("[{i}].group"), &group.group);
        for role in &group.roles {
            check.non_empty(&role.id, "name", &role.name);
            check.non_empty(&role.id, "level", &role.level);
            check_range(&mut check, &role.id, role.start, role.end);
        }
    }
    check.unique_ids("id", roles(groups).map(Entry::id));
}

impl Entry for Role {
    entry_id!(id);
    fn id_base(&self) -> String {
        id::base(&self.name, Some(self.start.year()))
    }
    fn summary(&self) -> String {
        let role = self.role.as_ref().map_or_default(|r| format!(", {r}"));
        format!("({}) {}{role}", self.level, self.name)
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
    use crate::model::assign_ids;

    /// Two groups with a role each.
    const YAML: &str = "\
- group: Example University
  roles:
  - name: Curriculum Committee
    level: College
    role: Chair
    start: 2023
    notes:
    - Meets monthly
- group: Community
  roles:
  - name: Curriculum Committee
    level: Community
    start: 2023
    end: 2024
    site: false
";

    #[test]
    fn test_service_parses_and_round_trips() {
        let groups: Vec<ServiceGroup> = serde_norway::from_str(YAML).unwrap();
        assert_eq!(serde_norway::to_string(&groups).unwrap(), YAML);
    }

    #[test]
    fn test_ids_are_unique_across_groups() {
        let mut groups: Vec<ServiceGroup> = serde_norway::from_str(YAML).unwrap();
        assert_eq!(assign_ids(roles_mut(&mut groups)), 2);
        let ids: Vec<&str> = roles(&groups).map(|r| r.id.as_str()).collect();
        assert_eq!(
            ids,
            ["curriculum-committee-2023", "curriculum-committee-2023-2"]
        );
    }

    #[test]
    fn test_role_entry_methods() {
        let groups: Vec<ServiceGroup> = serde_norway::from_str(YAML).unwrap();
        let all: Vec<&Role> = roles(&groups).collect();
        assert_eq!(all[0].summary(), "(College) Curriculum Committee, Chair");
        assert_eq!(all[1].summary(), "(Community) Curriculum Committee");
        assert!(all[0].is_current() && !all[1].is_current());
        assert_eq!(all[1].date(), Some(Date::Year(2024)));
    }

    #[test]
    fn test_check_flags_duplicate_ids_across_groups_and_bad_range() {
        let mut groups: Vec<ServiceGroup> = serde_norway::from_str(YAML).unwrap();
        for role in roles_mut(&mut groups) {
            role.id = "same".into();
            role.end = Some(Date::Year(2000));
        }
        let mut found = Vec::new();
        check(&groups, &mut found);
        let fields: Vec<_> = found.iter().map(|p| p.field.as_deref()).collect();
        assert_eq!(fields, [Some("end"), Some("end"), Some("id")]);
    }

    #[test]
    fn test_spans_run_from_start_open_while_current() {
        let groups: Vec<ServiceGroup> = serde_norway::from_str(YAML).unwrap();
        let spans: Vec<Vec<Span>> = roles(&groups).map(Entry::spans).collect();
        let span = crate::testing::years;
        assert_eq!(
            spans,
            [vec![span(2023, None)], vec![span(2023, Some(2024))]]
        );
    }
}
