//! Files: reading ones that may not exist yet (a data folder grows a file
//! at a time, so "missing" usually means "empty", not "error"), and writing
//! them atomically, for the data folder and for exports alike.

use std::fs::{self, File};
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

/// The contents of `path`, or `None` when it does not exist.
///
/// # Errors
///
/// Any other I/O error, naming the file.
pub(crate) fn read_optional(path: &Path) -> Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(Error::io(path, err)),
    }
}

/// The entries of `dir`, sorted by path; none when it does not exist.
///
/// # Errors
///
/// Any other I/O error, naming the folder.
pub(crate) fn read_dir_optional(dir: &Path) -> Result<Vec<PathBuf>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(Error::io(dir, err)),
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    Ok(paths)
}

/// Whether a file or folder called `name` is hidden: its name starts with
/// `.` (a `.git`, a `.DS_Store`).
#[must_use]
pub(crate) fn is_hidden(name: &str) -> bool {
    name.starts_with('.')
}

/// Whether `rel` names something inside a folder: it is not empty, and
/// every part of it is a plain name (no `..`, `.`, root or prefix).
#[must_use]
pub(crate) fn is_inside(rel: &Path) -> bool {
    let mut parts = rel.components().peekable();
    parts.peek().is_some() && parts.all(|part| matches!(part, std::path::Component::Normal(_)))
}

/// Whether `path`, inside `dir` as written, stays there once symbolic links
/// are followed: it is not a link itself, and the nearest part of it that
/// exists resolves inside `dir`: for a path a client asks for (an MCP tool,
/// a request to `vitae site serve`).
#[must_use]
pub(crate) fn stays_inside(dir: &Path, path: &Path) -> bool {
    let Ok(root) = std::fs::canonicalize(dir) else {
        return false;
    };
    let is_link = std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink());
    let existing = path.ancestors().find(|part| part.exists());
    let real = existing.and_then(|part| std::fs::canonicalize(part).ok());
    !is_link && real.is_some_and(|real| real.starts_with(&root))
}

/// Every file under `dir`, depth first in name order: its path, and its
/// path inside `dir` with the parts joined by `/`. None when there is no
/// such folder. Symbolic links are skipped, so nothing outside the folder
/// comes in, and so is every file or folder whose name starts with `.`
/// unless `keep_hidden` keeps it.
///
/// # Errors
///
/// When a folder cannot be read.
pub(crate) fn walk(dir: &Path, keep_hidden: fn(&str) -> bool) -> Result<Vec<(PathBuf, String)>> {
    let mut found = Vec::new();
    walk_into(dir, "", keep_hidden, &mut found)?;
    Ok(found)
}

/// [`walk`], for the folder `dir`, whose path inside the walk is `prefix`.
fn walk_into(
    dir: &Path,
    prefix: &str,
    keep_hidden: fn(&str) -> bool,
    found: &mut Vec<(PathBuf, String)>,
) -> Result<()> {
    for path in read_dir_optional(dir)? {
        let name = file_name(&path);
        if is_hidden(&name) && !keep_hidden(&name) {
            continue;
        }
        let rel = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            walk_into(&path, &rel, keep_hidden, found)?;
        } else if meta.is_file() {
            found.push((path, rel));
        }
    }
    Ok(())
}

/// The file name of `path` as text (lossy), or empty.
pub(crate) fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_default(|n| n.to_string_lossy().into_owned())
}

/// `value` as pretty JSON ending in a newline, as vitae writes JSON files;
/// `what` names it in the error.
///
/// # Errors
///
/// [`Error::Internal`] if it cannot be serialised.
pub(crate) fn json_text<T: serde::Serialize>(value: &T, what: &str) -> Result<String> {
    let mut text = serde_json::to_string_pretty(value).map_err(|err| Error::internal(what, err))?;
    text.push('\n');
    Ok(text)
}

/// Writes `contents` to `path` atomically (a synced temporary file renamed
/// into place), creating folders as needed. A symlink is followed. When
/// `private` the file is owner-only, whatever it was before; otherwise the
/// old file's permissions are kept, and a new file gets the usual mode.
/// Does nothing but that when the file already holds `contents`. Returns
/// whether it changed.
///
/// # Errors
///
/// Returns an error when the file cannot be written.
pub(crate) fn write_atomic(path: &Path, contents: impl AsRef<[u8]>, private: bool) -> Result<bool> {
    let contents = contents.as_ref();
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if fs::read(&target).is_ok_and(|old| old == contents) {
        if private {
            owner_only(&target)?;
        }
        return Ok(false);
    }
    let dir = match target.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir.to_path_buf(),
        _ => Path::new(".").to_path_buf(),
    };
    fs::create_dir_all(&dir).map_err(|err| Error::io(&dir, err))?;
    let temp = temp_file(&dir, private).map_err(|err| Error::io(&dir, err))?;
    fill(temp.as_file(), contents, &target, private)?;
    temp.persist(&target)
        .map_err(|err| Error::io(&target, err.error))?;
    Ok(true)
}

/// The mode of a file only its owner may read or write.
#[cfg(unix)]
const OWNER_ONLY: u32 = 0o600;

/// Makes `path` readable and writable by its owner only.
fn owner_only(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(OWNER_ONLY))
            .map_err(|err| Error::io(path, err))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

/// Whether others than `path`'s owner can read it (never off Unix, where
/// modes do not say).
#[must_use]
pub(crate) fn others_can_read(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path).is_ok_and(|meta| meta.permissions().mode() & 0o044 != 0)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

/// A temporary file in `dir`. New files get the usual mode (`0666` less the
/// umask), not the temporary file's owner-only one, unless `private`.
fn temp_file(dir: &Path, private: bool) -> std::io::Result<tempfile::NamedTempFile> {
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = if private { OWNER_ONLY } else { 0o666 };
        builder.permissions(fs::Permissions::from_mode(mode));
    }
    #[cfg(not(unix))]
    let _ = private;
    builder.tempfile_in(dir)
}

/// Writes `contents` into the temporary file `temp`, with the permissions
/// of `target` if it exists (unless `private`: the temporary file is
/// owner-only already, and an older file's looser mode must not carry
/// over), and syncs it to disk.
fn fill(temp: &File, contents: &[u8], target: &Path, private: bool) -> Result<()> {
    let io = |err| Error::io(target, err);
    if let Some(meta) = fs::metadata(target).ok().filter(|_| !private) {
        temp.set_permissions(meta.permissions()).map_err(io)?;
    }
    std::io::Write::write_all(&mut &*temp, contents).map_err(io)?;
    temp.sync_all().map_err(io)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_read_optional_missing_present_and_error() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read_optional(&dir.path().join("none")).unwrap(), None);
        std::fs::write(dir.path().join("a"), "x").unwrap();
        assert_eq!(
            read_optional(&dir.path().join("a")).unwrap().as_deref(),
            Some("x")
        );
        assert!(read_optional(dir.path()).is_err(), "a folder is not a file");
    }

    #[test]
    fn test_read_dir_optional_sorted_missing_and_error() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            read_dir_optional(&dir.path().join("none")).unwrap(),
            Vec::<PathBuf>::new()
        );
        std::fs::write(dir.path().join("b"), "").unwrap();
        std::fs::write(dir.path().join("a"), "").unwrap();
        let names: Vec<String> = read_dir_optional(dir.path())
            .unwrap()
            .iter()
            .map(|p| file_name(p))
            .collect();
        assert_eq!(names, ["a", "b"]);
        assert!(
            read_dir_optional(&dir.path().join("a")).is_err(),
            "a file is not a folder"
        );
    }

    #[test]
    fn test_file_name() {
        assert_eq!(file_name(Path::new("/x/y.yml")), "y.yml");
        assert_eq!(file_name(Path::new("/")), "");
    }

    #[test]
    fn test_walk_finds_files_but_not_links_or_hidden_ones() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("a/b")).unwrap();
        std::fs::create_dir_all(dir.path().join(".hidden")).unwrap();
        for file in ["z.txt", "a/b/c.txt", ".dot", ".hidden/x.txt", ".keep"] {
            std::fs::write(dir.path().join(file), "x").unwrap();
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink("/etc", dir.path().join("etc")).unwrap();
        let rels = |keep: fn(&str) -> bool| -> Vec<String> {
            walk(dir.path(), keep)
                .unwrap()
                .into_iter()
                .map(|(_, rel)| rel)
                .collect()
        };
        assert_eq!(rels(|_| false), ["a/b/c.txt", "z.txt"]);
        assert_eq!(
            rels(|name| name == ".keep"),
            [".keep", "a/b/c.txt", "z.txt"]
        );
        assert_eq!(
            walk(&dir.path().join("none"), |_| false).unwrap(),
            Vec::new()
        );
    }

    #[test]
    fn test_is_hidden_and_is_inside() {
        assert!(is_hidden(".git") && !is_hidden("index.html"));
        for good in ["a", "a/b.html", "templates/x.j2"] {
            assert!(is_inside(Path::new(good)), "{good}");
        }
        for bad in ["", ".", "..", "a/../b", "/etc", "./a"] {
            assert!(!is_inside(Path::new(bad)), "{bad}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn test_stays_inside_refuses_links_out() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("in")).unwrap();
        std::fs::write(dir.path().join("in/a"), "x").unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join("out")).unwrap();
        std::os::unix::fs::symlink(dir.path().join("in/a"), dir.path().join("link")).unwrap();
        assert!(stays_inside(dir.path(), &dir.path().join("in/a")));
        assert!(
            stays_inside(dir.path(), &dir.path().join("in/new/file")),
            "not there yet"
        );
        assert!(!stays_inside(dir.path(), &dir.path().join("out/a")));
        assert!(
            !stays_inside(dir.path(), &dir.path().join("link")),
            "a link itself"
        );
        assert!(!stays_inside(
            &dir.path().join("none"),
            &dir.path().join("in/a")
        ));
    }
}
