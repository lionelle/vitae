//! Tests for adding and changing `.bib` entries, spliced into the file as text:
//! keys, kinds, values and the entries left alone.

use serde_json::{Value, json};

use super::*;
use crate::edit::fields::object;

/// The section these tests mostly write to.
const PAPERS: &Section = &Section::Publications;

/// A `.bib` with a comment and one hand-formatted entry.
const SRC: &str = "% Kept as is\n@inproceedings{example2020tests,\n  title = {On Tests},\n  author = {Example, Ada},\n  year = 2020,\n  month = may,\n  booktitle = {Proc. of Things},\n}\n";

/// Fields for a journal article.
fn article() -> Fields {
    object(json!({
        "kind": "journal", "title": "Testing at Scale", "author": ["Ada Example", "Bo Sample"],
        "date": "2024-03", "journal": "J. Tests", "pages": "1–9"
    }))
}

#[test]
fn test_add_appends_entry_with_scheme_key() {
    let taken = HashSet::from(["example2024testing".to_owned()]);
    let (text, key) = add(SRC, PAPERS, &article(), &taken).unwrap();
    assert_eq!(key, "example2024testing-2");
    assert!(text.starts_with(SRC.trim_end()), "{text}");
    let parsed = bib::parse(&text);
    assert_eq!(parsed.problems, []);
    let paper = &parsed.publications[1];
    assert_eq!(paper.kind, PubKind::Journal);
    assert_eq!(paper.authors, ["Ada Example", "Bo Sample"]);
    assert_eq!(
        (paper.date, paper.pages.as_deref()),
        (Date::parse("2024-03").unwrap(), Some("1–9"))
    );
}

#[test]
fn test_add_kinds_given_key_and_defaults() {
    let mut fields = article();
    fields.insert(KIND.into(), json!("workshop"));
    fields.insert(KEY.into(), json!("mine"));
    let (text, key) = add("", PAPERS, &fields, &HashSet::new()).unwrap();
    assert_eq!(key, "mine");
    assert!(text.starts_with("@inproceedings{mine,"), "{text}");
    assert_eq!(bib::parse(&text).publications[0].kind, PubKind::Workshop);
    fields.remove(KIND);
    let (text, _) = add("", PAPERS, &fields, &HashSet::new()).unwrap();
    assert!(text.starts_with("@misc{mine,"), "{text}");
}

#[test]
fn test_add_refuses_bad_kind_values_and_incomplete_entries() {
    let mut bad_kind = article();
    bad_kind.insert(KIND.into(), json!("poem"));
    let err = add("", PAPERS, &bad_kind, &HashSet::new())
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("no kind `poem`; kinds are: conference,"),
        "{err}"
    );
    let mut object_value = article();
    object_value.insert("note".into(), json!({"a": 1}));
    assert!(add("", PAPERS, &object_value, &HashSet::new()).is_err());
    let mut bad_date = article();
    bad_date.insert("date".into(), json!("someday"));
    assert!(add("", PAPERS, &bad_date, &HashSet::new()).is_err());
    let untitled = object(json!({"author": "A B", "date": "2020"}));
    let err = add("", PAPERS, &untitled, &HashSet::new())
        .unwrap_err()
        .to_string();
    assert_eq!(err, "publications: the new entry: `title` is missing");
}

#[test]
fn test_update_changes_one_entry_and_keeps_the_rest() {
    let ops = [
        Op::Set("award".into(), json!("Best Paper")),
        Op::Set("date".into(), json!("2021")),
        Op::Set(KIND.into(), json!("abstract")),
        Op::Unset("booktitle".into()),
        Op::Set("note".into(), Value::Null),
    ];
    let (text, key) = update(SRC, PAPERS, "example2020tests", &ops).unwrap();
    assert_eq!(key, "example2020tests");
    assert!(text.starts_with("% Kept as is\n@inproceedings{example2020tests,\n"));
    assert!(text.contains("  title  = {On Tests},\n"), "{text}");
    assert!(
        !text.contains("may") && !text.contains("booktitle"),
        "{text}"
    );
    let paper = &bib::parse(&text).publications[0];
    assert_eq!(paper.award.as_deref(), Some("Best Paper"));
    assert_eq!(
        (paper.date, paper.kind),
        (Date::Year(2021), PubKind::Abstract)
    );
}

#[test]
fn test_update_refuses_missing_entries_pushes_and_bad_files() {
    let missing = update(SRC, PAPERS, "nope", &[]).unwrap_err();
    assert_eq!(
        missing.to_string(),
        "no entry with id `nope` in publications"
    );
    let push = [Op::Push("author".into(), json!("X"))];
    let err = update(SRC, PAPERS, "example2020tests", &push).unwrap_err();
    assert_eq!(err.to_string(), "publications: `author` is not a list");
    let err = update("@misc{x, title={", PAPERS, "x", &[]).unwrap_err();
    assert!(err.to_string().starts_with("publications.bib:"), "{err}");
}

#[test]
fn test_text_of_values() {
    assert_eq!(text_of(PAPERS, "f", &json!("a")).unwrap(), "a");
    assert_eq!(text_of(PAPERS, "f", &json!(12)).unwrap(), "12");
    assert_eq!(text_of(PAPERS, "f", &json!(true)).unwrap(), "true");
    assert_eq!(text_of(PAPERS, "f", &json!(["A", "B"])).unwrap(), "A and B");
    let err = text_of(PAPERS, "note", &json!({"a": 1}))
        .unwrap_err()
        .to_string();
    assert_eq!(err, r#"publications: `note`: `{"a":1}` is not text"#);
    assert!(text_of(PAPERS, "f", &json!([{"a": 1}])).is_err());
}

/// doi.org's BibTeX for the recorded conference paper.
fn fetched() -> String {
    let path = crate::testing::project("tests/fixtures/http/doi-10.5555-2024.1001.bib");
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn test_add_bibtex_tidies_fetched_entry() {
    let extras = object(json!({"venueshort": "ECCE 2024", "award": "Best Paper"}));
    let (text, key) = add_bibtex(SRC, &fetched(), &extras, &HashSet::<String>::new()).unwrap();
    assert_eq!(key, "example2024testing");
    let added = &text[SRC.trim_end().len()..];
    assert!(
        added.starts_with("\n\n@inproceedings{example2024testing,\n"),
        "{added}"
    );
    for gone in ["DOI", "url", "Mar"] {
        assert!(!added.contains(gone), "{gone} in {added}");
    }
    let parsed = bib::parse(&text);
    assert_eq!(parsed.problems, []);
    let paper = &parsed.publications[1];
    assert_eq!(paper.date, Date::parse("2024-03").unwrap());
    assert_eq!(paper.doi.as_deref(), Some("10.5555/2024.1001"));
    assert_eq!(
        (paper.venue_short.as_deref(), paper.award.as_deref()),
        (Some("ECCE 2024"), Some("Best Paper"))
    );
    assert_eq!(paper.pages.as_deref(), Some("101–107"));
}

#[test]
fn test_add_bibtex_kind_override_and_bad_input() {
    let kind = object(json!({"kind": "abstract"}));
    let (text, _) = add_bibtex("", &fetched(), &kind, &HashSet::<String>::new()).unwrap();
    assert_eq!(bib::parse(&text).publications[0].kind, PubKind::Abstract);
    let none = add_bibtex(
        "",
        "no entries here",
        &Fields::new(),
        &HashSet::<String>::new(),
    );
    assert_eq!(
        none.unwrap_err().to_string(),
        "publications: the BibTeX has no entry"
    );
    let broken = add_bibtex(
        "",
        "@misc{x, title={",
        &Fields::new(),
        &HashSet::<String>::new(),
    );
    assert!(broken.unwrap_err().to_string().contains("does not parse"));
}

#[test]
fn test_month_number_names_only() {
    assert_eq!(month_number("Mar"), Some(3));
    assert_eq!(month_number("{September}"), Some(9));
    assert_eq!(month_number("3"), None);
    assert_eq!(month_number("{3}"), None);
    assert_eq!(month_number("Fall"), None);
}

#[test]
fn test_update_renames_the_key_and_refuses_removing_it() {
    let rename = [Op::Set(ID.into(), json!("renamed"))];
    let (text, key) = update(SRC, PAPERS, "example2020tests", &rename).unwrap();
    assert_eq!(key, "renamed");
    assert!(text.contains("@inproceedings{renamed,"), "{text}");
    assert!(!text.contains("key"), "{text}");
    let err = update(SRC, PAPERS, "example2020tests", &[Op::Unset(KEY.into())]).unwrap_err();
    assert_eq!(
        err.to_string(),
        "publications: `example2020tests`: the key cannot be removed"
    );
}

#[test]
fn test_add_all_keys_avoid_each_other() {
    let entries = vec![(fetched(), Fields::new()), (fetched(), Fields::new())];
    let (text, keys) = add_all("", &entries, &HashSet::<String>::new()).unwrap();
    assert_eq!(keys, ["example2024testing", "example2024testing-2"]);
    assert_eq!(bib::parse(&text).publications.len(), 2);
}

#[test]
fn test_schema_lists_the_kind_and_every_field() {
    let schema = schema(PAPERS);
    let properties = schema["properties"].as_object().unwrap();
    assert!(properties.contains_key(KIND));
    for field in FIELDS {
        assert_eq!(
            properties[field.name]["description"], field.help,
            "{}",
            field.name
        );
    }
    assert_eq!(
        schema["required"],
        serde_json::json!(["title", "author", "date"])
    );
    let asked = FIELDS.iter().filter(|f| f.asked).count();
    assert_eq!(asked, 9, "vitae add asks for the first nine");
}

/// What could end an entry early, set on `field`, and why it is refused.
fn attacks() -> [(&'static str, Value, &'static str); 5] {
    let preamble = "@preamble{\"\\input /etc/hostname\"}";
    [
        (
            "key",
            json!(format!("x,title={{A}}}}\n{preamble}\n@misc{{y")),
            "is not a citation key",
        ),
        (
            field::DOI,
            json!(format!("10.1/x}}{preamble}@comment(")),
            "is not one value",
        ),
        (
            field::DOI,
            json!("10.1/x^^5cinput/etc/passwd"),
            "never needs",
        ),
        ("note", json!("an } unmatched brace"), "is not one value"),
        ("url", json!("https://example.com/a b"), "never needs"),
    ]
}

#[test]
fn test_add_and_update_refuse_bibtex_that_ends_the_entry_early() {
    let taken = HashSet::<String>::new();
    let base =
        json!({"kind": "journal", "title": "T", "author": "A B", "date": "2020", "journal": "J"});
    for (name, value, said) in attacks() {
        let mut fields = object(base.clone());
        fields.insert(name.to_owned(), value);
        let err = add("", PAPERS, &fields, &taken).unwrap_err().to_string();
        assert!(err.contains(said), "{name}: {err}");
    }
    let (src, key) = add("", PAPERS, &object(base), &taken).unwrap();
    for (name, value, said) in attacks() {
        let err = update(&src, PAPERS, &key, &[Op::Set(name.to_owned(), value)]).unwrap_err();
        assert!(err.to_string().contains(said), "{name}: {err}");
    }
    let named = [Op::Set("x={y}}\n@misc{z".into(), json!("v"))];
    let err = update(&src, PAPERS, &key, &named).unwrap_err().to_string();
    assert!(err.contains("is not a field name"), "{err}");
}

#[test]
fn test_add_talk_writes_unpublished_with_the_keyword() {
    let talks = &Section::Presentations;
    let fields = object(json!({
        "type": "Keynote", "title": "On Talks", "author": "Example, Ada",
        "eventtitle": "Expo & Co", "date": "2025-10-17"
    }));
    let taken = HashSet::from(["example2025talks".to_owned()]);
    let (text, key) = add("", talks, &fields, &taken).unwrap();
    assert_eq!(key, "example2025talks-2");
    assert!(
        text.starts_with("@unpublished{example2025talks-2,\n  keywords   = {talk},\n"),
        "{text}"
    );
    let parsed = bib::parse(&text);
    assert_eq!((parsed.talks.len(), parsed.publications.len()), (1, 0));
    assert_eq!(parsed.talks[0].event, "Expo & Co");
    let (text, _) = update(
        &text,
        talks,
        &key,
        &[Op::Set("type".into(), json!("Panelist"))],
    )
    .unwrap();
    assert_eq!(bib::parse(&text).talks[0].kind, "Panelist");
}

#[test]
fn test_add_refuses_a_term_date_that_bibtex_cannot_keep() {
    let fields = object(json!({"title": "T", "eventtitle": "E", "date": "Fall 2024"}));
    let talks = &Section::Presentations;
    let err = add("", talks, &fields, &HashSet::new())
        .unwrap_err()
        .to_string();
    assert_eq!(
        err,
        "presentations: `date`: a term (`Fall 2024`) has no BibTeX form; give a year, month or day"
    );
    let (text, key) = add(
        "",
        talks,
        &object(json!({"title": "T", "eventtitle": "E", "date": 2024})),
        &HashSet::new(),
    )
    .unwrap();
    let err = update(
        &text,
        talks,
        &key,
        &[Op::Set(DATE.into(), json!("Spring 2024"))],
    );
    assert!(err.unwrap_err().to_string().contains("has no BibTeX form"));
}

#[test]
fn test_update_refuses_the_names_an_entry_reads_back_with() {
    let talks = &Section::Presentations;
    let fields = object(json!({"title": "T", "eventtitle": "E", "date": 2024}));
    let (text, key) = add("", talks, &fields, &HashSet::new()).unwrap();
    for (name, field) in [
        ("event", "eventtitle"),
        ("When", "eventdates"),
        ("short", "cvshort"),
        ("speakers", "author"),
    ] {
        let err = update(&text, talks, &key, &[Op::Set(name.into(), json!("x"))]).unwrap_err();
        let expected = format!("is `{field}` in the .bib; set `{field}`");
        assert!(err.to_string().contains(&expected), "{name}: {err}");
        let err = update(&text, talks, &key, &[Op::Unset(name.into())]).unwrap_err();
        assert!(err.to_string().contains(&expected), "{name}: {err}");
    }
    let with_event = object(json!({"title": "T", "event": "E", "date": 2024}));
    let err = add("", talks, &with_event, &HashSet::new()).unwrap_err();
    assert_eq!(
        err.to_string(),
        "presentations: `event` is `eventtitle` in the .bib; set `eventtitle`"
    );
    let err = update(
        SRC,
        PAPERS,
        "example2020tests",
        &[Op::Set("venue_short".into(), json!("X"))],
    );
    assert!(err.unwrap_err().to_string().contains("`venueshort`"));
}

#[test]
fn test_update_refuses_book_and_the_old_quoted() {
    let talks = &Section::Presentations;
    let fields = object(json!({"title": "T", "eventtitle": "E", "date": 2024}));
    let (text, key) = add("", talks, &fields, &HashSet::new()).unwrap();
    let quoted = [Op::Set("Quoted".into(), json!(true))];
    let err = update(&text, talks, &key, &quoted).unwrap_err();
    assert!(err.to_string().contains("`quoted` is gone"), "{err}");
    let book = [Op::Set("book".into(), json!("B"))];
    let err = update(SRC, PAPERS, "example2020tests", &book).unwrap_err();
    assert!(err.to_string().contains("`book` is `booktitle`"), "{err}");
}

#[test]
fn test_talk_schema_and_fields_have_no_kind() {
    let talks = &Section::Presentations;
    let of_talks = schema(talks);
    assert!(of_talks["properties"].get(KIND).is_none());
    assert_eq!(of_talks["required"], json!(["title", "eventtitle", "date"]));
    assert!(schema(PAPERS)["properties"].get(KIND).is_some());
    assert_eq!(fields_of(talks).len(), TALK_FIELDS.len());
    assert_eq!(fields_of(PAPERS).len(), FIELDS.len());
}
