//! External programs vitae runs, and whether they are installed.

use std::ffi::OsStr;

/// The program that builds PDFs.
pub const LATEXMK: &str = "latexmk";

/// The programs a PDF render needs (`--format tex` needs neither).
pub const RENDER_TOOLS: [&str; 2] = [LATEXMK, "xelatex"];

/// The programs in `names` that are not on `path` (a `PATH`-style list).
#[must_use]
pub fn missing<'a>(names: &[&'a str], path: Option<&OsStr>) -> Vec<&'a str> {
    let dirs: Vec<_> = path.map_or_default(|p| std::env::split_paths(p).collect());
    names
        .iter()
        .copied()
        .filter(|name| !dirs.iter().any(|dir| dir.join(name).is_file()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_missing_finds_programs_on_path() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("latexmk"), "").unwrap();
        let path = std::env::join_paths([dir.path()]).unwrap();
        assert_eq!(missing(&RENDER_TOOLS, Some(&path)), ["xelatex"]);
    }

    #[test]
    fn test_missing_everything_without_path() {
        assert_eq!(missing(&RENDER_TOOLS, None), RENDER_TOOLS);
        assert_eq!(missing(&[], None), Vec::<&str>::new());
    }

    #[test]
    fn test_directories_do_not_count() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("xelatex")).unwrap();
        let path = std::env::join_paths([dir.path()]).unwrap();
        assert_eq!(missing(&["xelatex"], Some(&path)), ["xelatex"]);
    }
}
