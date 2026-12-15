//! Setup the unit tests share: paths in this project and new data folders
//! for made-up people. The integration tests in `tests/` cannot reach
//! `#[cfg(test)]` code, so `tests/common` holds their own.

use std::path::{Path, PathBuf};

use tempfile::TempDir;

use crate::model::CustomSection;
use crate::problem::Problem;
use crate::store::Store;

/// Writes `text` to `rel` in `store`'s data folder, making folders on the
/// way.
pub(crate) fn put(store: &Store, rel: &str, text: &str) {
    let path = store.path(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// What `check` records, each problem as `vitae check` prints it.
pub(crate) fn problems(check: impl FnOnce(&mut Vec<Problem>)) -> Vec<String> {
    let mut found = Vec::new();
    check(&mut found);
    found.iter().map(ToString::to_string).collect()
}

/// A user-defined section named `name`, read from `yaml` (which needs a
/// `title` and a `layout`).
pub(crate) fn custom_section(name: &str, yaml: &str) -> CustomSection {
    let mut section: CustomSection = serde_norway::from_str(yaml).unwrap();
    section.name = name.into();
    section
}

/// `rel`, inside this project (such as `samples/academic`).
pub(crate) fn project(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)
}

/// The made-up website data (Ada Example) that `vitae init --from` reads.
pub(crate) fn website() -> PathBuf {
    project("tests/fixtures/website")
}

/// Every extension a Markdown reader might turn on, but smart punctuation,
/// which rewrites quotes and dashes: for reading back what vitae writes.
pub(crate) fn every_markdown_extension() -> pulldown_cmark::Options {
    pulldown_cmark::Options::all().difference(pulldown_cmark::Options::ENABLE_SMART_PUNCTUATION)
}

/// The span from year `start` to year `end`, still going without one.
pub(crate) fn years(start: i32, end: Option<i32>) -> crate::date::Span {
    crate::date::Span::new(
        crate::date::Date::Year(start),
        end.map(crate::date::Date::Year),
    )
}

/// A talk keyed `key`, titled `title` and given on `date`: a
/// Presentation by Ada Example at Example Conference, nothing else set.
pub(crate) fn talk(key: &str, title: &str, date: &str) -> crate::model::Talk {
    crate::model::Talk {
        key: key.into(),
        kind: crate::model::bib::talk::DEFAULT_KIND.into(),
        speakers: vec!["Ada Example".into()],
        title: title.into(),
        event: "Example Conference".into(),
        location: None,
        date: crate::date::Date::parse(date).unwrap(),
        event_dates: None,
        short: None,
        review: false,
        openalex: None,
    }
}

/// The academic sample's data folder (Maya Okafor), read in place.
pub(crate) fn academic() -> Store {
    Store::new(project("samples/academic"))
}

/// A new data folder whose only file is `profile.yml`, holding `profile`.
pub(crate) fn with_profile(profile: &str) -> (TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    std::fs::write(store.path(crate::model::profile::FILE), profile).unwrap();
    (dir, store)
}

/// A new data folder whose only file is a profile for Ada Example.
pub(crate) fn folder() -> (TempDir, Store) {
    with_profile("name: Ada Example\n")
}

/// A new data folder imported from [`website`].
pub(crate) fn imported() -> (TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    crate::init::init(&store, Some(&website()), None).unwrap();
    (dir, store)
}

/// [`imported`], and what loads from it.
pub(crate) fn loaded() -> (tempfile::TempDir, Store, crate::store::Loaded) {
    let (dir, store) = imported();
    let loaded = store.load().unwrap();
    (dir, store, loaded)
}
