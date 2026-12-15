//! The data folder on disk.
//!
//! Reading collects every problem instead of stopping at the first, so
//! `vitae check` can list them all; [`Store::load`] then refuses to hand out
//! a CV with errors in it, because writing one back would replace a file
//! that failed to parse with an empty one. Writing (in `store/write.rs`) is
//! atomic and needs the folder's [`Lock`], so the CLI and a running MCP
//! server cannot interleave.

mod write;

use std::collections::HashSet;
use std::fs::File;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;

use crate::config::{SETTINGS_FILE, Settings};
use crate::error::{Error, Result};
use crate::fsutil::{file_name, read_dir_optional, read_optional};
use crate::model::{
    Cv, Publication, Talk, advising, bib, custom, custom::CustomSection, employment, grants, news,
    private, private::Private, profile, profile::Profile, projects, service, teaching,
};
use crate::problem::Problem;

/// The lock file, inside the data folder.
pub const LOCK_FILE: &str = ".vitae.lock";

/// The file talks were kept in before they moved into `publications.bib`;
/// one left behind is ignored, with a warning saying where they went.
pub const RETIRED_TALKS: &str = "presentations.yml";

/// The YAML files of the CV at the top of a data folder (`private.yml` is
/// read separately).
pub(crate) const CV_FILES: [&str; 8] = [
    profile::FILE,
    employment::FILE,
    teaching::FILE,
    service::FILE,
    advising::FILE,
    grants::FILE,
    projects::FILE,
    news::FILE,
];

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

impl Loaded {
    /// Checks the CV and settings again, after a change made in memory and
    /// before it is written.
    ///
    /// # Errors
    ///
    /// [`Error::Invalid`] listing every error.
    pub fn validate(&self) -> Result<()> {
        refuse_errors(&content_problems(&self.cv, &self.settings, &[]))
    }
}

/// [`Error::Invalid`] with the errors among `problems`, if there are any.
///
/// # Errors
///
/// [`Error::Invalid`] when any of `problems` is an error.
pub(crate) fn refuse_errors(problems: &[Problem]) -> Result<()> {
    let errors: Vec<Problem> = problems.iter().filter(|p| p.is_error()).cloned().collect();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(Error::Invalid(errors))
    }
}

/// Holds the data folder's lock until dropped. Every write takes one, so a
/// write cannot happen without it.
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

    /// The problem reported when the folder does not exist.
    fn missing(&self) -> Problem {
        let message = "does not exist; create it with `vitae init`";
        Problem::error(self.dir.display().to_string(), message)
    }

    /// Reads everything, never failing: whatever cannot be read becomes a
    /// problem, and its part of the CV is left empty.
    #[must_use]
    pub fn diagnose(&self) -> Loaded {
        if !self.dir.is_dir() {
            return Loaded {
                problems: vec![self.missing()],
                ..Loaded::default()
            };
        }
        let mut found = Vec::new();
        let mut cv = self.read_cv(&mut found);
        let settings = self.read_settings(&mut found);
        let assigned = cv.assign_ids();
        if assigned > 0 {
            let message = format!("{assigned} entries have no id yet; `vitae fmt` writes them");
            found.push(Problem::warning("data folder", message));
        }
        for file in self.unclaimed() {
            let message = if file == RETIRED_TALKS {
                "is ignored: talks are in publications.bib now, with `keywords = {talk}`"
            } else {
                "is not a vitae file and is ignored"
            };
            found.push(Problem::warning(file, message));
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
        refuse_errors(&loaded.problems)?;
        Ok(loaded)
    }

    /// `vitae.toml`, or the defaults when there is none.
    ///
    /// # Errors
    ///
    /// [`Error::Invalid`] when it cannot be read or parsed.
    pub fn settings(&self) -> Result<Settings> {
        let mut found = Vec::new();
        let settings = self.read_settings(&mut found);
        refuse_errors(&found)?;
        Ok(settings)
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
        serde_norway::from_str(&text).map(Some).map_err(|err| {
            // serde's messages quote the value they could not read: here
            // a private one, which must not reach an error, a log or an
            // MCP client.
            let at = err
                .location()
                .map_or_default(|at| format!("line {}, column {}: ", at.line(), at.column()));
            let message = format!("{at}not phone, email and address (the value is private)");
            Error::format(&path, message)
        })
    }

    /// YAML files in the folder (and in `sections/`) that vitae does not
    /// read, relative to the folder: their content would be silently missing
    /// from every CV.
    #[must_use]
    pub fn unclaimed(&self) -> Vec<String> {
        let names = |dir: &Path| -> Vec<String> {
            let paths = read_dir_optional(dir).unwrap_or_default();
            paths
                .iter()
                .map(|p| file_name(p))
                .filter(|name| is_yaml(name))
                .collect()
        };
        let top = names(&self.dir)
            .into_iter()
            .filter(|name| !CV_FILES.contains(&name.as_str()) && name != private::FILE);
        let sections = names(&self.path(custom::DIR))
            .into_iter()
            .filter(|name| Path::new(name).extension().is_none_or(|ext| ext != "yml"));
        top.chain(sections.map(|name| format!("{}/{name}", custom::DIR)))
            .collect()
    }

    /// When the CV last changed, in seconds since 1970: the newest of its
    /// files, `vitae.toml`, and the files in `sections/` and `templates/`
    /// (never `private.yml`); `None` when none can be read. A PDF carries
    /// this date, so one built twice from the same data is the same file.
    #[must_use]
    pub fn data_time(&self) -> Option<u64> {
        let top = CV_FILES
            .iter()
            .chain([&bib::FILE, &SETTINGS_FILE])
            .map(|file| self.path(file));
        let folders = [custom::DIR, crate::render::TEMPLATE_DIR]
            .iter()
            .flat_map(|dir| read_dir_optional(&self.path(dir)).unwrap_or_default());
        top.chain(folders)
            .filter_map(|path| {
                std::fs::metadata(path)
                    .and_then(|meta| meta.modified())
                    .ok()
            })
            .filter_map(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|since| since.as_secs())
            .max()
    }

    /// Every part of the CV, read from its file.
    fn read_cv(&self, found: &mut Vec<Problem>) -> Cv {
        // In file order, so problems are listed in the order they always were.
        let profile = self.read_profile(found);
        let employment = self.read_yaml(employment::FILE, found);
        let teaching = self.read_yaml(teaching::FILE, found);
        let (publications, talks) = self.read_bib(found);
        Cv {
            profile,
            employment,
            teaching,
            publications,
            talks,
            service: self.read_yaml(service::FILE, found),
            advising: self.read_yaml(advising::FILE, found),
            grants: self.read_yaml(grants::FILE, found),
            projects: self.read_yaml(projects::FILE, found),
            news: self.read_yaml(news::FILE, found),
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

    /// The publications and talks in `publications.bib`, or none when it is
    /// missing.
    fn read_bib(&self, found: &mut Vec<Problem>) -> (Vec<Publication>, Vec<Talk>) {
        match read_optional(&self.path(bib::FILE)) {
            Ok(Some(text)) => {
                let parsed = bib::parse(&text);
                found.extend(parsed.problems);
                (parsed.publications, parsed.talks)
            }
            Ok(None) => (Vec::new(), Vec::new()),
            Err(err) => {
                found.push(Problem::error(bib::FILE, without_path(&err)));
                (Vec::new(), Vec::new())
            }
        }
    }

    /// Every `sections/*.yml`, sorted by name.
    fn read_custom(&self, found: &mut Vec<Problem>) -> Vec<CustomSection> {
        let paths = match read_dir_optional(&self.path(custom::DIR)) {
            Ok(paths) => paths,
            Err(err) => {
                found.push(Problem::error(custom::DIR, without_path(&err)));
                return Vec::new();
            }
        };
        let names: Vec<String> = paths
            .iter()
            .filter_map(|p| file_name(p).strip_suffix(".yml").map(str::to_owned))
            .collect();
        names
            .into_iter()
            .filter_map(|name| self.read_section(name, found))
            .collect()
    }

    /// The user-defined section `name`; `None` (recorded in `found`) when
    /// its name is not allowed, or it cannot be read, or it is blank.
    fn read_section(&self, name: String, found: &mut Vec<Problem>) -> Option<CustomSection> {
        let file = custom::file(&name);
        if let Err(message) = custom::check_name(&name) {
            found.push(Problem::error(file, message));
            return None;
        }
        let text = match read_optional(&self.path(&file)) {
            Ok(text) => text.filter(|text| !is_blank(text)),
            Err(err) => {
                found.push(Problem::error(file, without_path(&err)));
                return None;
            }
        };
        let Some(text) = text else {
            found.push(Problem::error(
                file,
                "is empty; it needs at least `title` and `layout`",
            ));
            return None;
        };
        let parsed = serde_norway::from_str::<CustomSection>(&text);
        let section = parsed
            .map_err(|err| found.push(Problem::error(&file, err.to_string())))
            .ok()?;
        Some(CustomSection { name, ..section })
    }

    /// `vitae.toml`, or the defaults when there is none.
    fn read_settings(&self, found: &mut Vec<Problem>) -> Settings {
        let path = self.path(SETTINGS_FILE);
        let parsed = read_optional(&path).and_then(|text| match text {
            Some(text) => {
                toml::from_str(&text).map_err(|err| Error::format(&path, toml_error(&text, &err)))
            }
            None => Ok(Settings::default()),
        });
        parsed.unwrap_or_else(|err| {
            found.push(Problem::error(SETTINGS_FILE, without_path(&err)));
            Settings::default()
        })
    }
}

/// What is wrong with the content of `cv` and `settings`, leaving out files
/// that could not be read at all: such a file is empty in `cv`, and checking
/// that emptiness would only repeat the read error. (A problem in one entry,
/// which has an id, does not make the whole file unreadable.)
fn content_problems(cv: &Cv, settings: &Settings, found: &[Problem]) -> Vec<Problem> {
    let mut checked = Vec::new();
    cv.check(&mut checked);
    settings.check(cv, &mut checked);
    let unreadable: HashSet<&str> = found
        .iter()
        .filter(|p| p.is_error() && p.id.is_none())
        .map(|p| p.file.as_str())
        .collect();
    checked.retain(|p| !unreadable.contains(p.file.as_str()));
    checked
}

/// Whether `name` looks like a YAML file (`.yml` or `.yaml`, any case).
fn is_yaml(name: &str) -> bool {
    let ext = Path::new(name).extension();
    ext.is_some_and(|ext| ext.eq_ignore_ascii_case("yml") || ext.eq_ignore_ascii_case("yaml"))
}

/// Whether `text` holds nothing but whitespace and comments.
fn is_blank(text: &str) -> bool {
    text.lines()
        .map(str::trim)
        .all(|line| line.is_empty() || line.starts_with('#'))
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

/// A `vitae.toml` error as `line L, column C: message`. toml's own text
/// quotes the whole line, which can hold the OpenAlex key.
fn toml_error(text: &str, err: &toml::de::Error) -> String {
    let Some(span) = err.span() else {
        return err.message().to_owned();
    };
    let before = text.get(..span.start).unwrap_or_default();
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
    format!("line {line}, column {column}: {}", err.message())
}

#[cfg(test)]
mod tests;
