//! `vitae render`: a CV as TeX, then PDF through `latexmk -xelatex`.
//!
//! The data becomes a [`model::Document`] (every rule about what a form
//! shows), a template turns that into TeX ([`tex`]), and `latexmk` builds it
//! in a temporary folder. The built-in templates are `long`, `short` and
//! `resume`; a file with the same name in `<data>/templates/` overrides one.

pub mod model;
pub mod tex;

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::{Error, Result};
use crate::id;
use crate::model::custom::Form;
use crate::store::{Loaded, Store};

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
/// Fails when `private.yml` cannot be read (with `contact`), or the template
/// is missing or fails.
pub fn to_tex(store: &Store, loaded: &Loaded, options: &Options) -> Result<String> {
    let private = if options.contact {
        store.load_private()?
    } else {
        None
    };
    let inputs = model::Inputs {
        cv: &loaded.cv,
        settings: &loaded.settings,
        form: form_of(&options.template),
        year: options.year,
        private: private.as_ref(),
    };
    let document = model::document(&inputs);
    let env =
        tex::environment(Some(store.path(TEMPLATE_DIR))).map_err(|err| template_error(&err))?;
    let name = format!("{}.tex.j2", options.template);
    let template = env.get_template(&name).map_err(|err| match err.kind() {
        minijinja::ErrorKind::TemplateNotFound => Error::Usage(format!(
            "no template `{}`: use long, short, resume, or add {TEMPLATE_DIR}/{name}",
            options.template
        )),
        _ => template_error(&err),
    })?;
    template.render(minijinja::context! { doc => minijinja::Value::from(minijinja::value::Serde(&document)) }).map_err(|err| template_error(&err))
}

/// A template error as an [`Error`].
fn template_error(err: &minijinja::Error) -> Error {
    Error::Usage(format!("template: {err}"))
}

/// Renders the CV and returns the file written: a PDF, or the `.tex` with
/// `tex_only`.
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
    let stem = format!(
        "{}-{}",
        id::base(&loaded.cv.profile.name, None),
        options.template
    );
    let tex_path = out_dir.join(format!("{stem}.tex"));
    if options.tex_only {
        std::fs::write(&tex_path, &tex).map_err(|err| Error::io(&tex_path, err))?;
        return Ok(tex_path);
    }
    let pdf_path = out_dir.join(format!("{stem}.pdf"));
    let built = build_pdf(&tex)?;
    std::fs::write(&pdf_path, built).map_err(|err| Error::io(&pdf_path, err))?;
    Ok(pdf_path)
}

/// Builds `tex` with latexmk in a temporary folder and returns the PDF.
fn build_pdf(tex: &str) -> Result<Vec<u8>> {
    let dir = tempfile::tempdir().map_err(|err| Error::io(Path::new("temporary folder"), err))?;
    let source = dir.path().join("cv.tex");
    std::fs::write(&source, tex).map_err(|err| Error::io(&source, err))?;
    let output = Command::new("latexmk")
        .args([
            "-xelatex",
            "-interaction=nonstopmode",
            "-halt-on-error",
            "-file-line-error",
            "-quiet",
            "cv.tex",
        ])
        .current_dir(dir.path())
        .output()
        .map_err(|err| Error::External {
            tool: "latexmk".into(),
            message: err.to_string(),
        })?;
    let pdf = dir.path().join("cv.pdf");
    if !output.status.success() || !pdf.exists() {
        let log = std::fs::read_to_string(dir.path().join("cv.log")).unwrap_or_default();
        return Err(Error::External {
            tool: "latexmk".into(),
            message: latex_errors(&log),
        });
    }
    std::fs::read(&pdf).map_err(|err| Error::io(&pdf, err))
}

/// The error lines of a LaTeX log, or its last lines when none are marked.
fn latex_errors(log: &str) -> String {
    let lines: Vec<&str> = log.lines().collect();
    let marked: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|line| line.starts_with('!') || line.contains(".tex:"))
        .take(LOG_LINES)
        .collect();
    let tail = lines
        .get(lines.len().saturating_sub(LOG_LINES)..)
        .unwrap_or_default();
    let chosen = if marked.is_empty() { tail } else { &marked[..] };
    if chosen.is_empty() {
        "no log was written".to_owned()
    } else {
        chosen.join("\n")
    }
}

#[cfg(test)]
mod tests;
