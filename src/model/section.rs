//! Section names, as the CLI and MCP tools take them.

use std::fmt;

use super::{
    Cv, Entry, EntryView, advising, bib, custom, employment, grants, news, profile, projects,
    service, teaching,
};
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
    /// `publications.bib`, without its talks.
    Publications,
    /// Talks: the entries in `publications.bib` whose `keywords` include
    /// `talk`.
    Presentations,
    /// Roles in `service.yml`.
    Service,
    /// Committees in `advising.yml`.
    Advising,
    /// Items in `grants.yml`.
    Grants,
    /// Projects in `projects.yml`: exported, but left out of the CVs
    /// unless `[cv] show` names them.
    Projects,
    /// Stories in `news.yml`: exported, but left out of the CVs unless
    /// `[cv] show` names them.
    News,
    /// A user-defined section, by name.
    Custom(String),
}

/// The pseudo-section `vitae add` takes for a term taught: it adds an
/// offering to a course. Reserved, so no user-defined section takes it.
pub const SEMESTER: &str = "semester";

/// Whether `name` names the pseudo-section [`SEMESTER`] (in any case, and
/// as `semesters` too).
#[must_use]
pub fn is_semester(name: &str) -> bool {
    let name = name.trim().to_ascii_lowercase();
    name == SEMESTER || name.strip_suffix('s') == Some(SEMESTER)
}

/// Built-in sections with their names and accepted aliases, in CV order.
const BUILT_IN: [(Section, &str, &[&str]); 11] = [
    (Section::Education, "education", &["degrees"]),
    (Section::Certifications, "certifications", &["certs"]),
    (Section::Employment, "employment", &["positions", "jobs"]),
    (Section::Teaching, "teaching", &["courses"]),
    (Section::Publications, "publications", &["papers", "pubs"]),
    (Section::Presentations, "presentations", &["talks"]),
    (Section::Advising, "advising", &["committees"]),
    (Section::Grants, "grants", &["awards"]),
    (Section::Service, "service", &["roles"]),
    (Section::Projects, "projects", &["software"]),
    (Section::News, "news", &["press", "stories", "story"]),
];

impl Section {
    /// The section called `name` (or one of its aliases) in `cv`.
    ///
    /// # Errors
    ///
    /// [`Error::Usage`] naming every section when there is no such section.
    /// A singular (`talk`, `paper`) names the section its plural does,
    /// unless a user-defined section has that exact name.
    pub fn parse(name: &str, cv: &Cv) -> Result<Self> {
        let lower = name.trim().to_ascii_lowercase();
        if let Some(section) = built_in(&lower) {
            return Ok(section.clone());
        }
        if cv.custom_section(&lower).is_some() {
            return Ok(Self::Custom(lower));
        }
        let plural = format!("{lower}s");
        if let Some(section) = built_in(&plural) {
            return Ok(section.clone());
        }
        if cv.custom_section(&plural).is_some() {
            return Ok(Self::Custom(plural));
        }
        let names: Vec<String> = Self::all(cv).iter().map(ToString::to_string).collect();
        Err(Error::Usage(format!(
            "no section `{name}`; sections are: {}",
            names.join(", ")
        )))
    }

    /// Whether the CVs leave the section out unless `[cv] show` names it:
    /// projects and news, which are kept for a website.
    #[must_use]
    pub fn is_opt_in(&self) -> bool {
        matches!(self, Self::Projects | Self::News)
    }

    /// The sections `names` give in `cv`, in order, skipping any name that
    /// is no section: for lists in `vitae.toml`, whose check reports those.
    pub fn parse_known<'a>(names: &'a [String], cv: &'a Cv) -> impl Iterator<Item = Self> + 'a {
        names.iter().filter_map(|name| Self::parse(name, cv).ok())
    }

    /// The sections `names` give in `cv` (blank names skipped), each once,
    /// in the order of [`Section::all`]: for a render that keeps only some.
    ///
    /// # Errors
    ///
    /// [`Error::Usage`] when a name is no section of `cv`.
    pub fn parse_all(names: &[String], cv: &Cv) -> Result<Vec<Self>> {
        let asked = names
            .iter()
            .filter(|name| !name.trim().is_empty())
            .map(|name| Self::parse(name, cv))
            .collect::<Result<Vec<Self>>>()?;
        let all = Self::all(cv);
        Ok(all.into_iter().filter(|s| asked.contains(s)).collect())
    }

    /// Whether `name` is taken by a built-in section or alias, the singular
    /// of one, or [`SEMESTER`].
    #[must_use]
    pub fn is_reserved(name: &str) -> bool {
        is_semester(name) || built_in(name).is_some() || built_in(&format!("{name}s")).is_some()
    }

    /// The file the section's entries are kept in, relative to the data
    /// folder.
    #[must_use]
    pub fn file(&self) -> String {
        let file = match self {
            Self::Education | Self::Certifications => profile::FILE,
            Self::Employment => employment::FILE,
            Self::Teaching => teaching::FILE,
            Self::Publications | Self::Presentations => bib::FILE,
            Self::Service => service::FILE,
            Self::Advising => advising::FILE,
            Self::Grants => grants::FILE,
            Self::Projects => projects::FILE,
            Self::News => news::FILE,
            Self::Custom(name) => return custom::file(name),
        };
        file.to_owned()
    }

    /// Whether the section's entries are in `publications.bib` (papers and
    /// talks), edited as BibTeX rather than YAML.
    #[must_use]
    pub fn is_bib(&self) -> bool {
        matches!(self, Self::Publications | Self::Presentations)
    }

    /// Whether the section is the talks: the `.bib` entries whose
    /// `keywords` include `talk`.
    #[must_use]
    pub fn is_talks(&self) -> bool {
        matches!(self, Self::Presentations)
    }

    /// The built-in sections, in CV order.
    pub fn built_ins() -> impl Iterator<Item = Self> {
        BUILT_IN.iter().map(|(section, _, _)| section.clone())
    }

    /// Every section in `cv`: the built-in ones, then user-defined ones.
    #[must_use]
    pub fn all(cv: &Cv) -> Vec<Self> {
        Self::built_ins()
            .chain(cv.custom.iter().map(super::CustomSection::section))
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

/// The built-in section called `name` or one of its aliases (lowercase).
fn built_in(name: &str) -> Option<&'static Section> {
    BUILT_IN
        .iter()
        .find(|(_, n, aliases)| *n == name || aliases.contains(&name))
        .map(|(section, _, _)| section)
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
            Section::Presentations => views(name, &self.talks),
            Section::Service => views(name, service::roles(&self.service)),
            Section::Advising => views(name, &self.advising.committees),
            Section::Grants => views(name, &self.grants.items),
            Section::Projects => views(name, &self.projects),
            Section::News => views(name, &self.news),
            Section::Custom(custom) => {
                let section = self.custom_section(custom);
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

    /// A CV with one user-defined section named `skills`.
    fn cv_with_skills() -> Cv {
        let skills = crate::testing::custom_section("skills", "title: Skills\nlayout: list\n");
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
            ("talk", Section::Presentations),
            ("Paper", Section::Publications),
            ("position", Section::Employment),
            ("degree", Section::Education),
            ("skill", Section::Custom("skills".into())),
        ];
        for (name, expected) in cases {
            assert_eq!(Section::parse(name, &cv).unwrap(), expected, "{name}");
        }
    }

    #[test]
    fn test_parse_known_skips_names_that_are_no_section() {
        let names: Vec<String> = ["Talks", "hobbies", "skill", "", "grant"]
            .map(str::to_owned)
            .to_vec();
        let found: Vec<Section> = Section::parse_known(&names, &cv_with_skills()).collect();
        assert_eq!(
            found,
            [
                Section::Presentations,
                Section::Custom("skills".into()),
                Section::Grants
            ]
        );
        assert_eq!(Section::parse_known(&[], &Cv::default()).count(), 0);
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
        assert!(err.ends_with("service, projects, news, skills"), "{err}");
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
    fn test_is_opt_in_only_projects_and_news() {
        let opt_in: Vec<Section> = Section::all(&cv_with_skills())
            .into_iter()
            .filter(Section::is_opt_in)
            .collect();
        assert_eq!(opt_in, [Section::Projects, Section::News]);
        for name in ["projects", "project", "software"] {
            assert_eq!(
                Section::parse(name, &Cv::default()).unwrap(),
                Section::Projects
            );
        }
        for name in ["news", "press", "stories", "story"] {
            assert_eq!(Section::parse(name, &Cv::default()).unwrap(), Section::News);
        }
    }

    #[test]
    fn test_is_reserved() {
        assert!(Section::is_reserved("talks"));
        assert!(Section::is_reserved("service"));
        assert!(!Section::is_reserved("skills"));
        assert!(Section::is_reserved("talk"));
        assert!(Section::is_reserved("position"));
        assert!(Section::is_reserved("semester") && Section::is_reserved("semesters"));
    }

    #[test]
    fn test_is_bib_only_for_papers_and_talks() {
        let cv = cv_with_skills();
        let bib: Vec<Section> = Section::all(&cv)
            .into_iter()
            .filter(Section::is_bib)
            .collect();
        assert_eq!(bib, [Section::Publications, Section::Presentations]);
    }

    #[test]
    fn test_file_of_every_section() {
        let cv = cv_with_skills();
        let files: Vec<String> = Section::all(&cv).iter().map(Section::file).collect();
        assert_eq!(
            files,
            [
                "profile.yml",
                "profile.yml",
                "employment.yml",
                "teaching.yml",
                "publications.bib",
                "publications.bib",
                "advising.yml",
                "grants.yml",
                "service.yml",
                "projects.yml",
                "news.yml",
                "sections/skills.yml",
            ]
        );
        assert_eq!(cv.custom[0].file(), Section::Custom("skills".into()).file());
    }

    #[test]
    fn test_views_of_missing_custom_section_is_empty() {
        let cv = Cv::default();
        assert_eq!(cv.views(&Section::Custom("gone".into())), []);
        assert_eq!(cv.views(&Section::Teaching), []);
    }

    #[test]
    fn test_parse_all_keeps_the_cv_order_once_and_skips_blank_names() {
        let cv = cv_with_skills();
        let names = ["skills", "talks", " ", "publication", "presentations", ""].map(String::from);
        let found = Section::parse_all(&names, &cv).unwrap();
        let expected = [
            Section::Publications,
            Section::Presentations,
            Section::Custom("skills".into()),
        ];
        assert_eq!(found, expected);
        assert_eq!(Section::parse_all(&[], &cv).unwrap(), []);
        let bad = ["talks", "hobbies"].map(String::from);
        let err = Section::parse_all(&bad, &cv).unwrap_err();
        assert!(err.to_string().contains("no section `hobbies`"), "{err}");
    }
}
