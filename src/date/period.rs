//! A stretch of time to keep entries by (`--year 2006`, `--from 2025-07 --to
//! 2026-06`), and the spans entries cover. An entry is kept when one of its
//! spans overlaps the period: a talk on its date, a position or a service
//! role for as long as it ran (an ongoing one from its start on), a course
//! in each term it was taught. An undated entry is kept only when it is
//! still going and the period has no end.

use super::{Date, RANGE};

/// What an entry covers: one date, or the time from `start` to `end`, still
/// going while `end` is `None`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    /// When it starts.
    pub start: Date,
    /// When it ends; `None` while it is still going.
    pub end: Option<Date>,
}

impl Span {
    /// The span from `start` to `end`, still going when `end` is `None`.
    #[must_use]
    pub fn new(start: Date, end: Option<Date>) -> Self {
        Self { start, end }
    }

    /// The span of one date (a talk, a publication).
    #[must_use]
    pub fn on(date: Date) -> Self {
        Self::new(date, Some(date))
    }
}

/// A stretch of time from its first day to its last, open at either end;
/// all time with neither.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Period {
    /// Its first day is this date's first day; open when `None`.
    from: Option<Date>,
    /// Its last day is this date's last day; open when `None`.
    to: Option<Date>,
}

impl Period {
    /// All of `year`.
    #[must_use]
    pub fn year(year: i32) -> Self {
        Self::new_unchecked(Date::Year(year), Date::Year(year))
    }

    /// From the first day of `from` to the last day of `to`, either end open.
    ///
    /// # Errors
    ///
    /// A message when `from` starts after `to` ends.
    pub fn new(from: Option<Date>, to: Option<Date>) -> Result<Self, String> {
        if let (Some(from), Some(to)) = (from, to)
            && from.first_day() > to.last_day()
        {
            return Err(format!("the period starts ({from}) after it ends ({to})"));
        }
        Ok(Self { from, to })
    }

    /// The period that a year, or a range's ends, give; all time with none.
    ///
    /// # Errors
    ///
    /// A message when a year comes with an end, the year is not four digits
    /// (as in every date), or `from` is after `to`.
    pub fn of(year: Option<i32>, from: Option<Date>, to: Option<Date>) -> Result<Self, String> {
        match year {
            Some(_) if from.is_some() || to.is_some() => {
                Err("give a year or a range (from or since, to), not both".to_owned())
            }
            Some(year) => {
                Date::parse(&year.to_string()).map(|year| Self::new_unchecked(year, year))
            }
            None => Self::new(from, to),
        }
    }

    /// From `from` to `to`, which the caller knows are in order.
    fn new_unchecked(from: Date, to: Date) -> Self {
        Self {
            from: Some(from),
            to: Some(to),
        }
    }

    /// Whether it is all time: open at both ends.
    #[must_use]
    pub fn is_all(self) -> bool {
        self.from.is_none() && self.to.is_none()
    }

    /// Whether `span` and the period share a day.
    #[must_use]
    pub fn overlaps(self, span: Span) -> bool {
        let starts_by_its_end = self
            .to
            .is_none_or(|to| span.start.first_day() <= to.last_day());
        let ends_after_its_start = self.from.is_none_or(|from| {
            span.end
                .is_none_or(|end| end.last_day() >= from.first_day())
        });
        starts_by_its_end && ends_after_its_start
    }

    /// Whether `date` shares a day with it. A year or a month counts when
    /// any of its days is inside, so a paper dated only `2025` is in both
    /// academic years it touches (July 2024 – June 2025 and July 2025 – June
    /// 2026).
    #[must_use]
    pub fn contains(self, date: Date) -> bool {
        self.overlaps(Span::on(date))
    }

    /// Whether it keeps an entry covering `spans`, still going when
    /// `ongoing`: any entry when it is all time, else one with a span that
    /// overlaps it. An undated entry is left out, unless it is still going
    /// (a current project with no start) and the period is open at its end,
    /// as `--since` always kept it.
    #[must_use]
    pub fn keeps(self, spans: &[Span], ongoing: bool) -> bool {
        self.is_all()
            || spans.iter().any(|span| self.overlaps(*span))
            || (ongoing && spans.is_empty() && self.to.is_none())
    }

    /// The year its last day falls in, when it has an end.
    #[must_use]
    pub fn last_year(self) -> Option<i32> {
        self.to.map(Date::year)
    }

    /// How a page names it: `2006`, `July 2025 – June 2026`, `Since 2024`,
    /// `Through 2010`; `None` for all time.
    #[must_use]
    pub fn label(self) -> Option<String> {
        self.name(Date::long, RANGE, "Since ", "Through ")
    }

    /// How a file name names it: `2006`, `2025-07-to-2026-06`, `from-2024`,
    /// `to-2010`, `fall-2025`; `None` for all time. A month reads the same
    /// however it was written (`Jul 2025` and `2025-07` both `2025-07`).
    #[must_use]
    pub fn slug(self) -> Option<String> {
        let part = |date: Date| {
            let date = match date {
                Date::Named { year, month, .. } => Date::Month { year, month },
                other => other,
            };
            date.to_string().to_lowercase().replace(' ', "-")
        };
        self.name(part, "-to-", "from-", "to-")
    }

    /// The period named with `date` for each end: one date when both ends
    /// cover the same days, else the ends joined by `between`, or one end
    /// after `since` or `through`.
    fn name(
        self,
        date: impl Fn(Date) -> String,
        between: &str,
        since: &str,
        through: &str,
    ) -> Option<String> {
        match (self.from, self.to) {
            (Some(from), Some(to)) if same_days(from, to) => Some(date(from)),
            (Some(from), Some(to)) => Some(format!("{}{between}{}", date(from), date(to))),
            (Some(from), None) => Some(format!("{since}{}", date(from))),
            (None, Some(to)) => Some(format!("{through}{}", date(to))),
            (None, None) => None,
        }
    }
}

/// Whether `a` and `b` cover the same days (`Jul 2025` and `2025-07`).
fn same_days(a: Date, b: Date) -> bool {
    a.first_day() == b.first_day() && a.last_day() == b.last_day()
}

#[cfg(test)]
mod tests;
