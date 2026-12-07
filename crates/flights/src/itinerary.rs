//! A priced itinerary, read from SerpAPI's `best_flights` and `other_flights` into the shape
//! `flights` reports: camelCase fields, logos dropped, stops, airlines, and route worked out.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Number, Value};

use crate::failure::Failure;

/// One priced itinerary.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Itinerary {
    /// Whether Google Flights ranks it among the best flights; the others follow them.
    pub best: bool,
    /// The price in the search's currency; null when Google shows none.
    pub price: Option<Number>,
    /// Stops between the first departure and the last arrival.
    pub stops: usize,
    /// Minutes from the first departure to the last arrival.
    pub total_duration: Option<u64>,
    /// The operating airlines, in flight order, each once.
    pub airlines: Vec<String>,
    /// The first flight's departure airport code.
    pub from: Option<String>,
    /// The last flight's arrival airport code.
    pub to: Option<String>,
    pub flights: Vec<Flight>,
    pub layovers: Vec<Layover>,
    /// Google's label for the itinerary, such as `Round trip`.
    #[serde(rename = "type")]
    pub kind: Option<String>,
    /// Google's notes, such as `Checked baggage for a fee`.
    pub extensions: Vec<String>,
    pub carbon_emissions: Option<CarbonEmissions>,
    /// Repeat the search with `--departure-token <this>` for the return flights, or the next
    /// leg of a multi-city trip.
    pub departure_token: Option<String>,
    /// Search with `--booking-token <this>` for this itinerary's booking options.
    pub booking_token: Option<String>,
}

/// One flight of an itinerary.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Flight {
    pub airline: Option<String>,
    pub flight_number: Option<String>,
    pub departure: Option<Airport>,
    pub arrival: Option<Airport>,
    /// Minutes in the air.
    pub duration: Option<u64>,
    pub airplane: Option<String>,
    pub travel_class: Option<String>,
    pub legroom: Option<String>,
    pub overnight: bool,
    /// Whether the flight is often delayed by more than 30 minutes.
    pub often_delayed: bool,
    pub extensions: Vec<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Airport {
    /// The IATA code, such as `CDG`.
    pub id: Option<String>,
    pub name: Option<String>,
    /// Local time, `YYYY-MM-DD HH:MM`.
    pub time: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Layover {
    /// The IATA code of the layover airport.
    pub id: Option<String>,
    pub name: Option<String>,
    /// Minutes on the ground.
    pub duration: Option<u64>,
    pub overnight: bool,
}

/// Grams of CO2 per passenger.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CarbonEmissions {
    pub this_flight: Option<i64>,
    pub typical_for_this_route: Option<i64>,
    /// How this itinerary compares with the typical one, in percent.
    pub difference_percent: Option<i64>,
}

/// The itineraries of a SerpAPI Google Flights response, best first.
///
/// # Errors
///
/// `INTERNAL` when SerpAPI returns itineraries in a shape this version cannot read.
pub fn read(response: &Value) -> Result<Vec<Itinerary>, Failure> {
    let mut itineraries = Vec::new();
    for (key, best) in [("best_flights", true), ("other_flights", false)] {
        let Some(list) = response.get(key) else {
            continue;
        };
        let wire = Vec::<WireItinerary>::deserialize(list).map_err(|error| {
            Failure::internal(format!("SerpAPI returned `{key}` this version cannot read: {error}"))
                .suggest("Pass --raw to see SerpAPI's response as returned")
        })?;
        itineraries.extend(wire.into_iter().map(|itinerary| itinerary.into_itinerary(best)));
    }
    Ok(itineraries)
}

#[derive(Deserialize)]
struct WireItinerary {
    #[serde(default)]
    flights: Vec<WireFlight>,
    layovers: Option<Vec<WireLayover>>,
    total_duration: Option<u64>,
    carbon_emissions: Option<WireEmissions>,
    price: Option<Number>,
    #[serde(rename = "type")]
    kind: Option<String>,
    #[serde(default)]
    extensions: Vec<String>,
    departure_token: Option<String>,
    booking_token: Option<String>,
}

#[derive(Deserialize)]
struct WireFlight {
    departure_airport: Option<WireAirport>,
    arrival_airport: Option<WireAirport>,
    duration: Option<u64>,
    airplane: Option<String>,
    airline: Option<String>,
    travel_class: Option<String>,
    flight_number: Option<String>,
    legroom: Option<String>,
    #[serde(default)]
    extensions: Vec<String>,
    #[serde(default)]
    overnight: bool,
    #[serde(default)]
    often_delayed_by_over_30_min: bool,
}

#[derive(Deserialize)]
struct WireAirport {
    id: Option<String>,
    name: Option<String>,
    time: Option<String>,
}

#[derive(Deserialize)]
struct WireLayover {
    id: Option<String>,
    name: Option<String>,
    duration: Option<u64>,
    #[serde(default)]
    overnight: bool,
}

#[derive(Deserialize)]
struct WireEmissions {
    this_flight: Option<i64>,
    typical_for_this_route: Option<i64>,
    difference_percent: Option<i64>,
}

impl WireItinerary {
    fn into_itinerary(self, best: bool) -> Itinerary {
        // SerpAPI lists layovers for connecting itineraries; without them, count the gaps
        // between flights.
        let stops = self.layovers.as_ref().map_or(self.flights.len().saturating_sub(1), Vec::len);
        let mut airlines: Vec<String> = Vec::new();
        for airline in self.flights.iter().filter_map(|flight| flight.airline.as_ref()) {
            if !airlines.contains(airline) {
                airlines.push(airline.clone());
            }
        }
        let from =
            self.flights.first().and_then(|flight| flight.departure_airport.as_ref()?.id.clone());
        let to = self.flights.last().and_then(|flight| flight.arrival_airport.as_ref()?.id.clone());
        Itinerary {
            best,
            price: self.price,
            stops,
            total_duration: self.total_duration,
            airlines,
            from,
            to,
            flights: self.flights.into_iter().map(WireFlight::into_flight).collect(),
            layovers: self
                .layovers
                .unwrap_or_default()
                .into_iter()
                .map(|layover| Layover {
                    id: layover.id,
                    name: layover.name,
                    duration: layover.duration,
                    overnight: layover.overnight,
                })
                .collect(),
            kind: self.kind,
            extensions: self.extensions,
            carbon_emissions: self.carbon_emissions.map(|emissions| CarbonEmissions {
                this_flight: emissions.this_flight,
                typical_for_this_route: emissions.typical_for_this_route,
                difference_percent: emissions.difference_percent,
            }),
            departure_token: self.departure_token,
            booking_token: self.booking_token,
        }
    }
}

impl WireFlight {
    fn into_flight(self) -> Flight {
        let airport = |airport: WireAirport| Airport {
            id: airport.id,
            name: airport.name,
            time: airport.time,
        };
        Flight {
            airline: self.airline,
            flight_number: self.flight_number,
            departure: self.departure_airport.map(airport),
            arrival: self.arrival_airport.map(airport),
            duration: self.duration,
            airplane: self.airplane,
            travel_class: self.travel_class,
            legroom: self.legroom,
            overnight: self.overnight,
            often_delayed: self.often_delayed_by_over_30_min,
            extensions: self.extensions,
        }
    }
}

impl Itinerary {
    /// The price as a number to compare; `None` when Google shows none.
    pub fn price_value(&self) -> Option<f64> {
        self.price.as_ref().and_then(Number::as_f64)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_best_then_other_flights_and_works_out_the_route() {
        let response = json!({
            "best_flights": [{
                "price": 742,
                "total_duration": 900,
                "flights": [
                    { "airline": "United", "flight_number": "UA 1", "airline_logo": "x",
                      "departure_airport": { "id": "AUS", "time": "2027-03-10 07:00" },
                      "arrival_airport": { "id": "IAH" } },
                    { "airline": "United", "flight_number": "UA 2",
                      "departure_airport": { "id": "IAH" }, "arrival_airport": { "id": "LHR" },
                      "often_delayed_by_over_30_min": true }
                ],
                "layovers": [{ "id": "IAH", "duration": 90 }]
            }],
            "other_flights": [{ "price": 999, "flights": [{ "airline": "BA" }, { "airline": "AA" }] }]
        });
        let itineraries = read(&response).unwrap();
        assert_eq!(itineraries.len(), 2);
        let first = &itineraries[0];
        assert!(first.best);
        assert_eq!((first.from.as_deref(), first.to.as_deref()), (Some("AUS"), Some("LHR")));
        assert_eq!(first.stops, 1);
        assert_eq!(first.airlines, ["United"]);
        assert!(first.flights[1].often_delayed);
        let other = &itineraries[1];
        assert!(!other.best);
        assert_eq!(other.stops, 1, "without layovers, the gaps between flights");
        assert_eq!(other.airlines, ["BA", "AA"]);
    }

    #[test]
    fn a_response_without_flights_has_no_itineraries() {
        assert!(read(&json!({ "error": "no results" })).unwrap().is_empty());
    }

    #[test]
    fn an_unreadable_itinerary_is_a_defect_not_an_empty_result() {
        let failure = read(&json!({ "best_flights": [{ "total_duration": "long" }] })).unwrap_err();
        assert_eq!(failure.code, crate::failure::ErrorCode::Internal);
    }
}
