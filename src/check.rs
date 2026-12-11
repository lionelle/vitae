//! `vitae check`: every problem in the data folder, plus the external
//! programs it needs. The CLI and the MCP `check` tool both use this.

use std::ffi::OsStr;

use serde::Serialize;

use crate::problem::Problem;
use crate::query;
use crate::store::Store;
use crate::tools;

/// What a check found.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Report {
    /// Every problem, errors and warnings, in the order found.
    pub problems: Vec<Problem>,
    /// How many entries the folder holds.
    pub entries: usize,
}

impl Report {
    /// How many problems are errors.
    #[must_use]
    pub fn errors(&self) -> usize {
        self.problems.iter().filter(|p| p.is_error()).count()
    }

    /// How many problems are warnings.
    #[must_use]
    pub fn warnings(&self) -> usize {
        self.problems.len() - self.errors()
    }
}

/// Checks the folder, and the render tools on `path` (a `PATH`-style list).
#[must_use]
pub fn check(store: &Store, path: Option<&OsStr>) -> Report {
    let loaded = store.diagnose();
    let mut problems = loaded.problems;
    for tool in tools::missing(&tools::RENDER_TOOLS, path) {
        problems.push(Problem::warning(
            tool,
            "is not installed; `vitae render` needs it",
        ));
    }
    let entries = query::overview(&loaded.cv).iter().map(|s| s.entries).sum();
    Report { problems, entries }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_check_counts_entries_and_missing_tools() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        std::fs::write(store.path("profile.yml"), "name: A\n").unwrap();
        std::fs::write(
            store.path("grants.yml"),
            "items:\n- id: g\n  title: G\n  year: 2020\n",
        )
        .unwrap();
        let report = check(&store, None);
        assert_eq!(report.entries, 1);
        assert_eq!(
            (report.errors(), report.warnings()),
            (0, 2),
            "{:?}",
            report.problems
        );
        let empty = std::env::join_paths([dir.path()]).unwrap();
        std::fs::write(dir.path().join("latexmk"), "").unwrap();
        std::fs::write(dir.path().join("xelatex"), "").unwrap();
        assert_eq!(check(&store, Some(&empty)).warnings(), 0);
    }

    #[test]
    fn test_check_missing_folder_is_one_error() {
        let dir = tempfile::tempdir().unwrap();
        let report = check(&Store::new(dir.path().join("none")), None);
        assert_eq!(report.errors(), 1);
        assert_eq!(report.entries, 0);
    }
}
