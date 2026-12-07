//! What a scan keeps: the filters SerpAPI cannot apply, duplicates dropped, then the best
//! itineraries overall or per outbound date.

use std::collections::BTreeSet;

use crate::itinerary::Itinerary;
use crate::scan::ScanHit;

/// `--sort`, local to a scan.
pub const SORT_KEYS: &[&str] = &["price", "duration", "stops"];

/// Filters applied to every itinerary a scan finds. SerpAPI's `stops` is only a ceiling, and
/// it cannot cap total duration or a single layover.
#[derive(Default)]
pub struct Filters {
    /// Exactly this many stops.
    pub exact_stops: Option<usize>,
    pub max_price: Option<u64>,
    /// Minutes, first departure to last arrival.
    pub max_total_duration: Option<u64>,
    /// Minutes, the longest single layover.
    pub max_layover: Option<u64>,
}

impl Filters {
    fn keep(&self, itinerary: &Itinerary) -> bool {
        let fits = |limit: Option<u64>, value: Option<u64>| {
            limit.is_none_or(|limit| value.is_some_and(|value| value <= limit))
        };
        self.exact_stops.is_none_or(|stops| itinerary.stops == stops)
            && self
                .max_price
                .is_none_or(|max| itinerary.price_value().is_some_and(|price| price <= max as f64))
            && fits(self.max_total_duration, itinerary.total_duration)
            && self.max_layover.is_none_or(|max| {
                itinerary
                    .layovers
                    .iter()
                    .all(|layover| layover.duration.is_none_or(|minutes| minutes <= max))
            })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortKey {
    Price,
    Duration,
    Stops,
}

impl SortKey {
    /// The key `--sort` names: one of [`SORT_KEYS`]; price otherwise.
    pub fn named(name: &str) -> SortKey {
        match name {
            "duration" => SortKey::Duration,
            "stops" => SortKey::Stops,
            _ => SortKey::Price,
        }
    }

    /// Smaller is better; unknown sorts last.
    fn value(self, itinerary: &Itinerary) -> f64 {
        match self {
            SortKey::Price => itinerary.price_value(),
            SortKey::Duration => itinerary.total_duration.map(|minutes| minutes as f64),
            SortKey::Stops => Some(itinerary.stops as f64),
        }
        .unwrap_or(f64::INFINITY)
    }
}

pub struct Ranking {
    pub filters: Filters,
    pub sort: SortKey,
    /// Keep this many at most.
    pub top: Option<usize>,
    /// Keep only the cheapest itinerary of each outbound date.
    pub per_date: bool,
}

/// The hits that pass the filters, how many there were, and the ones kept, best first.
pub fn rank(hits: Vec<ScanHit>, ranking: &Ranking) -> (usize, Vec<ScanHit>) {
    let mut seen = BTreeSet::new();
    let mut kept: Vec<ScanHit> = hits
        .into_iter()
        .filter(|hit| ranking.filters.keep(&hit.itinerary))
        // Google lists some fares under both best and other flights.
        .filter(|hit| {
            seen.insert((
                hit.outbound_date.clone(),
                hit.return_date.clone(),
                hit.orientation.clone(),
                hit.itinerary.price.as_ref().map(ToString::to_string),
                hit.itinerary.total_duration,
            ))
        })
        .collect();
    let matches = kept.len();
    if ranking.per_date {
        sort(&mut kept, SortKey::Price);
        let mut dates = BTreeSet::new();
        kept.retain(|hit| dates.insert(hit.outbound_date.clone()));
    }
    sort(&mut kept, ranking.sort);
    if let Some(top) = ranking.top {
        kept.truncate(top);
    }
    (matches, kept)
}

fn sort(hits: &mut [ScanHit], key: SortKey) {
    hits.sort_by(|left, right| key.value(&left.itinerary).total_cmp(&key.value(&right.itinerary)));
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::itinerary;

    fn hit(price: u64, date: &str, stops: usize, duration: u64) -> ScanHit {
        let flights: Vec<_> = (0..=stops).map(|_| json!({})).collect();
        let response = json!({ "best_flights": [{ "price": price, "total_duration": duration, "flights": flights }] });
        let itinerary = itinerary::read(&response).unwrap().remove(0);
        ScanHit {
            outbound_date: date.into(),
            return_date: None,
            nights: None,
            orientation: "x".into(),
            itinerary,
        }
    }

    fn hits() -> Vec<ScanHit> {
        vec![
            hit(500, "2026-09-04", 1, 600),
            hit(300, "2026-09-04", 0, 700),
            hit(400, "2026-09-11", 2, 500),
        ]
    }

    fn prices(hits: &[ScanHit]) -> Vec<f64> {
        hits.iter().filter_map(|hit| hit.itinerary.price_value()).collect()
    }

    fn ranking() -> Ranking {
        Ranking { filters: Filters::default(), sort: SortKey::Price, top: None, per_date: false }
    }

    #[test]
    fn sorts_and_keeps_the_top() {
        let (matches, kept) = rank(hits(), &Ranking { top: Some(2), ..ranking() });
        assert_eq!(matches, 3);
        assert_eq!(prices(&kept), [300.0, 400.0]);
        let (_, by_duration) = rank(hits(), &Ranking { sort: SortKey::Duration, ..ranking() });
        assert_eq!(prices(&by_duration), [400.0, 500.0, 300.0]);
    }

    #[test]
    fn top_zero_keeps_nothing() {
        assert!(rank(hits(), &Ranking { top: Some(0), ..ranking() }).1.is_empty());
    }

    #[test]
    fn filters_compose() {
        let filters = Filters { max_price: Some(600), exact_stops: Some(1), ..Filters::default() };
        let (matches, kept) = rank(hits(), &Ranking { filters, ..ranking() });
        assert_eq!((matches, prices(&kept)), (1, vec![500.0]));
        let filters = Filters { max_total_duration: Some(600), ..Filters::default() };
        assert_eq!(prices(&rank(hits(), &Ranking { filters, ..ranking() }).1), [400.0, 500.0]);
    }

    #[test]
    fn per_date_keeps_the_cheapest_of_each_outbound_date() {
        let (_, kept) = rank(hits(), &Ranking { per_date: true, ..ranking() });
        let dates: Vec<&str> = kept.iter().map(|hit| hit.outbound_date.as_str()).collect();
        assert_eq!((prices(&kept), dates), (vec![300.0, 400.0], vec!["2026-09-04", "2026-09-11"]));
    }

    #[test]
    fn a_fare_listed_twice_counts_once() {
        let (matches, _) =
            rank(vec![hit(300, "2026-09-04", 0, 700), hit(300, "2026-09-04", 0, 700)], &ranking());
        assert_eq!(matches, 1);
    }

    #[test]
    fn the_longest_layover_is_capped() {
        let response = json!({ "best_flights": [{ "price": 1, "flights": [{}, {}], "layovers": [{ "duration": 400 }] }] });
        let itinerary = itinerary::read(&response).unwrap().remove(0);
        assert!(!Filters { max_layover: Some(300), ..Filters::default() }.keep(&itinerary));
        assert!(Filters { max_layover: Some(400), ..Filters::default() }.keep(&itinerary));
    }
}
