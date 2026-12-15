//! `vitae site workflow`: a GitHub Actions workflow that builds the website
//! from the data folder and publishes it with GitHub Pages on every push to
//! a branch. It is written into the data folder (the repository's root),
//! never over a workflow of the user's, and only by the CLI: a workflow runs
//! code in CI, so no MCP tool writes one.

use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::fsutil::{read_optional, stays_inside};
use crate::model::private;
use crate::store::Store;

/// Where the workflow goes, relative to the data folder.
pub const FILE: &str = ".github/workflows/vitae-site.yml";

/// The branch it publishes from when the folder's repository names none.
pub const BRANCH: &str = "main";

/// The workflow, with `@BRANCH@`, `@REPOSITORY@` and `@MANIFEST@` to fill
/// in.
const TEMPLATE: &str = include_str!("../../templates/github/vitae-site.yml");

/// The first line of every workflow vitae writes begins so: one that does
/// is vitae's to replace, and deleting the line makes it the user's.
const MARKER: &str = "# Written by `vitae site workflow`.";

/// What writing the workflow did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Installed {
    /// There was none; it is new.
    Created,
    /// An earlier one of vitae's was replaced.
    Updated,
    /// The one there is the same.
    Unchanged,
}

/// The workflow that publishes from `branch`.
///
/// # Errors
///
/// When `branch` is not a plain branch name ([`is_branch`]).
pub fn text(branch: &str) -> Result<String> {
    if !is_branch(branch) {
        return Err(Error::Usage(format!(
            "`{branch}` is not a branch name vitae writes into a workflow \
             (letters, digits, `.`, `_`, `-` and `/` between names)"
        )));
    }
    Ok(TEMPLATE
        .replace("@BRANCH@", branch)
        .replace("@REPOSITORY@", super::REPOSITORY)
        .replace("@MANIFEST@", super::write::MANIFEST))
}

/// Whether `name` is a branch name safe to write into the workflow as is:
/// names of letters, digits, `.`, `_` and `-` joined by `/`, none empty,
/// none starting with `.` or `-`, none ending with `.` or `.lock`, and no
/// `..`.
#[must_use]
pub fn is_branch(name: &str) -> bool {
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
    let part = |part: &str| {
        !part.is_empty()
            && part.chars().all(allowed)
            && !part.starts_with(['.', '-'])
            && !part.ends_with('.')
            && !part.to_ascii_lowercase().ends_with(".lock")
    };
    !name.contains("..") && name.split('/').all(part)
}

/// The branch the folder's git repository is on (`.git/HEAD`), else
/// [`BRANCH`].
#[must_use]
pub fn branch(store: &Store) -> String {
    let head = std::fs::read_to_string(store.path(".git/HEAD")).unwrap_or_default();
    let named = head.trim().strip_prefix("ref: refs/heads/");
    named
        .filter(|name| is_branch(name))
        .unwrap_or(BRANCH)
        .to_owned()
}

/// Whether the folder holds a `private.yml` that its `.gitignore` does not
/// list: in a public repository, it would be public.
#[must_use]
pub fn private_unlisted(store: &Store) -> bool {
    let ignored = std::fs::read_to_string(store.path(".gitignore")).unwrap_or_default();
    let listed = ignored
        .lines()
        .any(|line| line.trim().trim_start_matches('/') == private::FILE);
    store.path(private::FILE).exists() && !listed
}

/// Writes the workflow into `store`'s data folder, publishing from
/// `branch`; replaces only one vitae wrote.
///
/// # Errors
///
/// When the branch name is not plain, the folder is missing or locked,
/// it sits inside a git repository of which it is not the root (GitHub
/// runs only the root's workflows), the file is one of the user's or a
/// symbolic link (or leads out of the folder through one), or it cannot
/// be written.
pub fn install(store: &Store, branch: &str) -> Result<Installed> {
    let text = text(branch)?;
    let lock = store.lock()?;
    let path = target(store)?;
    let existing = read_optional(&path)?;
    if existing
        .as_ref()
        .is_some_and(|old| !old.starts_with(MARKER))
    {
        return Err(Error::Usage(format!(
            "{FILE} is a workflow of yours (its first line is not vitae's); vitae replaces \
             only one it wrote: move or delete it to let vitae write one"
        )));
    }
    let changed = store.write_text(&lock, FILE, &text)?;
    Ok(match (existing, changed) {
        (None, _) => Installed::Created,
        (Some(_), true) => Installed::Updated,
        (Some(_), false) => Installed::Unchanged,
    })
}

/// Where the workflow goes in `store`'s data folder, when GitHub would run
/// it from there: the folder is no subfolder of a git repository, and the
/// file is no symbolic link nor leads out of the folder through one.
fn target(store: &Store) -> Result<PathBuf> {
    if let Some(root) = repository_above(store.dir()) {
        return Err(Error::Usage(format!(
            "{} is inside the git repository {}; GitHub runs only the workflows in a \
             repository's own .github/workflows/, so make the data folder a repository \
             of its own",
            store.dir().display(),
            root.display()
        )));
    }
    let path = store.path(FILE);
    if !stays_inside(store.dir(), &path) {
        return Err(Error::Usage(format!(
            "{FILE} is a symbolic link, or leads out of the data folder through one; \
             vitae writes only a plain file there"
        )));
    }
    Ok(path)
}

/// The git repository `dir` is inside of without being its root, if any.
fn repository_above(dir: &Path) -> Option<PathBuf> {
    let dir = std::fs::canonicalize(dir).ok()?;
    if dir.join(".git").exists() {
        return None;
    }
    let above = dir
        .ancestors()
        .skip(1)
        .find(|above| above.join(".git").exists());
    above.map(Path::to_path_buf)
}

#[cfg(test)]
mod tests;
