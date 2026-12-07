//! A scan's plan: one SerpAPI search per outbound date, trip length, and orientation.

use std::collections::BTreeSet;

use jiff::ToSpan;
use jiff::civil::{Date, Weekday};
use serde_json::json;

use crate::dates;
use crate::failure::Failure;
use crate::query::{Leg, Query};
use crate::scan::window::Window;

/// Where a scan flies to.
#[derive(Debug, PartialEq, Eq)]
pub enum Destinations {
    /// A straight trip to each city: a round trip with nights, one way without.
    Cities(Vec<String>),
    /// Into one of two cities and out of the other, both ways round; with `baseline`, the
    /// straight round trip to each city too, for comparison.
    OpenJaw { first: String, second: String, baseline: bool },
    /// Always into one city and out of the other.
    Fixed { into: String, out_of: String },
}

impl Destinations {
    /// The destinations the scan arguments describe.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` when none are given, or `--open-jaw` is not given exactly two cities.
    pub fn new(
        cities: Vec<String>,
        open_jaw: bool,
        baseline: bool,
        fixed: Option<(String, String)>,
    ) -> Result<Destinations, Failure> {
        if let Some((into, out_of)) = fixed {
            return Ok(Destinations::Fixed { into, out_of });
        }
        if open_jaw {
            let [first, second]: [String; 2] =
                cities.try_into().map_err(|cities: Vec<String>| {
                    Failure::invalid_argument(format!(
                        "--open-jaw needs exactly two --cities, such as DUB,SNN; got {}",
                        cities.len()
                    ))
                    .with_details(json!({ "argument": "cities", "value": cities }))
                })?;
            return Ok(Destinations::OpenJaw { first, second, baseline });
        }
        if cities.is_empty() {
            return Err(Failure::invalid_argument(
                "a scan needs a destination: --cities, or --into with --out-of",
            )
            .with_details(json!({ "missing": ["--cities", "--into", "--out-of"] }))
            .suggest("flights schema scan"));
        }
        Ok(Destinations::Cities(cities))
    }

    fn is_open_jaw(&self) -> bool {
        !matches!(self, Destinations::Cities(_))
    }

    fn orientations(&self) -> Vec<Orientation> {
        match self {
            Destinations::Cities(cities) => {
                cities.iter().map(|city| Orientation::straight(city, city)).collect()
            }
            Destinations::Fixed { into, out_of } => vec![Orientation::open_jaw(into, out_of)],
            Destinations::OpenJaw { first, second, baseline } => {
                let mut orientations = vec![
                    Orientation::open_jaw(first, second),
                    Orientation::open_jaw(second, first),
                ];
                if *baseline {
                    orientations.push(Orientation::straight(&format!("RT {first}"), first));
                    orientations.push(Orientation::straight(&format!("RT {second}"), second));
                }
                orientations
            }
        }
    }
}

/// Which city a trip flies into and which it flies home from.
struct Orientation {
    label: String,
    into: String,
    out_of: String,
}

impl Orientation {
    fn straight(label: &str, city: &str) -> Orientation {
        Orientation { label: label.to_string(), into: city.to_string(), out_of: city.to_string() }
    }

    fn open_jaw(into: &str, out_of: &str) -> Orientation {
        Orientation {
            label: format!("in {into} / out {out_of}"),
            into: into.to_string(),
            out_of: out_of.to_string(),
        }
    }
}

/// Everything a scan's plan depends on.
pub struct Scan {
    /// Home airports; several joined by commas mean any of them.
    pub home: String,
    pub destinations: Destinations,
    pub window: Window,
    /// Outbound weekdays; empty means every day.
    pub weekdays: Vec<Weekday>,
    /// Trip lengths; `None` scans one-way trips.
    pub nights: Option<Vec<u32>>,
    /// Parameters every search shares: the server-side filters and localization.
    pub shared: Query,
}

/// One search of the plan.
#[derive(Debug)]
pub struct PlannedSearch {
    pub outbound_date: Date,
    pub return_date: Option<Date>,
    pub nights: Option<u32>,
    pub orientation: String,
    pub query: Query,
}

/// Every search the scan sends, in date, trip length, then orientation order, each once.
///
/// # Errors
///
/// `INVALID_ARGUMENT` for an open jaw without `--nights`: it has no return leg.
pub fn plan(scan: &Scan) -> Result<Vec<PlannedSearch>, Failure> {
    if scan.destinations.is_open_jaw() && scan.nights.is_none() {
        return Err(Failure::invalid_argument(
            "an open jaw flies home from another city, so it needs a return: pass --nights",
        )
        .with_details(json!({ "missing": ["--nights"] })));
    }
    let orientations = scan.destinations.orientations();
    let trip_lengths: Vec<Option<u32>> = match &scan.nights {
        Some(nights) => nights.iter().copied().map(Some).collect(),
        None => vec![None],
    };
    let mut searches = Vec::new();
    let mut seen: BTreeSet<Query> = BTreeSet::new();
    for outbound_date in scan.window.outbound_dates(&scan.weekdays) {
        for nights in &trip_lengths {
            let return_date = match nights {
                Some(nights) => {
                    Some(outbound_date.checked_add(i64::from(*nights).days()).map_err(|error| {
                        Failure::invalid_argument(format!(
                            "--nights runs past the calendar: {error}"
                        ))
                    })?)
                }
                None => None,
            };
            for orientation in &orientations {
                let query = trip_query(scan, orientation, outbound_date, return_date)?;
                if !seen.insert(query.clone()) {
                    continue;
                }
                searches.push(PlannedSearch {
                    outbound_date,
                    return_date,
                    nights: *nights,
                    orientation: orientation.label.clone(),
                    query,
                });
            }
        }
    }
    Ok(searches)
}

/// The search for one trip: one way, a straight round trip, or an open jaw as a multi-city trip
/// home → into, then out of → home.
fn trip_query(
    scan: &Scan,
    orientation: &Orientation,
    outbound: Date,
    return_date: Option<Date>,
) -> Result<Query, Failure> {
    let mut query = scan.shared.clone();
    // Cheapest first: SerpAPI's sort_by 2.
    query.insert("sort_by", "2".to_string());
    let Some(return_date) = return_date else {
        query.insert("type", "2".to_string());
        query.insert("departure_id", scan.home.clone());
        query.insert("arrival_id", orientation.into.clone());
        query.insert("outbound_date", dates::format(outbound));
        return Ok(query);
    };
    if orientation.into == orientation.out_of {
        query.insert("type", "1".to_string());
        query.insert("departure_id", scan.home.clone());
        query.insert("arrival_id", orientation.into.clone());
        query.insert("outbound_date", dates::format(outbound));
        query.insert("return_date", dates::format(return_date));
        return Ok(query);
    }
    let legs = [
        Leg {
            departure_id: scan.home.clone(),
            arrival_id: orientation.into.clone(),
            date: dates::format(outbound),
            times: None,
        },
        Leg {
            departure_id: orientation.out_of.clone(),
            arrival_id: scan.home.clone(),
            date: dates::format(return_date),
            times: None,
        },
    ];
    let encoded = serde_json::to_string(&legs)
        .map_err(|error| Failure::internal(format!("cannot encode the legs: {error}")))?;
    query.insert("type", "3".to_string());
    query.insert("multi_city_json", encoded);
    Ok(query)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> Date {
        dates::parse(text).unwrap()
    }

    fn scan(destinations: Destinations, from: &str, to: &str, nights: Option<Vec<u32>>) -> Scan {
        Scan {
            home: "AUS".into(),
            destinations,
            window: Window::days(date(from), date(to)).unwrap(),
            weekdays: Vec::new(),
            nights,
            shared: Query::new(),
        }
    }

    fn open_jaw(baseline: bool) -> Destinations {
        Destinations::new(vec!["DUB".into(), "SNN".into()], true, baseline, None).unwrap()
    }

    #[test]
    fn an_open_jaw_searches_both_orientations_as_multi_city_trips() {
        let searches =
            plan(&scan(open_jaw(false), "2026-09-04", "2026-09-04", Some(vec![10]))).unwrap();
        let labels: Vec<&str> = searches.iter().map(|search| search.orientation.as_str()).collect();
        assert_eq!(labels, ["in DUB / out SNN", "in SNN / out DUB"]);
        let first = &searches[0].query;
        assert_eq!(first["type"], "3");
        assert_eq!(
            first["multi_city_json"],
            r#"[{"departure_id":"AUS","arrival_id":"DUB","date":"2026-09-04"},{"departure_id":"SNN","arrival_id":"AUS","date":"2026-09-14"}]"#
        );
    }

    #[test]
    fn a_baseline_adds_the_straight_round_trips() {
        let searches =
            plan(&scan(open_jaw(true), "2026-09-04", "2026-09-04", Some(vec![7]))).unwrap();
        let labels: Vec<&str> = searches.iter().map(|search| search.orientation.as_str()).collect();
        assert_eq!(labels, ["in DUB / out SNN", "in SNN / out DUB", "RT DUB", "RT SNN"]);
        assert_eq!(searches[3].query["type"], "1");
        assert_eq!(searches[3].query["arrival_id"], "SNN");
    }

    #[test]
    fn an_open_jaw_needs_two_cities_and_nights() {
        assert!(Destinations::new(vec!["DUB".into()], true, false, None).is_err());
        let failure = plan(&scan(open_jaw(false), "2026-09-04", "2026-09-04", None)).unwrap_err();
        assert!(failure.message.contains("--nights"));
    }

    #[test]
    fn straight_trips_are_round_with_nights_and_one_way_without() {
        let cities = || Destinations::new(vec!["LHR".into()], false, false, None).unwrap();
        let round = plan(&scan(cities(), "2026-09-04", "2026-09-04", Some(vec![7]))).unwrap();
        assert_eq!(round[0].query["type"], "1");
        assert_eq!(round[0].query["return_date"], "2026-09-11");
        assert_eq!(round[0].query["sort_by"], "2");
        let one_way = plan(&scan(cities(), "2026-09-04", "2026-09-04", None)).unwrap();
        assert_eq!(one_way[0].query["type"], "2");
        assert!(!one_way[0].query.contains_key("return_date"));
        assert_eq!(one_way[0].return_date, None);
    }

    #[test]
    fn the_plan_is_dates_by_nights_by_orientations() {
        let searches =
            plan(&scan(open_jaw(false), "2026-09-01", "2026-09-03", Some(vec![10, 11, 12])))
                .unwrap();
        assert_eq!(searches.len(), 3 * 3 * 2);
    }

    #[test]
    fn a_destination_is_required() {
        assert!(Destinations::new(Vec::new(), false, false, None).is_err());
    }
}
