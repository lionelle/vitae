//! `vitae check`: every problem in the data folder, plus the external
//! programs it needs. The CLI and the MCP `check` tool both use this.

use std::ffi::OsStr;

use serde::Serialize;

use crate::fsutil::{others_can_read, read_dir_optional};
use crate::model::private::FILE as PRIVATE_FILE;
use crate::problem::Problem;
use crate::query;
use crate::render::{CONTACT_SUFFIX, OUT_DIR};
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
            "is not installed; `vitae render` needs it for a PDF",
        ));
    }
    problems.extend(readable_contact_files(store));
    let entries = query::overview(&loaded.cv).iter().map(|s| s.entries).sum();
    Report { problems, entries }
}

/// A warning for each file of contact details others can read:
/// `private.yml`, and the contact renders in `out/`.
fn readable_contact_files(store: &Store) -> Vec<Problem> {
    let out = read_dir_optional(&store.path(OUT_DIR)).unwrap_or_default();
    let contact = out.into_iter().filter(|path| {
        let stem = path.file_stem().map_or_default(OsStr::to_string_lossy);
        stem.ends_with(CONTACT_SUFFIX)
    });
    std::iter::once(store.path(PRIVATE_FILE))
        .chain(contact)
        .filter(|path| others_can_read(path))
        .map(|path| {
            let shown = path
                .strip_prefix(store.dir())
                .unwrap_or(&path)
                .display()
                .to_string();
            Problem::warning(shown, "holds contact details others can read: chmod 600 it")
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn test_check_warns_of_contact_details_others_can_read() {
        use std::os::unix::fs::PermissionsExt;
        let (_dir, store) = crate::testing::with_profile("name: A\n");
        let mode = |path: &std::path::Path, mode| {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        std::fs::write(store.path("private.yml"), "phone: '1'\n").unwrap();
        std::fs::create_dir_all(store.path("out")).unwrap();
        for file in ["out/a-long-contact.pdf", "out/a-long.pdf"] {
            std::fs::write(store.path(file), "x").unwrap();
            mode(&store.path(file), 0o644);
        }
        mode(&store.path("private.yml"), 0o640);
        let warned = |report: &Report| -> Vec<String> {
            let readable = report
                .problems
                .iter()
                .filter(|p| p.message.contains("chmod 600"));
            readable.map(|p| p.file.clone()).collect()
        };
        let report = check(&store, None);
        assert_eq!(warned(&report), ["private.yml", "out/a-long-contact.pdf"]);
        mode(&store.path("private.yml"), 0o600);
        mode(&store.path("out/a-long-contact.pdf"), 0o600);
        assert_eq!(warned(&check(&store, None)), Vec::<String>::new());
    }

    #[test]
    fn test_check_counts_entries_and_missing_tools() {
        let (dir, store) = crate::testing::with_profile("name: A\n");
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
