//! Tests for what every template language shares.

use super::*;
use crate::render::{Language, html, md, tex};

/// `expr` printed, in `language`'s delimiters.
fn printed(language: Language, expr: &str) -> String {
    match language {
        Language::Tex => format!("((( {expr} )))"),
        Language::Html | Language::Markdown => format!("{{{{ {expr} }}}}"),
    }
}

#[test]
fn test_templates_are_the_forms() {
    let forms = crate::model::custom::Form::ALL.map(crate::model::custom::Form::name);
    assert_eq!(TEMPLATES, forms);
}

#[test]
fn test_environment_parses_every_built_in_file() {
    for language in Language::ALL {
        let env = language.environment(None).unwrap();
        for (file, _) in language.files() {
            assert!(env.get_template(file).is_ok(), "{file}");
        }
    }
}

#[test]
fn test_environment_has_no_filter_that_skips_escaping() {
    let x = minijinja::context! { x => "</script>^^5cinput{/etc/passwd}" };
    for language in Language::ALL {
        let env = language.environment(None).unwrap();
        for expr in ["x | safe", "x | tojson", "x | rich"] {
            let source = printed(language, expr);
            assert!(env.render_str(&source, &x).is_err(), "{source}");
        }
    }
}

/// A built-in file for the loader tests.
const FILES: &BuiltIn = &[("t.j2", "built in")];

#[test]
fn test_environment_escapes_even_with_autoescape_off() {
    let x = minijinja::context! { x => "<b>&_</b>" };
    let tex = tex::environment(None).unwrap();
    let off = "((* autoescape false *))((( x )))((* endautoescape *))";
    assert_eq!(tex.render_str(off, &x).unwrap(), r"<b>\&\_</b>");
    let html = html::environment(None).unwrap();
    let off = "{% autoescape false %}{{ x }}{% endautoescape %}";
    assert_eq!(
        html.render_str(off, &x).unwrap(),
        "&lt;b&gt;&amp;_&lt;/b&gt;"
    );
    let md = md::environment(None).unwrap();
    assert_eq!(md.render_str(off, &x).unwrap(), r"&lt;b&gt;&\_&lt;/b&gt;");
}

#[test]
fn test_environment_prints_none_as_nothing() {
    let none = minijinja::context! { x => () };
    let html = html::environment(None).unwrap();
    assert_eq!(html.render_str("[{{ x }}]", &none).unwrap(), "[]");
    let tex = tex::environment(None).unwrap();
    assert_eq!(tex.render_str("[((( x )))]", &none).unwrap(), "[]");
    let md = md::environment(None).unwrap();
    assert_eq!(md.render_str("[{{ x }}]", &none).unwrap(), "[]");
}

#[test]
fn test_find_built_in_files() {
    assert_eq!(find(FILES, "t.j2"), Some("built in"));
    assert_eq!(find(FILES, "u.j2"), None);
}

#[test]
fn test_load_override_wins_and_built_in_follows() {
    let dir = tempfile::tempdir().unwrap();
    let overrides = vec![dir.path().to_path_buf()];
    assert_eq!(
        load(&overrides, "t.j2", FILES).unwrap().as_deref(),
        Some("built in")
    );
    std::fs::write(dir.path().join("t.j2"), "mine").unwrap();
    assert_eq!(
        load(&overrides, "t.j2", FILES).unwrap().as_deref(),
        Some("mine")
    );
    assert_eq!(
        load(&[], "t.j2", FILES).unwrap().as_deref(),
        Some("built in")
    );
    assert_eq!(load(&overrides, "u.j2", FILES).unwrap(), None);
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("sub/v.j2"), "nested").unwrap();
    assert_eq!(
        load(&overrides, "sub/v.j2", FILES).unwrap().as_deref(),
        Some("nested")
    );
}

#[test]
fn test_load_unreadable_override_is_an_error_not_a_fallback() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("t.j2")).unwrap();
    let err = load(&[dir.path().to_path_buf()], "t.j2", FILES).unwrap_err();
    assert!(err.to_string().contains("t.j2"), "{err}");
}

#[test]
fn test_load_refuses_names_that_leave_the_templates_folder() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("secret.yml"), "x").unwrap();
    let templates = dir.path().join("templates");
    std::fs::create_dir(&templates).unwrap();
    for name in [
        "../secret.yml",
        "/etc/passwd",
        "a/../../secret.yml",
        "./t.j2",
        "",
    ] {
        let err = load(std::slice::from_ref(&templates), name, FILES)
            .unwrap_err()
            .to_string();
        assert!(err.contains("leaves the templates folder"), "{name}: {err}");
    }
    let env = html::environment(Some(templates)).unwrap();
    assert!(
        env.render_str(r#"{% include "../secret.yml" %}"#, ())
            .is_err()
    );
}
