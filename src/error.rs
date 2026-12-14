//! The crate's error type. Everything fallible in the library returns
//! [`Result`]; the binary turns an [`Error`] into a message and an exit code.

use std::fmt;
use std::path::{Path, PathBuf};

use crate::problem::Problem;

/// Everything that can go wrong in the library.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Reading or writing a file failed.
    #[error("{}: {source}", path.display())]
    Io {
        /// The file or folder involved.
        path: PathBuf,
        /// The underlying I/O error.
        #[source]
        source: std::io::Error,
    },

    /// A file could not be parsed or serialised.
    #[error("{}: {message}", path.display())]
    Format {
        /// The file involved.
        path: PathBuf,
        /// What was wrong, including a line number when one is known.
        message: String,
    },

    /// The data folder has problems that must be fixed before this command
    /// can run. Every problem is listed, not just the first.
    #[error("{}", Problems(.0))]
    Invalid(Vec<Problem>),

    /// The command was asked to do something that does not make sense, such
    /// as naming a section that does not exist.
    #[error("{0}")]
    Usage(String),

    /// An external program (latexmk, a web service) failed.
    #[error("{tool} failed:\n{message}")]
    External {
        /// The program or service.
        tool: String,
        /// What it reported.
        message: String,
    },

    /// No entry in `section` has this id.
    #[error("no entry with id `{id}` in {section}")]
    NotFound {
        /// The section searched.
        section: String,
        /// The id asked for.
        id: String,
    },

    /// Something vitae itself got wrong, never the data or the command:
    /// turning its own values into JSON or YAML, a change sent to the wrong
    /// kind of section, or a task that stopped early.
    #[error("a bug in vitae: {0}")]
    Internal(String),
}

/// The crate's result type.
pub type Result<T, E = Error> = std::result::Result<T, E>;

impl Error {
    /// An [`Error::Io`] for `path`.
    pub(crate) fn io(path: &Path, source: std::io::Error) -> Self {
        Self::Io {
            path: path.to_path_buf(),
            source,
        }
    }

    /// An [`Error::Format`] for `path`.
    pub(crate) fn format(path: &Path, message: impl fmt::Display) -> Self {
        Self::Format {
            path: path.to_path_buf(),
            message: message.to_string(),
        }
    }

    /// An [`Error::External`]: `tool` failed, as `message` says.
    pub(crate) fn external(tool: &str, message: impl fmt::Display) -> Self {
        Self::External {
            tool: tool.to_owned(),
            message: message.to_string(),
        }
    }

    /// An [`Error::Internal`]: `err`, met while doing `what`.
    pub(crate) fn internal(what: &str, err: impl fmt::Display) -> Self {
        Self::Internal(format!("{what}: {err}"))
    }
}

/// Displays a list of problems one per line, with a count first.
struct Problems<'a>(&'a [Problem]);

impl fmt::Display for Problems<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let count = crate::problem::plural(self.0.len(), "problem");
        write!(f, "{count} in the data folder (run `vitae check`):")?;
        for problem in self.0 {
            write!(f, "\n  {problem}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_error_display_names_the_file() {
        let err = Error::format(Path::new("data/employment.yml"), "line 3: bad date");
        assert_eq!(err.to_string(), "data/employment.yml: line 3: bad date");
        let err = Error::io(Path::new("x.yml"), std::io::Error::other("denied"));
        assert_eq!(err.to_string(), "x.yml: denied");
    }

    #[test]
    fn test_error_internal_says_what_it_was_doing() {
        let err = Error::internal("the export as JSON", "key must be a string");
        assert_eq!(
            err.to_string(),
            "a bug in vitae: the export as JSON: key must be a string"
        );
    }

    #[test]
    fn test_error_display_lists_every_problem() {
        let problems = vec![
            Problem::error("employment.yml", "missing title").with_id("a-2020"),
            Problem::error("service.yml", "bad end"),
        ];
        let text = Error::Invalid(problems).to_string();
        assert!(text.starts_with("2 problems in the data folder"));
        assert!(text.contains("\n  employment.yml [a-2020]: missing title"));
        assert!(text.contains("\n  service.yml: bad end"));
    }

    #[test]
    fn test_error_display_singular_problem() {
        let text = Error::Invalid(vec![Problem::error("a.yml", "x")]).to_string();
        assert!(text.starts_with("1 problem in"));
    }
}
