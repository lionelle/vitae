//! Problems found while loading and checking a data folder.
//!
//! Loading keeps going past a bad file or entry so `vitae check` can list
//! everything at once. Each problem names the file, and the entry id and field
//! when it has them.

use std::fmt;

use serde::Serialize;

use crate::link;

/// `count` and `noun`, plural when `count` is not one (`entry` → `entries`).
/// It lives here, not in the CLI, because the library's own messages use
/// it too: [`Error::Invalid`](crate::error::Error::Invalid) counts its
/// problems with it.
#[must_use]
pub fn plural(count: usize, noun: &str) -> String {
    match (count, noun.strip_suffix('y')) {
        (1, _) => format!("1 {noun}"),
        (_, Some(stem)) => format!("{count} {stem}ies"),
        (_, None) => format!("{count} {noun}s"),
    }
}

/// How serious a [`Problem`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// The data is wrong; commands that read or write it refuse to run.
    Error,
    /// Worth knowing, but nothing is wrong enough to stop.
    Warning,
}

/// One thing wrong (or worth a look) in the data folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Problem {
    /// How serious it is.
    pub severity: Severity,
    /// The file, relative to the data folder (`employment.yml`).
    pub file: String,
    /// The entry's id, when the problem is in one entry.
    pub id: Option<String>,
    /// The field, when the problem is in one field.
    pub field: Option<String>,
    /// What is wrong.
    pub message: String,
}

impl Problem {
    /// An error in `file`.
    pub fn error(file: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(Severity::Error, file, message)
    }

    /// A warning about `file`.
    pub fn warning(file: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(Severity::Warning, file, message)
    }

    /// A problem with no entry or field yet.
    fn new(severity: Severity, file: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            severity,
            file: file.into(),
            id: None,
            field: None,
            message: message.into(),
        }
    }

    /// The same problem, placed in the entry with this id. An empty id
    /// leaves the problem without an entry.
    #[must_use]
    pub fn with_id(mut self, id: impl Into<String>) -> Self {
        let id = id.into();
        self.id = (!id.is_empty()).then_some(id);
        self
    }

    /// The same problem, placed in this field (none when empty).
    #[must_use]
    pub fn with_field(mut self, field: impl Into<String>) -> Self {
        let field = field.into();
        self.field = (!field.is_empty()).then_some(field);
        self
    }

    /// Whether this problem stops commands from running.
    #[must_use]
    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.severity == Severity::Warning {
            f.write_str("warning: ")?;
        }
        f.write_str(&self.file)?;
        if let Some(id) = &self.id {
            write!(f, " [{id}]")?;
        }
        if let Some(field) = &self.field {
            write!(f, " {field}")?;
        }
        write!(f, ": {}", self.message)
    }
}

/// Collects problems for one file, so each check need not repeat the name.
#[derive(Debug)]
pub struct Checker<'a> {
    /// The file being checked.
    file: &'a str,
    /// What has been found so far, across every file.
    found: &'a mut Vec<Problem>,
}

impl<'a> Checker<'a> {
    /// A checker for `file` that appends to `found`.
    pub fn new(file: &'a str, found: &'a mut Vec<Problem>) -> Self {
        Self { file, found }
    }

    /// Records an error in the entry `id`, field `field`.
    pub fn error(&mut self, id: &str, field: &str, message: impl Into<String>) {
        let problem = Problem::error(self.file, message)
            .with_id(id)
            .with_field(field);
        self.found.push(problem);
    }

    /// Records a warning about the entry `id`.
    pub fn warning(&mut self, id: &str, message: impl Into<String>) {
        self.field_warning(id, "", message);
    }

    /// Records a warning about `field` of the entry `id`.
    pub fn field_warning(&mut self, id: &str, field: &str, message: impl Into<String>) {
        let problem = Problem::warning(self.file, message)
            .with_id(id)
            .with_field(field);
        self.found.push(problem);
    }

    /// Records an error when `value` is empty or only whitespace.
    pub fn non_empty(&mut self, id: &str, field: &str, value: &str) {
        if value.trim().is_empty() {
            self.error(id, field, "must not be empty");
        }
    }

    /// Records an error unless `value`, when there is one, is a web address
    /// ([`link::is_web_address`]): another scheme could run something when
    /// the link is clicked.
    pub fn web_address(&mut self, id: &str, field: &str, value: Option<&str>) {
        if value.is_some_and(|url| !link::is_web_address(url)) {
            self.error(id, field, "must be a web address (http:// or https://)");
        }
    }

    /// Like [`Checker::web_address`], but a path on the website itself
    /// (`/teaching/`) will do too: a link the website, not the CV, follows.
    pub fn site_link(&mut self, id: &str, field: &str, value: Option<&str>) {
        if value.is_some_and(|url| !link::is_site_path(url) && !link::is_web_address(url)) {
            self.error(
                id,
                field,
                "must be a path on the site (/teaching/) or a web address",
            );
        }
    }

    /// Records an error, in `field`, for every id in `ids` that appears more
    /// than once.
    pub fn unique_ids<'i>(&mut self, field: &str, ids: impl IntoIterator<Item = &'i str>) {
        let mut seen = std::collections::HashSet::new();
        for id in ids {
            if !id.is_empty() && !seen.insert(id) {
                self.error(id, field, "is used by more than one entry");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_web_address_and_site_link_record_errors_only_for_bad_links() {
        let mut found = Vec::new();
        let mut check = Checker::new("f.yml", &mut found);
        check.web_address("a", "website", None);
        check.web_address("a", "website", Some("https://a.org"));
        check.site_link("b", "url", Some("/teaching/"));
        check.web_address("c", "website", Some("javascript:alert(1)"));
        check.site_link("d", "url", Some("run:/usr/bin/true"));
        let ids: Vec<Option<&str>> = found.iter().map(|p| p.id.as_deref()).collect();
        assert_eq!(ids, [Some("c"), Some("d")]);
    }

    #[test]
    fn test_plural_counts_and_spells_y_as_ies() {
        assert_eq!(plural(1, "entry"), "1 entry");
        assert_eq!(plural(0, "entry"), "0 entries");
        assert_eq!(plural(2, "warning"), "2 warnings");
        assert_eq!(plural(1, "error"), "1 error");
    }

    #[test]
    fn test_problem_display_forms() {
        let cases = [
            (Problem::error("a.yml", "bad"), "a.yml: bad"),
            (
                Problem::error("a.yml", "bad").with_id("x"),
                "a.yml [x]: bad",
            ),
            (
                Problem::error("a.yml", "bad")
                    .with_id("x")
                    .with_field("end"),
                "a.yml [x] end: bad",
            ),
            (Problem::warning("a.yml", "hm"), "warning: a.yml: hm"),
            (Problem::error("a.yml", "bad").with_id(""), "a.yml: bad"),
        ];
        for (problem, expected) in cases {
            assert_eq!(problem.to_string(), expected);
        }
    }

    #[test]
    fn test_problem_is_error() {
        assert!(Problem::error("a", "b").is_error());
        assert!(!Problem::warning("a", "b").is_error());
    }

    #[test]
    fn test_checker_non_empty_flags_blank_and_whitespace() {
        let mut found = Vec::new();
        let mut check = Checker::new("f.yml", &mut found);
        check.non_empty("i", "title", "ok");
        check.non_empty("i", "title", "");
        check.non_empty("i", "org", "  \t");
        assert_eq!(found.len(), 2);
        assert_eq!(found[1].to_string(), "f.yml [i] org: must not be empty");
    }

    #[test]
    fn test_checker_unique_ids_reports_each_repeat_and_skips_empty() {
        let mut found = Vec::new();
        Checker::new("f.yml", &mut found).unique_ids("id", ["a", "b", "a", "", "", "a"]);
        assert_eq!(found.len(), 2);
        assert!(found.iter().all(|p| p.id.as_deref() == Some("a")));
    }

    #[test]
    fn test_checker_warning_has_no_field() {
        let mut found = Vec::new();
        Checker::new("f.yml", &mut found).warning("x", "to review");
        assert_eq!(found[0].severity, Severity::Warning);
        assert_eq!(found[0].field, None);
    }

    #[test]
    fn test_checker_field_warning_names_its_field() {
        let mut found = Vec::new();
        let mut check = Checker::new("f.toml", &mut found);
        check.field_warning("", "cv.show", "does nothing");
        check.field_warning("x", "", "no field");
        let text: Vec<String> = found.iter().map(ToString::to_string).collect();
        assert_eq!(
            text,
            [
                "warning: f.toml cv.show: does nothing",
                "warning: f.toml [x]: no field"
            ]
        );
    }
}
