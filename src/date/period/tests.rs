//! Tests for periods: bounds, open ends, terms, labels and slugs.

use super::*;

/// The date `text` names.
fn date(text: &str) -> Date {
    Date::parse(text).unwrap()
}

/// The period from `from` to `to`, either open when empty.
fn period(from: &str, to: &str) -> Period {
    let end = |text: &str| (!text.is_empty()).then(|| date(text));
    Period::new(end(from), end(to)).unwrap()
}

/// The span from `start` to `end`, still going when `end` is empty.
fn span(start: &str, end: &str) -> Span {
    Span {
        start: date(start),
        end: (!end.is_empty()).then(|| date(end)),
    }
}

#[test]
fn test_overlaps_a_year_keeps_what_ran_in_it() {
    let year = Period::year(2006);
    let cases = [
        (span("2006-03-15", "2006-03-15"), true),
        (span("2004", "2008"), true),
        (span("2005-09", "2006-01"), true),
        (span("2006-12", ""), true),
        (span("2001", ""), true),
        (span("2004", "2005"), false),
        (span("2007-01", "2009"), false),
        (span("2007", ""), false),
        (span("Fall 2005", "Fall 2005"), false),
        (span("Spring 2006", "Spring 2006"), true),
    ];
    for (span, kept) in cases {
        assert_eq!(year.overlaps(span), kept, "{span:?}");
    }
}

#[test]
fn test_overlaps_an_academic_year_holds_each_term_once() {
    let first = period("2025-07", "2026-06");
    let second = period("2026-07", "2027-06");
    for (term, in_first) in [
        ("Summer 2025", false),
        ("Fall 2025", true),
        ("Winter 2026", true),
        ("Spring 2026", true),
        ("Summer 2026", true),
        ("Fall 2026", false),
    ] {
        let term = date(term);
        assert_eq!(first.contains(term), in_first, "{term}");
        assert_eq!(
            second.contains(term),
            !in_first && term.year() == 2026,
            "{term}"
        );
    }
}

#[test]
fn test_overlaps_open_ends() {
    let since = period("2024", "");
    assert!(since.contains(date("2030-01-01")));
    assert!(since.overlaps(span("2010", "")));
    assert!(since.overlaps(span("2010", "2024-01")));
    assert!(!since.overlaps(span("2010", "2023")));
    let through = period("", "2010");
    assert!(through.contains(date("1990")));
    assert!(through.overlaps(span("2010-12-31", "")));
    assert!(!through.contains(date("2011-01-01")));
}

#[test]
fn test_keeps_everything_for_all_time_and_nothing_undated_otherwise() {
    let all = Period::default();
    assert!(all.is_all());
    assert!(all.keeps(&[], false));
    assert!(all.keeps(&[span("1990", "1991")], false));
    let year = Period::year(2006);
    assert!(!year.is_all());
    assert!(!year.keeps(&[], false));
    assert!(year.keeps(&[span("2004", "2004"), span("2006", "2006")], false));
    assert!(!year.keeps(&[span("2004", "2004"), span("2008", "2008")], false));
}

#[test]
fn test_keeps_an_undated_ongoing_entry_only_when_open_at_the_end() {
    assert!(period("2024", "").keeps(&[], true));
    assert!(!Period::year(2024).keeps(&[], true));
    assert!(!period("", "2024").keeps(&[], true));
    assert!(!period("2024", "").keeps(&[], false));
}

#[test]
fn test_contains_counts_a_coarse_date_reaching_into_the_period() {
    let academic = period("2025-07", "2026-06");
    for (text, inside) in [
        ("2025", true),
        ("2026", true),
        ("2025-06", false),
        ("2025-07-01", true),
        ("2026-06-30", true),
        ("2026-07-01", false),
    ] {
        assert_eq!(academic.contains(date(text)), inside, "{text}");
    }
    assert!(period("", "2024-02").contains(date("2024-02-29")));
    assert!(!period("", "2023-02").contains(date("2023-03-01")));
}

#[test]
fn test_last_year_is_the_end_s_year() {
    assert_eq!(period("2025-07", "2026-06").last_year(), Some(2026));
    assert_eq!(Period::year(2006).last_year(), Some(2006));
    assert_eq!(period("2024", "").last_year(), None);
}

#[test]
fn test_new_refuses_a_start_after_the_end() {
    let err = Period::new(Some(date("2026")), Some(date("2025"))).unwrap_err();
    assert_eq!(err, "the period starts (2026) after it ends (2025)");
    assert!(Period::new(Some(date("2025-07")), Some(date("2025"))).is_ok());
    assert!(Period::new(Some(date("2025-07-02")), Some(date("2025-07"))).is_ok());
    assert!(Period::new(Some(date("2025-08")), Some(date("2025-07"))).is_err());
}

#[test]
fn test_of_takes_a_year_or_a_range() {
    assert_eq!(Period::of(Some(2006), None, None), Ok(Period::year(2006)));
    assert_eq!(Period::of(None, None, None), Ok(Period::default()));
    assert_eq!(
        Period::of(None, Some(date("2024")), None),
        Ok(period("2024", ""))
    );
    let both = Period::of(Some(2006), Some(date("2005")), None).unwrap_err();
    assert!(both.contains("not both"), "{both}");
    for year in [99, -2006, 20_060] {
        let err = Period::of(Some(year), None, None).unwrap_err();
        assert!(err.contains("is not a date"), "{err}");
    }
    assert!(Period::of(Some(2006), None, Some(date("2007"))).is_err());
    assert!(Period::of(None, Some(date("2007")), Some(date("2006"))).is_err());
}

#[test]
fn test_label_and_slug_name_every_shape() {
    let cases = [
        (Period::year(2006), "2006", "2006"),
        (
            period("2025-07", "2026-06"),
            "July 2025 – June 2026",
            "2025-07-to-2026-06",
        ),
        (period("2024", ""), "Since 2024", "from-2024"),
        (period("", "2010"), "Through 2010", "to-2010"),
        (period("Fall 2025", "Fall 2025"), "Fall 2025", "fall-2025"),
        (period("Jul 2025", ""), "Since July 2025", "from-2025-07"),
        (period("Jul 2025", "2025-07"), "July 2025", "2025-07"),
        (
            period("2025-07-04", "July 2026"),
            "July 4, 2025 – July 2026",
            "2025-07-04-to-2026-07",
        ),
    ];
    for (period, label, slug) in cases {
        assert_eq!(period.label().as_deref(), Some(label));
        assert_eq!(period.slug().as_deref(), Some(slug));
    }
    assert_eq!(Period::default().label(), None);
    assert_eq!(Period::default().slug(), None);
}
