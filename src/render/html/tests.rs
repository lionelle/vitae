//! Tests for HTML escaping, styled text and the template environment.

use super::*;

/// Renders `source` with `ctx` in the default environment.
fn render(source: &str, ctx: minijinja::Value) -> String {
    environment(None).unwrap().render_str(source, ctx).unwrap()
}

#[test]
fn test_escape_every_special_character() {
    assert_eq!(
        escape(r#"<script>a & "b" 'c'</script>"#),
        "&lt;script&gt;a &amp; &quot;b&quot; &#39;c&#39;&lt;/script&gt;"
    );
    assert_eq!(escape("Müller – “ok”"), "Müller – “ok”");
}

#[test]
fn test_rich_to_html_styles_and_links() {
    let mut text = Rich::default();
    text.push("A & B, ", Style::Plain);
    text.push("Ada", Style::Strong);
    text.push(" <Venue>", Style::Emph);
    text.push("Best Paper", Style::Award);
    text.link("doi", "https://doi.org/10.1/x?a=1&b=2");
    assert_eq!(
        rich(&text),
        "A &amp; B, <strong>Ada</strong><em> &lt;Venue&gt;</em>\
         <span class=\"award\">Best Paper</span>\
         <a href=\"https://doi.org/10.1/x?a=1&amp;b=2\">doi</a>"
    );
}

#[test]
fn test_rich_to_html_links_web_mail_and_site_paths_only() {
    let cases = [
        ("https://a.org", true),
        ("mailto:ada@example.org", true),
        ("/teaching/", true),
        ("//evil.example/", false),
        ("javascript:alert(1)", false),
        ("data:text/html,<script>", false),
        ("file:///etc/passwd", false),
    ];
    for (url, linked) in cases {
        let mut text = Rich::default();
        text.link("here", url);
        let html = rich(&text);
        assert_eq!(html.contains("<a href"), linked, "{url}: {html}");
        assert!(html.contains("here"), "{url}: the text stays");
    }
}

#[test]
fn test_url_filter_passes_only_safe_targets_and_printing_escapes_them() {
    let ctx = |url: &str| minijinja::context! { u => url };
    assert_eq!(
        render(r#"<a href="{{ u | url }}">"#, ctx("https://a.org/?x=1&y=2")),
        r#"<a href="https://a.org/?x=1&amp;y=2">"#
    );
    assert_eq!(render("{{ u | url }}", ctx("/align/")), "/align/");
    let bad = [
        "javascript:alert(1)",
        "//evil.example/",
        "",
        "vbscript:x",
        "https://a.org/\"onmouseover=\"x()",
    ];
    for url in bad {
        assert_eq!(render("[{{ u | url }}]", ctx(url)), "[]", "{url}");
    }
}

#[test]
fn test_environment_escapes_every_value_and_keeps_macro_output() {
    let ctx = minijinja::context! { x => "<b onclick=\"x()\">" };
    assert_eq!(
        render("{{ x }}", ctx.clone()),
        "&lt;b onclick=&quot;x()&quot;&gt;"
    );
    let source = "{% macro m(v) %}<i>{{ v }}</i>{% endmacro %}{{ m(x) }}";
    assert_eq!(
        render(source, ctx),
        "<i>&lt;b onclick=&quot;x()&quot;&gt;</i>"
    );
}

#[test]
fn test_environment_has_no_filter_that_skips_escaping() {
    let env = environment(None).unwrap();
    let ctx = minijinja::context! { x => "</script><script>alert(1)</script>" };
    for source in ["{{ x | safe }}", "{{ x | tojson }}"] {
        assert!(env.render_str(source, &ctx).is_err(), "{source}");
    }
    let escaped = env.render_str("{{ x | e }}", ctx).unwrap();
    assert!(!escaped.contains('<'), "{escaped}");
}

#[test]
fn test_rich_filter_rejects_plain_strings() {
    let env = environment(None).unwrap();
    let ctx = minijinja::context! { x => "plain" };
    assert!(env.render_str("{{ x | rich }}", ctx).is_err());
}

#[test]
fn test_environment_parses_every_built_in_template() {
    let env = environment(None).unwrap();
    for (name, _) in BUILT_IN {
        env.get_template(name).unwrap();
    }
}
