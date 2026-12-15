//! Every choice a render takes, for `vitae render --list` and the MCP
//! `render_options` tool: the templates (built in, and the data folder's
//! own), formats, forms, looks, palettes with their colours, and the style
//! `vitae.toml` sets now.

use serde::Serialize;

use super::{Format, Language, TEMPLATE_DIR};
use crate::error::Result;
use crate::fsutil::{file_name, read_dir_optional};
use crate::id::is_slug;
use crate::model::custom::Form;
use crate::store::Store;
use crate::style::{Colors, Look, Palette, Style, StyleSettings};

/// Every choice a render takes.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Catalog {
    /// The templates `render` takes, built-in ones first.
    pub templates: Vec<Template>,
    /// The pieces the built-in templates share that the data folder
    /// replaces with its own, by file name without `.j2` (`cv.tex`,
    /// `macros.html`, `cv.css`).
    /// A copy older than a feature (the styles, say) leaves that feature
    /// out.
    pub pieces: Vec<String>,
    /// What a render can produce.
    pub formats: Vec<FormatChoice>,
    /// The CVs a template can be given.
    pub forms: Vec<&'static str>,
    /// The looks.
    pub looks: Vec<&'static str>,
    /// The palettes and their colours.
    pub palettes: Vec<PaletteChoice>,
    /// The palette `vitae.toml` names.
    pub palette: &'static str,
    /// The style `vitae.toml` sets, settled: what a render gets unless it
    /// overrides it.
    pub style: Style,
}

/// A template a render can name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Template {
    /// The name `render` takes.
    pub name: String,
    /// The language it is written in, which decides the formats it makes.
    pub language: Language,
    /// Where it comes from.
    pub origin: Origin,
}

/// Where a template comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Origin {
    /// vitae's own.
    BuiltIn,
    /// A file in `<data>/templates/`.
    Own,
    /// A file in `<data>/templates/` with a built-in file's name, used
    /// instead of it.
    Override,
}

/// A format, and the file it writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct FormatChoice {
    /// Its name.
    pub name: &'static str,
    /// The extension of the file it writes.
    pub extension: &'static str,
    /// The language of the templates it fills in.
    pub language: Language,
}

/// A palette and its colours.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PaletteChoice {
    /// Its name.
    pub name: &'static str,
    /// Its colours.
    pub colors: Colors,
}

/// Every choice a render of `store`'s data folder takes, with `style`, the
/// `[style]` of its `vitae.toml`.
///
/// # Errors
///
/// When `<data>/templates/` exists but cannot be read.
pub fn catalog(store: &Store, style: &StyleSettings) -> Result<Catalog> {
    let formats = Format::ALL.map(|format| FormatChoice {
        name: format.name(),
        extension: format.extension(),
        language: format.language(),
    });
    let palettes = Palette::ALL.map(|palette| PaletteChoice {
        name: palette.name(),
        colors: palette.colors(),
    });
    let (templates, pieces) = templates(store)?;
    Ok(Catalog {
        templates,
        pieces,
        formats: formats.to_vec(),
        forms: Form::ALL.map(Form::name).to_vec(),
        looks: Look::ALL.map(Look::name).to_vec(),
        palettes: palettes.to_vec(),
        palette: style.palette.name(),
        style: style.resolve(),
    })
}

/// The templates `render` takes: the built-in ones, then the data folder's
/// own by name; and the shared pieces the folder replaces. A file whose
/// name `render` would refuse is left out.
///
/// # Errors
///
/// When `<data>/templates/` exists but cannot be read.
pub(crate) fn templates(store: &Store) -> Result<(Vec<Template>, Vec<String>)> {
    let built_in = Language::ALL.iter().flat_map(|&language| {
        let names = language.built_in().iter();
        names.map(move |name| template(name, language, Origin::BuiltIn))
    });
    let mut found: Vec<Template> = built_in.collect();
    let mut pieces = Vec::new();
    for path in read_dir_optional(&store.path(TEMPLATE_DIR))? {
        let file = file_name(&path);
        if !path.is_file() {
            continue;
        }
        if let Some(piece) = piece(&file) {
            pieces.push(piece);
            continue;
        }
        let Some((name, language)) = template_name(&file) else {
            continue;
        };
        match found
            .iter_mut()
            .find(|t| t.name == name && t.language == language)
        {
            Some(built) => built.origin = Origin::Override,
            None => found.push(template(name, language, Origin::Own)),
        }
    }
    Ok((found, pieces))
}

/// The piece `file` replaces, without `.j2` (`macros.tex`, `cv.css`), when
/// it has the name of a built-in file that is not a template `render`
/// takes.
fn piece(file: &str) -> Option<String> {
    let is_piece = Language::ALL.into_iter().any(|language| {
        let takes = |name: &&str| language.template_file(name) == file;
        language.has_built_in_file(file) && !language.built_in().iter().any(takes)
    });
    is_piece.then(|| file.strip_suffix(".j2").unwrap_or(file).to_owned())
}

/// The template `file` holds and its language, when it is a name `render`
/// takes (`mine.tex.j2`); `None` for anything else.
fn template_name(file: &str) -> Option<(&str, Language)> {
    Language::ALL.into_iter().find_map(|language| {
        let name = file.strip_suffix(&language.template_suffix())?;
        is_slug(name).then_some((name, language))
    })
}

/// A template entry.
fn template(name: &str, language: Language, origin: Origin) -> Template {
    Template {
        name: name.to_owned(),
        language,
        origin,
    }
}

#[cfg(test)]
mod tests;
