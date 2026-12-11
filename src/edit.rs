//! Changes to the data folder. Each takes the lock, reads and validates the
//! folder, changes it, and writes only what changed.

use crate::error::{Error, Result};
use crate::model::Section;
use crate::model::custom::{CustomSection, Form, Layout};
use crate::store::Store;

/// Rewrites every YAML file in canonical form, writing ids for entries that
/// had none. Returns the files that changed.
///
/// # Errors
///
/// Fails when the folder has errors, or a file cannot be written.
pub fn format(store: &Store) -> Result<Vec<String>> {
    let _lock = store.lock()?;
    let loaded = store.load()?;
    store.save(&loaded.cv)
}

/// What `vitae section new` creates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewSection {
    /// The file stem and section name (`programming-skills`).
    pub name: String,
    /// The heading.
    pub title: String,
    /// The layout.
    pub layout: Layout,
    /// Which CVs show it; empty means the long CV only.
    pub forms: Vec<Form>,
    /// The section it follows.
    pub after: Option<String>,
}

/// Creates a user-defined section and returns its file.
///
/// # Errors
///
/// [`Error::Usage`] when the name is not a lowercase slug, is taken, or
/// `after` names no section; and any read or write error.
pub fn new_section(store: &Store, new: NewSection) -> Result<String> {
    check_name(&new.name)?;
    let _lock = store.lock()?;
    let loaded = store.load()?;
    if Section::parse(&new.name, &loaded.cv).is_ok() {
        return Err(Error::Usage(format!(
            "there is already a section `{}`",
            new.name
        )));
    }
    if let Some(after) = &new.after {
        Section::parse(after, &loaded.cv)?;
    }
    let forms = if new.forms.is_empty() {
        vec![Form::Long]
    } else {
        new.forms
    };
    let section = CustomSection {
        name: new.name,
        title: new.title,
        layout: new.layout,
        forms,
        after: new.after,
        site: true,
        entries: Vec::new(),
    };
    store.save_section(&section)?;
    Ok(section.file())
}

/// Fails unless `name` is a lowercase slug: letters, digits and hyphens,
/// starting with a letter or digit.
///
/// # Errors
///
/// [`Error::Usage`] explaining the rule.
pub fn check_name(name: &str) -> Result<()> {
    let mut chars = name.chars();
    let first_ok = chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    let rest_ok = chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if first_ok && rest_ok {
        return Ok(());
    }
    Err(Error::Usage(format!(
        "`{name}` is not a section name: use lowercase letters, digits and hyphens (`programming-skills`)"
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A data folder with a profile and an employment entry without an id.
    fn folder() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        std::fs::write(store.path("profile.yml"), "name: Ada Example\n").unwrap();
        std::fs::write(
            store.path("employment.yml"),
            "- title: Engineer\n  org: Acme\n  start: 2020\n",
        )
        .unwrap();
        (dir, store)
    }

    /// A request for a list section called `name`.
    fn request(name: &str) -> NewSection {
        NewSection {
            name: name.into(),
            title: "Skills".into(),
            layout: Layout::Categories,
            forms: vec![],
            after: Some("teaching".into()),
        }
    }

    #[test]
    fn test_format_writes_ids_then_is_idempotent() {
        let (_dir, store) = folder();
        let changed = format(&store).unwrap();
        assert!(changed.contains(&"employment.yml".to_owned()));
        let text = std::fs::read_to_string(store.path("employment.yml")).unwrap();
        assert!(text.contains("id: engineer-2020"));
        assert_eq!(format(&store).unwrap(), Vec::<String>::new());
    }

    #[test]
    fn test_format_refuses_folder_with_errors() {
        let (_dir, store) = folder();
        std::fs::write(store.path("grants.yml"), "items: 3\n").unwrap();
        assert!(format(&store).is_err());
        let text = std::fs::read_to_string(store.path("grants.yml")).unwrap();
        assert_eq!(text, "items: 3\n");
    }

    #[test]
    fn test_new_section_creates_file_with_defaults() {
        let (_dir, store) = folder();
        let file = new_section(&store, request("skills")).unwrap();
        assert_eq!(file, "sections/skills.yml");
        let loaded = store.load().unwrap();
        let section = &loaded.cv.custom[0];
        assert_eq!(section.forms, [Form::Long]);
        assert_eq!(section.after.as_deref(), Some("teaching"));
    }

    #[test]
    fn test_new_section_refuses_taken_names_and_bad_after() {
        let (_dir, store) = folder();
        new_section(&store, request("skills")).unwrap();
        let err = new_section(&store, request("skills"))
            .unwrap_err()
            .to_string();
        assert!(err.contains("already a section `skills`"), "{err}");
        let err = new_section(&store, request("talks"))
            .unwrap_err()
            .to_string();
        assert!(err.contains("already a section `talks`"), "{err}");
        let bad_after = NewSection {
            after: Some("hobbies".into()),
            ..request("tools")
        };
        assert!(new_section(&store, bad_after).is_err());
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
}
