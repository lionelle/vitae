//! The typed CV: one module per section file, plus [`bib`] for
//! publications and talks.
//!
//! Every struct that maps a YAML file rejects unknown fields, so a typo is a
//! `vitae check` error instead of a line that silently drops off the CV. Doc
//! comments on fields double as the descriptions in `vitae schema`.

pub mod advising;
pub mod bib;
pub mod custom;
pub mod employment;
pub mod grants;
pub mod news;
pub mod private;
pub mod profile;
pub mod projects;
pub mod section;
pub mod service;
pub mod teaching;

use std::collections::HashSet;

use serde::Serialize;

use crate::date::{Date, Span};
use crate::id;
use crate::problem::Problem;

pub use advising::Advising;
pub use bib::{Publication, Talk};
pub use custom::CustomSection;
pub use employment::Position;
pub use grants::Grants;
pub use news::Story;
pub use private::Private;
pub use profile::Profile;
pub use projects::Project;
pub use section::Section;
pub use service::ServiceGroup;
pub use teaching::Course;

/// Everything in a data folder except `private.yml`, which is only read when
/// a command asks for contact details.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cv {
    /// `profile.yml`.
    pub profile: Profile,
    /// `employment.yml`.
    pub employment: Vec<Position>,
    /// `teaching.yml`.
    pub teaching: Vec<Course>,
    /// `publications.bib`, in file order, without its talks.
    pub publications: Vec<Publication>,
    /// The talks in `publications.bib` (entries whose `keywords` include
    /// `talk`), in file order.
    pub talks: Vec<Talk>,
    /// `service.yml`.
    pub service: Vec<ServiceGroup>,
    /// `advising.yml`.
    pub advising: Advising,
    /// `grants.yml`.
    pub grants: Grants,
    /// `projects.yml`.
    pub projects: Vec<Project>,
    /// `news.yml`.
    pub news: Vec<Story>,
    /// `sections/*.yml`, sorted by file name.
    pub custom: Vec<CustomSection>,
}

impl Cv {
    /// The user-defined section called `name`.
    #[must_use]
    pub fn custom_section(&self, name: &str) -> Option<&CustomSection> {
        self.custom.iter().find(|section| section.name == name)
    }

    /// The publications that are not still to review, newest first (file
    /// order among those of one date), as the CVs and the export list them.
    #[must_use]
    pub fn reviewed_publications(&self) -> Vec<&Publication> {
        newest_first(self.publications.iter().filter(|p| !p.review))
    }

    /// The talks that are not still to review, newest first (file order
    /// among those of one date), as the CVs and the export list them.
    #[must_use]
    pub fn reviewed_talks(&self) -> Vec<&Talk> {
        newest_first(self.talks.iter().filter(|t| !t.review))
    }

    /// Records everything wrong across the CV in `found`.
    pub fn check(&self, found: &mut Vec<Problem>) {
        // Every field, so a new section that is not checked does not compile.
        let Self {
            profile,
            employment,
            teaching,
            publications,
            talks,
            service,
            advising,
            grants,
            projects,
            news,
            custom,
        } = self;
        profile.check(found);
        employment::check(employment, found);
        teaching::check(teaching, found);
        bib::check(publications, talks, found);
        service::check(service, found);
        advising.check(found);
        grants.check(found);
        projects::check(projects, found);
        news::check(news, found);
        for section in custom {
            section.check(found);
            self.check_placement(section, found);
        }
    }

    /// Records a problem when a user-defined section's name is taken by a
    /// built-in one, or its `after` names no section.
    fn check_placement(&self, section: &CustomSection, found: &mut Vec<Problem>) {
        let file = section.file();
        let mut check = crate::problem::Checker::new(&file, found);
        if Section::is_reserved(&section.name) {
            check.error(
                "",
                "name",
                format!("`{}` is a built-in section; rename the file", section.name),
            );
        }
        let after = section.after.as_deref();
        if let Some(after) = after {
            let target = Section::parse(after, self)
                .ok()
                .filter(|s| s.name() != section.name);
            if target.is_none() {
                check.error("", "after", format!("`{after}` names no other section"));
            }
        }
    }

    /// Gives every entry without an id one, and returns how many were
    /// assigned. Publications and talks always have one: their citation
    /// key.
    pub fn assign_ids(&mut self) -> usize {
        // Every field, so a new section left without ids does not compile.
        let Self {
            profile,
            employment,
            teaching,
            publications: _,
            talks: _,
            service,
            advising,
            grants,
            projects,
            news,
            custom,
        } = self;
        assign_ids(&mut profile.education)
            + assign_ids(&mut profile.certifications)
            + assign_ids(employment)
            + assign_ids(teaching)
            + assign_ids(service::roles_mut(service))
            + assign_ids(&mut advising.committees)
            + assign_ids(&mut grants.items)
            + assign_ids(projects)
            + assign_ids(news)
            + custom
                .iter_mut()
                .map(|s| assign_ids(&mut s.entries))
                .sum::<usize>()
    }
}

/// An entry in a section: something with an id that can be listed.
pub trait Entry: Serialize {
    /// The entry's id; empty until one is assigned.
    fn id(&self) -> &str;

    /// Replaces the entry's id.
    fn set_id(&mut self, id: String);

    /// The id the entry would get if it had none (before clash suffixes).
    fn id_base(&self) -> String;

    /// One line describing the entry, for `vitae list`.
    fn summary(&self) -> String;

    /// The date lists sort on and show, when the entry has one; what a
    /// period keeps is [`Entry::spans`].
    fn date(&self) -> Option<Date> {
        None
    }

    /// Whether the entry is still going (a position, role, project or dated
    /// entry with no end).
    fn ongoing(&self) -> bool {
        false
    }

    /// What the entry covers, for a [`Period`](crate::date::Period) to keep
    /// it by: its date by default, a position's or role's time from start to
    /// end, each term a course was taught; none when it is undated.
    fn spans(&self) -> Vec<Span> {
        self.date().map(Span::on).into_iter().collect()
    }
}

/// Implements [`Entry::id`] and [`Entry::set_id`] over the named field.
macro_rules! entry_id {
    ($field:ident) => {
        fn id(&self) -> &str {
            &self.$field
        }
        fn set_id(&mut self, id: String) {
            self.$field = id;
        }
    };
}
pub(crate) use entry_id;

/// An entry seen from outside its section, as `vitae query` and the MCP tools
/// return it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EntryView {
    /// The section it belongs to.
    pub section: String,
    /// The entry's id.
    pub id: String,
    /// The date it sorts on and lists show (in a period, a course's last
    /// term there).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<Date>,
    /// Still going: a position, role, project or dated entry with no end.
    #[serde(skip_serializing_if = "is_false")]
    pub current: bool,
    /// One line describing it.
    pub summary: String,
    /// Every field, as stored.
    pub entry: serde_json::Value,
    /// What it covers, for a period to keep it by ([`Entry::spans`]).
    #[serde(skip)]
    pub spans: Vec<Span>,
}

impl EntryView {
    /// The view of `entry` in `section`.
    pub fn of<E: Entry>(section: &str, entry: &E) -> Self {
        Self {
            section: section.to_owned(),
            id: entry.id().to_owned(),
            date: entry.date(),
            current: entry.ongoing(),
            summary: entry.summary(),
            entry: serde_json::to_value(entry).unwrap_or_default(),
            spans: entry.spans(),
        }
    }
}

/// Gives every entry without an id one, unique among `entries`, and returns
/// how many were assigned. Existing ids are kept as they are.
pub fn assign_ids<'a, E: Entry + 'a>(entries: impl IntoIterator<Item = &'a mut E>) -> usize {
    let mut entries: Vec<&mut E> = entries.into_iter().collect();
    let mut taken: HashSet<String> = entries
        .iter()
        .map(|e| e.id().to_owned())
        .filter(|id| !id.is_empty())
        .collect();
    let mut assigned = 0;
    for entry in entries.iter_mut().filter(|e| e.id().is_empty()) {
        let id = id::unique(&entry.id_base(), &mut taken);
        entry.set_id(id);
        assigned += 1;
    }
    assigned
}

/// `entries`, newest first by [`Entry::date`] (undated last; the order
/// given among those of one date).
fn newest_first<'a, E: Entry>(entries: impl Iterator<Item = &'a E>) -> Vec<&'a E> {
    let mut kept: Vec<&E> = entries.collect();
    kept.sort_by_key(|e| std::cmp::Reverse(e.date().map(Date::sort_key)));
    kept
}

/// The date a span sorts on: its end, or its start while it is ongoing.
pub(crate) fn span_date(start: Date, end: Option<Date>) -> Date {
    end.unwrap_or(start)
}

/// For `skip_serializing_if`: leaves `false` flags out of written files.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde passes fields by reference"
)]
pub(crate) fn is_false(value: &bool) -> bool {
    !*value
}

/// For `skip_serializing_if`: leaves `true` flags out of written files.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde passes fields by reference"
)]
pub(crate) fn is_true(value: &bool) -> bool {
    *value
}

/// For `#[serde(default = ...)]`: a flag that is on unless turned off.
pub(crate) fn yes() -> bool {
    true
}

/// A labelled link: a project's extra links, and the header's website and
/// ORCID and a project's address on a CV.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Link {
    /// What the link says (`Documentation`, `Install: cargo install q`).
    pub label: String,
    /// Where it goes: a web address, or a path on your website.
    pub url: String,
}

/// Records, for each of `links` (in `field` of entry `id`), an error when
/// its label is empty or its address is neither a web address nor a site
/// path.
pub(crate) fn check_links(
    check: &mut crate::problem::Checker<'_>,
    id: &str,
    field: &str,
    links: &[Link],
) {
    for (i, link) in links.iter().enumerate() {
        check.non_empty(id, &format!("{field}[{i}].label"), &link.label);
        check.site_link(id, &format!("{field}[{i}].url"), Some(&link.url));
    }
}

/// Records an error when an optional span is wrong: `end` before `start`
/// ([`check_range`]), or an `end` with no `start`.
pub(crate) fn check_span(
    check: &mut crate::problem::Checker<'_>,
    id: &str,
    start: Option<Date>,
    end: Option<Date>,
) {
    match (start, end) {
        (Some(start), end) => check_range(check, id, start, end),
        (None, Some(_)) => check.error(id, "end", "an end needs a start"),
        (None, None) => {}
    }
}

/// Records an error when `end` is before `start` (at the precision both
/// have, so a bare-year end in the start's year is fine).
pub(crate) fn check_range(
    check: &mut crate::problem::Checker<'_>,
    id: &str,
    start: Date,
    end: Option<Date>,
) {
    if end.is_some_and(|end| end.is_before(start)) {
        check.error(id, "end", "is before start");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A minimal entry for exercising the shared helpers.
    #[derive(Serialize)]
    struct Item {
        id: String,
        title: String,
    }

    impl Entry for Item {
        entry_id!(id);
        fn id_base(&self) -> String {
            id::base(&self.title, None)
        }
        fn summary(&self) -> String {
            self.title.clone()
        }
    }

    /// An item with this id and title.
    fn item(id: &str, title: &str) -> Item {
        Item {
            id: id.into(),
            title: title.into(),
        }
    }

    #[test]
    fn test_assign_ids_keeps_existing_and_avoids_them() {
        let mut items = vec![item("", "Talk"), item("talk", "Other"), item("", "Talk")];
        assert_eq!(assign_ids(&mut items), 2);
        let ids: Vec<&str> = items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, ["talk-2", "talk", "talk-3"]);
    }

    #[test]
    fn test_assign_ids_empty_and_complete_lists() {
        let mut none: Vec<Item> = Vec::new();
        assert_eq!(assign_ids(&mut none), 0);
        let mut done = vec![item("a", "A")];
        assert_eq!(assign_ids(&mut done), 0);
        assert_eq!(done[0].id, "a");
    }

    #[test]
    fn test_entry_view_carries_fields() {
        let view = EntryView::of("talks", &item("t", "Title"));
        assert_eq!(view.summary, "Title");
        assert_eq!(view.entry["title"], "Title");
        assert_eq!(view.date, None);
        assert_eq!(view.spans, []);
    }

    #[test]
    fn test_span_date_and_default_ongoing() {
        assert_eq!(span_date(Date::Year(2015), None), Date::Year(2015));
        assert_eq!(
            span_date(Date::Year(2015), Some(Date::Year(2020))),
            Date::Year(2020)
        );
        assert!(!item("a", "x").ongoing());
        assert!(!EntryView::of("s", &item("a", "x")).current);
    }

    #[test]
    fn test_check_placement_after_itself_or_unknown() {
        let problems = |after: &str| {
            let section = custom::CustomSection {
                name: "skills".into(),
                title: "Skills".into(),
                layout: custom::Layout::List,
                forms: vec![custom::Form::Long],
                after: Some(after.into()),
                site: true,
                entries: vec![],
            };
            let mut found = Vec::new();
            Cv {
                custom: vec![section],
                ..Cv::default()
            }
            .check(&mut found);
            found.iter().map(ToString::to_string).collect::<Vec<_>>()
        };
        for after in ["skills", "hobbies"] {
            let expected = format!("sections/skills.yml after: `{after}` names no other section");
            assert!(problems(after).contains(&expected), "{after}");
        }
        assert!(problems("Talks").iter().all(|p| !p.contains(" after: ")));
    }

    #[test]
    fn test_check_range() {
        let mut found = Vec::new();
        let mut check = crate::problem::Checker::new("f.yml", &mut found);
        check_range(&mut check, "a", Date::Year(2020), Some(Date::Year(2019)));
        check_range(&mut check, "b", Date::Year(2020), Some(Date::Year(2020)));
        check_range(&mut check, "c", Date::Year(2020), None);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id.as_deref(), Some("a"));
    }

    #[test]
    fn test_flag_helpers() {
        assert!(is_false(&false) && !is_false(&true));
        assert!(is_true(&true) && !is_true(&false));
        assert!(yes());
    }
}
