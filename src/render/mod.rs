//! `vitae render`: a CV in one [`Format`], from a template.
//!
//! The data becomes a [`view::Document`] (every rule about what a form
//! shows, and the style settled from `vitae.toml` and the render's own
//! [`StyleOverride`]). A template in the format's language fills it in
//! ([`tex`] for TeX, [`html`] for HTML, [`md`] for Markdown, sharing
//! `markup.rs`), and the format finishes the file ([`format`](mod@format)):
//! a PDF is that TeX built by latexmk in a temporary folder ([`pdf`]). The
//! built-in templates are `long`, `short` and `resume` in each language;
//! `long` and `short` share the layout in `cv.tex.j2`, and all three the
//! page in `cv.html.j2` and the document in `cv.md.j2`. A file with the same
//! name in `<data>/templates/` overrides a built-in one, and any other
//! `NAME.tex.j2`, `NAME.html.j2` or `NAME.md.j2` there is a template of its
//! own, given the long CV's data unless the render names another form. A render
//! may keep only a period (`--year 2006`) or some sections (`--section
//! talks`): the document then holds only those ([`view::document`]).
//! [`catalog`] lists every choice.

pub mod catalog;
pub mod format;
pub mod html;
mod markup;
pub mod md;
pub mod pdf;
pub mod tex;
pub mod view;

use std::path::{Path, PathBuf};

use minijinja::value::{Serde, Value};

pub use format::{Format, Language};

use crate::date::Period;
use crate::error::{Error, Result};
use crate::fsutil::write_atomic;
use crate::id;
use crate::model::custom::Form;
use crate::model::{Cv, Section};
use crate::store::{Loaded, Store};
use crate::style::{StyleOverride, StyleSettings};

/// The folder, inside the data folder, for template overrides.
pub const TEMPLATE_DIR: &str = "templates";

/// The default output folder, inside the data folder.
pub const OUT_DIR: &str = "out";

/// How the name of a file with contact details ends (before its extension),
/// so it never replaces the public one a hook might publish.
pub const CONTACT_SUFFIX: &str = "-contact";

/// What to render, and how.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    /// The template: `long`, `short`, `resume`, or the name of one in
    /// `<data>/templates/` (without `.tex.j2`, `.html.j2` or `.md.j2`).
    pub template: String,
    /// What to produce.
    pub format: Format,
    /// The CV the template gets; the template's own ([`form_of`]) when
    /// `None`.
    pub form: Option<Form>,
    /// This render's own style, over `[style]` in `vitae.toml`.
    pub style: StyleOverride,
    /// Include `private.yml`'s contact details.
    pub contact: bool,
    /// Where to write the result; `<data>/out/` when `None`.
    pub out_dir: Option<PathBuf>,
    /// The current year, for the short CV's recent-years rule.
    pub year: i32,
    /// Only what falls in this period; all time by default.
    pub period: Period,
    /// Only these sections (names, aliases or singulars), in the CV's
    /// order; the form's own when empty.
    pub sections: Vec<String>,
}

impl Options {
    /// Options for rendering `template` as `format` this year, in
    /// `vitae.toml`'s style, into `<data>/out/`.
    #[must_use]
    pub fn new(template: &str, format: Format, contact: bool) -> Self {
        Self {
            template: template.to_owned(),
            format,
            form: None,
            style: StyleOverride::default(),
            contact,
            out_dir: None,
            year: crate::date::this_year(),
            period: Period::default(),
            sections: Vec::new(),
        }
    }

    /// The form the template gets.
    #[must_use]
    pub fn form(&self) -> Form {
        self.form.unwrap_or_else(|| form_of(&self.template))
    }

    /// Whether it is a trial: a form other than the template's own, a
    /// style of its own (in a format that has one), a period or some
    /// sections.
    #[must_use]
    pub fn is_trial(&self) -> bool {
        self.styled()
            || self.form.is_some_and(|f| f != form_of(&self.template))
            || !self.period.is_all()
            || self.sections.iter().any(|name| !name.trim().is_empty())
    }

    /// These options with their sections settled for `cv`: each by its own
    /// name, once, in the order of [`Section::all`] (the built-in ones, then
    /// the user-defined ones by file name), so the same sections always make
    /// the same file name.
    ///
    /// # Errors
    ///
    /// [`Error::Usage`] when a name is no section of `cv`.
    pub fn settled(&self, cv: &Cv) -> Result<Self> {
        let sections = Section::parse_all(&self.sections, cv)?;
        Ok(Self {
            sections: sections.iter().map(|s| s.name().to_owned()).collect(),
            ..self.clone()
        })
    }

    /// Whether the render hooks fire for it: not with contact details (a
    /// hook may publish the file), nor for a trial (one may copy it over
    /// the usual one).
    #[must_use]
    pub fn fires_hooks(&self) -> bool {
        !self.contact && !self.is_trial()
    }

    /// Whether this render's own style changes the file: Markdown has no
    /// look, so its style is no choice.
    fn styled(&self) -> bool {
        self.format.has_style() && !self.style.is_empty()
    }

    /// The written file's name, without its extension: `<person>-<template>`,
    /// then the form when it is not the template's own, the period
    /// ([`Period::slug`]), the sections (as [`Options::settled`] names
    /// them), the style when this render overrides `[style]`
    /// ([`StyleSettings::label`]), and `contact`. So a render never replaces
    /// one made with other choices (but a user-defined section or template
    /// named like a year, a form or a period can share one). The sections
    /// are named as given, so [`settle`](Options::settled) the options
    /// first.
    #[must_use]
    pub fn stem(&self, person: &str, settings: &StyleSettings) -> String {
        let mut parts = vec![id::words(person).join("-"), self.template.clone()];
        if let Some(form) = self.form.filter(|form| *form != form_of(&self.template)) {
            parts.push(form.name().to_owned());
        }
        parts.extend(self.period.slug());
        parts.extend(self.sections.iter().map(|name| id::words(name).join("-")));
        if self.styled() {
            parts.extend(settings.label(&self.style));
        }
        let stem = parts.join("-");
        if self.contact {
            return format!("{stem}{CONTACT_SUFFIX}");
        }
        stem
    }
}

/// The form a template renders: its own name for the built-in ones, else long.
#[must_use]
pub fn form_of(template: &str) -> Form {
    let named = Form::ALL.into_iter().find(|form| form.name() == template);
    named.unwrap_or(Form::Long)
}

/// The filled-in template: the CV in the format's template language (TeX,
/// HTML or Markdown).
///
/// # Errors
///
/// [`Error::Usage`] when the template name is not a plain name, there is no
/// such template, a section is unknown or one the form never shows, or
/// `contact` is asked for without a `private.yml`; [`Error::Format`] when
/// the template fails.
pub fn to_source(store: &Store, loaded: &Loaded, options: &Options) -> Result<String> {
    check_template_name(&options.template)?;
    let document = document(store, loaded, options)?;
    let language = options.format.language();
    let file = language.template_file(&options.template);
    // A piece the templates share (a layout, a website's page) is no CV.
    if !language.built_in().contains(&options.template.as_str())
        && language.has_built_in_file(&file)
    {
        return Err(unknown_template(store, options));
    }
    let env = language
        .environment(Some(store.path(TEMPLATE_DIR)))
        .map_err(|err| template_error(&file, &err))?;
    let template = env.get_template(&file).map_err(|err| match err.kind() {
        minijinja::ErrorKind::TemplateNotFound => unknown_template(store, options),
        _ => template_error(&file, &err),
    })?;
    let doc = Value::from(Serde(&document));
    template
        .render(minijinja::context! { doc })
        .map_err(|err| template_error(&file, &err))
}

/// Fails unless `name` can name a template: a slug (it is a file name),
/// and not ending in [`CONTACT_SUFFIX`], which marks files with contact
/// details.
fn check_template_name(name: &str) -> Result<()> {
    let why = if !id::is_slug(name) {
        "use lowercase letters, digits and hyphens (`my-cv`)"
    } else if name.ends_with(CONTACT_SUFFIX) {
        "`-contact` ends the names of files with contact details"
    } else {
        return Ok(());
    };
    Err(Error::Usage(format!(
        "`{name}` is not a template name: {why}"
    )))
}

/// The error for a template that is neither built in nor in the data
/// folder: it names the ones there are.
fn unknown_template(store: &Store, options: &Options) -> Error {
    let language = options.format.language();
    let (templates, _) = catalog::templates(store).unwrap_or_default();
    let known: Vec<String> = templates
        .into_iter()
        .filter(|t| t.language == language)
        .map(|t| t.name)
        .collect();
    let file = language.template_file(&options.template);
    Error::Usage(format!(
        "no template `{}`; templates are: {}, or add {TEMPLATE_DIR}/{file}",
        options.template,
        known.join(", ")
    ))
}

/// The document the template gets. A period's short CV counts its recent
/// years back from the period's last year, or this year if that is earlier.
///
/// # Errors
///
/// [`Error::Usage`] when a section is unknown or one this form never shows,
/// or contact details have no `private.yml`.
fn document(store: &Store, loaded: &Loaded, options: &Options) -> Result<view::Document> {
    let only = Section::parse_all(&options.sections, &loaded.cv)?;
    let private = options.contact.then(|| private(store)).transpose()?;
    let style = loaded.settings.style.resolve_with(&options.style);
    let last = options.period.last_year();
    let inputs = view::Inputs {
        cv: &loaded.cv,
        settings: &loaded.settings,
        form: options.form(),
        year: last.map_or(options.year, |last| last.min(options.year)),
        private: private.as_ref(),
        style: &style,
        period: options.period,
        only: &only,
    };
    refuse_unshown(&inputs)?;
    Ok(view::document(&inputs))
}

/// Fails when the render names a section its form never shows, which would
/// otherwise leave a CV with nothing in it but its header.
///
/// # Errors
///
/// [`Error::Usage`], naming them.
fn refuse_unshown(inputs: &view::Inputs<'_>) -> Result<()> {
    let unshown = view::unshown(inputs);
    if unshown.is_empty() {
        return Ok(());
    }
    let names: Vec<&str> = unshown.iter().map(Section::name).collect();
    Err(Error::Usage(format!(
        "the {} never shows {}: render another form (`--form long`), or leave {} out",
        form_label(inputs.form),
        names.join(", "),
        if names.len() == 1 { "it" } else { "them" }
    )))
}

/// `private.yml`, which `--contact` needs.
fn private(store: &Store) -> Result<crate::model::Private> {
    store.load_private()?.ok_or_else(|| {
        Error::Usage("contact details need a private.yml, and there is none".to_owned())
    })
}

/// A template error, naming the template.
fn template_error(file: &str, err: &minijinja::Error) -> Error {
    Error::format(Path::new(TEMPLATE_DIR).join(file), err)
}

/// Renders the CV and returns the file written (see [`Options::stem`]).
/// When the format fails to finish (LaTeX fails), the source is written
/// beside it anyway, so the error can be looked up.
///
/// # Errors
///
/// Fails as [`to_source`] does, when the output cannot be written, or when
/// the format cannot finish: latexmk is missing or fails
/// ([`Error::External`], with the LaTeX errors).
pub fn render(store: &Store, loaded: &Loaded, options: &Options) -> Result<PathBuf> {
    let rendered = render_file(store, loaded, options);
    if !options.contact {
        return rendered;
    }
    // LaTeX's errors quote the source line they stopped on, which may hold
    // a private value, TeX-escaped (`a\_b@x.org`).
    rendered.map_err(|err| match store.load_private() {
        Ok(Some(private)) => {
            let escaped: Vec<String> = private.values().iter().map(|v| tex::escape(v)).collect();
            let mut secrets = private.values();
            secrets.extend(escaped.iter().map(String::as_str));
            err.redact(&secrets)
        }
        _ => err,
    })
}

/// [`render`], before its errors are redacted.
fn render_file(store: &Store, loaded: &Loaded, options: &Options) -> Result<PathBuf> {
    let options = &options.settled(&loaded.cv)?;
    let stem = public_stem(options, loaded)?;
    let source = to_source(store, loaded, options)?;
    let out_dir = options
        .out_dir
        .clone()
        .unwrap_or_else(|| store.path(OUT_DIR));
    std::fs::create_dir_all(&out_dir).map_err(|err| Error::io(&out_dir, err))?;
    let named = |extension: &str| out_dir.join(format!("{stem}.{extension}"));
    // Whatever holds contact details is owner-only, like `private.yml`.
    let private = options.contact;
    let kept = named(options.format.language().extension());
    let file = options
        .format
        .finish(&source, store.data_time())
        .map_err(|err| keep_source(err, &kept, &source, private))?;
    let path = named(options.format.extension());
    write_atomic(&path, file, private)?;
    Ok(path)
}

/// How an error names `form`: the long CV, the short CV, the résumé.
fn form_label(form: Form) -> &'static str {
    match form {
        Form::Long => "long CV",
        Form::Short => "short CV",
        Form::Resume => "résumé",
    }
}

/// The file name for `options` ([`Options::stem`]), which only a render
/// with contact details may end with [`CONTACT_SUFFIX`].
///
/// # Errors
///
/// [`Error::Usage`] when a public file would be named like a contact one
/// (a user-defined section called `contact`, say), and replace it.
fn public_stem(options: &Options, loaded: &Loaded) -> Result<String> {
    let stem = options.stem(&loaded.cv.profile.name, &loaded.settings.style);
    if !options.contact && stem.ends_with(CONTACT_SUFFIX) {
        return Err(Error::Usage(format!(
            "`{stem}` would end like a file with contact details (`{CONTACT_SUFFIX}`): \
             name another section after it, or rename the section"
        )));
    }
    Ok(stem)
}

/// `err`, after writing `source` to `path` (owner-only when `private`) and
/// pointing the message at it, so the LaTeX line numbers mean something.
fn keep_source(err: Error, path: &Path, source: &str, private: bool) -> Error {
    match err {
        Error::External { tool, message } if write_atomic(path, source, private).is_ok() => {
            let message = format!("{message}\n(line numbers refer to {})", path.display());
            Error::External { tool, message }
        }
        other => other,
    }
}

#[cfg(test)]
mod tests;
