//! Setup the unit tests share: paths in this project and new data folders
//! for made-up people. The integration tests in `tests/` cannot reach
//! `#[cfg(test)]` code, so `tests/common` holds their own.

use std::path::{Path, PathBuf};

use tempfile::TempDir;

use crate::store::Store;

/// `rel`, inside this project (such as `samples/academic`).
pub(crate) fn project(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)
}

/// The made-up website data (Ada Example) that `vitae init --from` reads.
pub(crate) fn website() -> PathBuf {
    project("tests/fixtures/website")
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
