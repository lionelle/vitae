//! Tests for formats and template languages.

use super::*;

#[test]
fn test_name_matches_what_format_takes() {
    for format in Format::ALL {
        assert_eq!(serde_json::to_value(format).unwrap(), format.name());
    }
    assert_eq!(Format::default(), Format::Pdf);
}

#[test]
fn test_extension_and_language_of_each_format() {
    let cases = [
        (Format::Pdf, "pdf", Language::Tex),
        (Format::Tex, "tex", Language::Tex),
        (Format::Html, "html", Language::Html),
    ];
    for (format, extension, language) in cases {
        assert_eq!(format.extension(), extension);
        assert_eq!(format.language(), language);
    }
    assert_eq!(Language::Tex.template_file("long"), "long.tex.j2");
    assert_eq!(Language::Html.template_suffix(), ".html.j2");
}

#[test]
fn test_finish_tex_and_html_are_the_source_itself() {
    for (format, source) in [
        (Format::Tex, "\\documentclass{article}"),
        (Format::Html, "<p>x</p>"),
    ] {
        assert_eq!(format.finish(source, None).unwrap(), source.as_bytes());
    }
}

#[test]
fn test_environment_has_every_built_in_template() {
    for language in Language::ALL {
        let env = language.environment(None).unwrap();
        for name in language.built_in() {
            let file = language.template_file(name);
            assert!(env.get_template(&file).is_ok(), "{file}");
            assert!(language.has_built_in_file(&file), "{file}");
        }
    }
}
