//! How the CVs look: `[style]` in `vitae.toml`. A look (`plain`, or `fancy`
//! with a band of colour across the top of the first page) and a palette, a
//! named set of colours, any of which `[style.colors]` can replace. One
//! render can override any of it ([`StyleOverride`]).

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
        self.resolve_with(&StyleOverride::default())
    }

    /// The same, with one render's `over` winning. A palette it names
    /// starts from its own colours: `[style.colors]` were chosen for the
    /// other one. Its own colours win over everything.
    #[must_use]
    pub fn resolve_with(&self, over: &StyleOverride) -> Style {
        let colors = match over.palette {
            Some(palette) => palette.colors(),
            None => self.palette.colors().with(&self.colors),
        };
        Style {
            look: over.look.unwrap_or(self.look),
            colors: colors.with(&over.colors),
        }
    }

    /// What a render with `over` is called in its file name: its look and
    /// palette, then `custom` when its colours are not the palette's own
    /// (from `[style.colors]` or the render); `None` when it overrides
    /// nothing, so the usual file name stays the usual style's.
    #[must_use]
    pub fn label(&self, over: &StyleOverride) -> Option<String> {
        if over.is_empty() {
            return None;
        }
        let style = self.resolve_with(over);
        let palette = over.palette.unwrap_or(self.palette);
        let custom = if style.colors == palette.colors() {
            ""
        } else {
            "-custom"
        };
        Some(format!("{}-{}{custom}", style.look.name(), palette.name()))
    }
}

/// One render's own style, over `[style]` in `vitae.toml`: what it sets
/// wins, and a palette it names starts from its own colours.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StyleOverride {
    /// The look, instead of `[style]`'s.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<Look>,
    /// The palette, instead of `[style]`'s; its own colours, without
    /// `[style.colors]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub palette: Option<Palette>,
    /// Colours over everything else.
    #[serde(default)]
    pub colors: ColorChoices,
}

impl StyleOverride {
    /// Whether it changes nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.look.is_none() && self.palette.is_none() && self.colors.is_empty()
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

impl Look {
    /// Every look.
    pub const ALL: [Self; 2] = [Self::Plain, Self::Fancy];

    /// The look's name, as `vitae.toml` writes it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::Fancy => "fancy",
        }
    }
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

    /// The palette's name, as `vitae.toml` writes it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Ink => "ink",
            Self::Harbor => "harbor",
            Self::Forest => "forest",
            Self::Plum => "plum",
            Self::Ember => "ember",
            Self::Crimson => "crimson",
        }
    }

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

impl Color {
    /// The six hex digits.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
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

impl ColorChoices {
    /// Whether it chooses no colour.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Colours from `(name, hex)` pairs, named as in `[style.colors]`; a
    /// later pair wins over an earlier one with the same name.
    ///
    /// # Errors
    ///
    /// A name that is not a colour's, or a value that is not six hex digits.
    pub fn from_pairs(pairs: &[(String, String)]) -> Result<Self, String> {
        let unknown = pairs
            .iter()
            .find(|(n, _)| !Colors::NAMES.contains(&n.as_str()));
        if let Some((name, _)) = unknown {
            let names = Colors::NAMES.join(", ");
            return Err(format!("no colour `{name}`; colours are {names}"));
        }
        let map = pairs
            .iter()
            .map(|(name, hex)| (name.clone(), serde_json::Value::String(hex.clone())))
            .collect();
        serde_json::from_value(serde_json::Value::Object(map)).map_err(|err| err.to_string())
    }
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
    /// The colours' names in `[style.colors]`, in field order.
    pub const NAMES: [&'static str; 7] = [
        "name",
        "name_text",
        "contact",
        "contact_text",
        "accent",
        "highlight",
        "muted",
    ];

    /// Each colour with its name in `[style.colors]`, in that order.
    #[must_use]
    pub fn named(&self) -> [(&'static str, &Color); 7] {
        let [
            name,
            name_text,
            contact,
            contact_text,
            accent,
            highlight,
            muted,
        ] = Self::NAMES;
        [
            (name, &self.name),
            (name_text, &self.name_text),
            (contact, &self.contact),
            (contact_text, &self.contact_text),
            (accent, &self.accent),
            (highlight, &self.highlight),
            (muted, &self.muted),
        ]
    }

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
