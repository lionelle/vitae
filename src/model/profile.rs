//! `profile.yml`: who the CV is about, with education and certifications.
//!
//! Contact details (phone, email, address) are not here: they live in
//! `private.yml`, which nothing exports.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Entry, entry_id};
use crate::date::Date;
use crate::id;
use crate::problem::{Checker, Problem};

/// The file this module maps.
pub const FILE: &str = "profile.yml";

/// Who the CV is about.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    /// Full name, as it heads the CV and appears in author lists.
    pub name: String,
    /// Shown after the name on the CV (`Ph.D.`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suffix: Option<String>,
    /// A one-line description under the name (`Senior Software Engineer`);
    /// the CVs fall back to current positions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headline: Option<String>,
    /// A short paragraph about you, for the résumé and the website.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// Where you are, as a résumé prints it (`Boston, MA`). Public; the
    /// street address belongs in `private.yml`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    /// ORCID iD, without the URL (`0000-0002-1825-0097`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orcid: Option<String>,
    /// OpenAlex author id (`A5039005973`), used to find new publications.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub openalex: Option<String>,
    /// Personal website URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub website: Option<String>,
    /// Research interests, most important first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub interests: Vec<String>,
    /// A sentence introducing the teaching section of the long CV.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub teaching_summary: Option<String>,
    /// Topics taught, shown under the teaching summary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub teaching_topics: Option<String>,
    /// Degrees, newest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub education: Vec<Degree>,
    /// Certifications and licences, listed under Education in the long CV.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub certifications: Vec<Certification>,
}

/// A degree.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Degree {
    /// Stable id, assigned by vitae.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// The degree (`PhD`).
    pub degree: String,
    /// The field (`Computer Science`).
    pub field: String,
    /// The awarding school.
    pub school: String,
    /// When it was awarded (`Dec 2021`).
    pub date: Date,
    /// What to call the thesis (`Dissertation`, `Thesis`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thesis_label: Option<String>,
    /// The thesis title; long CV only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thesis: Option<String>,
    /// Focus areas; long CV only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<String>,
    /// The committee, advisor first; long CV only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub committee: Option<String>,
}

/// A certification or licence.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Certification {
    /// Stable id, assigned by vitae.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// What it is.
    pub name: String,
    /// Who issued it, and where.
    pub issuer: String,
    /// When it was issued.
    pub date: Date,
}

impl Profile {
    /// The address of the profile's ORCID record, when it has an `orcid`.
    #[must_use]
    pub fn orcid_url(&self) -> Option<String> {
        self.orcid
            .as_ref()
            .map(|id| format!("https://orcid.org/{id}"))
    }

    /// Records everything wrong with the profile in `found`.
    pub fn check(&self, found: &mut Vec<Problem>) {
        let mut check = Checker::new(FILE, found);
        check.non_empty("", "name", &self.name);
        check.web_address("", "website", self.website.as_deref());
        for degree in &self.education {
            check.non_empty(&degree.id, "degree", &degree.degree);
            check.non_empty(&degree.id, "school", &degree.school);
        }
        for cert in &self.certifications {
            check.non_empty(&cert.id, "name", &cert.name);
        }
        check.unique_ids("education.id", self.education.iter().map(Entry::id));
        check.unique_ids(
            "certifications.id",
            self.certifications.iter().map(Entry::id),
        );
    }
}

impl Entry for Degree {
    entry_id!(id);
    fn id_base(&self) -> String {
        id::base(&self.degree, Some(self.date.year()))
    }
    fn summary(&self) -> String {
        format!("{}, {}, {}", self.degree, self.field, self.school)
    }
    fn date(&self) -> Option<Date> {
        Some(self.date)
    }
}

impl Entry for Certification {
    entry_id!(id);
    fn id_base(&self) -> String {
        id::base(&self.name, None)
    }
    fn summary(&self) -> String {
        format!("{}, {}", self.name, self.issuer)
    }
    fn date(&self) -> Option<Date> {
        Some(self.date)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_check_refuses_a_website_that_is_not_a_web_address() {
        let profile: Profile =
            serde_norway::from_str("name: A\nwebsite: 'javascript:alert(1)'\n").unwrap();
        let mut found = Vec::new();
        profile.check(&mut found);
        let fields: Vec<_> = found.iter().filter_map(|p| p.field.as_deref()).collect();
        assert_eq!(fields, ["website"]);
    }
    use crate::model::assign_ids;

    /// A profile with one degree and one certification.
    const YAML: &str = "\
name: Ada Example
suffix: Ph.D.
education:
- degree: PhD
  field: Computer Science
  school: Example University
  date: Dec 2021
  thesis: On Examples
certifications:
- name: First Aid
  issuer: Red Cross
  date: May 2011
";

    #[test]
    fn test_profile_parses_and_round_trips() {
        let profile: Profile = serde_norway::from_str(YAML).unwrap();
        assert_eq!(profile.education[0].date.to_string(), "Dec 2021");
        assert_eq!(serde_norway::to_string(&profile).unwrap(), YAML);
    }

    #[test]
    fn test_profile_rejects_unknown_field() {
        let err = serde_norway::from_str::<Profile>("name: A\nnmae: B\n").unwrap_err();
        assert!(err.to_string().contains("unknown field `nmae`"), "{err}");
    }

    #[test]
    fn test_profile_requires_name() {
        assert!(serde_norway::from_str::<Profile>("suffix: X\n").is_err());
    }

    #[test]
    fn test_profile_ids_and_summaries() {
        let mut profile: Profile = serde_norway::from_str(YAML).unwrap();
        assign_ids(&mut profile.education);
        assign_ids(&mut profile.certifications);
        assert_eq!(profile.education[0].id, "phd-2021");
        assert_eq!(profile.certifications[0].id, "first-aid");
        assert_eq!(
            profile.education[0].summary(),
            "PhD, Computer Science, Example University"
        );
        assert_eq!(profile.certifications[0].summary(), "First Aid, Red Cross");
        assert_eq!(profile.certifications[0].date().map(Date::year), Some(2011));
    }

    #[test]
    fn test_profile_check_flags_blank_fields_and_duplicate_ids() {
        let mut profile: Profile = serde_norway::from_str(YAML).unwrap();
        profile.name = " ".into();
        profile.education.push(profile.education[0].clone());
        profile.education[0].id = "x".into();
        profile.education[1].id = "x".into();
        profile.education[1].school = String::new();
        let mut found = Vec::new();
        profile.check(&mut found);
        let text: Vec<String> = found.iter().map(ToString::to_string).collect();
        assert_eq!(
            text,
            [
                "profile.yml name: must not be empty",
                "profile.yml [x] school: must not be empty",
                "profile.yml [x] education.id: is used by more than one entry",
            ]
        );
    }
}
