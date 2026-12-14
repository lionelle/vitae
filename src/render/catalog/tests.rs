//! Tests for listing what a render takes.

use super::*;
use crate::store::Loaded;

/// A data folder imported from the made-up fixture, with its store.
fn folder() -> (tempfile::TempDir, Store, Loaded) {
    let (dir, store) = crate::testing::imported();
    let loaded = store.load().unwrap();
    (dir, store, loaded)
}

/// `catalog`'s templates as `(name, origin)`.
fn templates_of(catalog: &Catalog) -> Vec<(&str, Origin)> {
    let templates = catalog.templates.iter();
    templates.map(|t| (t.name.as_str(), t.origin)).collect()
}

#[test]
fn test_catalog_lists_every_choice() {
    let (_dir, store, loaded) = folder();
    let catalog = catalog(&store, &loaded.settings.style).unwrap();
    let built_in = [
        ("long", Origin::BuiltIn),
        ("short", Origin::BuiltIn),
        ("resume", Origin::BuiltIn),
    ];
    assert_eq!(templates_of(&catalog), built_in);
    let formats: Vec<_> = catalog
        .formats
        .iter()
        .map(|f| (f.name, f.extension))
        .collect();
    assert_eq!(formats, [("pdf", "pdf"), ("tex", "tex")]);
    assert_eq!(catalog.forms, ["long", "short", "resume"]);
    assert_eq!(catalog.looks, ["plain", "fancy"]);
    assert_eq!(catalog.palettes.len(), Palette::ALL.len());
    assert_eq!(catalog.palettes[1].colors, Palette::Harbor.colors());
    assert_eq!(catalog.style, loaded.settings.style.resolve());
    assert_eq!(catalog.palette, "ink");
    assert_eq!(catalog.pieces, Vec::<String>::new());
}

#[test]
fn test_catalog_marks_own_templates_and_overrides() {
    let (dir, store, loaded) = folder();
    let templates = dir.path().join(TEMPLATE_DIR);
    std::fs::create_dir_all(&templates).unwrap();
    for file in [
        "mine.tex.j2",
        "long.tex.j2",
        "macros.tex.j2",
        "notes.txt",
        ".tex.j2",
    ] {
        std::fs::write(templates.join(file), "x").unwrap();
    }
    let catalog = catalog(&store, &loaded.settings.style).unwrap();
    let want = [
        ("long", Origin::Override),
        ("short", Origin::BuiltIn),
        ("resume", Origin::BuiltIn),
        ("mine", Origin::Own),
    ];
    assert_eq!(templates_of(&catalog), want);
    assert_eq!(catalog.pieces, ["macros"]);
}

#[test]
fn test_catalog_lists_only_names_render_takes() {
    let (dir, store, loaded) = folder();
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
    let names: Vec<&str> = catalog.templates.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["long", "short", "resume", "ok-1"]);
}

#[test]
fn test_catalog_templates_folder_that_is_a_file_is_an_error() {
    let (dir, store, loaded) = folder();
    std::fs::write(dir.path().join(TEMPLATE_DIR), "x").unwrap();
    let err = catalog(&store, &loaded.settings.style).unwrap_err();
    assert!(err.to_string().contains(TEMPLATE_DIR), "{err}");
}
