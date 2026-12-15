//! `projects.yml`: software, programs and other work you lead or helped
//! build, as a website shows them (cards on a home page, a projects page).
//! The CVs leave them out unless `[cv] show` names `projects`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Entry, Link, check_links, check_span, entry_id, is_false, span_date};
use crate::date::{Date, Span};
use crate::id;
use crate::problem::{Checker, Problem};

/// The file this module maps.
pub const FILE: &str = "projects.yml";

/// A project.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Project {
    /// Stable id, assigned by vitae.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// Its name.
    pub title: String,
    /// What it is and does, in a sentence or a short paragraph.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Its home: a web address, or a path on your website.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// More links, which a website shows under the description (the CVs
    /// leave them out).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<Link>,
    /// Your part in it (`lead`, `maintainer`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// Where it stands (`active`, `alpha`, `archive`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// When it started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<Date>,
    /// When it ended; leave out while current.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<Date>,
    /// Feature it: a website puts highlighted projects on its home page.
    #[serde(default, skip_serializing_if = "is_false")]
    pub highlight: bool,
    /// `false` keeps it off the website and out of the export.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<bool>,
}

/// Records everything wrong with `projects` in `found`.
pub fn check(projects: &[Project], found: &mut Vec<Problem>) {
    let mut check = Checker::new(FILE, found);
    for project in projects {
        let id = project.id.as_str();
        check.non_empty(id, "title", &project.title);
        check.site_link(id, "url", project.url.as_deref());
        check_links(&mut check, id, "links", &project.links);
        check_span(&mut check, id, project.start, project.end);
    }
    check.unique_ids("id", projects.iter().map(Entry::id));
}

impl Project {
    /// Whether it is still going: no `end`.
    #[must_use]
    pub fn is_current(&self) -> bool {
        self.end.is_none()
    }

    /// Whether it is on the website (in `vitae export`).
    #[must_use]
    pub fn on_site(&self) -> bool {
        self.site != Some(false)
    }
}

impl Entry for Project {
    entry_id!(id);
    fn id_base(&self) -> String {
        id::base(&self.title, self.start.map(Date::year))
    }
    fn summary(&self) -> String {
        match &self.role {
            Some(role) => format!("{} ({role})", self.title),
            None => self.title.clone(),
        }
    }
    fn date(&self) -> Option<Date> {
        self.start.map(|start| span_date(start, self.end))
    }
    fn ongoing(&self) -> bool {
        self.is_current()
    }
    /// Its start to its end, open while current; none without a start.
    fn spans(&self) -> Vec<Span> {
        let span = |start| Span {
            start,
            end: self.end,
        };
        self.start.map(span).into_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A current, highlighted project with a link, and a finished one kept
    /// off the website.
    const YAML: &str = "\
- title: Queue Tools
  description: A small job-queue library.
  url: https://code.example.com/queue/
  links:
  - label: Docs
    url: /projects/queue/
  role: lead
  status: active
  start: 2021
  highlight: true
- title: Old Portal
  role: designer
  status: archive
  start: 2015
  end: 2018
  site: false
";

    /// The projects in [`YAML`].
    fn projects() -> Vec<Project> {
        serde_norway::from_str(YAML).unwrap()
    }

    /// The problems `check` finds in `projects`, as text.
    fn problems(projects: &[Project]) -> Vec<String> {
        crate::testing::problems(|found| check(projects, found))
    }

    #[test]
    fn test_projects_parse_and_round_trip() {
        assert_eq!(serde_norway::to_string(&projects()).unwrap(), YAML);
        let bare: Vec<Project> = serde_norway::from_str("- title: T\n").unwrap();
        assert!(bare[0].on_site() && !bare[0].highlight && bare[0].is_current());
        assert!(!projects()[1].on_site());
    }

    #[test]
    fn test_project_entry_methods() {
        let [current, old] = <[Project; 2]>::try_from(projects()).unwrap();
        assert_eq!(current.id_base(), "queue-tools-2021");
        assert_eq!(current.summary(), "Queue Tools (lead)");
        assert_eq!(current.date(), Some(Date::Year(2021)));
        assert_eq!(
            old.date(),
            Some(Date::Year(2018)),
            "a span sorts on its end"
        );
        assert!(current.ongoing() && !old.ongoing() && !old.is_current());
        let undated: Vec<Project> = serde_norway::from_str("- title: Idea\n").unwrap();
        let idea = &undated[0];
        assert_eq!((idea.summary(), idea.date()), ("Idea".to_owned(), None));
        assert!(idea.ongoing(), "no end: current, in the CV and in `list`");
    }

    #[test]
    fn test_check_accepts_the_sample() {
        assert_eq!(problems(&projects()), Vec::<String>::new());
    }

    #[test]
    fn test_check_flags_blank_fields_bad_links_and_ranges() {
        let mut projects = projects();
        projects[0].title = " ".into();
        projects[0].url = Some("javascript:alert(1)".into());
        projects[0].links[0].label = String::new();
        projects[0].links[0].url = "file:///etc/passwd".into();
        projects[1].end = Some(Date::Year(2010));
        let found = problems(&projects);
        let fields: Vec<&str> = found
            .iter()
            .map(|p| p.split_once(": ").map_or("", |(head, _)| head))
            .collect();
        assert_eq!(
            fields,
            [
                "projects.yml title",
                "projects.yml url",
                "projects.yml links[0].label",
                "projects.yml links[0].url",
                "projects.yml end",
            ],
            "{found:?}"
        );
    }

    #[test]
    fn test_check_flags_an_end_without_a_start() {
        let mut projects = projects();
        projects[1].start = None;
        assert_eq!(
            problems(&projects),
            ["projects.yml end: an end needs a start"]
        );
    }

    #[test]
    fn test_spans_run_from_the_start_and_need_one() {
        let [current, old] = <[Project; 2]>::try_from(projects()).unwrap();
        let span = crate::testing::years;
        assert_eq!(current.spans(), [span(2021, None)]);
        assert_eq!(old.spans(), [span(2015, Some(2018))]);
        let undated: Vec<Project> = serde_norway::from_str("- title: Idea\n").unwrap();
        assert_eq!(undated[0].spans(), []);
    }
}
