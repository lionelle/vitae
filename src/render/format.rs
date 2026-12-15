//! What a render produces. A [`Format`] names the template [`Language`] its
//! templates are written in and finishes the filled-in template into the
//! file: a PDF is that TeX built with latexmk ([`pdf`]); TeX, HTML and
//! Markdown are the filled-in template itself. A new format is another
//! variant here, with a language of its own when its templates differ: a
//! variant of [`Language`] with its markup (`render/markup.rs`) and
//! built-in templates, which the catalog then lists too.

use std::path::PathBuf;

use minijinja::Environment;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{html, markup, md, pdf, tex};
use crate::error::Result;
use crate::tools::LATEXMK;

/// What a render produces.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    /// A PDF: the TeX, built with `latexmk -xelatex`.
    #[default]
    Pdf,
    /// The TeX alone (no LaTeX needed).
    Tex,
    /// One web page, its style inside it.
    Html,
    /// Markdown, to paste or convert (`md`, or `markdown`).
    #[serde(alias = "markdown")]
    Md,
}

impl Format {
    /// Every format.
    pub const ALL: [Self; 4] = [Self::Pdf, Self::Tex, Self::Html, Self::Md];

    /// The format's name, as `--format` takes it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Tex => "tex",
            Self::Html => "html",
            Self::Md => "md",
        }
    }

    /// Whether it has a look and colours: every format but Markdown, which a
    /// style leaves as it is.
    #[must_use]
    pub fn has_style(self) -> bool {
        self != Self::Md
    }

    /// The extension of the file it writes: its name.
    #[must_use]
    pub fn extension(self) -> &'static str {
        self.name()
    }

    /// The language its templates are written in.
    #[must_use]
    pub fn language(self) -> Language {
        match self {
            Self::Pdf | Self::Tex => Language::Tex,
            Self::Html => Language::Html,
            Self::Md => Language::Markdown,
        }
    }

    /// The file, from the filled-in template; a PDF dated `epoch` (seconds
    /// since 1970) when given, so the same source makes the same file.
    ///
    /// # Errors
    ///
    /// For a PDF, [`Error::External`](crate::error::Error::External): latexmk
    /// is missing, or LaTeX fails (with the lines of its log that say why).
    pub fn finish(self, source: &str, epoch: Option<u64>) -> Result<Vec<u8>> {
        match self {
            Self::Pdf => pdf::build(LATEXMK, source, epoch),
            Self::Tex | Self::Html | Self::Md => Ok(source.as_bytes().to_vec()),
        }
    }
}

/// A template language: how values print in it, and what its templates are
/// called.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    /// TeX: templates `NAME.tex.j2`, every value TeX-escaped ([`tex`]).
    Tex,
    /// HTML: templates `NAME.html.j2`, every value HTML-escaped ([`html`]).
    Html,
    /// Markdown: templates `NAME.md.j2`, every value escaped to read as
    /// its text ([`md`]).
    Markdown,
}

impl Language {
    /// Every language.
    pub const ALL: [Self; 3] = [Self::Tex, Self::Html, Self::Markdown];

    /// The extension of its files: templates are `NAME.<extension>.j2`, and a
    /// failed build keeps the source as `NAME.<extension>`.
    #[must_use]
    pub fn extension(self) -> &'static str {
        match self {
            Self::Tex => "tex",
            Self::Html => "html",
            Self::Markdown => "md",
        }
    }

    /// What its template files' names end with: `.<extension>.j2`.
    #[must_use]
    pub fn template_suffix(self) -> String {
        format!(".{}.j2", self.extension())
    }

    /// The file name of template `name`.
    #[must_use]
    pub fn template_file(self, name: &str) -> String {
        format!("{name}{}", self.template_suffix())
    }

    /// The templates built in, by the names `render` takes: the same in
    /// every language.
    #[must_use]
    pub fn built_in(self) -> &'static [&'static str] {
        &markup::TEMPLATES
    }

    /// Its built-in template files (the ones `render` takes, and the
    /// pieces they share), by file name.
    #[must_use]
    pub(super) fn files(self) -> &'static markup::BuiltIn {
        match self {
            Self::Tex => &tex::BUILT_IN,
            Self::Html => &html::BUILT_IN,
            Self::Markdown => &md::BUILT_IN,
        }
    }

    /// Whether `file` is the name of one of its built-in template files.
    #[must_use]
    pub fn has_built_in_file(self, file: &str) -> bool {
        markup::find(self.files(), file).is_some()
    }

    /// The template environment: the built-in templates, with the files in
    /// `overrides` over them.
    ///
    /// # Errors
    ///
    /// When the environment cannot be set up.
    pub fn environment(
        self,
        overrides: Option<PathBuf>,
    ) -> std::result::Result<Environment<'static>, minijinja::Error> {
        match self {
            Self::Tex => tex::environment(overrides),
            Self::Html => html::environment(overrides),
            Self::Markdown => md::environment(overrides),
        }
    }
}

#[cfg(test)]
mod tests;
