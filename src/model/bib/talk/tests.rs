//! Tests for talks read from `.bib` entries.

use super::*;
use crate::model::bib::{check, keys, parse};
use crate::problem::Problem;

/// A paper and two talks: one with every field, one panel with none to
/// spare (no speakers, no type, the event in `booktitle`).
const SAMPLE: &str = r"
@inproceedings{example2025paper,
  title     = {A Paper},
  author    = {Ada Example},
  booktitle = {Proceedings},
  year      = {2025},
}

@unpublished{example2025keynote,
  keywords   = {education, talk},
  type       = {Opening Keynote},
  title      = {On Examples},
  author     = {Example, Ada and Chen, Dana},
  eventtitle = {Example Conference},
  venue      = {Springfield},
  date       = {2025-10-17},
  eventdates = {October 17--18, 2025},
  cvshort    = {false},
}

@misc{bridge2024,
  keywords  = {talk},
  title     = {Bridge Programs},
  booktitle = {Example Consortium},
  year      = {2024},
  month     = {11},
}
";

/// Parses `src`, failing the test on any problem.
fn talks(src: &str) -> Vec<Talk> {
    let parsed = parse(src);
    assert_eq!(parsed.problems, [], "{src}");
    parsed.talks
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
fn test_parse_splits_talks_from_publications() {
    let parsed = parse(SAMPLE);
    assert_eq!(parsed.problems, []);
    let papers: Vec<&str> = parsed.publications.iter().map(|p| p.key.as_str()).collect();
    let talks: Vec<&str> = parsed.talks.iter().map(|t| t.key.as_str()).collect();
    assert_eq!(papers, ["example2025paper"]);
    assert_eq!(talks, ["example2025keynote", "bridge2024"]);
}

#[test]
fn test_read_takes_every_field() {
    let read = talks(SAMPLE);
    let keynote = &read[0];
    assert_eq!(keynote.kind, "Opening Keynote");
    assert_eq!(keynote.speakers, ["Ada Example", "Dana Chen"]);
    assert_eq!(keynote.title, "On Examples");
    assert_eq!(keynote.event, "Example Conference");
    assert_eq!(keynote.location.as_deref(), Some("Springfield"));
    assert_eq!(keynote.date, Date::parse("2025-10-17").unwrap());
    assert_eq!(keynote.event_dates.as_deref(), Some("October 17–18, 2025"));
    assert_eq!(keynote.short, Some(false));
    assert!(!keynote.review);
}

#[test]
fn test_read_defaults_kind_and_falls_back_for_the_event() {
    let panel = &talks(SAMPLE)[1];
    assert_eq!(panel.kind, DEFAULT_KIND);
    assert_eq!(panel.speakers, Vec::<String>::new());
    assert_eq!(panel.event, "Example Consortium");
    assert_eq!((panel.location.clone(), panel.short), (None, None));
    let src = "@misc{a, keywords={talk}, title={T}, howpublished={Seminar}, year={2020}}";
    assert_eq!(talks(src)[0].event, "Seminar");
}

#[test]
fn test_read_reports_what_is_missing_and_skips_the_talk() {
    let src = "@misc{a, keywords={talk}, cvshort={maybe}}";
    let found = problems(src);
    for field in ["date", "cvshort", "title", "eventtitle"] {
        assert!(
            found.iter().any(|p| p.contains(&format!(" {field}: "))),
            "{field}: {found:?}"
        );
    }
    assert_eq!(parse(src).talks, []);
}

#[test]
fn test_is_talk_matches_as_biblatex_does() {
    for yes in ["talk", " talk ", "talk, education", "education,talk"] {
        assert!(is_talk(yes) && !is_almost_talk(yes), "{yes}");
    }
    for near in ["Talk", " TALK ", "education; talk", "talk;education"] {
        assert!(!is_talk(near) && is_almost_talk(near), "{near}");
    }
    for no in ["", "talks", "small talk", "education", "talk-show"] {
        assert!(!is_talk(no) && !is_almost_talk(no), "{no}");
    }
}

#[test]
fn test_parse_warns_of_a_talk_keyword_biblatex_misses() {
    let src = "@misc{a, keywords={Talk}, title={T}, author={A B}, year={2020}}";
    let parsed = parse(src);
    assert_eq!((parsed.talks.len(), parsed.publications.len()), (0, 1));
    let warned: Vec<String> = parsed.problems.iter().map(ToString::to_string).collect();
    assert_eq!(warned.len(), 1, "{warned:?}");
    assert!(
        warned[0].contains("biblatex's keyword=talk does not match"),
        "{warned:?}"
    );
}

#[test]
fn test_talk_entry_methods() {
    let read = talks(SAMPLE);
    assert_eq!(read[0].id_base(), "example2025examples");
    assert_eq!(read[1].id_base(), "presentation2024bridge");
    assert_eq!(
        read[0].summary(),
        "Opening Keynote: On Examples, Example Conference"
    );
    assert_eq!(read[1].date().map(Date::year), Some(2024));
}

#[test]
fn test_keys_are_shared_with_publications() {
    let src = format!(
        "{SAMPLE}\n@unpublished{{Example2025Paper, keywords={{talk}}, title={{T}}, eventtitle={{E}}, year={{2025}}, cvreview={{true}}}}"
    );
    let parsed = parse(&src);
    let taken = keys(&parsed.publications, &parsed.talks);
    assert!(taken.contains("example2025paper") && taken.contains("bridge2024"));
    let mut found = Vec::new();
    check(&parsed.publications, &parsed.talks, &mut found);
    let errors: Vec<&str> = found
        .iter()
        .filter(|p| p.is_error())
        .filter_map(|p| p.id.as_deref())
        .collect();
    assert_eq!(errors, ["example2025paper", "Example2025Paper"]);
    let warned = found.iter().filter(|p| !Problem::is_error(p));
    let warned: Vec<&str> = warned.filter_map(|p| p.id.as_deref()).collect();
    assert_eq!(warned, ["Example2025Paper"]);
}

#[test]
fn test_read_takes_the_place_from_location_or_address() {
    for field in ["location", "address"] {
        let src = format!(
            "@misc{{a, keywords={{talk}}, title={{T}}, eventtitle={{E}}, {field}={{Town}}, year={{2020}}}}"
        );
        assert_eq!(talks(&src)[0].location.as_deref(), Some("Town"), "{field}");
    }
}

#[test]
fn test_is_talk_entry_resolves_macros_and_reads_the_first_entry_only() {
    assert!(is_talk_entry(
        "@string{kw = \"talk\"}\n@misc{a, keywords = kw, title = {T}}"
    ));
    assert!(is_talk_entry("@misc{a, keywords = {education, {talk}}}"));
    let paper_then_talk = "@misc{a, title={P}}\n@misc{b, keywords={talk}}";
    assert!(!is_talk_entry(paper_then_talk));
    assert!(!is_talk_entry("@misc{a, title={"));
    assert!(!is_talk_entry(""));
}
