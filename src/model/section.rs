//! Section names, as the CLI and MCP tools take them.

use std::fmt;

use super::{Cv, Entry, EntryView, service};
use crate::error::{Error, Result};

/// A section of the CV that holds entries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Section {
    /// Degrees, from `profile.yml`.
    Education,
    /// Certifications, from `profile.yml`.
    Certifications,
    /// `employment.yml`.
    Employment,
    /// `teaching.yml`.
    Teaching,
    /// `publications.bib`.
    Publications,
    /// Talks in `presentations.yml`.
    Presentations,
    /// Roles in `service.yml`.
    Service,
    /// Committees in `advising.yml`.
    Advising,
    /// Items in `grants.yml`.
    Grants,
    /// A user-defined section, by name.
    Custom(String),
}

/// Built-in sections with their names and accepted aliases, in CV order.
const BUILT_IN: [(Section, &str, &[&str]); 9] = [
    (Section::Education, "education", &["degrees"]),
    (Section::Certifications, "certifications", &["certs"]),
    (Section::Employment, "employment", &["positions", "jobs"]),
    (Section::Teaching, "teaching", &["courses"]),
    (Section::Publications, "publications", &["papers", "pubs"]),
    (Section::Presentations, "presentations", &["talks"]),
    (Section::Advising, "advising", &["committees"]),
    (Section::Grants, "grants", &["awards"]),
    (Section::Service, "service", &["roles"]),
];

impl Section {
    /// The section called `name` (or one of its aliases) in `cv`.
    ///
    /// # Errors
    ///
    /// [`Error::Usage`] naming every section when there is no such section.
    pub fn parse(name: &str, cv: &Cv) -> Result<Self> {
        let lower = name.trim().to_ascii_lowercase();
        let built_in = BUILT_IN
            .iter()
            .find(|(_, n, aliases)| *n == lower || aliases.contains(&lower.as_str()));
        if let Some((section, _, _)) = built_in {
            return Ok(section.clone());
        }
        if cv.custom.iter().any(|s| s.name == lower) {
            return Ok(Self::Custom(lower));
        }
        let names: Vec<String> = Self::all(cv).iter().map(ToString::to_string).collect();
        Err(Error::Usage(format!(
            "no section `{name}`; sections are: {}",
            names.join(", ")
        )))
    }

    /// Whether `name` is taken by a built-in section or alias.
    #[must_use]
    pub fn is_reserved(name: &str) -> bool {
        BUILT_IN
            .iter()
            .any(|(_, n, aliases)| *n == name || aliases.contains(&name))
    }

    /// Every section in `cv`: the built-in ones, then user-defined ones.
    #[must_use]
    pub fn all(cv: &Cv) -> Vec<Self> {
        let built_in = BUILT_IN.iter().map(|(section, _, _)| section.clone());
        built_in
            .chain(cv.custom.iter().map(|s| Self::Custom(s.name.clone())))
            .collect()
    }

    /// The section's name.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Custom(name) => name,
            built_in => BUILT_IN
                .iter()
                .find(|(s, _, _)| s == built_in)
                .map_or("", |(_, n, _)| n),
        }
    }
}

impl fmt::Display for Section {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl Cv {
    /// Every entry in `section`, in file order.
    #[must_use]
    pub fn views(&self, section: &Section) -> Vec<EntryView> {
        let name = section.name();
        match section {
            Section::Education => views(name, &self.profile.education),
            Section::Certifications => views(name, &self.profile.certifications),
            Section::Employment => views(name, &self.employment),
            Section::Teaching => views(name, &self.teaching),
            Section::Publications => views(name, &self.publications),
            Section::Presentations => views(name, &self.presentations.talks),
            Section::Service => views(name, service::roles(&self.service)),
            Section::Advising => views(name, &self.advising.committees),
            Section::Grants => views(name, &self.grants.items),
            Section::Custom(custom) => {
                let section = self.custom.iter().find(|s| &s.name == custom);
                section.map_or_default(|s| views(name, &s.entries))
            }
        }
    }
}

/// Views of `entries` in `section`.
fn views<'a, E: Entry + 'a>(
    section: &str,
    entries: impl IntoIterator<Item = &'a E>,
) -> Vec<EntryView> {
    entries
        .into_iter()
        .map(|entry| EntryView::of(section, entry))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::custom::{CustomSection, Layout};

    /// A CV with one user-defined section named `skills`.
    fn cv_with_skills() -> Cv {
        let skills = CustomSection {
            name: "skills".into(),
            title: "Skills".into(),
            layout: Layout::List,
            forms: vec![],
            after: None,
            site: true,
            entries: vec![],
        };
        Cv {
            custom: vec![skills],
            ..Cv::default()
        }
    }

    #[test]
    fn test_parse_names_aliases_and_custom() {
        let cv = cv_with_skills();
        let cases = [
            ("teaching", Section::Teaching),
            ("Talks", Section::Presentations),
            (" papers ", Section::Publications),
            ("roles", Section::Service),
            ("skills", Section::Custom("skills".into())),
        ];
        for (name, expected) in cases {
            assert_eq!(Section::parse(name, &cv).unwrap(), expected, "{name}");
        }
    }

    #[test]
    fn test_parse_unknown_lists_sections() {
        let err = Section::parse("hobbies", &cv_with_skills())
            .unwrap_err()
            .to_string();
        assert!(
            err.starts_with("no section `hobbies`; sections are: education,"),
            "{err}"
        );
        assert!(err.ends_with("service, skills"), "{err}");
    }

    #[test]
    fn test_name_and_display_round_trip() {
        let cv = cv_with_skills();
        for section in Section::all(&cv) {
            assert_eq!(Section::parse(section.name(), &cv).unwrap(), section);
            assert_eq!(section.to_string(), section.name());
        }
    }

    #[test]
    fn test_is_reserved() {
        assert!(Section::is_reserved("talks"));
        assert!(Section::is_reserved("service"));
        assert!(!Section::is_reserved("skills"));
    }

    #[test]
    fn test_views_of_missing_custom_section_is_empty() {
        let cv = Cv::default();
        assert_eq!(cv.views(&Section::Custom("gone".into())), []);
        assert_eq!(cv.views(&Section::Teaching), []);
    }
}
