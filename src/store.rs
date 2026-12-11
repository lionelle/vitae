//! The data folder on disk.
//!
//! Reading collects every problem instead of stopping at the first, so
//! `vitae check` can list them all; [`Store::load`] then refuses to hand out
//! a CV with errors in it, because writing one back would replace a file
//! that failed to parse with an empty one.
//!
//! Writing is atomic (a temporary file renamed into place) and serialised by
//! a lock file, so the CLI and a running MCP server cannot interleave.

use std::collections::HashSet;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::config::{SETTINGS_FILE, Settings};
use crate::error::{Error, Result};
use crate::model::{
    Cv, advising, bib, custom, custom::CustomSection, employment, grants, presentations, private,
    private::Private, profile, profile::Profile, service, teaching,
};
use crate::problem::Problem;
use crate::schema;

/// The lock file, inside the data folder.
pub const LOCK_FILE: &str = ".vitae.lock";

/// A data folder.
#[derive(Clone, Debug)]
pub struct Store {
    /// The folder.
    dir: PathBuf,
}

/// Everything read from a data folder, and what is wrong with it.
#[derive(Clone, Debug, Default)]
pub struct Loaded {
    /// The CV, with ids assigned in memory to entries that had none.
    pub cv: Cv,
    /// `vitae.toml`.
    pub settings: Settings,
    /// Errors and warnings, in the order found.
    pub problems: Vec<Problem>,
}

/// Holds the data folder's lock until dropped.
#[derive(Debug)]
pub struct Lock {
    /// The locked file; closing it releases the lock.
    _file: File,
}

impl Store {
    /// The data folder at `dir`, which need not exist yet.
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// The folder.
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The path of `rel` inside the folder.
    #[must_use]
    pub fn path(&self, rel: &str) -> PathBuf {
        self.dir.join(rel)
    }

    /// Reads everything, never failing: whatever cannot be read becomes a
    /// problem, and its part of the CV is left empty.
    #[must_use]
    pub fn diagnose(&self) -> Loaded {
        let mut found = Vec::new();
        if !self.dir.is_dir() {
            let message = "does not exist; create it with `vitae init`";
            found.push(Problem::error(self.dir.display().to_string(), message));
            return Loaded {
                problems: found,
                ..Loaded::default()
            };
        }
        let mut cv = self.read_cv(&mut found);
        let settings = self.read_settings(&mut found);
        let assigned = cv.assign_ids();
        if assigned > 0 {
            let message = format!("{assigned} entries have no id yet; `vitae fmt` writes them");
            found.push(Problem::warning("data folder", message));
        }
        let checked = content_problems(&cv, &settings, &found);
        found.extend(checked);
        Loaded {
            cv,
            settings,
            problems: found,
        }
    }

    /// Reads everything.
    ///
    /// # Errors
    ///
    /// [`Error::Invalid`] listing every error when anything is wrong;
    /// warnings alone do not stop it.
    pub fn load(&self) -> Result<Loaded> {
        let loaded = self.diagnose();
        let errors: Vec<Problem> = loaded
            .problems
            .iter()
            .filter(|p| p.is_error())
            .cloned()
            .collect();
        if errors.is_empty() {
            Ok(loaded)
        } else {
            Err(Error::Invalid(errors))
        }
    }

    /// Reads `private.yml`, or `None` when there is none.
    ///
    /// # Errors
    ///
    /// Returns an error when the file exists but cannot be read or parsed.
    pub fn load_private(&self) -> Result<Option<Private>> {
        let path = self.path(private::FILE);
        let Some(text) = read_optional(&path)? else {
            return Ok(None);
        };
        if is_blank(&text) {
            return Ok(Some(Private::default()));
        }
        serde_norway::from_str(&text)
            .map(Some)
            .map_err(|err| Error::format(&path, err))
    }

    /// Every part of the CV, read from its file.
    fn read_cv(&self, found: &mut Vec<Problem>) -> Cv {
        Cv {
            profile: self.read_profile(found),
            employment: self.read_yaml(employment::FILE, found),
            teaching: self.read_yaml(teaching::FILE, found),
            publications: self.read_bib(found),
            presentations: self.read_yaml(presentations::FILE, found),
            service: self.read_yaml(service::FILE, found),
            advising: self.read_yaml(advising::FILE, found),
            grants: self.read_yaml(grants::FILE, found),
            custom: self.read_custom(found),
        }
    }

    /// `profile.yml`, which, unlike the other files, must exist.
    fn read_profile(&self, found: &mut Vec<Problem>) -> Profile {
        if !self.path(profile::FILE).exists() {
            found.push(Problem::error(
                profile::FILE,
                "is missing; every CV needs a name",
            ));
            return Profile::default();
        }
        self.read_yaml(profile::FILE, found)
    }

    /// The YAML file `file`, or its default when it is missing, blank, or
    /// cannot be read (which is recorded in `found`).
    fn read_yaml<T: DeserializeOwned + Default>(&self, file: &str, found: &mut Vec<Problem>) -> T {
        let path = self.path(file);
        let parsed = read_optional(&path).and_then(|text| match text {
            Some(text) if !is_blank(&text) => {
                serde_norway::from_str(&text).map_err(|err| Error::format(&path, err))
            }
            _ => Ok(T::default()),
        });
        parsed.unwrap_or_else(|err| {
            found.push(Problem::error(file, without_path(&err)));
            T::default()
        })
    }

    /// `publications.bib`, or nothing when it is missing.
    fn read_bib(&self, found: &mut Vec<Problem>) -> Vec<crate::model::Publication> {
        match read_optional(&self.path(bib::FILE)) {
            Ok(Some(text)) => {
                let parsed = bib::parse(&text);
                found.extend(parsed.problems);
                parsed.publications
            }
            Ok(None) => Vec::new(),
            Err(err) => {
                found.push(Problem::error(bib::FILE, without_path(&err)));
                Vec::new()
            }
        }
    }

    /// Every `sections/*.yml`, sorted by name.
    fn read_custom(&self, found: &mut Vec<Problem>) -> Vec<CustomSection> {
        let names = match section_names(&self.path(custom::DIR)) {
            Ok(names) => names,
            Err(err) => {
                found.push(Problem::error(custom::DIR, without_path(&err)));
                return Vec::new();
            }
        };
        let mut sections = Vec::new();
        for name in names {
            let file = format!("{}/{name}.yml", custom::DIR);
            if let Err(err) = crate::edit::check_name(&name) {
                found.push(Problem::error(file, err.to_string()));
                continue;
            }
            let mut section: CustomSection = match self.read_section(&file, found) {
                Some(section) => section,
                None => continue,
            };
            section.name = name;
            sections.push(section);
        }
        sections
    }

    /// One user-defined section file; `None` (recorded in `found`) when it
    /// cannot be read, or is blank.
    fn read_section(&self, file: &str, found: &mut Vec<Problem>) -> Option<CustomSection> {
        let path = self.path(file);
        let text = read_optional(&path)
            .ok()
            .flatten()
            .filter(|text| !is_blank(text));
        let Some(text) = text else {
            found.push(Problem::error(
                file,
                "is empty; it needs at least `title` and `layout`",
            ));
            return None;
        };
        serde_norway::from_str(&text)
            .map_err(|err| found.push(Problem::error(file, err.to_string())))
            .ok()
    }

    /// `vitae.toml`, or the defaults when there is none.
    fn read_settings(&self, found: &mut Vec<Problem>) -> Settings {
        let path = self.path(SETTINGS_FILE);
        let parsed = read_optional(&path).and_then(|text| match text {
            Some(text) => toml::from_str(&text).map_err(|err| Error::format(&path, err)),
            None => Ok(Settings::default()),
        });
        parsed.unwrap_or_else(|err| {
            found.push(Problem::error(SETTINGS_FILE, without_path(&err)));
            Settings::default()
        })
    }
}

/// Writing.
impl Store {
    /// Takes the data folder's lock, waiting for any other holder.
    ///
    /// # Errors
    ///
    /// Returns an error when the lock file cannot be opened or locked.
    pub fn lock(&self) -> Result<Lock> {
        let path = self.path(LOCK_FILE);
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path);
        let file = file.map_err(|err| Error::io(&path, err))?;
        file.lock().map_err(|err| Error::io(&path, err))?;
        Ok(Lock { _file: file })
    }

    /// Writes every YAML file of `cv` (not the `.bib`, which is edited in
    /// place) and the schemas they point to. Returns the files that changed.
    ///
    /// # Errors
    ///
    /// Returns an error when a file cannot be serialised or written.
    pub fn save(&self, cv: &Cv) -> Result<Vec<String>> {
        let mut changed = Vec::new();
        let mut write = |file: &str, schema: &str, yaml: Result<String>| -> Result<()> {
            if self.write_yaml(file, schema, &yaml?)? {
                changed.push(file.to_owned());
            }
            Ok(())
        };
        write(profile::FILE, "profile", to_yaml(&cv.profile))?;
        write(employment::FILE, "employment", to_yaml(&cv.employment))?;
        write(teaching::FILE, "teaching", to_yaml(&cv.teaching))?;
        write(
            presentations::FILE,
            "presentations",
            to_yaml(&cv.presentations),
        )?;
        write(service::FILE, "service", to_yaml(&cv.service))?;
        write(advising::FILE, "advising", to_yaml(&cv.advising))?;
        write(grants::FILE, "grants", to_yaml(&cv.grants))?;
        for section in &cv.custom {
            write(&section.file(), "section", to_yaml(section))?;
        }
        Ok(changed)
    }

    /// Writes one user-defined section's file.
    ///
    /// # Errors
    ///
    /// Returns an error when the file cannot be serialised or written.
    pub fn save_section(&self, section: &CustomSection) -> Result<bool> {
        self.write_yaml(&section.file(), "section", &to_yaml(section)?)
    }

    /// Writes `private.yml`.
    ///
    /// # Errors
    ///
    /// Returns an error when the file cannot be serialised or written.
    pub fn save_private(&self, private: &Private) -> Result<bool> {
        self.write_yaml(private::FILE, "private", &to_yaml(private)?)
    }

    /// Writes `yaml` to `file` under the generated header that points at
    /// schema `schema`, and makes sure that schema is on disk. Returns
    /// whether the file changed.
    fn write_yaml(&self, file: &str, schema: &str, yaml: &str) -> Result<bool> {
        self.write_text(&schema::path(schema), &schema::json(schema)?)?;
        let depth = file.matches('/').count();
        let to_schema = format!("{}{}", "../".repeat(depth), schema::path(schema));
        let header = format!(
            "# yaml-language-server: $schema={to_schema}\n\
             # Written by vitae: comments here are not kept. Fields: `vitae schema {schema}`.\n"
        );
        self.write_text(file, &format!("{header}{yaml}"))
    }

    /// Writes every schema to `.schema/`.
    ///
    /// # Errors
    ///
    /// Returns an error when a schema cannot be written.
    pub fn write_schemas(&self) -> Result<()> {
        for name in schema::NAMES {
            self.write_text(&schema::path(name), &schema::json(name)?)?;
        }
        Ok(())
    }

    /// Writes `text` to `rel` atomically, creating folders as needed. Does
    /// nothing when the file already holds `text`. Returns whether it changed.
    ///
    /// # Errors
    ///
    /// Returns an error when the file cannot be written.
    pub fn write_text(&self, rel: &str, text: &str) -> Result<bool> {
        let path = self.path(rel);
        if fs::read_to_string(&path).is_ok_and(|old| old == text) {
            return Ok(false);
        }
        let dir = path.parent().unwrap_or(&self.dir);
        fs::create_dir_all(dir).map_err(|err| Error::io(dir, err))?;
        let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(|err| Error::io(dir, err))?;
        std::io::Write::write_all(&mut temp, text.as_bytes())
            .map_err(|err| Error::io(&path, err))?;
        temp.persist(&path)
            .map_err(|err| Error::io(&path, err.error))?;
        Ok(true)
    }
}

/// What is wrong with the content of `cv` and `settings`, leaving out files
/// that already have a read error in `found`: such a file is empty in `cv`,
/// and checking that emptiness would only repeat the read error.
fn content_problems(cv: &Cv, settings: &Settings, found: &[Problem]) -> Vec<Problem> {
    let mut checked = Vec::new();
    cv.check(&mut checked);
    settings.check(cv, &mut checked);
    let unreadable: HashSet<&str> = found
        .iter()
        .filter(|p| p.is_error())
        .map(|p| p.file.as_str())
        .collect();
    checked.retain(|p| !unreadable.contains(p.file.as_str()));
    checked
}

/// `value` as YAML.
fn to_yaml<T: Serialize>(value: &T) -> Result<String> {
    serde_norway::to_string(value).map_err(|err| Error::Usage(format!("cannot write YAML: {err}")))
}

/// The contents of `path`, or `None` when it does not exist.
fn read_optional(path: &Path) -> Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(Error::io(path, err)),
    }
}

/// Whether `text` holds nothing but whitespace and comments.
fn is_blank(text: &str) -> bool {
    text.lines()
        .map(str::trim)
        .all(|line| line.is_empty() || line.starts_with('#'))
}

/// The stems of the `.yml` files in `dir`, sorted; none when it is missing.
fn section_names(dir: &Path) -> Result<Vec<String>> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(Error::io(dir, err)),
    };
    let mut names: Vec<String> = entries
        .filter_map(std::result::Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "yml"))
        .filter_map(|path| {
            path.file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
        })
        .collect();
    names.sort();
    Ok(names)
}

/// An error's message without the path it names, for a [`Problem`] that
/// already names the file.
fn without_path(err: &Error) -> String {
    match err {
        Error::Io { source, .. } => source.to_string(),
        Error::Format { message, .. } => message.clone(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests;
