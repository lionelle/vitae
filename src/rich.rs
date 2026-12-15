//! Styled text: a citation or a talk line is built once as [`Rich`] text,
//! then written as TeX, HTML or Markdown for the CVs (each language's
//! `rich` filter) or as plain text for the export, so both follow the same
//! formatting rules.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How a run of text is styled.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    /// Ordinary text.
    #[default]
    Plain,
    /// Bold: your name in author lists, a talk's kind.
    Strong,
    /// Italic: venues, book titles.
    Emph,
    /// An award, set apart (on the academic CVs: bold, upper case, in the
    /// accent colour).
    Award,
}

impl Style {
    /// For `skip_serializing_if`.
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde passes fields by reference"
    )]
    fn is_plain(&self) -> bool {
        *self == Self::Plain
    }
}

/// A run of text in one style, optionally a link.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Span {
    /// The text.
    pub text: String,
    /// How it is styled.
    #[serde(default, skip_serializing_if = "Style::is_plain")]
    pub style: Style,
    /// Where it links to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// A line of styled text.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct Rich(pub Vec<Span>);

impl Rich {
    /// Appends `text` in `style`, joining it to the last span when that has
    /// the same style and no link.
    pub fn push(&mut self, text: &str, style: Style) -> &mut Self {
        if text.is_empty() {
            return self;
        }
        match self.0.last_mut() {
            Some(last) if last.style == style && last.url.is_none() => last.text.push_str(text),
            _ => self.0.push(Span {
                text: text.to_owned(),
                style,
                url: None,
            }),
        }
        self
    }

    /// Appends plain text.
    pub fn plain(&mut self, text: &str) -> &mut Self {
        self.push(text, Style::Plain)
    }

    /// Appends bold text.
    pub fn strong(&mut self, text: &str) -> &mut Self {
        self.push(text, Style::Strong)
    }

    /// Appends italic text.
    pub fn emph(&mut self, text: &str) -> &mut Self {
        self.push(text, Style::Emph)
    }

    /// Appends an award.
    pub fn award(&mut self, text: &str) -> &mut Self {
        self.push(text, Style::Award)
    }

    /// Appends a link showing `text`.
    pub fn link(&mut self, text: &str, url: &str) -> &mut Self {
        self.0.push(Span {
            text: text.to_owned(),
            style: Style::Plain,
            url: Some(url.to_owned()),
        });
        self
    }

    /// Appends every span of `other`.
    pub fn append(&mut self, other: &Self) -> &mut Self {
        for span in &other.0 {
            match &span.url {
                Some(url) => self.link(&span.text, url),
                None => self.push(&span.text, span.style),
            };
        }
        self
    }

    /// The text without styling.
    #[must_use]
    pub fn to_plain(&self) -> String {
        self.0.iter().map(|span| span.text.as_str()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_push_merges_same_style_and_skips_empty() {
        let mut rich = Rich::default();
        rich.plain("a").plain("b").strong("C").strong("").plain("d");
        let styles: Vec<(&str, Style)> =
            rich.0.iter().map(|s| (s.text.as_str(), s.style)).collect();
        assert_eq!(
            styles,
            [
                ("ab", Style::Plain),
                ("C", Style::Strong),
                ("d", Style::Plain)
            ]
        );
    }

    #[test]
    fn test_links_are_never_merged() {
        let mut rich = Rich::default();
        rich.link("x", "https://a").plain("y");
        assert_eq!(rich.0.len(), 2);
        assert_eq!(rich.0[0].url.as_deref(), Some("https://a"));
        assert_eq!(rich.to_plain(), "xy");
    }

    #[test]
    fn test_append_keeps_styles_and_links() {
        let mut first = Rich::default();
        first.plain("In ");
        let mut second = Rich::default();
        second
            .emph("Venue")
            .plain(". ")
            .link("doi", "https://doi.org/x");
        first.append(&second);
        assert_eq!(first.to_plain(), "In Venue. doi");
        assert_eq!(first.0.len(), 4);
    }

    #[test]
    fn test_serialises_compactly() {
        let mut rich = Rich::default();
        rich.plain("a").award("B");
        let json = serde_json::to_string(&rich).unwrap();
        assert_eq!(json, r#"[{"text":"a"},{"text":"B","style":"award"}]"#);
    }
}
