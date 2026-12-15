//! Tests for TeX escaping and the template environment.

use super::*;

/// Renders `source` with `ctx` in the default environment.
fn render(source: &str, ctx: minijinja::Value) -> String {
    environment(None).unwrap().render_str(source, ctx).unwrap()
}

#[test]
fn test_escape_every_special_character_and_brackets() {
    assert_eq!(
        escape(r"a&b%c$d#e_f{g}h~i^j\k"),
        r"a\&b\%c\$d\#e\_f\{g\}h\textasciitilde{}i\textasciicircum{}j\textbackslash{}k"
    );
    assert_eq!(escape("[Remote] x"), "{[}Remote{]} x");
    assert_eq!(escape("Müller – “ok”"), "Müller – “ok”");
}

#[test]
fn test_escape_url_keeps_url_characters() {
    assert_eq!(
        escape_url("https://a.com/x_y?q=1%20&r=(2)#top"),
        r"https://a.com/x_y?q=1\%20\&r=(2)\#top"
    );
}

#[test]
fn test_escape_url_encodes_whatever_tex_reads_specially() {
    let cases = [
        // `^^7d` is a closing brace to TeX: it would end `\href`'s argument.
        (
            r"https://a.com/^^7d^^5cinput",
            r"https://a.com/\%5E\%5E7d\%5E\%5E5cinput",
        ),
        (r"https://a.com/{x}\y", r"https://a.com/\%7Bx\%7D\%5Cy"),
        ("https://a.com/a b\u{b}\n", r"https://a.com/a\%20b\%0B\%0A"),
        ("https://a.com/é", r"https://a.com/\%C3\%A9"),
    ];
    for (url, escaped) in cases {
        assert_eq!(escape_url(url), escaped, "{url}");
    }
}

#[test]
fn test_rich_to_tex_styles_and_links() {
    let mut text = Rich::default();
    text.award("Best & Brightest")
        .plain(". ")
        .strong("Ada")
        .plain(" in ")
        .emph("Venue_1")
        .link("doi", "https://doi.org/10.1/a%b");
    assert_eq!(
        rich(&text),
        r"\award{Best \& Brightest}. \textbf{Ada} in \emph{Venue\_1}\href{https://doi.org/10.1/a\%b}{doi}"
    );
}

#[test]
fn test_rich_to_tex_lets_only_a_printed_address_move_to_the_next_line() {
    let url = "https://doi.org/10.1/a_b";
    let mut text = Rich::default();
    text.plain("In Venue. ").link(url, url);
    assert_eq!(
        rich(&text),
        format!(
            r"In Venue. {BREAK_BEFORE_ADDRESS}\href{{https://doi.org/10.1/a_b}}{{https://doi.org/10.1/a\_b}}"
        )
    );
    let mut named = Rich::default();
    named.plain("See ").link("the paper", url);
    assert!(!rich(&named).contains(BREAK_BEFORE_ADDRESS));
}

#[test]
fn test_bullets_keep_two_items_on_each_side_of_a_page_break() {
    let source = r#"((* from "macros.tex.j2" import bullets *))((( bullets(items) )))"#;
    let save = r"\edef\vitaeitempenalty{\the\csname @itempenalty\endcsname}";
    let keep = r"\csname @itempenalty\endcsname=10000 ";
    let second = format!("{save}{keep}");
    let back = r"\csname @itempenalty\endcsname=\vitaeitempenalty\relax ";
    let lists: [&[&str]; 5] = [
        &[""],
        &["", &second],
        &["", &second, keep],
        &["", &second, back, keep],
        &["", &second, back, "", keep],
    ];
    for want in lists {
        let items: Vec<String> = (1..=want.len()).map(|i| format!("item {i}")).collect();
        let tex = render(source, minijinja::context! { items });
        let got: Vec<&str> = tex
            .lines()
            .filter_map(|line| line.trim_start().split_once(r"\item "))
            .map(|(before, _)| before)
            .collect();
        assert_eq!(got, want, "{} items", want.len());
    }
}

#[test]
fn test_formatter_escapes_values_and_prints_none_as_nothing() {
    let ctx = minijinja::context! { x => "50% & $5", n => minijinja::Value::from(()) };
    assert_eq!(render("[((( x )))][((( n )))]", ctx), r"[50\% \& \$5][]");
}

#[test]
fn test_environment_printing_undefined_is_an_error_but_testing_it_is_not() {
    let env = environment(None).unwrap();
    assert!(env.render_str("((( missing.deep )))", ()).is_err());
    assert_eq!(
        env.render_str("((* if missing *))x((* endif *))", ())
            .unwrap(),
        ""
    );
}

#[test]
fn test_escape_filter_is_tex_escaping() {
    let ctx = minijinja::context! { x => r"\input{x} & 50%" };
    assert_eq!(
        render("((( x | e )))", ctx),
        r"\textbackslash{}input\{x\} \& 50\%"
    );
}

#[test]
fn test_macro_output_is_not_escaped_again() {
    let source = "((* macro b(x) *))\\textbf{((( x )))}((* endmacro *))((( b('&') )))";
    assert_eq!(render(source, minijinja::Value::UNDEFINED), r"\textbf{\&}");
}

#[test]
fn test_url_filter_escapes_only_url_specials() {
    let ctx = minijinja::context! { u => "https://a.edu/~ada_e?q=1%20#x" };
    assert_eq!(
        render("((( u | url )))", ctx),
        r"https://a.edu/~ada_e?q=1\%20\#x"
    );
}

#[test]
fn test_rich_filter_matches_rich_function() {
    let mut text = Rich::default();
    text.strong("Ada").plain(" & co").link("x", "https://x");
    let ctx = minijinja::context! { r => minijinja::Value::from(minijinja::value::Serde(&text)) };
    assert_eq!(render("((( r | rich )))", ctx), rich(&text));
}

#[test]
fn test_safe_values_pass_through_and_tex_delimiters_are_literal() {
    let ctx = minijinja::context! { t => minijinja::Value::from_safe_string(r"\textbf{x}".into()) };
    assert_eq!(
        render("{#1}{{a}}{%b%}((( t )))((= gone =))", ctx),
        r"{#1}{{a}}{%b%}\textbf{x}"
    );
}

#[test]
fn test_block_tags_on_their_own_lines_leave_no_blank_lines() {
    let ctx = minijinja::context! { items => vec!["a", "b"] };
    assert_eq!(
        render(
            "x\n((* for i in items *))\n((( i )))\n((* endfor *))\ny\n",
            ctx
        ),
        "x\na\nb\ny\n"
    );
}

#[test]
fn test_rich_to_tex_links_only_web_and_mail_addresses() {
    let cases = [
        ("https://a.org", true),
        ("mailto:ada@example.org", true),
        ("run:/usr/bin/true", false),
        ("javascript:alert(1)", false),
        ("file:///etc/passwd", false),
    ];
    for (url, linked) in cases {
        let mut text = Rich::default();
        text.link("here", url);
        let tex = rich(&text);
        assert_eq!(tex.contains(r"\href"), linked, "{url}: {tex}");
        assert!(tex.contains("here"), "{url}: the text stays");
    }
}
