//! Calendar dates as the command line and SerpAPI write them: `YYYY-MM-DD`.

use jiff::civil::Date;

/// The date `text` names, when it is written exactly `YYYY-MM-DD` and exists.
pub fn parse(text: &str) -> Option<Date> {
    let bytes = text.as_bytes();
    let shaped = bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit());
    if !shaped {
        return None;
    }
    let year = text[0..4].parse().ok()?;
    let month = text[5..7].parse().ok()?;
    let day = text[8..10].parse().ok()?;
    Date::new(year, month, day).ok()
}

/// `date` written `YYYY-MM-DD`.
pub fn format(date: Date) -> String {
    date.strftime("%Y-%m-%d").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_only_real_dates_in_the_one_format() {
        assert_eq!(parse("2027-03-10"), Some(Date::new(2027, 3, 10).unwrap()));
        assert_eq!(parse("2028-02-29"), Some(Date::new(2028, 2, 29).unwrap()));
        for bad in ["2027-02-29", "2027/03/10", "20270310", "2027-3-10", "2027-03-10T00:00", ""] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn writes_the_format_it_reads() {
        assert_eq!(format(Date::new(2027, 1, 5).unwrap()), "2027-01-05");
    }
}
