//! Writing to a data folder. Every write is atomic (a temporary file renamed
//! into place, synced first) and takes the folder's [`Lock`].

use std::fs::File;

use serde::Serialize;

use super::{CV_FILES, LOCK_FILE, Lock, Store};
use crate::error::{Error, Result};
use crate::fsutil::write_atomic;
use crate::model::{
    Cv, advising, custom::CustomSection, employment, grants, news, presentations, private,
    private::Private, profile, projects, service, teaching,
};
use crate::schema;

impl Store {
    /// Takes the data folder's lock, waiting for any other holder.
    ///
    /// # Errors
    ///
    /// [`Error::Invalid`] when the folder does not exist, and any error
    /// opening or locking the lock file.
    pub fn lock(&self) -> Result<Lock> {
        if !self.dir.is_dir() {
            return Err(Error::Invalid(vec![self.missing()]));
        }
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
    pub fn save(&self, lock: &Lock, cv: &Cv) -> Result<Vec<String>> {
        let files = CV_FILES
            .iter()
            .map(|&file| file.to_owned())
            .chain(cv.custom.iter().map(CustomSection::file));
        let mut changed = Vec::new();
        for file in files {
            if self.save_file(lock, cv, &file)? {
                changed.push(file);
            }
        }
        Ok(changed)
    }

    /// Writes the one YAML file `file` of `cv`, leaving the others as they
    /// are (comments and all). Returns whether it changed.
    ///
    /// # Errors
    ///
    /// [`Error::Usage`] when `file` is not one of `cv`'s YAML files, and
    /// any error serialising or writing it.
    pub fn save_file(&self, lock: &Lock, cv: &Cv, file: &str) -> Result<bool> {
        let yaml = match file {
            profile::FILE => to_yaml(file, &cv.profile)?,
            employment::FILE => to_yaml(file, &cv.employment)?,
            teaching::FILE => to_yaml(file, &cv.teaching)?,
            presentations::FILE => to_yaml(file, &cv.presentations)?,
            service::FILE => to_yaml(file, &cv.service)?,
            advising::FILE => to_yaml(file, &cv.advising)?,
            grants::FILE => to_yaml(file, &cv.grants)?,
            projects::FILE => to_yaml(file, &cv.projects)?,
            news::FILE => to_yaml(file, &cv.news)?,
            _ => match cv.custom.iter().find(|s| s.file() == file) {
                Some(section) => to_yaml(file, section)?,
                None => return Err(Error::Usage(format!("`{file}` is not a CV file"))),
            },
        };
        self.write_yaml(lock, file, &yaml)
    }

    /// Writes one user-defined section's file. Returns whether it changed.
    ///
    /// # Errors
    ///
    /// Returns an error when the file cannot be serialised or written.
    pub fn save_section(&self, lock: &Lock, section: &CustomSection) -> Result<bool> {
        let file = section.file();
        self.write_yaml(lock, &file, &to_yaml(&file, section)?)
    }

    /// Writes `private.yml`. Returns whether it changed.
    ///
    /// # Errors
    ///
    /// Returns an error when the file cannot be serialised or written.
    pub fn save_private(&self, lock: &Lock, private: &Private) -> Result<bool> {
        self.write_yaml(lock, private::FILE, &to_yaml(private::FILE, private)?)
    }

    /// Writes `yaml` to `file` under the generated header that points at its
    /// schema, and makes sure that schema is on disk. Returns whether the
    /// file changed.
    fn write_yaml(&self, lock: &Lock, file: &str, yaml: &str) -> Result<bool> {
        let schema = schema::for_file(file);
        self.write_text(lock, &schema::path(schema), &schema::json(schema)?)?;
        let depth = file.matches('/').count();
        let to_schema = format!("{}{}", "../".repeat(depth), schema::path(schema));
        let header = format!(
            "# yaml-language-server: $schema={to_schema}\n\
             # Written by vitae: comments here are not kept. Fields: `vitae schema {schema}`.\n"
        );
        self.write_text(lock, file, &format!("{header}{yaml}"))
    }

    /// Writes every schema to `.schema/`.
    ///
    /// # Errors
    ///
    /// Returns an error when a schema cannot be written.
    pub fn write_schemas(&self, lock: &Lock) -> Result<()> {
        for name in schema::NAMES {
            self.write_text(lock, &schema::path(name), &schema::json(name)?)?;
        }
        Ok(())
    }

    /// Writes `text` to `rel` atomically, creating folders as needed. A
    /// symlink is followed (the file it points to is replaced), and the old
    /// file's permissions are kept, but `private.yml` is always made
    /// readable by its owner only. Does nothing else when the file already
    /// holds `text`. Returns whether it changed.
    ///
    /// # Errors
    ///
    /// Returns an error when the file cannot be written.
    pub fn write_text(&self, _lock: &Lock, rel: &str, text: &str) -> Result<bool> {
        write_atomic(&self.path(rel), text, rel == private::FILE)
    }
}

/// `value` as YAML, for `file`.
fn to_yaml<T: Serialize>(file: &str, value: &T) -> Result<String> {
    serde_norway::to_string(value).map_err(|err| Error::internal(&format!("{file} as YAML"), err))
}
