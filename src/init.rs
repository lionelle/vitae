//! `vitae init`: a new data folder, empty or imported.

use std::fs;
use std::path::Path;

use crate::config::{SETTINGS_FILE, SETTINGS_TEMPLATE};
use crate::error::{Error, Result};
use crate::import;
use crate::model::{Cv, Profile, bib, custom};
use crate::store::{LOCK_FILE, Store};

/// The data folder's `.gitignore`: build output and the lock file.
pub const GITIGNORE: &str = "# Written by vitae init.\n/out/\n/.vitae.lock\n";

/// The name a new, empty data folder starts with.
pub const PLACEHOLDER_NAME: &str = "Your Name";

/// Creates a data folder at `store`, importing the website data folder
/// `from` when given, and returns the CV read back from it. `name` sets the
/// profile name of an empty folder.
///
/// # Errors
///
/// [`Error::Usage`] when the folder already has files (other than `.git`),
/// and any import or write error.
pub fn init(store: &Store, from: Option<&Path>, name: Option<&str>) -> Result<Cv> {
    ensure_empty(store.dir())?;
    let (mut cv, bib_text, private) = match from {
        Some(src) => {
            let imported = import::from_website(src)?;
            (imported.cv, imported.bib, imported.private)
        }
        None => (
            starter(name.unwrap_or(PLACEHOLDER_NAME)),
            String::new(),
            None,
        ),
    };
    cv.assign_ids();
    store.write_text(SETTINGS_FILE, SETTINGS_TEMPLATE)?;
    store.write_text(".gitignore", GITIGNORE)?;
    store.write_schemas()?;
    store.save(&cv)?;
    store.write_text(bib::FILE, &bib_text)?;
    if let Some(private) = private {
        store.save_private(&private)?;
    }
    let sections = store.path(custom::DIR);
    fs::create_dir_all(&sections).map_err(|err| Error::io(&sections, err))?;
    Ok(store.load()?.cv)
}

/// An empty CV for `name`.
fn starter(name: &str) -> Cv {
    Cv {
        profile: Profile {
            name: name.to_owned(),
            ..Profile::default()
        },
        ..Cv::default()
    }
}

/// Fails unless `dir` is missing, empty, or holds only `.git` (and a stale
/// lock file).
fn ensure_empty(dir: &Path) -> Result<()> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(Error::io(dir, err)),
    };
    let allowed = [".git", LOCK_FILE];
    let taken = entries
        .filter_map(std::result::Result::ok)
        .any(|entry| !allowed.iter().any(|name| entry.file_name() == *name));
    if taken {
        let dir = dir.display();
        return Err(Error::Usage(format!(
            "{dir} already has files; init only fills a new or empty folder"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Section;

    /// The made-up website data folder in `tests/fixtures`.
    fn fixture() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/website")
    }

    #[test]
    fn test_init_empty_folder_loads_clean() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().join("cv"));
        init(&store, None, Some("Ada Example")).unwrap();
        let loaded = store.load().unwrap();
        assert_eq!(loaded.problems, []);
        assert_eq!(loaded.cv.profile.name, "Ada Example");
        for file in [
            SETTINGS_FILE,
            ".gitignore",
            bib::FILE,
            "employment.yml",
            ".schema/vitae.json",
        ] {
            assert!(store.path(file).exists(), "{file}");
        }
        assert!(store.path(custom::DIR).is_dir());
    }

    #[test]
    fn test_init_default_name_is_placeholder() {
        let dir = tempfile::tempdir().unwrap();
        let cv = init(&Store::new(dir.path()), None, None).unwrap();
        assert_eq!(cv.profile.name, PLACEHOLDER_NAME);
    }

    #[test]
    fn test_init_from_website_imports_everything() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        init(&store, Some(&fixture()), None).unwrap();
        let loaded = store.load().unwrap();
        let warnings: Vec<String> = loaded.problems.iter().map(ToString::to_string).collect();
        assert_eq!(
            warnings,
            [
                "warning: publications.bib [example2020tutoring]: imported and not yet reviewed (remove `cvreview`)"
            ]
        );
        assert_eq!(loaded.cv.views(&Section::Publications).len(), 5);
        assert_eq!(loaded.cv.views(&Section::Service).len(), 3);
        assert!(store.load_private().unwrap().is_some());
    }

    #[test]
    fn test_init_refuses_folder_with_files_but_allows_git() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join(".git")).unwrap();
        let store = Store::new(dir.path());
        init(&store, None, None).unwrap();
        let err = init(&store, None, None).unwrap_err().to_string();
        assert!(err.contains("already has files"), "{err}");
    }
}
