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
