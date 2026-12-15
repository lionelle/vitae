//! Tests for reading and writing `.bib` entries.

use super::*;

/// Three entries covering a conference paper, a chapter and a journal article.
const SAMPLE: &str = r#"
@inproceedings{example2025mastery,
  title     = {Mastery Grading in {CS1}: M{\"u}ller \& Co},
  author    = {Example, Ada and J{\"o}rg M{\"u}ller and van der Berg, Ann},
  booktitle = {Proceedings of the 56th ACM Technical Symposium},
  venueshort = {SIGCSE 2025},
  date      = {2025-02},
  pages     = {43--49},
  award     = {Best Paper, SIGCSE 2025},
  cvshort   = {true},
  doi       = {10.1145/3641554.3701846},
}

@incollection{example2026chapter,
  title     = {A Chapter},
  author    = {Ada Example},
  booktitle = {A Long Book Title: With a Subtitle},
  cvvenue   = {A Long Book Title},
  editor    = {Sam Editor and Lee Editor},
  chapter   = {9},
  year      = {2026},
  month     = {jan},
}

@article{example2020journal,
  title   = {In a Journal},
  author  = {Example, Ada},
  journal = {Journal of Examples},
  volume  = {12},
  number  = {3},
  year    = {2020},
  month   = {3},
  pagetotal = {10},
  cvreview = {true},
}
"#;

/// Parses `src`, failing the test on any problem.
fn parse_clean(src: &str) -> Vec<Publication> {
    let parsed = parse(src);
    assert!(parsed.problems.is_empty(), "{:?}", parsed.problems);
    parsed.publications
}

/// The problems `src` produces, as text.
fn problems(src: &str) -> Vec<String> {
    parse(src)
        .problems
        .iter()
        .map(ToString::to_string)
        .collect()
}

#[test]
fn test_parse_resolves_latex_and_reads_fields() {
    let pubs = parse_clean(SAMPLE);
    let first = &pubs[0];
    assert_eq!(first.title, "Mastery Grading in CS1: Müller & Co");
    assert_eq!(
        first.authors,
        ["Ada Example", "Jörg Müller", "Ann van der Berg"]
    );
    assert_eq!(first.kind, PubKind::Conference);
    assert_eq!(first.date.to_string(), "2025-02");
    assert_eq!(first.pages.as_deref(), Some("43–49"));
    assert_eq!(first.venue_short.as_deref(), Some("SIGCSE 2025"));
    assert_eq!(first.short, Some(true));
    assert_eq!(first.doi.as_deref(), Some("10.1145/3641554.3701846"));
    assert!(!first.review);
}

#[test]
fn test_parse_chapter_and_journal_specifics() {
    let pubs = parse_clean(SAMPLE);
    let chapter = &pubs[1];
    assert_eq!(chapter.kind, PubKind::Chapter);
    assert_eq!(chapter.venue.as_deref(), Some("A Long Book Title"));
    assert_eq!(
        chapter.book.as_deref(),
        Some("A Long Book Title: With a Subtitle")
    );
    assert_eq!(
        chapter.editors.as_deref(),
        Some("Sam Editor and Lee Editor")
    );
    assert_eq!(chapter.date.to_string(), "Jan 2026");
    let journal = &pubs[2];
    assert_eq!(journal.kind, PubKind::Journal);
    assert_eq!(journal.venue.as_deref(), Some("Journal of Examples"));
    assert_eq!(journal.date.to_string(), "2020-03");
    assert_eq!(journal.page_count, Some(10));
    assert_eq!(journal.number.as_deref(), Some("3"));
    assert!(journal.review);
}

#[test]
fn test_parse_cvtype_overrides_entry_type() {
    let src = "@inproceedings{k, title={T}, author={A B}, year={2024}, cvtype={Abstract}}";
    assert_eq!(parse_clean(src)[0].kind, PubKind::Abstract);
    let src = "@misc{k, title={T}, author={A B}, year={2024}}";
    assert_eq!(parse_clean(src)[0].kind, PubKind::Other);
}

#[test]
fn test_parse_reports_missing_required_fields_and_skips_entry() {
    let src = "@article{bad, journal={J}}\n@article{good, title={T}, author={A B}, year={2020}}";
    let parsed = parse(src);
    assert_eq!(parsed.publications.len(), 1);
    let text: Vec<String> = parsed.problems.iter().map(ToString::to_string).collect();
    assert_eq!(
        text,
        [
            "publications.bib [bad] date: is missing (set `date` or `year`)",
            "publications.bib [bad] title: is missing",
            "publications.bib [bad] author: is missing",
        ]
    );
}

#[test]
fn test_parse_reports_bad_values_but_keeps_entry() {
    let src = "@article{k, title={T}, author={A B}, date={2020-13}}";
    assert_eq!(
        problems(src),
        [
            "publications.bib [k] date: `2020-13` is not a date; use 2026, 2026-03, 2026-03-15, Mar 2026 or Fall 2026"
        ]
    );
    let src = "@article{k, title={T}, author={A B}, year={2020}, cvtype={poem}, cvshort={maybe}, pagetotal={ten}}";
    let parsed = parse(src);
    assert_eq!(parsed.publications.len(), 1);
    let fields: Vec<_> = parsed
        .problems
        .iter()
        .map(|p| p.field.clone().unwrap())
        .collect();
    assert_eq!(fields, ["cvtype", "pagetotal", "cvshort"]);
}

#[test]
fn test_parse_syntax_error_names_the_line() {
    let src = "@article{ok, title={T}, author={A B}, year={2020}}\n\n@article{broken, title={T\n";
    let text = problems(src);
    assert_eq!(text.len(), 1);
    assert_eq!(
        text,
        ["publications.bib: line 3: entry is not closed before the end of the file"]
    );
    let text = problems("@article{k, title={T}}\n@@@");
    assert!(text[0].starts_with("publications.bib: line 2:"), "{text:?}");
}

#[test]
fn test_parse_duplicate_key_is_a_problem() {
    let src = "@article{k, title={A}, author={A B}, year={2020}}\n@article{k, title={B}, author={A B}, year={2021}}";
    let text = problems(src);
    assert_eq!(text.len(), 1);
    assert!(text[0].contains("duplicate key"), "{text:?}");
}

#[test]
fn test_parse_empty_file() {
    let parsed = parse("");
    assert!(parsed.publications.is_empty() && parsed.problems.is_empty());
}

#[test]
fn test_written_entries_read_back_unchanged() {
    let values = [
        "Plain title",
        "AAC&U 100% of $5 #1 a_b {braces}",
        "Dashes – and — here",
        "Accents: Müller, Šimić, Ångström",
        "Question?",
        r"path\b and C-- and a––b and x---y",
        "tilde ~ and caret ^",
    ];
    for value in values {
        let mut entry = BibEntry::new("misc", "k");
        entry.push("title", value);
        entry.push("author", "Ada Example");
        entry.push("year", "2020");
        entry.push("url", "https://example.com/a_b%20c%7Bx%7D");
        let pubs = parse_clean(&entry.to_bibtex());
        assert_eq!(pubs[0].title, value, "round trip of {value}");
        assert_eq!(
            pubs[0].url.as_deref(),
            Some("https://example.com/a_b%20c%7Bx%7D")
        );
    }
}

#[test]
fn test_bib_entry_text_layout() {
    let mut entry = BibEntry::new("article", "example2020x");
    entry.push("title", "T & U");
    entry.push("journaltitle", "J");
    entry.push("note", "  ");
    entry.push_opt("volume", None::<String>);
    entry.push_opt("number", Some("3"));
    assert_eq!(
        entry.to_bibtex(),
        "@article{example2020x,\n  title        = {T \\& U},\n  journaltitle = {J},\n  number       = {3},\n}\n"
    );
}

#[test]
fn test_key_base_examples() {
    let cases = [
        (
            vec!["Ada Example".to_owned()],
            2025,
            "Mastery Grading Works",
            "example2025mastery",
        ),
        (
            vec!["Jörg Müller".to_owned()],
            2026,
            "Does Reducing Complexity Help?",
            "muller2026reducing",
        ),
        (vec![], 2020, "The Art", "anon2020art"),
        (vec!["A B".to_owned()], 2020, "", "b2020"),
    ];
    for (authors, year, title, expected) in cases {
        assert_eq!(key_base(&authors, year, title), expected, "{title}");
    }
}

#[test]
fn test_key_base_skips_name_suffix() {
    assert_eq!(
        key_base(&["Martin Luther King Jr.".into()], 1963, "Dream"),
        "king1963dream"
    );
    assert_eq!(key_base(&["Sam Smith III".into()], 2000, "X"), "smith2000x");
}

#[test]
fn test_parse_month_macro_from_doi_org() {
    let src = "@article{k, title={T}, author={A B}, year={2020}, month=jun}";
    assert_eq!(parse_clean(src)[0].date.sort_key(), (2020, 6, 0));
}

#[test]
fn test_new_key_avoids_taken() {
    let mut taken = HashSet::from(["example2025mastery".to_owned()]);
    let key = new_key(&["Ada Example".to_owned()], 2025, "Mastery", &mut taken);
    assert_eq!(key, "example2025mastery-2");
    assert!(taken.contains(&key));
}

#[test]
fn test_bare_doi_strips_prefixes_and_lowercases() {
    let cases = [
        ("10.1145/ABC", "10.1145/ABC"),
        ("https://doi.org/10.1145/abc", "10.1145/abc"),
        ("HTTPS://DX.DOI.ORG/10.1/x", "10.1/x"),
        ("doi:10.1/x ", "10.1/x"),
        ("http://doi.org/10.1/x", "10.1/x"),
        ("http://dx.doi.org/10.1/X", "10.1/X"),
        ("https://www.doi.org/10.1/x", "10.1/x"),
        ("doi.org/10.1/x", "10.1/x"),
    ];
    for (input, expected) in cases {
        assert_eq!(bare_doi(input), expected);
        assert_eq!(doi_key(input), expected.to_ascii_lowercase());
    }
}

#[test]
fn test_publication_entry_methods() {
    let pubs = parse_clean(SAMPLE);
    assert_eq!(pubs[0].id(), "example2025mastery");
    assert_eq!(pubs[0].id_base(), "example2025mastery");
    assert_eq!(
        pubs[0].summary(),
        "Ada Example, Jörg Müller, Ann van der Berg (2025). Mastery Grading in CS1: Müller & Co. SIGCSE 2025."
    );
    assert_eq!(
        pubs[2].summary(),
        "Ada Example (2020). In a Journal. Journal of Examples."
    );
}

#[test]
fn test_check_warns_on_review_and_errors_on_duplicate_keys() {
    let mut pubs = parse_clean(SAMPLE);
    let mut found = Vec::new();
    check(&pubs, &[], &mut found);
    assert_eq!(found.len(), 1);
    assert!(!found[0].is_error());
    pubs[1].key = pubs[0].key.clone();
    let mut found = Vec::new();
    check(&pubs, &[], &mut found);
    assert!(found.iter().any(Problem::is_error));
}

#[test]
fn test_pub_kind_names_round_trip() {
    for kind in PubKind::ALL {
        assert_eq!(PubKind::from_name(kind.name()), Some(kind));
    }
    assert_eq!(PubKind::from_entry_type("InBook"), PubKind::Chapter);
}

#[test]
fn test_year_month_forms() {
    assert_eq!(year_month("2020", None).unwrap().to_string(), "2020");
    assert_eq!(
        year_month("2020", Some("11")).unwrap().to_string(),
        "2020-11"
    );
    assert_eq!(
        year_month("2020", Some("March")).unwrap().to_string(),
        "March 2020"
    );
    assert!(year_month("2020", Some("13")).is_err());
}

#[test]
fn test_line_of() {
    assert_eq!(line_of("a\nb\nc", 0), 1);
    assert_eq!(line_of("a\nb\nc", 2), 2);
    assert_eq!(line_of("a\nb\nc", 99), 3);
}

#[test]
fn test_flags_accept_false_and_no() {
    let src = "@article{a, title={T}, author={A B}, year={2020}, cvshort={false}, cvreview={no}}";
    let publication = &parse_clean(src)[0];
    assert_eq!(publication.short, Some(false));
    assert!(!publication.review);
}

#[test]
fn test_parse_warns_of_entries_that_would_not_write_back_and_preambles() {
    let src = "@preamble{\"\\input x\"}\n@string{j = {J}}\n\
               @misc{good2020, title={T}, author={A B}, year={2020}}\n\
               @misc{bad2021, title={T}, author={A B}, year={2021}, doi={10.1/a b}}\n";
    let parsed = parse(src);
    assert_eq!(parsed.publications.len(), 2, "both still read");
    let messages: Vec<(Option<&str>, &str)> = parsed
        .problems
        .iter()
        .inspect(|p| assert!(!p.is_error(), "{p}"))
        .map(|p| (p.id.as_deref(), p.message.as_str()))
        .collect();
    let has =
        |id: Option<&str>, words: &str| messages.iter().any(|(i, m)| *i == id && m.contains(words));
    assert!(
        has(Some("bad2021"), "vitae will not rewrite this entry"),
        "{messages:?}"
    );
    assert!(
        has(None, "@preamble") && has(None, "@string"),
        "{messages:?}"
    );
}

#[test]
fn test_parse_finds_a_preamble_bibtex_sees_but_the_parser_does_not() {
    for hidden in [
        "% @preamble{\"\\input x\"}\n",
        "@comment{ @preamble{\"\\input x\"} }\n",
    ] {
        let src = format!("{hidden}@misc{{a2020, title={{T}}, author={{A B}}, year={{2020}}}}\n");
        let parsed = parse(&src);
        let warned = parsed
            .problems
            .iter()
            .any(|p| p.message.contains("@preamble"));
        assert!(warned, "{hidden}: {:?}", parsed.problems);
    }
}

#[test]
fn test_check_refuses_keys_that_differ_only_in_case() {
    let src = "@misc{Ab2020, title={T}, author={A B}, year={2020}}\n\
               @misc{ab2020, title={U}, author={A B}, year={2020}}\n\
               @misc{cd2020, title={V}, author={A B}, year={2020}}\n";
    let publications = parse_clean(src);
    let mut found = Vec::new();
    check(&publications, &[], &mut found);
    let repeated: Vec<_> = found
        .iter()
        .filter(|p| p.is_error() && p.field.as_deref() == Some("key"))
        .map(|p| p.id.as_deref().unwrap_or_default())
        .collect();
    assert_eq!(repeated, ["Ab2020", "ab2020"]);
    assert!(keys(&publications, &[]).contains("ab2020"));
}

#[test]
fn test_parse_refuses_a_url_that_is_not_a_web_address() {
    for url in [
        "run:/usr/bin/true",
        "javascript:alert(1)",
        "file:///etc/passwd",
    ] {
        let src =
            format!("@misc{{k2020, title={{T}}, author={{A B}}, year={{2020}}, url={{{url}}}}}\n");
        let parsed = parse(&src);
        let urls: Vec<_> = parsed
            .problems
            .iter()
            .filter(|p| p.field.as_deref() == Some("url"))
            .collect();
        assert_eq!(urls.len(), 1, "{url}: {:?}", parsed.problems);
    }
}
