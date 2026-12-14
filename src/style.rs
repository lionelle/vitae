//! How the CVs look: `[style]` in `vitae.toml`. A look (`plain`, or `fancy`
//! with a band of colour across the top of the first page) and a palette, a
//! named set of colours, any of which `[style.colors]` can replace.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// `[style]` in `vitae.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StyleSettings {
    /// The layout: `plain` (the default) or `fancy`.
    #[serde(default)]
    pub look: Look,
    /// The colours to start from: `ink` (the default), `harbor`, `forest`,
    /// `plum`, `ember` or `crimson`.
    #[serde(default)]
    pub palette: Palette,
    /// Colours of your own, each over the palette's.
    #[serde(default)]
    pub colors: ColorChoices,
}

impl StyleSettings {
    /// What templates see: the look, and every colour settled.
    #[must_use]
    pub fn resolve(&self) -> Style {
        Style {
            look: self.look,
            colors: self.palette.colors().with(&self.colors),
        }
    }
}

/// The layout.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    /// Black and white: `accent` on section titles, links and award labels,
    /// `muted` grey on dates, numbers and the footer.
    #[default]
    Plain,
    /// A band across the top of the first page, the name and headline on one
    /// colour and the contact details on another, and a mark of colour on
    /// every section title.
    Fancy,
}

/// A named set of colours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Palette {
    /// Near-black and slate: the plain look's colours.
    #[default]
    Ink,
    /// Navy and steel blue.
    Harbor,
    /// Deep green and sage.
    Forest,
    /// Aubergine and mauve.
    Plum,
    /// Charcoal and amber.
    Ember,
    /// Deep red and grey.
    Crimson,
}

impl Palette {
    /// Every palette, in the order the docs list them.
    pub const ALL: [Self; 6] = [
        Self::Ink,
        Self::Harbor,
        Self::Forest,
        Self::Plum,
        Self::Ember,
        Self::Crimson,
    ];

    /// The palette's colours.
    #[must_use]
    pub fn colors(self) -> Colors {
        let hex = match self {
            Self::Ink => INK,
            Self::Harbor => HARBOR,
            Self::Forest => FOREST,
            Self::Plum => PLUM,
            Self::Ember => EMBER,
            Self::Crimson => CRIMSON,
        };
        let [
            name,
            name_text,
            contact,
            contact_text,
            accent,
            highlight,
            muted,
        ] = hex.map(|h| Color(h.to_owned()));
        Colors {
            name,
            name_text,
            contact,
            contact_text,
            accent,
            highlight,
            muted,
        }
    }
}

// Each palette in the order of `Colors`' fields: name, name_text, contact,
// contact_text, accent, highlight, muted. The text colour on each block
// passes WCAG AA contrast (4.5:1).

/// See [`Palette::Ink`].
const INK: [&str; 7] = [
    "1F2A33", "FFFFFF", "4A5761", "FFFFFF", "1F2A33", "4A5761", "555555",
];
/// See [`Palette::Harbor`].
const HARBOR: [&str; 7] = [
    "1B2A41", "FFFFFF", "2E5E82", "FFFFFF", "1B2A41", "2E5E82", "5A6270",
];
/// See [`Palette::Forest`].
const FOREST: [&str; 7] = [
    "1F3D2B", "FFFFFF", "4A7C59", "FFFFFF", "1F3D2B", "4A7C59", "5B635D",
];
/// See [`Palette::Plum`].
const PLUM: [&str; 7] = [
    "3B1F3A", "FFFFFF", "8A4F7D", "FFFFFF", "3B1F3A", "8A4F7D", "625A61",
];
/// See [`Palette::Ember`].
const EMBER: [&str; 7] = [
    "2B2B2B", "FFFFFF", "E0A030", "1E1E1E", "2B2B2B", "D08C1E", "5E5E5E",
];
/// See [`Palette::Crimson`].
const CRIMSON: [&str; 7] = [
    "7A1F2B", "FFFFFF", "5E6469", "FFFFFF", "7A1F2B", "9B2335", "5E5E5E",
];

/// A colour as six hex digits (`1B2A41`, a leading `#` allowed), as TeX's
/// `HTML` colour model takes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String", into = "String")]
#[schemars(extend("pattern" = "^#?[0-9A-Fa-f]{6}$"))]
pub struct Color(String);

impl TryFrom<String> for Color {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        let hex = text.strip_prefix('#').unwrap_or(&text);
        if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
            Ok(Self(hex.to_ascii_uppercase()))
        } else {
            Err(format!(
                "`{text}` is not a colour: give six hex digits, like 1B2A41"
            ))
        }
    }
}

impl From<Color> for String {
    fn from(color: Color) -> Self {
        color.0
    }
}

/// `[style.colors]`: colours of your own, by what they paint. The plain
/// look uses `accent` and `muted` only.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ColorChoices {
    /// Behind the name and headline (fancy).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<Color>,
    /// The name and headline (fancy).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_text: Option<Color>,
    /// Behind the contact details (fancy).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<Color>,
    /// The contact details (fancy).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact_text: Option<Color>,
    /// Section titles, links and awards.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent: Option<Color>,
    /// The mark and rule on section titles (fancy).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub highlight: Option<Color>,
    /// Dates, numbers and the footer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub muted: Option<Color>,
}

/// Every colour a template uses, settled: see [`ColorChoices`] for what
/// each paints.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Colors {
    /// Behind the name and headline.
    pub name: Color,
    /// The name and headline.
    pub name_text: Color,
    /// Behind the contact details.
    pub contact: Color,
    /// The contact details.
    pub contact_text: Color,
    /// Section titles, links and awards.
    pub accent: Color,
    /// The mark and rule on section titles.
    pub highlight: Color,
    /// Dates, numbers and the footer.
    pub muted: Color,
}

impl Colors {
    /// These colours, with `choices` over them.
    #[must_use]
    pub fn with(self, choices: &ColorChoices) -> Self {
        let pick = |choice: &Option<Color>, base: Color| choice.clone().unwrap_or(base);
        Self {
            name: pick(&choices.name, self.name),
            name_text: pick(&choices.name_text, self.name_text),
            contact: pick(&choices.contact, self.contact),
            contact_text: pick(&choices.contact_text, self.contact_text),
            accent: pick(&choices.accent, self.accent),
            highlight: pick(&choices.highlight, self.highlight),
            muted: pick(&choices.muted, self.muted),
        }
    }
}

/// What templates see as `doc.style`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Style {
    /// `plain` or `fancy`.
    pub look: Look,
    /// Every colour, settled.
    pub colors: Colors,
}

#[cfg(test)]
mod tests;
