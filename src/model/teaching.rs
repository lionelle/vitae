//! `teaching.yml`: courses taught, one entry per course as the CV groups them.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Entry, entry_id};
use crate::date::{Date, Span};
use crate::id;
use crate::problem::{Checker, Problem};

/// The file this module maps.
pub const FILE: &str = "teaching.yml";

/// A course as the CV lists it: one or more catalogue courses taught together,
/// with the terms it was offered.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Course {
    /// Stable id, assigned by vitae.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// The course's name on the CV.
    pub title: String,
    /// The code(s) the CV shows (`CS 5001/5003`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cv_code: Option<String>,
    /// Where it was taught; the CV groups courses by school.
    pub school: String,
    /// `false` leaves the course out of `vitae export` (and off the website).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<bool>,
    /// The catalogue courses, as the website lists them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub courses: Vec<Listing>,
    /// Notes on the course; long CV only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bullets: Vec<String>,
    /// Each term it was taught; long CV only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub offerings: Vec<Offering>,
}

/// A catalogue course.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Listing {
    /// The catalogue code (`CS5001`).
    pub code: String,
    /// The catalogue name.
    pub name: String,
    /// The catalogue description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// A term a course was taught.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Offering {
    /// The term (`Fall 2024`).
    pub term: Date,
    /// Anything worth adding (`25 students, online`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Records everything wrong with `courses` in `found`.
pub fn check(courses: &[Course], found: &mut Vec<Problem>) {
    let mut check = Checker::new(FILE, found);
    for course in courses {
        check.non_empty(&course.id, "title", &course.title);
        check.non_empty(&course.id, "school", &course.school);
        for (i, listing) in course.courses.iter().enumerate() {
            check.non_empty(&course.id, &format!("courses[{i}].code"), &listing.code);
        }
    }
    check.unique_ids("id", courses.iter().map(Entry::id));
}

impl Course {
    /// Whether the course is on the website (in `vitae export`).
    #[must_use]
    pub fn on_site(&self) -> bool {
        self.site != Some(false)
    }
}

impl Entry for Course {
    entry_id!(id);
    fn id_base(&self) -> String {
        id::base(self.cv_code.as_deref().unwrap_or(&self.title), None)
    }
    fn summary(&self) -> String {
        match &self.cv_code {
            Some(code) => format!("{code} {}, {}", self.title, self.school),
            None => format!("{}, {}", self.title, self.school),
        }
    }
    /// The latest term it was taught.
    fn date(&self) -> Option<Date> {
        self.offerings
            .iter()
            .map(|o| o.term)
            .max_by_key(|term| term.sort_key())
    }
    /// Each term it was taught.
    fn spans(&self) -> Vec<Span> {
        self.offerings.iter().map(|o| Span::on(o.term)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One course with two offerings.
    const YAML: &str = "\
- title: Intro to CS
  cv_code: CS 101/102
  school: Example University
  courses:
  - code: CS101
    name: Intro to CS
    description: Basics.
  offerings:
  - term: Fall 2024
    note: 30 students
  - term: Spring 2025
";

    #[test]
    fn test_courses_parse_and_round_trip() {
        let courses: Vec<Course> = serde_norway::from_str(YAML).unwrap();
        assert_eq!(serde_norway::to_string(&courses).unwrap(), YAML);
    }

    #[test]
    fn test_course_entry_methods() {
        let mut courses: Vec<Course> = serde_norway::from_str(YAML).unwrap();
        assert_eq!(courses[0].id_base(), "cs-101-102");
        assert_eq!(
            courses[0].summary(),
            "CS 101/102 Intro to CS, Example University"
        );
        assert_eq!(
            courses[0].date().map(|d| d.to_string()),
            Some("Spring 2025".into())
        );
        courses[0].cv_code = None;
        courses[0].offerings.clear();
        assert_eq!(courses[0].id_base(), "intro-cs");
        assert_eq!(courses[0].summary(), "Intro to CS, Example University");
        assert_eq!(courses[0].date(), None);
    }

    #[test]
    fn test_check_flags_blank_code() {
        let mut courses: Vec<Course> = serde_norway::from_str(YAML).unwrap();
        courses[0].courses[0].code = String::new();
        let mut found = Vec::new();
        check(&courses, &mut found);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].field.as_deref(), Some("courses[0].code"));
    }

    #[test]
    fn test_offering_rejects_bad_term() {
        assert!(serde_norway::from_str::<Offering>("term: Autumn 2024\n").is_err());
    }

    #[test]
    fn test_spans_are_each_term_taught() {
        let mut courses: Vec<Course> = serde_norway::from_str(YAML).unwrap();
        let spans = courses[0].spans();
        let terms: Vec<String> = spans.iter().map(|s| s.start.to_string()).collect();
        assert_eq!(terms, ["Fall 2024", "Spring 2025"]);
        assert!(spans.iter().all(|s| s.end == Some(s.start)));
        courses[0].offerings.clear();
        assert_eq!(courses[0].spans(), []);
    }
}
