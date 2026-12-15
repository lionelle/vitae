//! Writing a built site: the static files it copies, the check that no
//! private detail reached a page, and the output folder kept in step with
//! a manifest of what vitae wrote there, so it replaces and removes only
//! its own files and never one of yours (a `.git`, a `CNAME`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::fsutil::{file_name, is_hidden, is_inside, read_dir_optional, walk, write_atomic};

/// The files of a built site: each path, relative to the output folder
/// with its parts joined by `/`, and its bytes.
pub type Files = BTreeMap<String, Vec<u8>>;

/// The manifest in the output folder: the files vitae wrote there last.
pub const MANIFEST: &str = ".vitae-site";

/// The hidden names a site may hold: `.well-known/` (verification files a
/// host or service asks for) and `.nojekyll` (GitHub Pages). Every other
/// name starting with `.` is the user's (`.git`), never copied or written.
pub const HIDDEN_ALLOWED: [&str; 2] = [".well-known", ".nojekyll"];

/// What writing a site did.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct Written {
    /// Files written because they are new or changed.
    pub changed: usize,
    /// Files a former build wrote that this one no longer has, removed.
    pub removed: usize,
}

impl Written {
    /// Whether the folder changed at all.
    #[must_use]
    pub fn any(&self) -> bool {
        self.changed + self.removed > 0
    }
}

/// Whether `name` is a hidden name a site may hold ([`HIDDEN_ALLOWED`]).
pub(crate) fn allowed_hidden(name: &str) -> bool {
    HIDDEN_ALLOWED.contains(&name)
}

/// Whether `part`, one name of a path in a site, keeps the path in the
/// site's folder as written: a plain name (not empty, no `..`, `.`, root or
/// drive), no backslash, and not hidden but [`HIDDEN_ALLOWED`].
pub(crate) fn is_plain_part(part: &str) -> bool {
    is_inside(Path::new(part)) && !part.contains('\\') && (!is_hidden(part) || allowed_hidden(part))
}

/// Adds every file under `dir` (`site/static/`) to `files`, by its path
/// inside `dir`. Symbolic links are skipped, so nothing outside the folder
/// is copied in, and so are hidden files (but [`HIDDEN_ALLOWED`]).
///
/// # Errors
///
/// When a file or folder cannot be read.
pub fn add_static(dir: &Path, files: &mut Files) -> Result<()> {
    for (path, rel) in walk(dir, allowed_hidden)? {
        let bytes = std::fs::read(&path).map_err(|err| Error::io(&path, err))?;
        files.insert(rel, bytes);
    }
    Ok(())
}

/// `text` as the leak check compares it: lower case, with HTML's escapes
/// and typographic quotes undone, so a value a page escaped (`O&#39;Brien`)
/// or Markdown curled (`O’Brien`) still matches.
fn comparable(text: &str) -> String {
    text.to_lowercase()
        .replace("&#10;", "\n")
        .replace("&#13;", "\r")
        .replace("&#91;", "[")
        .replace("&#93;", "]")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
        .replace(['‘', '’'], "'")
        .replace(['“', '”'], "\"")
}

/// Fails, naming the file, when any text file in `files` holds one of
/// `secrets` (the values of `private.yml`) that `public` (the export's
/// text) does not: a page must never publish a phone number or a home
/// address, but an office address may share a line with the employer the
/// CV names anyway. Case, HTML escapes and typographic quotes are ignored.
///
/// # Errors
///
/// [`Error::Usage`] naming the first file that holds one.
pub fn check_private(files: &Files, secrets: &[&str], public: &str) -> Result<()> {
    let public = comparable(public);
    let secrets: Vec<String> = secrets
        .iter()
        .map(|secret| comparable(secret.trim()))
        .filter(|secret| !secret.is_empty() && !public.contains(secret.as_str()))
        .collect();
    for (path, bytes) in files {
        let Ok(text) = std::str::from_utf8(bytes) else {
            continue;
        };
        let text = comparable(text);
        if secrets.iter().any(|secret| text.contains(secret.as_str())) {
            return Err(Error::Usage(format!(
                "{path} would publish a value from private.yml; take it out of the page or the file"
            )));
        }
    }
    Ok(())
}

/// Writes `files` into `out`, and removes what the last build wrote there
/// that this one does not have. It never touches a file it did not write:
/// a folder it has not built into before must hold nothing but hidden
/// files (a `.git`), a new path must not hold a different file of yours,
/// and no path goes through a hidden name or a symbolic link. The manifest
/// lists everything it may have written before anything is, so a build
/// that fails part way leaves no file unaccounted for.
///
/// # Errors
///
/// [`Error::Usage`] when `out` holds files of someone else's where the
/// site goes, or a path leaves the folder; any error writing or removing.
pub fn sync(out: &Path, files: &Files) -> Result<Written> {
    let old = manifest(out)?;
    if old.is_none() {
        refuse_foreign(out)?;
    }
    let old = old.unwrap_or_default();
    refuse_unmanaged(out, files, &old)?;
    let stale: Vec<PathBuf> = old
        .iter()
        .filter(|rel| !files.contains_key(*rel))
        .map(|rel| target(out, rel))
        .collect::<Result<_>>()?;
    let new: BTreeSet<String> = files.keys().cloned().collect();
    write_manifest(out, old.union(&new))?;
    let removed = remove(out, &stale)?;
    let mut changed = 0;
    for (rel, bytes) in files {
        if write_atomic(&target(out, rel)?, bytes, false)? {
            changed += 1;
        }
    }
    write_manifest(out, new.iter())?;
    Ok(Written { changed, removed })
}

/// The files the manifest in `out` lists, or `None` when there is none.
fn manifest(out: &Path) -> Result<Option<BTreeSet<String>>> {
    let text = crate::fsutil::read_optional(&out.join(MANIFEST))?;
    Ok(text.map(|text| {
        text.lines()
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect()
    }))
}

/// Writes the manifest of `out`: the files in `listed`, one to a line.
fn write_manifest<'a>(out: &Path, listed: impl Iterator<Item = &'a String>) -> Result<()> {
    let mut text = String::new();
    for rel in listed {
        text.push_str(rel);
        text.push('\n');
    }
    write_atomic(&out.join(MANIFEST), text, false).map(|_| ())
}

/// Fails when `out` holds anything but hidden files: a folder of someone
/// else's, which a build would write over.
fn refuse_foreign(out: &Path) -> Result<()> {
    let foreign: Vec<String> = read_dir_optional(out)?
        .iter()
        .map(|path| file_name(path))
        .filter(|name| !is_hidden(name))
        .collect();
    if foreign.is_empty() {
        return Ok(());
    }
    Err(Error::Usage(format!(
        "{} holds files vitae did not write ({}); build into an empty folder, or one vitae built",
        out.display(),
        foreign.join(", ")
    )))
}

/// Fails when a path the last build did not write (it is not in `old`)
/// holds a file of someone else's with other content, which this build
/// would replace.
fn refuse_unmanaged(out: &Path, files: &Files, old: &BTreeSet<String>) -> Result<()> {
    let mut taken = Vec::new();
    for (rel, bytes) in files.iter().filter(|(rel, _)| !old.contains(*rel)) {
        let path = target(out, rel)?;
        let same = std::fs::read(&path).is_ok_and(|there| &there == bytes);
        if std::fs::symlink_metadata(&path).is_ok() && !same {
            taken.push(rel.as_str());
        }
    }
    if taken.is_empty() {
        return Ok(());
    }
    Err(Error::Usage(format!(
        "{} holds files vitae did not write where the site goes ({}); move them, or put them in site/static/",
        out.display(),
        taken.join(", ")
    )))
}

/// Removes each of `stale` (files a former build wrote), and the folders
/// that leaves empty; returns how many were there to remove.
fn remove(out: &Path, stale: &[PathBuf]) -> Result<usize> {
    let mut removed = 0;
    for path in stale {
        match std::fs::remove_file(path) {
            Ok(()) => {
                removed += 1;
                remove_empty_parents(out, path);
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(Error::io(path, err)),
        }
    }
    Ok(removed)
}

/// `rel` inside `out`, when it stays there: plain parts
/// ([`is_plain_part`]), and none of them a symbolic
/// link, so nothing is written or removed through a link out of the folder.
fn target(out: &Path, rel: &str) -> Result<PathBuf> {
    let refuse = |why: &str| {
        Error::Usage(format!(
            "`{rel}` is not a path vitae may write in the site: {why}"
        ))
    };
    if !rel.split('/').all(is_plain_part) {
        return Err(refuse("each part must be a plain, visible name"));
    }
    let mut at = out.to_path_buf();
    for part in rel.split('/') {
        at.push(part);
        if at.is_symlink() {
            return Err(refuse("it goes through a symbolic link"));
        }
    }
    Ok(at)
}

/// Removes the folders between `path` and `out` that are left empty.
fn remove_empty_parents(out: &Path, path: &Path) {
    let mut dir = path.parent();
    while let Some(at) = dir.filter(|at| *at != out && at.starts_with(out)) {
        if std::fs::remove_dir(at).is_err() {
            break;
        }
        dir = at.parent();
    }
}

#[cfg(test)]
mod tests;
