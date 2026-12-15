//! One date type for every section, so "newest first" and a period
//! (`--year`, `--from`, `--to`) mean the same thing everywhere.
//!
//! A CV writes dates at whatever precision it knows: a year (`2022`), a month
//! (`2025-12`), a day (`2026-11-11`), a named month (`Dec 2021`) or an
//! academic term (`Fall 2024`). [`Date`] keeps the form it was written in, so a
//! file reads back the same after `vitae` writes it, and gives them all one
//! ordering through [`Date::sort_key`]. A [`Period`] (`--year 2006`, `--from
//! 2025-07 --to 2026-06`) keeps the entries whose [`Span`]s overlap it.

use std::borrow::Cow;
use std::fmt;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

mod period;

pub use period::{Period, Span};

/// Month names, January first.
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// What joins the two ends of a range: `2018 – 2022`.
const RANGE: &str = " – ";

/// What every date error says it accepts.
const ACCEPTED: &str = "use 2026, 2026-03, 2026-03-15, Mar 2026 or Fall 2026";

/// A date at the precision it was written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Date {
    /// `2026`
    Year(i32),
    /// `2026-03`
    Month {
        /// The year.
        year: i32,
        /// 1–12.
        month: u8,
    },
    /// `2026-03-15`
    Day {
        /// The year.
        year: i32,
        /// 1–12.
        month: u8,
        /// 1–31, valid for the month.
        day: u8,
    },
    /// `Mar 2026` or `March 2026`.
    Named {
        /// The year.
        year: i32,
        /// 1–12.
        month: u8,
        /// Whether the month was written as three letters.
        abbreviated: bool,
    },
    /// `Fall 2026`.
    Term {
        /// The year.
        year: i32,
        /// The academic term.
        term: Term,
    },
}

/// An academic term.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Term {
    /// Winter term or quarter.
    Winter,
    /// Spring semester or quarter.
    Spring,
    /// Summer session.
    Summer,
    /// Fall semester or quarter.
    Fall,
}

impl Term {
    /// Every term, in calendar order.
    const ALL: [Self; 4] = [Self::Winter, Self::Spring, Self::Summer, Self::Fall];

    /// The term's name as written.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Winter => "Winter",
            Self::Spring => "Spring",
            Self::Summer => "Summer",
            Self::Fall => "Fall",
        }
    }

    /// The month the term is sorted at, so terms interleave with dated
    /// entries in a plausible order.
    fn month(self) -> u8 {
        match self {
            Self::Winter => 1,
            Self::Spring => 3,
            Self::Summer => 6,
            Self::Fall => 9,
        }
    }

    /// The term called `name` (any case).
    fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|term| term.name().eq_ignore_ascii_case(name))
    }
}

impl Date {
    /// Parses a date in any of the forms above.
    ///
    /// # Errors
    ///
    /// Returns a message naming the accepted forms when `text` is none of
    /// them, or names a month or day that does not exist.
    pub fn parse(text: &str) -> Result<Self, String> {
        let text = text.trim();
        let parsed = if text.contains('-') {
            parse_numeric(text)
        } else if let Some((word, year)) = text.split_once(' ') {
            parse_worded(word, year.trim())
        } else {
            parse_year(text).map(Self::Year)
        };
        parsed.ok_or_else(|| format!("`{text}` is not a date; {ACCEPTED}"))
    }

    /// The date as a page reads it: `2025`, `July 2025`, `July 4, 2025`,
    /// `Fall 2024`.
    #[must_use]
    pub fn long(self) -> String {
        match self {
            Self::Year(year) => year.to_string(),
            Self::Month { year, month } | Self::Named { year, month, .. } => {
                format!("{} {year}", month_name(month))
            }
            Self::Day { year, month, day } => format!("{} {day}, {year}", month_name(month)),
            Self::Term { year, term } => format!("{} {year}", term.name()),
        }
    }

    /// The year.
    #[must_use]
    pub fn year(self) -> i32 {
        match self {
            Self::Year(year)
            | Self::Month { year, .. }
            | Self::Day { year, .. }
            | Self::Named { year, .. }
            | Self::Term { year, .. } => year,
        }
    }

    /// A key that orders dates of any form: year, then month, then day, with
    /// unknown parts as zero (so `2026` sorts before `2026-01`).
    #[must_use]
    pub fn sort_key(self) -> (i32, u8, u8) {
        match self {
            Self::Year(year) => (year, 0, 0),
            Self::Month { year, month } | Self::Named { year, month, .. } => (year, month, 0),
            Self::Day { year, month, day } => (year, month, day),
            Self::Term { year, term } => (year, term.month(), 0),
        }
    }

    /// Whether this date is before `other`, at the precision both have: a
    /// bare year is compared by year only, so `2026` is not before
    /// `2026-03` (an end in 2026 is fine for a start in March 2026).
    #[must_use]
    pub fn is_before(self, other: Self) -> bool {
        if matches!(self, Self::Year(_)) || matches!(other, Self::Year(_)) {
            self.year() < other.year()
        } else {
            self.sort_key() < other.sort_key()
        }
    }

    /// The first day the date covers, as (year, month, day): January 1 for a
    /// year, the 1st for a month. A term counts as the month it sorts by
    /// (Winter January, Spring March, Summer June, Fall September), so a
    /// period of whole months holds each term once.
    #[must_use]
    pub fn first_day(self) -> (i32, u8, u8) {
        let (year, month, day) = self.sort_key();
        (year, month.max(1), day.max(1))
    }

    /// The last day the date covers, as (year, month, day): December 31 for
    /// a year, the month's last day for a month or a term.
    #[must_use]
    pub fn last_day(self) -> (i32, u8, u8) {
        match self.sort_key() {
            (year, 0, _) => (year, 12, 31),
            (year, month, 0) => (year, month, days_in_month(year, month)),
            day => day,
        }
    }

    /// The date as a reader expects it: `March 15, 2026`, `March 2026`, or
    /// the written form for years, named months and terms.
    #[must_use]
    pub fn pretty(self) -> String {
        match self {
            Self::Month { year, month } => format!("{} {year}", month_name(month)),
            Self::Day { year, month, day } => format!("{} {day}, {year}", month_name(month)),
            other => other.to_string(),
        }
    }
}

/// The current year, from the local clock.
#[must_use]
pub fn this_year() -> i32 {
    chrono::Datelike::year(&chrono::Local::now())
}

/// A span of dates as the CVs and lists show it: `2018 – 2022`, or
/// `2022 – Current` while it has no end.
#[must_use]
pub fn span_label(start: Date, end: Option<Date>) -> String {
    let end = end.map_or_else(|| "Current".to_owned(), |end| end.to_string());
    format!("{start}{RANGE}{end}")
}

/// Parses `2026-03` or `2026-03-15`.
fn parse_numeric(text: &str) -> Option<Date> {
    let mut parts = text.split('-');
    let year = parse_year(parts.next()?)?;
    let month = parse_two_digits(parts.next()?).filter(|m| (1..=12).contains(m))?;
    let Some(day) = parts.next() else {
        return Some(Date::Month { year, month });
    };
    let day = parse_two_digits(day).filter(|d| (1..=days_in_month(year, month)).contains(d))?;
    parts
        .next()
        .is_none()
        .then_some(Date::Day { year, month, day })
}

/// Parses `Mar 2026`, `March 2026` or `Fall 2026`.
fn parse_worded(word: &str, year: &str) -> Option<Date> {
    let year = parse_year(year)?;
    if let Some(term) = Term::from_name(word) {
        return Some(Date::Term { year, term });
    }
    let word = word.trim_end_matches('.');
    let word = if word.eq_ignore_ascii_case("sept") {
        "Sep"
    } else {
        word
    };
    let index = MONTHS.iter().position(|name| {
        name.eq_ignore_ascii_case(word)
            || (word.len() == 3
                && name
                    .get(..3)
                    .is_some_and(|abbr| abbr.eq_ignore_ascii_case(word)))
    })?;
    let month = u8::try_from(index + 1).ok()?;
    Some(Date::Named {
        year,
        month,
        abbreviated: word.len() == 3,
    })
}

/// Parses exactly `len` ASCII digits.
fn parse_digits<T: std::str::FromStr>(text: &str, len: usize) -> Option<T> {
    let digits = text.len() == len && text.bytes().all(|b| b.is_ascii_digit());
    digits.then(|| text.parse().ok()).flatten()
}

/// Parses a four-digit year.
fn parse_year(text: &str) -> Option<i32> {
    parse_digits(text, 4)
}

/// Parses a two-digit month or day (`03`).
fn parse_two_digits(text: &str) -> Option<u8> {
    parse_digits(text, 2)
}

/// The number of days in `month` of `year`.
fn days_in_month(year: i32, month: u8) -> u8 {
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The full name of `month` (1–12); empty for anything else.
fn month_name(month: u8) -> &'static str {
    MONTHS
        .get(usize::from(month).wrapping_sub(1))
        .copied()
        .unwrap_or_default()
}

impl fmt::Display for Date {
    /// The canonical written form, the one `vitae` writes back to files.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Year(year) => write!(f, "{year}"),
            Self::Month { year, month } => write!(f, "{year}-{month:02}"),
            Self::Day { year, month, day } => write!(f, "{year}-{month:02}-{day:02}"),
            Self::Named {
                year,
                month,
                abbreviated: true,
            } => {
                write!(
                    f,
                    "{} {year}",
                    month_name(month).get(..3).unwrap_or_default()
                )
            }
            Self::Named {
                year,
                month,
                abbreviated: false,
            } => {
                write!(f, "{} {year}", month_name(month))
            }
            Self::Term { year, term } => write!(f, "{} {year}", term.name()),
        }
    }
}

impl Serialize for Date {
    /// A bare year is written as a number, everything else as a string, so a
    /// file keeps the shape it was written in.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Year(year) => serializer.serialize_i32(*year),
            other => serializer.collect_str(other),
        }
    }
}

impl<'de> Deserialize<'de> for Date {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(DateVisitor)
    }
}

/// Reads a [`Date`] from a YAML number or string.
struct DateVisitor;

impl Visitor<'_> for DateVisitor {
    type Value = Date;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "a date ({ACCEPTED})")
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<Date, E> {
        Date::parse(&value.to_string()).map_err(E::custom)
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Date, E> {
        Date::parse(&value.to_string()).map_err(E::custom)
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Date, E> {
        Date::parse(value).map_err(E::custom)
    }
}

impl JsonSchema for Date {
    fn schema_name() -> Cow<'static, str> {
        "Date".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": format!("A date: {ACCEPTED}."),
            "anyOf": [
                { "type": "integer", "minimum": 1000, "maximum": 9999 },
                { "type": "string" }
            ]
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_accepts_every_form_and_round_trips() {
        for text in [
            "2026",
            "2026-03",
            "2024-02-29",
            "Dec 2021",
            "December 2021",
            "Fall 2024",
        ] {
            let date = Date::parse(text).unwrap();
            assert_eq!(date.to_string(), text, "round trip of {text}");
        }
    }

    #[test]
    fn test_parse_normalises_case_and_dots() {
        assert_eq!(Date::parse("fall 2024").unwrap().to_string(), "Fall 2024");
        assert_eq!(Date::parse("dec. 2021").unwrap().to_string(), "Dec 2021");
        assert_eq!(Date::parse("Sept 2024").unwrap().to_string(), "Sep 2024");
        assert_eq!(Date::parse("  2026-03 ").unwrap().to_string(), "2026-03");
    }

    #[test]
    fn test_parse_rejects_bad_dates() {
        for text in [
            "",
            "26",
            "20261",
            "2026-13",
            "2026-00",
            "2026-3",
            "2025-02-29",
            "2026-04-31",
            "2026-01-01-01",
            "Mar",
            "Marc 2026",
            "Autumn 2026",
            "Fall 26",
            "next year",
        ] {
            let err = Date::parse(text).unwrap_err();
            assert!(err.contains("is not a date"), "{text}: {err}");
        }
    }

    #[test]
    fn test_sort_key_orders_mixed_forms() {
        let mut dates: Vec<Date> = ["Fall 2024", "2024", "2024-11-07", "Spring 2024", "Dec 2023"]
            .iter()
            .map(|t| Date::parse(t).unwrap())
            .collect();
        dates.sort_by_key(|d| d.sort_key());
        let order: Vec<String> = dates.iter().map(ToString::to_string).collect();
        assert_eq!(
            order,
            ["Dec 2023", "2024", "Spring 2024", "Fall 2024", "2024-11-07"]
        );
    }

    #[test]
    fn test_long_reads_every_form() {
        let cases = [
            ("2025", "2025"),
            ("2025-07", "July 2025"),
            ("Jul 2025", "July 2025"),
            ("2026-11-04", "November 4, 2026"),
            ("Fall 2024", "Fall 2024"),
        ];
        for (text, long) in cases {
            assert_eq!(Date::parse(text).unwrap().long(), long, "{text}");
        }
    }

    #[test]
    fn test_year_of_every_form() {
        for text in ["2019", "2019-05", "2019-05-01", "May 2019", "Summer 2019"] {
            assert_eq!(Date::parse(text).unwrap().year(), 2019);
        }
    }

    #[test]
    fn test_pretty_spells_out_numeric_months() {
        let cases = [
            ("2026-11-11", "November 11, 2026"),
            ("2025-12", "December 2025"),
            ("2026", "2026"),
            ("Dec 2021", "Dec 2021"),
            ("Fall 2024", "Fall 2024"),
        ];
        for (text, pretty) in cases {
            assert_eq!(Date::parse(text).unwrap().pretty(), pretty);
        }
    }

    #[test]
    fn test_serde_year_is_a_number_and_others_strings() {
        #[derive(Serialize, Deserialize)]
        struct Row {
            start: Date,
            date: Date,
        }
        let row: Row = serde_norway::from_str("start: 2022\ndate: 2026-11-11\n").unwrap();
        assert_eq!(row.start, Date::Year(2022));
        let yaml = serde_norway::to_string(&row).unwrap();
        assert_eq!(yaml, "start: 2022\ndate: 2026-11-11\n");
    }

    #[test]
    fn test_serde_rejects_bad_date_with_message() {
        let err = serde_norway::from_str::<Date>("2026-13").unwrap_err();
        assert!(err.to_string().contains("is not a date"));
        assert!(serde_norway::from_str::<Date>("true").is_err());
    }

    #[test]
    fn test_is_before_compares_years_when_either_is_a_year() {
        let date = |text: &str| Date::parse(text).unwrap();
        let cases = [
            ("2026", "2026-03", false),
            ("2026-03", "2026", false),
            ("2025", "2026-03", true),
            ("2026-02", "2026-03", true),
            ("Fall 2026", "2026-03", false),
            ("Spring 2026", "Fall 2026", true),
            ("2026-03-02", "2026-03-01", false),
        ];
        for (a, b, expected) in cases {
            assert_eq!(date(a).is_before(date(b)), expected, "{a} before {b}");
        }
    }

    #[test]
    fn test_span_label_open_and_closed() {
        assert_eq!(
            span_label(Date::Year(2018), Some(Date::Year(2022))),
            "2018 – 2022"
        );
        assert_eq!(span_label(Date::Year(2022), None), "2022 – Current");
    }

    #[test]
    fn test_first_and_last_day_of_every_form() {
        let cases = [
            ("2026", (2026, 1, 1), (2026, 12, 31)),
            ("2024-02", (2024, 2, 1), (2024, 2, 29)),
            ("2023-02", (2023, 2, 1), (2023, 2, 28)),
            ("Feb 2100", (2100, 2, 1), (2100, 2, 28)),
            ("2026-03-15", (2026, 3, 15), (2026, 3, 15)),
            ("Sep 2025", (2025, 9, 1), (2025, 9, 30)),
            ("Winter 2026", (2026, 1, 1), (2026, 1, 31)),
            ("Spring 2026", (2026, 3, 1), (2026, 3, 31)),
            ("Summer 2026", (2026, 6, 1), (2026, 6, 30)),
            ("Fall 2025", (2025, 9, 1), (2025, 9, 30)),
        ];
        for (text, first, last) in cases {
            let date = Date::parse(text).unwrap();
            assert_eq!(date.first_day(), first, "{text}");
            assert_eq!(date.last_day(), last, "{text}");
        }
    }

    #[test]
    fn test_days_in_month_leap_rules() {
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(1900, 2), 28);
        assert_eq!(days_in_month(2000, 2), 29);
        assert_eq!(days_in_month(2026, 4), 30);
        assert_eq!(days_in_month(2026, 12), 31);
    }

    #[test]
    fn test_winter_sorts_first_and_negative_numbers_are_rejected() {
        let winter = Date::parse("Winter 2024").unwrap();
        let spring = Date::parse("Spring 2024").unwrap();
        assert!(winter.sort_key() < spring.sort_key());
        assert!(serde_norway::from_str::<Date>("-2024").is_err());
    }
}
