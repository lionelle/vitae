//! Reading files and folders that may not exist yet. A data folder grows a
//! file at a time, so "missing" usually means "empty", not "error".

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

/// The file name of `path` as text (lossy), or empty.
pub(crate) fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_default(|n| n.to_string_lossy().into_owned())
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
}
