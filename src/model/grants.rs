//! `grants.yml`: grants, awards and fellowships. Long CV only; paper awards
//! live on the publication.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Entry, check_ids};
use crate::date::Date;
use crate::id;
use crate::problem::{Checker, Problem};

/// The file this module maps.
pub const FILE: &str = "grants.yml";

/// The grants file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Grants {
    /// A note printed before the list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The grants, newest first.
    #[serde(default)]
    pub items: Vec<Grant>,
}

/// A grant, award or fellowship.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Grant {
    /// Stable id, assigned by vitae.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// Its name.
    pub title: String,
    /// When it was awarded.
    pub year: Date,
    /// Details: people, amount, funder, what it did.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bullets: Vec<String>,
}

impl Grants {
    /// Records everything wrong with the grants in `found`.
    pub fn check(&self, found: &mut Vec<Problem>) {
        let mut check = Checker::new(FILE, found);
        for grant in &self.items {
            check.non_empty(&grant.id, "title", &grant.title);
        }
        check_ids(FILE, &self.items, found);
    }
}

impl Entry for Grant {
    fn id(&self) -> &str {
        &self.id
    }
    fn set_id(&mut self, id: String) {
        self.id = id;
    }
    fn id_base(&self) -> String {
        id::base(&self.title, Some(self.year.year()))
    }
    fn summary(&self) -> String {
        format!("{} ({})", self.title, self.year)
    }
    fn date(&self) -> Option<Date> {
        Some(self.year)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A note and one grant.
    const YAML: &str = "\
note: Not an expectation of my role.
items:
- title: Teaching Innovation Grant
  year: 2020
  bullets:
  - $2,000
";

    #[test]
    fn test_grants_parse_and_round_trip() {
        let file: Grants = serde_norway::from_str(YAML).unwrap();
        assert_eq!(serde_norway::to_string(&file).unwrap(), YAML);
    }

    #[test]
    fn test_grant_entry_methods() {
        let file: Grants = serde_norway::from_str(YAML).unwrap();
        let grant = &file.items[0];
        assert_eq!(grant.id_base(), "teaching-innovation-grant-2020");
        assert_eq!(grant.summary(), "Teaching Innovation Grant (2020)");
        assert_eq!(grant.date(), Some(Date::Year(2020)));
    }

    #[test]
    fn test_check_flags_blank_title() {
        let mut file: Grants = serde_norway::from_str(YAML).unwrap();
        file.items[0].title = " ".into();
        let mut found = Vec::new();
        file.check(&mut found);
        assert_eq!(found.len(), 1);
    }
}
