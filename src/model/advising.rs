//! `advising.yml`: graduate committees and other advising. Long CV only.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Entry, check_ids};
use crate::id;
use crate::problem::{Checker, Problem};

/// The file this module maps.
pub const FILE: &str = "advising.yml";

/// The advising file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Advising {
    /// A note printed before the list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Student committees.
    #[serde(default)]
    pub committees: Vec<Committee>,
    /// Other advising, one line each.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub other: Vec<String>,
}

/// A student committee.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Committee {
    /// Stable id, assigned by vitae.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// The student's name.
    pub student: String,
    /// Their degree (`PhD (HCI)`).
    pub degree: String,
    /// Where it stands (`in progress`, `completed Fall 2023`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// Your role (`committee member`, `advisor`).
    pub role: String,
}

impl Advising {
    /// Records everything wrong with the committees in `found`.
    pub fn check(&self, found: &mut Vec<Problem>) {
        let mut check = Checker::new(FILE, found);
        for committee in &self.committees {
            check.non_empty(&committee.id, "student", &committee.student);
            check.non_empty(&committee.id, "role", &committee.role);
        }
        check_ids(FILE, &self.committees, found);
    }
}

impl Entry for Committee {
    fn id(&self) -> &str {
        &self.id
    }
    fn set_id(&mut self, id: String) {
        self.id = id;
    }
    fn id_base(&self) -> String {
        id::base(&self.student, None)
    }
    fn summary(&self) -> String {
        let status = self.status.as_ref().map_or_default(|s| format!(" – {s}"));
        format!("{} ({}{status}) – {}", self.student, self.degree, self.role)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A note, two committees and one other line.
    const YAML: &str = "\
note: Remote role.
committees:
- student: Sam Student
  degree: PhD (HCI)
  status: in progress
  role: committee member
- student: Lee Learner
  degree: MS
  role: advisor
other:
- Research team of undergraduates.
";

    #[test]
    fn test_advising_parses_and_round_trips() {
        let file: Advising = serde_norway::from_str(YAML).unwrap();
        assert_eq!(serde_norway::to_string(&file).unwrap(), YAML);
    }

    #[test]
    fn test_committee_entry_methods() {
        let file: Advising = serde_norway::from_str(YAML).unwrap();
        assert_eq!(file.committees[0].id_base(), "sam-student");
        assert_eq!(
            file.committees[0].summary(),
            "Sam Student (PhD (HCI) – in progress) – committee member"
        );
        assert_eq!(file.committees[1].summary(), "Lee Learner (MS) – advisor");
        assert_eq!(file.committees[1].date(), None);
    }

    #[test]
    fn test_check_flags_blank_student() {
        let mut file: Advising = serde_norway::from_str(YAML).unwrap();
        file.committees[0].student = String::new();
        let mut found = Vec::new();
        file.check(&mut found);
        assert_eq!(found.len(), 1);
    }
}
