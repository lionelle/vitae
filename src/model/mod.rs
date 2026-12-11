//! The typed CV: one module per section file, plus [`bib`] for publications.
//!
//! Every struct that maps a YAML file rejects unknown fields, so a typo is a
//! `vitae check` error instead of a line that silently drops off the CV. Doc
//! comments on fields double as the descriptions in `vitae schema`.

pub mod advising;
pub mod bib;
pub mod custom;
pub mod employment;
pub mod grants;
pub mod presentations;
pub mod private;
pub mod profile;
pub mod section;
pub mod service;
pub mod teaching;

use std::collections::HashSet;

use serde::Serialize;

use crate::date::Date;
use crate::id;
use crate::problem::Problem;

pub use advising::Advising;
pub use bib::Publication;
pub use custom::CustomSection;
pub use employment::Position;
pub use grants::Grants;
pub use presentations::Presentations;
pub use private::Private;
pub use profile::Profile;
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
    /// `publications.bib`, in file order.
    pub publications: Vec<Publication>,
    /// `presentations.yml`.
    pub presentations: Presentations,
    /// `service.yml`.
    pub service: Vec<ServiceGroup>,
    /// `advising.yml`.
    pub advising: Advising,
    /// `grants.yml`.
    pub grants: Grants,
    /// `sections/*.yml`, sorted by file name.
    pub custom: Vec<CustomSection>,
}

impl Cv {
    /// Records everything wrong across the CV in `found`.
    pub fn check(&self, found: &mut Vec<Problem>) {
        self.profile.check(found);
        employment::check(&self.employment, found);
        teaching::check(&self.teaching, found);
        bib::check(&self.publications, found);
        self.presentations.check(found);
        service::check(&self.service, found);
        self.advising.check(found);
        self.grants.check(found);
        for section in &self.custom {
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
        if after.is_some_and(|after| after == section.name || Section::parse(after, self).is_err())
        {
            check.error("", "after", "names no other section");
        }
    }

    /// Gives every entry without an id one, and returns how many were
    /// assigned. Publications always have one: their citation key.
    pub fn assign_ids(&mut self) -> usize {
        assign_ids(&mut self.profile.education)
            + assign_ids(&mut self.profile.certifications)
            + assign_ids(&mut self.employment)
            + assign_ids(&mut self.teaching)
            + assign_ids(&mut self.presentations.talks)
            + assign_ids(service::roles_mut(&mut self.service))
            + assign_ids(&mut self.advising.committees)
            + assign_ids(&mut self.grants.items)
            + self
                .custom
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

    /// The date `--since` filters and lists sort on, when the entry has one.
    fn date(&self) -> Option<Date> {
        None
    }
}

/// An entry seen from outside its section, as `vitae query` and the MCP tools
/// return it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EntryView {
    /// The section it belongs to.
    pub section: String,
    /// The entry's id.
    pub id: String,
    /// The date it sorts and filters on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<Date>,
    /// One line describing it.
    pub summary: String,
    /// Every field, as stored.
    pub entry: serde_json::Value,
}

impl EntryView {
    /// The view of `entry` in `section`.
    pub fn of<E: Entry>(section: &str, entry: &E) -> Self {
        Self {
            section: section.to_owned(),
            id: entry.id().to_owned(),
            date: entry.date(),
            summary: entry.summary(),
            entry: serde_json::to_value(entry).unwrap_or_default(),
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

/// Checks that `entries` have unique ids, reporting repeats in `file`.
pub(crate) fn check_ids<'a, E: Entry + 'a>(
    file: &str,
    entries: impl IntoIterator<Item = &'a E>,
    found: &mut Vec<Problem>,
) {
    crate::problem::Checker::new(file, found).unique_ids(entries.into_iter().map(Entry::id));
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

/// Records an error when `end` is before `start`.
pub(crate) fn check_range(
    check: &mut crate::problem::Checker<'_>,
    id: &str,
    start: Date,
    end: Option<Date>,
) {
    if end.is_some_and(|end| end.sort_key() < start.sort_key()) {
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
        fn id(&self) -> &str {
            &self.id
        }
        fn set_id(&mut self, id: String) {
            self.id = id;
        }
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
    }

    #[test]
    fn test_check_ids_reports_duplicates() {
        let items = [item("a", "x"), item("a", "y")];
        let mut found = Vec::new();
        check_ids("f.yml", &items, &mut found);
        assert_eq!(found.len(), 1);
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
