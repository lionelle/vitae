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
    let cases = [(Format::Pdf, "pdf"), (Format::Tex, "tex")];
    for (format, extension) in cases {
        assert_eq!(format.extension(), extension);
        assert_eq!(format.language(), Language::Tex);
    }
    assert_eq!(Language::Tex.template_file("long"), "long.tex.j2");
    assert_eq!(Language::Tex.template_suffix(), ".tex.j2");
}

#[test]
fn test_finish_tex_is_the_source_itself() {
    let source = "\\documentclass{article}";
    assert_eq!(Format::Tex.finish(source).unwrap(), source.as_bytes());
}

#[test]
fn test_environment_has_every_built_in_template() {
    let env = Language::Tex.environment(None).unwrap();
    for name in Language::Tex.built_in() {
        let file = Language::Tex.template_file(name);
        assert!(env.get_template(&file).is_ok(), "{file}");
    }
}
