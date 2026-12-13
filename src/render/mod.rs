//! `vitae render`: a CV as TeX, then PDF through `latexmk -xelatex`.
//!
//! The data becomes a [`view::Document`] (every rule about what a form
//! shows), a template turns that into TeX ([`tex`]), and `latexmk` builds it
//! in a temporary folder. The built-in templates are `long`, `short` and
//! `resume`; `long` and `short` share the layout in `cv.tex.j2`. A file with
//! the same name in `<data>/templates/` overrides a built-in one, and any
//! other `NAME.tex.j2` there is a template of its own, given the long CV's
//! data.

pub mod tex;
pub mod view;

use std::path::{Path, PathBuf};
use std::process::Command;

use minijinja::value::{Serde, Value};

use crate::error::{Error, Result};
use crate::fsutil::write_atomic;
use crate::id;
use crate::model::custom::{Form, check_name};
use crate::store::{Loaded, Store};
use crate::tools::LATEXMK;

/// The folder, inside the data folder, for template overrides.
pub const TEMPLATE_DIR: &str = "templates";

/// The default output folder, inside the data folder.
pub const OUT_DIR: &str = "out";

/// The LaTeX log lines kept in an error message.
const LOG_LINES: usize = 12;

/// What to render, and how.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    /// The template: `long`, `short`, `resume`, or the name of one in
    /// `<data>/templates/` (without `.tex.j2`).
    pub template: String,
    /// Include `private.yml`'s contact details.
    pub contact: bool,
    /// Where to write the result; `<data>/out/` when `None`.
    pub out_dir: Option<PathBuf>,
    /// Stop at the `.tex` file.
    pub tex_only: bool,
    /// The current year, for the short CV's recent-years rule.
    pub year: i32,
}

impl Options {
    /// Options for rendering `template` this year into `<data>/out/`.
    #[must_use]
    pub fn new(template: &str, contact: bool, tex_only: bool) -> Self {
        Self {
            template: template.to_owned(),
            contact,
            out_dir: None,
            tex_only,
            year: crate::date::this_year(),
        }
    }
}

/// The form a template renders: its own name for the built-in ones, else long.
#[must_use]
pub fn form_of(template: &str) -> Form {
    match template {
        "short" => Form::Short,
        "resume" => Form::Resume,
        _ => Form::Long,
    }
}

/// The CV as TeX.
///
/// # Errors
///
/// [`Error::Usage`] when the template name is not a plain name, there is no
/// such template, or `contact` is asked for without a `private.yml`;
/// [`Error::Format`] when the template fails.
pub fn to_tex(store: &Store, loaded: &Loaded, options: &Options) -> Result<String> {
    check_name(&options.template).map_err(|err| Error::Usage(format!("template {err}")))?;
    let private = if options.contact {
        Some(private(store)?)
    } else {
        None
    };
    let inputs = view::Inputs {
        cv: &loaded.cv,
        settings: &loaded.settings,
        form: form_of(&options.template),
        year: options.year,
        private: private.as_ref(),
    };
    let document = view::document(&inputs);
    let file = format!("{}.tex.j2", options.template);
    let env = tex::environment(Some(store.path(TEMPLATE_DIR)))
        .map_err(|err| template_error(&file, &err))?;
    let template = env.get_template(&file).map_err(|err| match err.kind() {
        minijinja::ErrorKind::TemplateNotFound => Error::Usage(format!(
            "no template `{}`; templates are: long, short, resume, or add {TEMPLATE_DIR}/{file}",
            options.template
        )),
        _ => template_error(&file, &err),
    })?;
    let doc = Value::from(Serde(&document));
    template
        .render(minijinja::context! { doc })
        .map_err(|err| template_error(&file, &err))
}

/// `private.yml`, which `--contact` needs.
fn private(store: &Store) -> Result<crate::model::Private> {
    store.load_private()?.ok_or_else(|| {
        Error::Usage("contact details need a private.yml, and there is none".to_owned())
    })
}

/// A template error, naming the template.
fn template_error(file: &str, err: &minijinja::Error) -> Error {
    Error::format(Path::new(TEMPLATE_DIR).join(file).as_path(), err)
}

/// Renders the CV and returns the file written: a PDF, or the `.tex` with
/// `tex_only`. When LaTeX fails, the `.tex` is written anyway so the error
/// can be looked up.
///
/// # Errors
///
/// Fails as [`to_tex`] does, when the output cannot be written, or when
/// `latexmk` is missing or fails ([`Error::External`], with the LaTeX errors).
pub fn render(store: &Store, loaded: &Loaded, options: &Options) -> Result<PathBuf> {
    let tex = to_tex(store, loaded, options)?;
    let out_dir = options
        .out_dir
        .clone()
        .unwrap_or_else(|| store.path(OUT_DIR));
    std::fs::create_dir_all(&out_dir).map_err(|err| Error::io(&out_dir, err))?;
    // A CV with contact details gets a name of its own, so it never
    // replaces the public one a hook might publish.
    let contact = if options.contact { "-contact" } else { "" };
    let name = id::words(&loaded.cv.profile.name).join("-");
    let stem = format!("{name}-{}{contact}", options.template);
    let tex_path = out_dir.join(format!("{stem}.tex"));
    // Whatever holds contact details is owner-only, like `private.yml`.
    let private = options.contact;
    if options.tex_only {
        write_atomic(&tex_path, &tex, private)?;
        return Ok(tex_path);
    }
    let pdf_path = out_dir.join(format!("{stem}.pdf"));
    let built = build_pdf(LATEXMK, &tex).map_err(|err| keep_tex(err, &tex_path, &tex, private))?;
    write_atomic(&pdf_path, built, private)?;
    Ok(pdf_path)
}

/// `err`, after writing `tex` to `path` (owner-only when `private`) and
/// pointing the message at it, so the LaTeX line numbers mean something.
fn keep_tex(err: Error, path: &Path, tex: &str, private: bool) -> Error {
    match err {
        Error::External { tool, message } if write_atomic(path, tex, private).is_ok() => {
            let message = format!("{message}\n(line numbers refer to {})", path.display());
            Error::External { tool, message }
        }
        other => other,
    }
}

/// Builds `tex` with `program` (latexmk) in a temporary folder and returns
/// the PDF.
fn build_pdf(program: &str, tex: &str) -> Result<Vec<u8>> {
    let dir = tempfile::tempdir().map_err(|err| Error::io(Path::new("temporary folder"), err))?;
    let source = dir.path().join("cv.tex");
    std::fs::write(&source, tex).map_err(|err| Error::io(&source, err))?;
    let output = Command::new(program)
        .args([
            "-xelatex",
            // A CV never needs to run programs; nothing in one may.
            "-no-shell-escape",
            "-interaction=nonstopmode",
            "-halt-on-error",
            "-file-line-error",
            "-quiet",
            "cv.tex",
        ])
        .current_dir(dir.path())
        .output()
        .map_err(|err| external(program, &not_installed(&err)))?;
    let pdf = dir.path().join("cv.pdf");
    if !output.status.success() || !pdf.exists() {
        let log = std::fs::read_to_string(dir.path().join("cv.log")).unwrap_or_default();
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(external(program, &latex_errors(&log, &stderr)));
    }
    std::fs::read(&pdf).map_err(|err| Error::io(&pdf, err))
}

/// An [`Error::External`] for `program`.
fn external(program: &str, message: &str) -> Error {
    Error::External {
        tool: program.to_owned(),
        message: message.to_owned(),
    }
}

/// What to say when `program` could not be started.
fn not_installed(err: &std::io::Error) -> String {
    if err.kind() == std::io::ErrorKind::NotFound {
        "is not installed or not on PATH (`vitae check` lists what is missing)".to_owned()
    } else {
        err.to_string()
    }
}

/// The error lines of a LaTeX log; else its last lines; else latexmk's own
/// error output.
fn latex_errors(log: &str, stderr: &str) -> String {
    let marked: Vec<&str> = log
        .lines()
        .filter(|line| is_error_line(line))
        .take(LOG_LINES)
        .collect();
    if !marked.is_empty() {
        return marked.join("\n");
    }
    let source = if log.trim().is_empty() { stderr } else { log };
    let lines: Vec<&str> = source.lines().collect();
    let tail = lines
        .get(lines.len().saturating_sub(LOG_LINES)..)
        .unwrap_or_default();
    if tail.is_empty() {
        "no log was written".to_owned()
    } else {
        tail.join("\n")
    }
}

/// Whether a LaTeX log line reports an error: `! …`, or, with
/// `-file-line-error`, `file.ext:LINE: …` in any file (a package's too).
fn is_error_line(line: &str) -> bool {
    if line.starts_with('!') {
        return true;
    }
    let mut parts = line.splitn(3, ':');
    let (Some(file), Some(number), Some(_)) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    file.contains('.') && !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())
}

#[cfg(test)]
mod tests;
