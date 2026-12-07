//! The SerpAPI Google Flights request: which argument sets which documented parameter, and the
//! rules SerpAPI documents between parameters, checked before a request is spent.
//!
//! Parameters: <https://serpapi.com/google-flights-api>.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::json;

use crate::dates;
use crate::failure::Failure;

/// SerpAPI parameters by name, without `engine` and `api_key`, which the client adds.
pub type Query = BTreeMap<&'static str, String>;

/// The arguments given on the command line, by argument name; a set flag is present.
pub type Given = BTreeMap<&'static str, String>;

/// `--type`, coded 1 to 3.
pub const TRIP_TYPES: &[&str] = &["round", "oneway", "multi"];
/// `--class`, coded 1 to 4.
pub const CABINS: &[&str] = &["economy", "premium", "business", "first"];
/// `--max-stops`, coded 0 to 3: SerpAPI's `stops` is a ceiling, "this many or fewer".
pub const STOP_LIMITS: &[&str] = &["any", "nonstop", "1", "2"];
/// `--sort`, coded 1 to 6.
pub const SORT_ORDERS: &[&str] = &["top", "price", "departure", "arrival", "duration", "emissions"];
/// `--serp-output`, sent as written.
pub const RESPONSE_FORMATS: &[&str] = &["json", "html", "md"];

/// How an argument's value becomes a parameter's.
pub enum Encoding {
    /// The value as written.
    Verbatim,
    /// A flag: this value when it is set.
    Set(&'static str),
    /// A choice: its position among `choices`, counted from `first`.
    Code { choices: &'static [&'static str], first: usize },
}

/// One documented request parameter and the argument that sets it.
pub struct Lever {
    pub argument: &'static str,
    pub parameter: &'static str,
    pub encoding: Encoding,
}

const fn verbatim(argument: &'static str, parameter: &'static str) -> Lever {
    Lever { argument, parameter, encoding: Encoding::Verbatim }
}

const fn set(argument: &'static str, parameter: &'static str, value: &'static str) -> Lever {
    Lever { argument, parameter, encoding: Encoding::Set(value) }
}

const fn code(
    argument: &'static str,
    parameter: &'static str,
    choices: &'static [&'static str],
    first: usize,
) -> Lever {
    Lever { argument, parameter, encoding: Encoding::Code { choices, first } }
}

/// Every documented request parameter but `multi_city_json`, which `--leg` builds.
pub const LEVERS: &[Lever] = &[
    verbatim("from", "departure_id"),
    verbatim("to", "arrival_id"),
    code("type", "type", TRIP_TYPES, 1),
    verbatim("depart", "outbound_date"),
    verbatim("return", "return_date"),
    verbatim("adults", "adults"),
    verbatim("children", "children"),
    verbatim("infants-in-seat", "infants_in_seat"),
    verbatim("infants-on-lap", "infants_on_lap"),
    code("class", "travel_class", CABINS, 1),
    code("max-stops", "stops", STOP_LIMITS, 0),
    verbatim("include-airlines", "include_airlines"),
    verbatim("exclude-airlines", "exclude_airlines"),
    verbatim("bags", "bags"),
    verbatim("max-price", "max_price"),
    verbatim("depart-times", "outbound_times"),
    verbatim("return-times", "return_times"),
    set("less-emissions", "emissions", "1"),
    verbatim("layover-duration", "layover_duration"),
    verbatim("exclude-conns", "exclude_conns"),
    verbatim("max-duration", "max_duration"),
    code("sort", "sort_by", SORT_ORDERS, 1),
    verbatim("gl", "gl"),
    verbatim("hl", "hl"),
    verbatim("currency", "currency"),
    set("show-hidden", "show_hidden", "true"),
    set("deep", "deep_search", "true"),
    set("exclude-basic", "exclude_basic", "true"),
    verbatim("selected-flights-json", "selected_flights_json"),
    verbatim("departure-token", "departure_token"),
    verbatim("booking-token", "booking_token"),
    set("no-cache", "no_cache", "true"),
    set("async", "async", "true"),
    set("zero-trace", "zero_trace", "true"),
    verbatim("serp-output", "output"),
    verbatim("json-restrictor", "json_restrictor"),
];

/// The parameters the given arguments set, before the rules between them are checked.
///
/// # Errors
///
/// `INVALID_ARGUMENT` for a choice outside its list, which the parser already rejects.
pub fn encode(given: &Given) -> Result<Query, Failure> {
    let mut query = Query::new();
    for lever in LEVERS {
        let Some(value) = given.get(lever.argument) else {
            continue;
        };
        let value = match lever.encoding {
            Encoding::Verbatim => value.clone(),
            Encoding::Set(set) => set.to_string(),
            Encoding::Code { choices, first } => {
                let position =
                    choices.iter().position(|choice| choice == value).ok_or_else(|| {
                        Failure::invalid_argument(format!(
                            "--{} must be one of {}",
                            lever.argument,
                            choices.join(", ")
                        ))
                        .with_details(json!({
                            "argument": lever.argument,
                            "value": value,
                            "acceptedValues": choices,
                        }))
                    })?;
                (first + position).to_string()
            }
        };
        query.insert(lever.parameter, value);
    }
    check_hours("depart-times", query.get("outbound_times"))?;
    check_hours("return-times", query.get("return_times"))?;
    check_layover(query.get("layover_duration"))?;
    Ok(query)
}

/// The whole request for `flights search`: the given arguments, the multi-city `legs`, and the
/// documented rules between them.
///
/// # Errors
///
/// `INVALID_ARGUMENT` naming the argument when a value is malformed or the arguments contradict
/// each other.
pub fn build(given: &Given, legs: &[String]) -> Result<Query, Failure> {
    let mut query = encode(given)?;
    if !legs.is_empty() {
        if query.get("type").is_some_and(|code| code != "3") {
            return Err(conflict("leg", "--leg is only valid with --type multi"));
        }
        let legs: Vec<Leg> = legs.iter().map(|leg| Leg::parse(leg)).collect::<Result<_, _>>()?;
        let encoded = serde_json::to_string(&legs)
            .map_err(|error| Failure::internal(format!("cannot encode --leg: {error}")))?;
        query.insert("multi_city_json", encoded);
        query.insert("type", "3".to_string());
    }
    if query.get("type").is_some_and(|code| code == "3") {
        if legs.is_empty() {
            return Err(conflict(
                "leg",
                "--type multi needs at least one --leg FROM:TO:DATE, one per flight",
            ));
        }
        if query.contains_key("outbound_date") {
            return Err(conflict(
                "depart",
                "--depart is not used for a multi-city trip: each --leg carries its date",
            ));
        }
    }
    if query.get("type").is_some_and(|code| code != "1") {
        if query.contains_key("return_date") {
            return Err(conflict("return", "--return is only valid for a round trip"));
        }
        if query.contains_key("return_times") {
            return Err(conflict("return-times", "--return-times is only valid for a round trip"));
        }
    }
    Ok(query)
}

fn conflict(argument: &str, message: &str) -> Failure {
    Failure::invalid_argument(message)
        .with_details(json!({ "argument": argument }))
        .suggest("flights schema search")
}

/// One flight of a multi-city trip, as `multi_city_json` holds it.
#[derive(Debug, PartialEq, Serialize)]
pub struct Leg {
    pub departure_id: String,
    pub arrival_id: String,
    pub date: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub times: Option<String>,
}

impl Leg {
    /// Reads `FROM:TO:DATE[:TIMES]`. FROM and TO may list several airports joined by commas.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` when a field is missing or the date or times are malformed.
    pub fn parse(text: &str) -> Result<Leg, Failure> {
        let malformed = |reason: &str| {
            Failure::invalid_argument(format!(
                "--leg `{text}` {reason}; write FROM:TO:DATE[:TIMES], such as AUS:CDG:2027-03-10"
            ))
            .with_details(json!({ "argument": "leg", "value": text }))
        };
        let fields: Vec<&str> = text.split(':').collect();
        let (from, to, date, times) = match fields.as_slice() {
            [from, to, date] => (*from, *to, *date, None),
            [from, to, date, times] => (*from, *to, *date, Some(*times)),
            _ => return Err(malformed("does not have three or four fields")),
        };
        if from.is_empty() || to.is_empty() {
            return Err(malformed("has an empty airport"));
        }
        if dates::parse(date).is_none() {
            return Err(malformed("has no valid YYYY-MM-DD date"));
        }
        if let Some(times) = times {
            check_hours("leg", Some(&times.to_string()))?;
        }
        Ok(Leg {
            departure_id: from.to_string(),
            arrival_id: to.to_string(),
            date: date.to_string(),
            times: times.map(str::to_string),
        })
    }
}

/// A time window is two hours (departure) or four (departure and arrival), each 0 to 23.
fn check_hours(argument: &str, window: Option<&String>) -> Result<(), Failure> {
    let Some(window) = window else {
        return Ok(());
    };
    let hours: Vec<Option<u8>> =
        window.split(',').map(|hour| hour.trim().parse().ok().filter(|hour| *hour <= 23)).collect();
    if matches!(hours.len(), 2 | 4) && hours.iter().all(Option::is_some) {
        return Ok(());
    }
    Err(Failure::invalid_argument(format!(
        "--{argument} `{window}` is not a time window: write two hours (departure) or four \
         (departure, then arrival), each 0 to 23, such as 6,18 or 6,18,8,23"
    ))
    .with_details(json!({ "argument": argument, "value": window })))
}

/// A layover window is two minute counts, shortest then longest.
fn check_layover(window: Option<&String>) -> Result<(), Failure> {
    let Some(window) = window else {
        return Ok(());
    };
    let minutes: Vec<Option<u32>> =
        window.split(',').map(|value| value.trim().parse().ok()).collect();
    if let [Some(shortest), Some(longest)] = minutes.as_slice()
        && shortest <= longest
    {
        return Ok(());
    }
    Err(Failure::invalid_argument(format!(
        "--layover-duration `{window}` is not a window: write the shortest and longest layover \
         in minutes, such as 90,330"
    ))
    .with_details(json!({ "argument": "layover-duration", "value": window })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::failure::ErrorCode;

    fn given(pairs: &[(&'static str, &str)]) -> Given {
        pairs.iter().map(|(name, value)| (*name, (*value).to_string())).collect()
    }

    fn rejected(pairs: &[(&'static str, &str)], legs: &[&str]) -> Failure {
        let legs: Vec<String> = legs.iter().map(|leg| (*leg).to_string()).collect();
        let failure = build(&given(pairs), &legs).expect_err("the arguments are rejected");
        assert_eq!(failure.code, ErrorCode::InvalidArgument);
        failure
    }

    #[test]
    fn maps_choices_numbers_and_flags_to_serpapi_codes() {
        let query = build(
            &given(&[
                ("from", "AUS"),
                ("to", "LHR"),
                ("type", "round"),
                ("depart", "2027-03-10"),
                ("return", "2027-03-20"),
                ("class", "business"),
                ("max-stops", "nonstop"),
                ("adults", "2"),
                ("less-emissions", "true"),
                ("deep", "true"),
                ("sort", "price"),
            ]),
            &[],
        )
        .unwrap();
        let expected: Query = [
            ("departure_id", "AUS"),
            ("arrival_id", "LHR"),
            ("type", "1"),
            ("outbound_date", "2027-03-10"),
            ("return_date", "2027-03-20"),
            ("travel_class", "3"),
            ("stops", "1"),
            ("adults", "2"),
            ("emissions", "1"),
            ("deep_search", "true"),
            ("sort_by", "2"),
        ]
        .into_iter()
        .map(|(parameter, value)| (parameter, value.to_string()))
        .collect();
        assert_eq!(query, expected);
    }

    #[test]
    fn stop_limits_are_ceilings_from_zero() {
        for (limit, code) in [("any", "0"), ("nonstop", "1"), ("1", "2"), ("2", "3")] {
            assert_eq!(build(&given(&[("max-stops", limit)]), &[]).unwrap()["stops"], code);
        }
    }

    #[test]
    fn legs_become_multi_city_json_and_imply_a_multi_city_trip() {
        let legs = ["AUS:CDG:2027-03-10".to_string(), "NRT:AUS:2027-03-24:8,18".to_string()];
        let query = build(&Given::new(), &legs).unwrap();
        assert_eq!(query["type"], "3");
        assert_eq!(
            query["multi_city_json"],
            r#"[{"departure_id":"AUS","arrival_id":"CDG","date":"2027-03-10"},{"departure_id":"NRT","arrival_id":"AUS","date":"2027-03-24","times":"8,18"}]"#
        );
    }

    #[test]
    fn a_leg_may_name_several_airports() {
        let leg = Leg::parse("NRT:LAX,SEA:2027-03-24").unwrap();
        assert_eq!(leg.arrival_id, "LAX,SEA");
    }

    #[test]
    fn rejects_malformed_legs() {
        for leg in ["AUS:CDG", "AUS::2027-03-10", "AUS:CDG:2027-13-01", "AUS:CDG:2027-03-10:25,3"] {
            assert_eq!(rejected(&[], &[leg]).details["argument"], "leg", "{leg}");
        }
    }

    #[test]
    fn enforces_the_documented_trip_type_rules() {
        let leg = "AUS:CDG:2027-03-10";
        assert_eq!(rejected(&[("type", "round")], &[leg]).details["argument"], "leg");
        assert_eq!(rejected(&[("type", "multi")], &[]).details["argument"], "leg");
        assert_eq!(
            rejected(&[("type", "oneway"), ("return", "2027-03-20")], &[]).details["argument"],
            "return"
        );
        assert_eq!(rejected(&[("return", "2027-03-20")], &[leg]).details["argument"], "return");
        assert_eq!(
            rejected(&[("type", "oneway"), ("return-times", "4,18")], &[]).details["argument"],
            "return-times"
        );
        assert_eq!(rejected(&[("depart", "2027-03-01")], &[leg]).details["argument"], "depart");
    }

    #[test]
    fn checks_time_and_layover_windows() {
        for window in ["4,18", "0,23,3,19"] {
            build(&given(&[("depart-times", window)]), &[]).unwrap();
        }
        for window in ["4", "4,18,3", "4,24", "a,b"] {
            assert_eq!(
                rejected(&[("depart-times", window)], &[]).details["argument"],
                "depart-times"
            );
        }
        build(&given(&[("layover-duration", "90,330")]), &[]).unwrap();
        for window in ["330,90", "90", "x,1"] {
            rejected(&[("layover-duration", window)], &[]);
        }
    }

    #[test]
    fn every_lever_sets_its_own_parameter() {
        let mut parameters: Vec<&str> = LEVERS.iter().map(|lever| lever.parameter).collect();
        parameters.sort_unstable();
        parameters.dedup();
        assert_eq!(parameters.len(), LEVERS.len());
    }
}
