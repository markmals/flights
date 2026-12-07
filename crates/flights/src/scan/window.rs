//! The outbound dates of a scan: a month range or a day range, optionally only some weekdays,
//! and the trip lengths in nights.

use jiff::ToSpan;
use jiff::civil::{Date, Weekday};
use serde_json::json;

use crate::failure::Failure;

/// `--dow`, Monday first.
pub const WEEKDAYS: &[&str] = &["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

/// The first and last outbound dates, inclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub start: Date,
    pub end: Date,
}

impl Window {
    /// The days of `YYYY-MM` or `YYYY-MM..YYYY-MM`, first of the first month to last of the
    /// last.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` for another shape, or a range that ends before it starts.
    pub fn months(spec: &str) -> Result<Window, Failure> {
        let malformed = || {
            Failure::invalid_argument(format!(
                "--months `{spec}` is not a month or month range; write YYYY-MM or \
                 YYYY-MM..YYYY-MM, such as 2027-03..2027-05"
            ))
            .with_details(json!({ "argument": "months", "value": spec }))
        };
        let (first, last) = spec.split_once("..").unwrap_or((spec, spec));
        let start = first_day(first).ok_or_else(malformed)?;
        let end = first_day(last).ok_or_else(malformed)?.last_of_month();
        Window::days(start, end).map_err(|_| malformed())
    }

    /// `start` to `end`, inclusive.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` when `end` is before `start`.
    pub fn days(start: Date, end: Date) -> Result<Window, Failure> {
        if end < start {
            return Err(Failure::invalid_argument(format!(
                "the window ends ({end}) before it starts ({start})"
            ))
            .with_details(json!({ "argument": "to-date", "value": end.to_string() })));
        }
        Ok(Window { start, end })
    }

    /// Every day of the window, or only those on `weekdays` when any are given.
    pub fn outbound_dates(&self, weekdays: &[Weekday]) -> Vec<Date> {
        let mut dates = Vec::new();
        let mut date = self.start;
        while date <= self.end {
            if weekdays.is_empty() || weekdays.contains(&date.weekday()) {
                dates.push(date);
            }
            match date.checked_add(1.day()) {
                Ok(next) => date = next,
                Err(_) => break,
            }
        }
        dates
    }
}

fn first_day(month: &str) -> Option<Date> {
    let (year, month) = month.trim().split_once('-')?;
    if year.len() != 4 || month.len() != 2 {
        return None;
    }
    Date::new(year.parse().ok()?, month.parse().ok()?, 1).ok()
}

/// The weekday `--dow` names: one of [`WEEKDAYS`].
pub fn weekday(name: &str) -> Option<Weekday> {
    let index = WEEKDAYS.iter().position(|day| *day == name)?;
    Some(Weekday::Monday.wrapping_add(i8::try_from(index).ok()?))
}

/// The trip lengths `N` or `LO-HI` names.
///
/// # Errors
///
/// `INVALID_ARGUMENT` for another shape, or a range whose high end is below its low.
pub fn nights(spec: &str) -> Result<Vec<u32>, Failure> {
    let malformed = |reason: &str| {
        Failure::invalid_argument(format!("--nights `{spec}` {reason}"))
            .with_details(json!({ "argument": "nights", "value": spec }))
    };
    let (low, high) = spec.trim().split_once('-').unwrap_or((spec.trim(), spec.trim()));
    let (Ok(low), Ok(high)) = (low.parse::<u32>(), high.parse::<u32>()) else {
        return Err(malformed("is not N or LO-HI, such as 10 or 10-14"));
    };
    if high < low {
        return Err(malformed("ends below where it starts"));
    }
    Ok((low..=high).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> Date {
        crate::dates::parse(text).unwrap()
    }

    #[test]
    fn month_ranges_run_from_the_first_to_the_last_day() {
        let window = Window::months("2027-09..2027-11").unwrap();
        assert_eq!((window.start, window.end), (date("2027-09-01"), date("2027-11-30")));
        let february = Window::months("2028-02").unwrap();
        assert_eq!((february.start, february.end), (date("2028-02-01"), date("2028-02-29")));
        for bad in ["2027-9", "2027-13", "2027-11..2027-09", "September"] {
            assert!(Window::months(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn outbound_dates_cover_the_window_or_its_weekdays() {
        let window = Window::days(date("2026-09-01"), date("2026-09-30")).unwrap();
        assert_eq!(window.outbound_dates(&[]).len(), 30);
        let fridays: Vec<String> = window
            .outbound_dates(&[Weekday::Friday])
            .into_iter()
            .map(crate::dates::format)
            .collect();
        assert_eq!(fridays, ["2026-09-04", "2026-09-11", "2026-09-18", "2026-09-25"]);
        assert!(Window::days(date("2026-09-10"), date("2026-09-01")).is_err());
    }

    #[test]
    fn weekdays_are_named_by_three_letters() {
        assert_eq!(weekday("mon"), Some(Weekday::Monday));
        assert_eq!(weekday("sun"), Some(Weekday::Sunday));
        assert_eq!(weekday("friday"), None);
    }

    #[test]
    fn nights_are_one_length_or_a_range() {
        assert_eq!(nights("10").unwrap(), [10]);
        assert_eq!(nights("10-14").unwrap(), [10, 11, 12, 13, 14]);
        assert!(nights("14-10").is_err());
        assert!(nights("abc").is_err());
    }
}
