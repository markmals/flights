//! Renderings of itineraries for people (`--output text`) and spreadsheets (`--output csv`).

use crate::itinerary::Itinerary;

/// `5h 30m`, `1h`, `45m`; `?` when unknown.
pub fn duration(minutes: Option<u64>) -> String {
    let Some(minutes) = minutes else {
        return "?".to_string();
    };
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes}m"),
        (hours, 0) => format!("{hours}h"),
        (hours, minutes) => format!("{hours}h {minutes}m"),
    }
}

/// `$1,234` for the currencies with a common symbol, `1,234 CHF` for the rest, rounded to whole
/// units; `—` when Google shows no price.
pub fn price(price: Option<f64>, currency: &str) -> String {
    let Some(price) = price else {
        return "—".to_string();
    };
    let amount = grouped(price.round());
    match currency {
        "USD" => format!("${amount}"),
        "EUR" => format!("€{amount}"),
        "GBP" => format!("£{amount}"),
        "JPY" => format!("¥{amount}"),
        _ => format!("{amount} {currency}"),
    }
}

/// A whole number with thousands separated by commas.
fn grouped(whole: f64) -> String {
    let digits = format!("{:.0}", whole.abs());
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            text.push(',');
        }
        text.push(digit);
    }
    if whole < 0.0 { format!("-{text}") } else { text }
}

pub fn stops(count: usize) -> String {
    match count {
        0 => "nonstop".to_string(),
        1 => "1 stop".to_string(),
        count => format!("{count} stops"),
    }
}

/// One line: price, route, stops, duration, airlines, and where it connects.
pub fn itinerary_line(itinerary: &Itinerary, currency: &str) -> String {
    let route = format!(
        "{}→{}",
        itinerary.from.as_deref().unwrap_or("?"),
        itinerary.to.as_deref().unwrap_or("?")
    );
    let connections: Vec<&str> =
        itinerary.layovers.iter().filter_map(|layover| layover.id.as_deref()).collect();
    let via = if connections.is_empty() {
        String::new()
    } else {
        format!(" via {}", connections.join(","))
    };
    format!(
        "{:>8}  {route:<9}  {:<8}  {:<9}  {}{via}",
        price(itinerary.price_value(), currency),
        stops(itinerary.stops),
        duration(itinerary.total_duration),
        itinerary.airlines.join(", "),
    )
}

/// The CSV columns every itinerary row ends with.
pub const ITINERARY_COLUMNS: &[&str] =
    &["price", "stops", "duration_min", "duration", "airlines", "from", "to"];

/// The cells of [`ITINERARY_COLUMNS`] for one itinerary.
pub fn itinerary_cells(itinerary: &Itinerary) -> Vec<String> {
    vec![
        itinerary.price.as_ref().map(ToString::to_string).unwrap_or_default(),
        itinerary.stops.to_string(),
        itinerary.total_duration.map(|minutes| minutes.to_string()).unwrap_or_default(),
        duration(itinerary.total_duration),
        itinerary.airlines.join("; "),
        itinerary.from.clone().unwrap_or_default(),
        itinerary.to.clone().unwrap_or_default(),
    ]
}

/// One CSV line, quoting the cells that need it.
pub fn csv_row<S: AsRef<str>>(cells: &[S]) -> String {
    let quoted: Vec<String> = cells
        .iter()
        .map(|cell| {
            let cell = cell.as_ref();
            if cell.contains(['"', ',', '\n']) {
                format!("\"{}\"", cell.replace('"', "\"\""))
            } else {
                cell.to_string()
            }
        })
        .collect();
    quoted.join(",")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_read_as_hours_and_minutes() {
        assert_eq!(duration(Some(330)), "5h 30m");
        assert_eq!(duration(Some(60)), "1h");
        assert_eq!(duration(Some(45)), "45m");
        assert_eq!(duration(None), "?");
    }

    #[test]
    fn prices_use_the_currency_and_group_thousands() {
        assert_eq!(price(Some(900.0), "USD"), "$900");
        assert_eq!(price(Some(1234.4), "EUR"), "€1,234");
        assert_eq!(price(Some(1_234_567.0), "CHF"), "1,234,567 CHF");
        assert_eq!(price(None, "USD"), "—");
    }

    #[test]
    fn csv_quotes_only_cells_that_need_it() {
        assert_eq!(csv_row(&["a", "b,c", "say \"hi\""]), "a,\"b,c\",\"say \"\"hi\"\"\"");
    }
}
