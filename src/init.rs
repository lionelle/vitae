//! `vitae init`: a new data folder, empty or imported.

use std::fs;
use std::path::Path;

use crate::config::{SETTINGS_FILE, SETTINGS_TEMPLATE};
use crate::error::{Error, Result};
use crate::fsutil::{file_name, read_dir_optional};
use crate::import;
use crate::model::{Cv, Profile, bib, custom};
use crate::store::{LOCK_FILE, Store};

/// The data folder's `.gitignore`: build output and the lock file (whose
/// name, [`LOCK_FILE`], a test keeps in step). `private.yml` is left out on
/// purpose: whether it is committed (to a private repository, say) is the
/// folder owner's choice.
pub const GITIGNORE: &str = "# Written by vitae init.\n/out/\n/.vitae.lock\n";

/// The name a new, empty data folder starts with.
pub const PLACEHOLDER_NAME: &str = "Your Name";

/// Creates a data folder at `store`, importing the website data folder
/// `from` when given, and returns the CV read back from it. `name` sets the
/// profile name of an empty folder. The source is read in full before
/// anything is written, so a bad source leaves no folder behind.
///
/// # Errors
///
/// [`Error::Usage`] when the folder already has files (other than `.git`),
/// and any import or write error.
pub fn init(store: &Store, from: Option<&Path>, name: Option<&str>) -> Result<Cv> {
    ensure_empty(store.dir())?;
    let (mut cv, bib_text, private, talks_note) = match from {
        Some(src) => {
            let imported = import::from_website(src)?;
            let note = imported.talks_note;
            (imported.cv, imported.bib, imported.private, note)
        }
        None => (
            starter(name.unwrap_or(PLACEHOLDER_NAME)),
            String::new(),
            None,
            None,
        ),
    };
    cv.assign_ids();
    let sections = store.path(custom::DIR);
    fs::create_dir_all(&sections).map_err(|err| Error::io(&sections, err))?;
    let lock = store.lock()?;
    store.write_text(&lock, SETTINGS_FILE, &settings(talks_note.as_deref()))?;
    store.write_text(&lock, ".gitignore", GITIGNORE)?;
    store.write_schemas(&lock)?;
    store.save(&lock, &cv)?;
    store.write_text(&lock, bib::FILE, &bib_text)?;
    if let Some(private) = private {
        store.save_private(&lock, &private)?;
    }
    drop(lock);
    Ok(store.load()?.cv)
}

/// The `vitae.toml` a new folder starts with: the template, with the talks'
/// note an import brought set under `[cv]`.
fn settings(talks_note: Option<&str>) -> String {
    let Some(note) = talks_note else {
        return SETTINGS_TEMPLATE.to_owned();
    };
    let value = toml::Value::String(note.to_owned());
    let table = format!("{CV_TABLE}talks_note = {value}\n");
    SETTINGS_TEMPLATE.replacen(CV_TABLE, &table, 1)
}

/// The line that opens `[cv]` in [`SETTINGS_TEMPLATE`].
const CV_TABLE: &str = "\n[cv]\n";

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
    let allowed = [".git", LOCK_FILE];
    let entries = read_dir_optional(dir)?;
    let taken = entries
        .iter()
        .any(|path| !allowed.contains(&file_name(path).as_str()));
    if taken {
        let dir = dir.display();
        let message = format!("{dir} already has files; init only fills a new or empty folder");
        return Err(Error::Usage(message));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Section;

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
        init(&store, Some(&crate::testing::website()), None).unwrap();
        let loaded = store.load().unwrap();
        let warnings: Vec<String> = loaded.problems.iter().map(ToString::to_string).collect();
        let expected = "warning: publications.bib [example2020tutoring]: \
                        imported and not yet reviewed (remove `cvreview`)";
        assert_eq!(warnings, [expected]);
        assert_eq!(loaded.cv.views(&Section::Publications).len(), 5);
        assert_eq!(loaded.cv.views(&Section::Presentations).len(), 2);
        assert_eq!(loaded.cv.views(&Section::Service).len(), 3);
        assert!(store.load_private().unwrap().is_some());
        let note = "I also present to faculty committees a few times a year.";
        assert_eq!(loaded.settings.cv.talks_note.as_deref(), Some(note));
        assert!(!store.path("presentations.yml").exists());
    }

    #[test]
    fn test_settings_sets_an_escaped_note_under_cv() {
        assert_eq!(settings(None), SETTINGS_TEMPLATE);
        let note = "A \"quoted\" line,\nthen [a table] = 1 \\ more";
        let text = settings(Some(note));
        let read: crate::config::Settings = toml::from_str(&text).unwrap();
        assert_eq!(read.cv.talks_note.as_deref(), Some(note));
        assert!(text.contains("\n[cv]\ntalks_note = "), "{text}");
    }

    #[test]
    fn test_init_refuses_folder_with_files_but_allows_git_and_lock() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join(".git")).unwrap();
        fs::write(dir.path().join(LOCK_FILE), "").unwrap();
        let store = Store::new(dir.path());
        init(&store, None, None).unwrap();
        let err = init(&store, None, None).unwrap_err().to_string();
        assert!(err.contains("already has files"), "{err}");
    }

    #[test]
    fn test_init_from_bad_source_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        fs::create_dir(&src).unwrap();
        fs::write(src.join("profile.yml"), "nmae: A\n").unwrap();
        let store = Store::new(dir.path().join("cv"));
        assert!(init(&store, Some(&src), None).is_err());
        assert!(!store.dir().exists());
    }

    #[test]
    fn test_gitignore_names_the_lock_file_and_leaves_private_yml_alone() {
        assert!(GITIGNORE.contains(&format!("/{LOCK_FILE}\n")));
        assert!(!GITIGNORE.contains(crate::model::private::FILE));
    }
}
