//! Tests for looks, palettes and colours.

use super::*;

/// `[style]` parsed from `text`.
fn parse(text: &str) -> Result<StyleSettings, toml::de::Error> {
    toml::from_str(text)
}

#[test]
fn test_color_try_from_takes_six_hex_digits_with_or_without_hash() {
    let cases = [
        ("1b2a41", "1B2A41"),
        ("#1B2A41", "1B2A41"),
        ("ffffff", "FFFFFF"),
        ("#00aAfF", "00AAFF"),
    ];
    for (text, hex) in cases {
        let color = Color::try_from(text.to_owned()).unwrap();
        assert_eq!(String::from(color), hex, "{text}");
    }
}

#[test]
fn test_color_try_from_rejects_anything_else() {
    for text in [
        "", "#", "12345", "1234567", "GGGGGG", "red", " 1B2A41", "##1B2A41", "1B2A١",
    ] {
        let err = Color::try_from(text.to_owned()).unwrap_err();
        assert!(err.contains("six hex digits"), "{text}: {err}");
    }
}

#[test]
fn test_resolve_default_is_plain_with_the_plain_colours() {
    let style = StyleSettings::default().resolve();
    assert_eq!(style.look, Look::Plain);
    // The colours the plain templates had before styles: unchanged output.
    assert_eq!(String::from(style.colors.accent), "1F2A33");
    assert_eq!(String::from(style.colors.muted), "555555");
}

#[test]
fn test_resolve_puts_chosen_colours_over_the_palette() {
    let settings =
        parse("look = \"fancy\"\npalette = \"forest\"\n[colors]\naccent = \"#abcdef\"\n").unwrap();
    let style = settings.resolve();
    let forest = Palette::Forest.colors();
    assert_eq!(style.look, Look::Fancy);
    assert_eq!(String::from(style.colors.accent), "ABCDEF");
    assert_eq!(style.colors.name, forest.name);
    assert_eq!(style.colors.highlight, forest.highlight);
}

#[test]
fn test_every_palette_parses_by_name_and_has_colours_of_its_own() {
    let mut seen = Vec::new();
    for palette in Palette::ALL {
        let name = serde_json::to_value(palette).unwrap();
        let settings = parse(&format!("palette = {name}\n")).unwrap();
        assert_eq!(settings.palette, palette);
        let colors = palette.colors();
        assert!(!seen.contains(&colors.name), "{name} repeats a name colour");
        seen.push(colors.name);
    }
}

#[test]
fn test_every_palette_colour_is_valid_hex() {
    for palette in Palette::ALL {
        let colors = serde_json::to_value(palette.colors()).unwrap();
        for (field, hex) in colors.as_object().unwrap() {
            let hex = hex.as_str().unwrap().to_owned();
            let color = Color::try_from(hex.clone()).unwrap();
            assert_eq!(String::from(color), hex, "{palette:?}.{field}");
        }
    }
}

#[test]
fn test_parse_rejects_unknown_looks_palettes_colours_and_keys() {
    let cases = [
        ("look = \"loud\"\n", "plain"),
        ("palette = \"neon\"\n", "harbor"),
        ("[colors]\naccent = \"blue\"\n", "six hex digits"),
        ("[colors]\nbackground = \"FFFFFF\"\n", "unknown field"),
        ("size = 11\n", "unknown field"),
    ];
    for (text, expected) in cases {
        let err = parse(text).unwrap_err().to_string();
        assert!(err.contains(expected), "{text}: {err}");
    }
}

#[test]
fn test_name_matches_what_vitae_toml_writes() {
    for look in Look::ALL {
        assert_eq!(serde_json::to_value(look).unwrap(), look.name());
    }
    for palette in Palette::ALL {
        assert_eq!(serde_json::to_value(palette).unwrap(), palette.name());
    }
}

/// `[style]` with crimson and a colour of its own.
fn crimson_with_highlight() -> StyleSettings {
    parse("palette = \"crimson\"\n[colors]\nhighlight = \"B22234\"\n").unwrap()
}

#[test]
fn test_resolve_with_an_empty_override_is_resolve() {
    let settings = crimson_with_highlight();
    let none = StyleOverride::default();
    assert_eq!(settings.resolve_with(&none), settings.resolve());
    assert_eq!(settings.label(&none), None);
}

#[test]
fn test_resolve_with_look_keeps_the_palette_and_its_colours() {
    let settings = crimson_with_highlight();
    let over = StyleOverride {
        look: Some(Look::Fancy),
        ..StyleOverride::default()
    };
    let style = settings.resolve_with(&over);
    assert_eq!(style.look, Look::Fancy);
    assert_eq!(String::from(style.colors.highlight), "B22234");
    // highlight is not crimson's own: the name says so.
    assert_eq!(
        settings.label(&over).as_deref(),
        Some("fancy-crimson-custom")
    );
}

#[test]
fn test_resolve_with_palette_starts_afresh_but_keeps_its_own_colours() {
    let settings = crimson_with_highlight();
    let mut over = StyleOverride {
        palette: Some(Palette::Harbor),
        ..StyleOverride::default()
    };
    assert_eq!(
        settings.resolve_with(&over).colors,
        Palette::Harbor.colors()
    );
    over.colors = ColorChoices::from_pairs(&[("accent".into(), "#123456".into())]).unwrap();
    let style = settings.resolve_with(&over);
    assert_eq!(String::from(style.colors.accent), "123456");
    assert_eq!(style.colors.highlight, Palette::Harbor.colors().highlight);
    assert_eq!(
        settings.label(&over).as_deref(),
        Some("plain-harbor-custom")
    );
}

#[test]
fn test_from_pairs_names_colours_as_style_colors_does() {
    let pairs = [
        ("accent".to_owned(), "111111".to_owned()),
        ("muted".to_owned(), "#abcdef".to_owned()),
        ("accent".to_owned(), "222222".to_owned()),
    ];
    let colors = ColorChoices::from_pairs(&pairs).unwrap();
    assert_eq!(colors.accent.map(String::from).as_deref(), Some("222222"));
    assert_eq!(colors.muted.map(String::from).as_deref(), Some("ABCDEF"));
    assert!(ColorChoices::from_pairs(&[]).unwrap().is_empty());
    let unknown = ColorChoices::from_pairs(&[("background".into(), "FFFFFF".into())]);
    let err = unknown.unwrap_err();
    assert!(
        err.starts_with("no colour `background`; colours are name, "),
        "{err}"
    );
    let bad = ColorChoices::from_pairs(&[("accent".into(), "blue".into())]);
    assert!(bad.unwrap_err().contains("six hex digits"));
}

#[test]
fn test_label_tells_a_palette_from_style_colors_over_it() {
    let settings = crimson_with_highlight();
    let look = StyleOverride {
        look: Some(Look::Fancy),
        ..StyleOverride::default()
    };
    let both = StyleOverride {
        palette: Some(Palette::Crimson),
        ..look.clone()
    };
    assert_ne!(settings.resolve_with(&look), settings.resolve_with(&both));
    assert_eq!(settings.label(&both).as_deref(), Some("fancy-crimson"));
    assert_ne!(settings.label(&look), settings.label(&both));
}

#[test]
fn test_named_names_every_colour_as_style_colors_does() {
    let plum = Palette::Plum.colors();
    let pairs: Vec<(String, String)> = plum
        .named()
        .iter()
        .map(|(name, color)| ((*name).to_owned(), color.as_str().to_owned()))
        .collect();
    let choices = ColorChoices::from_pairs(&pairs).unwrap();
    assert_eq!(Palette::Ink.colors().with(&choices), plum);
}
