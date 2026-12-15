//! `sections/*.yml`: user-defined sections such as "Programming Skills".
//!
//! Each file describes itself (title, layout, which CVs show it) and needs no
//! code change. All layouts share one entry type with optional fields; the
//! check makes sure each entry has the fields its layout needs.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Entry, check_span, entry_id, is_true, yes};
use crate::date::{Date, Span};
use crate::id;
use crate::problem::{Checker, Problem};

/// The folder, inside the data folder, that holds user-defined sections.
pub const DIR: &str = "sections";

/// A user-defined section. Its name is its file name without `.yml`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CustomSection {
    /// The file stem (`programming-skills`); not stored in the file.
    #[serde(skip)]
    pub name: String,
    /// The heading (`Programming Skills`).
    pub title: String,
    /// How entries are laid out.
    pub layout: Layout,
    /// Which CVs show the section.
    #[serde(default = "long_only", skip_serializing_if = "is_long_only")]
    pub forms: Vec<Form>,
    /// The section it follows in the CV, unless `vitae.toml` sets the order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    /// Include the section in `vitae export`.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub site: bool,
    /// The entries, in the order shown.
    #[serde(default)]
    pub entries: Vec<CustomEntry>,
}

/// How a user-defined section lays out its entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    /// A label and its items: "Languages: Rust, Python". Needs `label`, `items`.
    Categories,
    /// A title with optional details. Needs `title`.
    List,
    /// A title, organisation, dates and details, like a position. Needs
    /// `title` and `date` or `start`.
    Dated,
}

impl Layout {
    /// The layout's name, as files write it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Categories => "categories",
            Self::List => "list",
            Self::Dated => "dated",
        }
    }
}

/// The file of the user-defined section `name`, in the data folder.
#[must_use]
pub fn file(name: &str) -> String {
    format!("{DIR}/{name}.yml")
}

/// Fails unless `name` is a lowercase slug: letters, digits and hyphens,
/// starting with a letter or digit. Section names are file names.
///
/// # Errors
///
/// A message explaining the rule.
pub fn check_name(name: &str) -> Result<(), String> {
    if crate::id::is_slug(name) {
        return Ok(());
    }
    Err(format!(
        "`{name}` is not a section name: use lowercase letters, digits and hyphens (`programming-skills`)"
    ))
}

/// A CV: long, short or résumé. A user-defined section lists the ones it
/// appears in; a render builds one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Form {
    /// The full CV.
    Long,
    /// The two-page CV.
    Short,
    /// The one-page résumé.
    Resume,
}

impl Form {
    /// Every form.
    pub const ALL: [Self; 3] = [Self::Long, Self::Short, Self::Resume];

    /// The form's name, as files write it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Long => "long",
            Self::Short => "short",
            Self::Resume => "resume",
        }
    }
}

/// An entry in a user-defined section. Which fields it needs depends on the
/// section's layout.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CustomEntry {
    /// Stable id, assigned by vitae.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// The category label (`categories` layout).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// The category's items (`categories` layout).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<String>,
    /// The entry's title (`list` and `dated` layouts).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The organisation (`dated` layout).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub org: Option<String>,
    /// A link for the entry: a web address, or a path on your website
    /// (`/projects/align/`). The CVs link the title (a category's label)
    /// to a web address only; the export keeps either.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// A single date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<Date>,
    /// When it started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<Date>,
    /// When it ended; leave out while current.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<Date>,
    /// Details, one line each.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub details: Vec<String>,
    /// `true` forces it into the short CV, `false` out; the long CV and the
    /// résumé show it either way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub short: Option<bool>,
}

/// The default for `forms`: the long CV only.
pub(crate) fn long_only() -> Vec<Form> {
    vec![Form::Long]
}

/// For `skip_serializing_if`: whether `forms` is the default.
fn is_long_only(forms: &[Form]) -> bool {
    forms == [Form::Long]
}

impl CustomSection {
    /// The section this is, by its name.
    #[must_use]
    pub fn section(&self) -> super::Section {
        super::Section::Custom(self.name.clone())
    }

    /// The section's file, relative to the data folder.
    #[must_use]
    pub fn file(&self) -> String {
        super::Section::Custom(self.name.clone()).file()
    }

    /// Records everything wrong with the section in `found`.
    pub fn check(&self, found: &mut Vec<Problem>) {
        let file = self.file();
        let mut check = Checker::new(&file, found);
        check.non_empty("", "title", &self.title);
        if self.forms.is_empty() {
            check.error("", "forms", "must list at least one of long, short, resume");
        }
        for entry in &self.entries {
            entry.check(self.layout, &mut check);
        }
        check.unique_ids("id", self.entries.iter().map(Entry::id));
    }
}

impl CustomEntry {
    /// Records the fields this entry is missing for `layout`, and a link
    /// that is neither a web address nor a site path.
    fn check(&self, layout: Layout, check: &mut Checker<'_>) {
        let id = self.id.as_str();
        check.site_link(id, "url", self.url.as_deref());
        match layout {
            Layout::Categories => {
                require(check, id, "label", self.label.as_deref(), layout);
                if self.items.is_empty() {
                    check.error(id, "items", "a categories entry needs at least one item");
                }
            }
            Layout::List => require(check, id, "title", self.title.as_deref(), layout),
            Layout::Dated => {
                require(check, id, "title", self.title.as_deref(), layout);
                if self.start.is_none() && self.date.is_none() {
                    check.error(id, "date", "a dated entry needs `date` or `start`");
                }
                check_span(check, id, self.start, self.end);
            }
        }
    }
}

/// Records an error when a field `layout` needs is missing or blank.
fn require(check: &mut Checker<'_>, id: &str, field: &str, value: Option<&str>, layout: Layout) {
    if value.is_none_or(|v| v.trim().is_empty()) {
        check.error(
            id,
            field,
            format!("a {} entry needs `{field}`", layout.name()),
        );
    }
}

impl Entry for CustomEntry {
    entry_id!(id);
    fn id_base(&self) -> String {
        let text = self
            .label
            .as_deref()
            .or(self.title.as_deref())
            .unwrap_or_default();
        id::base(text, self.date().map(Date::year))
    }
    fn summary(&self) -> String {
        if let Some(label) = &self.label {
            return format!("{label}: {}", self.items.join(", "));
        }
        let title = self.title.as_deref().unwrap_or_default();
        match &self.org {
            Some(org) => format!("{title}, {org}"),
            None => title.to_owned(),
        }
    }
    fn date(&self) -> Option<Date> {
        self.date.or(self.end).or(self.start)
    }
    fn ongoing(&self) -> bool {
        self.start.is_some() && self.end.is_none() && self.date.is_none()
    }
    /// Its date, else its start to its end, else its end.
    fn spans(&self) -> Vec<Span> {
        let span = match (self.date, self.start, self.end) {
            (Some(date), _, _) | (None, None, Some(date)) => Span::on(date),
            (None, Some(start), end) => Span::new(start, end),
            (None, None, None) => return Vec::new(),
        };
        vec![span]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A categories section in the long and short CVs.
    const SKILLS: &str = "\
title: Programming Skills
layout: categories
forms:
- long
- short
after: teaching
entries:
- label: Languages
  items:
  - Rust
  - Python
";

    /// Parses `yaml` as a section named `name`.
    fn section(name: &str, yaml: &str) -> CustomSection {
        crate::testing::custom_section(name, yaml)
    }

    /// The problems `section` reports, as text.
    fn problems(section: &CustomSection) -> Vec<String> {
        crate::testing::problems(|found| section.check(found))
    }

    #[test]
    fn test_section_parses_and_round_trips() {
        let skills = section("programming-skills", SKILLS);
        assert_eq!(skills.file(), "sections/programming-skills.yml");
        assert_eq!(serde_norway::to_string(&skills).unwrap(), SKILLS);
        assert_eq!(problems(&skills), Vec::<String>::new());
    }

    #[test]
    fn test_section_defaults_long_only_and_on_site() {
        let s = section("x", "title: X\nlayout: list\n");
        assert_eq!(s.forms, [Form::Long]);
        assert!(s.site && s.entries.is_empty());
        assert_eq!(
            serde_norway::to_string(&s).unwrap(),
            "title: X\nlayout: list\nentries: []\n"
        );
    }

    #[test]
    fn test_check_categories_needs_label_and_items() {
        let s = section(
            "s",
            "title: S\nlayout: categories\nentries:\n- id: a\n  title: T\n",
        );
        assert_eq!(
            problems(&s),
            [
                "sections/s.yml [a] label: a categories entry needs `label`",
                "sections/s.yml [a] items: a categories entry needs at least one item",
            ]
        );
    }

    #[test]
    fn test_check_list_and_dated_requirements() {
        let list = section(
            "l",
            "title: L\nlayout: list\nentries:\n- id: a\n  label: x\n",
        );
        assert_eq!(
            problems(&list),
            ["sections/l.yml [a] title: a list entry needs `title`"]
        );
        let dated = section(
            "d",
            "title: D\nlayout: dated\nentries:\n- id: a\n  title: T\n",
        );
        assert_eq!(
            problems(&dated),
            ["sections/d.yml [a] date: a dated entry needs `date` or `start`"]
        );
        let range =
            "title: D\nlayout: dated\nentries:\n- id: a\n  title: T\n  start: 2020\n  end: 2019\n";
        assert_eq!(
            problems(&section("d", range)),
            ["sections/d.yml [a] end: is before start"]
        );
        let dated_ok = "title: D\nlayout: dated\nentries:\n- title: T\n  date: 2020\n";
        assert_eq!(problems(&section("d", dated_ok)), Vec::<String>::new());
        let end_only =
            "title: D\nlayout: dated\nentries:\n- id: a\n  title: T\n  date: 2020\n  end: 2021\n";
        assert_eq!(
            problems(&section("d", end_only)),
            ["sections/d.yml [a] end: an end needs a start"]
        );
    }

    #[test]
    fn test_check_url_takes_web_addresses_and_site_paths() {
        let with_url = |url: &str| {
            let yaml =
                format!("title: L\nlayout: list\nentries:\n- id: a\n  title: T\n  url: '{url}'\n");
            problems(&section("l", &yaml))
        };
        for good in ["https://example.org/a?b=1&c=2", "/projects/align/"] {
            assert_eq!(with_url(good), Vec::<String>::new(), "{good}");
        }
        for bad in ["javascript:alert(1)", "//evil.example/", "example.org"] {
            let found = with_url(bad);
            assert!(
                found.len() == 1 && found[0].contains("[a] url:"),
                "{bad}: {found:?}"
            );
        }
    }

    #[test]
    fn test_check_empty_forms_and_title() {
        let s = section("e", "title: ''\nlayout: list\nforms: []\n");
        assert_eq!(
            problems(&s),
            [
                "sections/e.yml title: must not be empty",
                "sections/e.yml forms: must list at least one of long, short, resume",
            ]
        );
    }

    #[test]
    fn test_entry_methods_per_layout() {
        let skills = section("s", SKILLS);
        let entry = &skills.entries[0];
        assert_eq!(entry.id_base(), "languages");
        assert_eq!(entry.summary(), "Languages: Rust, Python");
        let dated = CustomEntry {
            title: Some("Member".into()),
            org: Some("ACM".into()),
            start: Some(Date::Year(2010)),
            ..CustomEntry::default()
        };
        assert_eq!(dated.id_base(), "member-2010");
        assert_eq!(dated.summary(), "Member, ACM");
        assert_eq!(dated.date(), Some(Date::Year(2010)));
        assert_eq!(CustomEntry::default().summary(), "");
    }

    #[test]
    fn test_layout_names_match_serde() {
        for layout in [Layout::Categories, Layout::List, Layout::Dated] {
            assert_eq!(serde_json::to_value(layout).unwrap(), layout.name());
        }
    }

    #[test]
    fn test_form_names_match_serde() {
        for form in Form::ALL {
            assert_eq!(serde_json::to_value(form).unwrap(), form.name());
        }
    }

    #[test]
    fn test_check_name_rules() {
        for good in ["skills", "programming-skills", "2fa", "a"] {
            assert!(check_name(good).is_ok(), "{good}");
        }
        for bad in ["", "Skills", "-x", "a_b", "a b", "ü"] {
            assert!(check_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn test_ongoing_needs_open_start() {
        let open = CustomEntry {
            start: Some(Date::Year(2010)),
            ..CustomEntry::default()
        };
        assert!(open.ongoing());
        assert!(
            !CustomEntry {
                end: Some(Date::Year(2012)),
                ..open.clone()
            }
            .ongoing()
        );
        assert!(!CustomEntry::default().ongoing());
    }

    #[test]
    fn test_unknown_layout_is_rejected() {
        assert!(serde_norway::from_str::<CustomSection>("title: X\nlayout: grid\n").is_err());
    }

    #[test]
    fn test_spans_take_the_date_else_start_to_end() {
        let year = |y| Some(Date::Year(y));
        let spans = |date, start, end| {
            CustomEntry {
                date,
                start,
                end,
                ..CustomEntry::default()
            }
            .spans()
        };
        let on = |y| Span::on(Date::Year(y));
        let from = crate::testing::years;
        assert_eq!(spans(year(2020), year(2010), None), [on(2020)]);
        assert_eq!(
            spans(None, year(2010), year(2012)),
            [from(2010, Some(2012))]
        );
        assert_eq!(spans(None, year(2010), None), [from(2010, None)]);
        assert_eq!(spans(None, None, year(2012)), [on(2012)]);
        assert_eq!(spans(None, None, None), []);
    }
}
