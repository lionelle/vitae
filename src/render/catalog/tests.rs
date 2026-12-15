//! Tests for listing what a render takes.

use super::*;

/// `catalog`'s templates in `language` as `(name, origin)`.
fn templates_of(catalog: &Catalog, language: Language) -> Vec<(&str, Origin)> {
    let templates = catalog.templates.iter().filter(|t| t.language == language);
    templates.map(|t| (t.name.as_str(), t.origin)).collect()
}

#[test]
fn test_catalog_lists_every_choice() {
    let (_dir, store, loaded) = crate::testing::loaded();
    let catalog = catalog(&store, &loaded.settings.style).unwrap();
    let built_in = [
        ("long", Origin::BuiltIn),
        ("short", Origin::BuiltIn),
        ("resume", Origin::BuiltIn),
    ];
    for language in Language::ALL {
        assert_eq!(templates_of(&catalog, language), built_in, "{language:?}");
    }
    let formats: Vec<_> = catalog
        .formats
        .iter()
        .map(|f| (f.name, f.language))
        .collect();
    let want = [
        ("pdf", Language::Tex),
        ("tex", Language::Tex),
        ("html", Language::Html),
        ("md", Language::Markdown),
    ];
    assert_eq!(formats, want);
    assert!(catalog.formats.iter().all(|f| f.extension == f.name));
    assert_eq!(catalog.forms, ["long", "short", "resume"]);
    assert_eq!(catalog.looks, ["plain", "fancy"]);
    assert_eq!(catalog.palettes.len(), Palette::ALL.len());
    assert_eq!(catalog.palettes[1].colors, Palette::Harbor.colors());
    assert_eq!(catalog.style, loaded.settings.style.resolve());
    assert_eq!(catalog.palette, "ink");
    assert_eq!(catalog.pieces, Vec::<String>::new());
}

/// The catalog of a data folder whose `templates/` holds `files`.
fn catalog_with(files: &[&str]) -> Catalog {
    let (dir, store, loaded) = crate::testing::loaded();
    let templates = dir.path().join(TEMPLATE_DIR);
    std::fs::create_dir_all(&templates).unwrap();
    for file in files {
        std::fs::write(templates.join(file), "x").unwrap();
    }
    catalog(&store, &loaded.settings.style).unwrap()
}

#[test]
fn test_catalog_marks_own_templates_and_overrides() {
    let files = [
        "mine.tex.j2",
        "long.tex.j2",
        "macros.tex.j2",
        "notes.txt",
        ".tex.j2",
    ];
    let catalog = catalog_with(&files);
    let want = [
        ("long", Origin::Override),
        ("short", Origin::BuiltIn),
        ("resume", Origin::BuiltIn),
        ("mine", Origin::Own),
    ];
    assert_eq!(templates_of(&catalog, Language::Tex), want);
    assert_eq!(catalog.pieces, ["macros.tex"]);
}

#[test]
fn test_catalog_marks_html_templates_and_every_piece_kind() {
    let catalog = catalog_with(&["cv.html.j2", "cv.css.j2", "page.html.j2", "short.html.j2"]);
    let html = [
        ("long", Origin::BuiltIn),
        ("short", Origin::Override),
        ("resume", Origin::BuiltIn),
        ("page", Origin::Own),
    ];
    assert_eq!(templates_of(&catalog, Language::Html), html);
    let mut pieces = catalog.pieces.clone();
    pieces.sort();
    assert_eq!(pieces, ["cv.css", "cv.html"]);
}

#[test]
fn test_catalog_lists_only_names_render_takes() {
    let (dir, store, loaded) = crate::testing::loaded();
    let templates = dir.path().join(TEMPLATE_DIR);
    std::fs::create_dir_all(templates.join("folder.tex.j2")).unwrap();
    for file in [
        "Mine.tex.j2",
        "two words.tex.j2",
        "ok-1.tex.j2",
        "long.tex.j2.bak",
    ] {
        std::fs::write(templates.join(file), "x").unwrap();
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::ffi::OsStrExt;
        let latin1 = std::ffi::OsStr::from_bytes(b"caf\xe9.tex.j2");
        std::fs::write(templates.join(latin1), "x").unwrap();
    }
    let catalog = catalog(&store, &loaded.settings.style).unwrap();
    let names: Vec<&str> = templates_of(&catalog, Language::Tex)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(names, ["long", "short", "resume", "ok-1"]);
}

#[test]
fn test_catalog_templates_folder_that_is_a_file_is_an_error() {
    let (dir, store, loaded) = crate::testing::loaded();
    std::fs::write(dir.path().join(TEMPLATE_DIR), "x").unwrap();
    let err = catalog(&store, &loaded.settings.style).unwrap_err();
    assert!(err.to_string().contains(TEMPLATE_DIR), "{err}");
}
