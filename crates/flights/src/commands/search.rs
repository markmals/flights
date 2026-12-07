//! `flights search`: one Google Flights search, with an argument for every documented SerpAPI
//! parameter.

use std::collections::BTreeMap;

use schemars::schema_for;

use crate::NAME;
use crate::failure::{ErrorCode, Failure};
use crate::invocation::Invocation;
use crate::query::{
    self, CABINS, Given, LEVERS, Query, RESPONSE_FORMATS, SORT_ORDERS, STOP_LIMITS, TRIP_TYPES,
};
use crate::registry::{
    ArgumentSpec, CommandSpec, DRY_RUN, Effect, Example, Requirement, ValueKind,
};
use crate::response::Response;
use crate::search_result::{SearchResult, SearchStatus};
use crate::serpapi::{self, API_KEY_VARIABLE, Client, ENDPOINT_VARIABLE, Endpoint, Reply};

const ROUTE: &str = "Route and trip";
const PASSENGERS: &str = "Passengers";
const FILTERS: &str = "Filters";
const LOCALIZATION: &str = "Localization";
const ADVANCED: &str = "Advanced";

const COUNT: ValueKind = ValueKind::Integer { min: 0, max: None };

pub const CLASS: ArgumentSpec =
    ArgumentSpec::option("class", ValueKind::Choice(CABINS), "Cabin; SerpAPI's default is economy")
        .group(FILTERS);

pub const MAX_STOPS: ArgumentSpec = ArgumentSpec::option(
    "max-stops",
    ValueKind::Choice(STOP_LIMITS),
    "Most stops: any, nonstop, 1 (one or fewer), or 2 (two or fewer)",
)
.group(FILTERS);

pub const MAX_PRICE: ArgumentSpec =
    ArgumentSpec::option("max-price", COUNT, "Highest ticket price, in --currency").group(FILTERS);

pub const INCLUDE_AIRLINES: ArgumentSpec = ArgumentSpec::option(
    "include-airlines",
    ValueKind::String,
    "Only these airlines or alliances: two-character IATA codes or STAR_ALLIANCE, SKYTEAM, \
     ONEWORLD, joined by commas",
)
.conflicts_with(&["exclude-airlines"])
.group(FILTERS);

pub const EXCLUDE_AIRLINES: ArgumentSpec = ArgumentSpec::option(
    "exclude-airlines",
    ValueKind::String,
    "Not these airlines or alliances, written as for --include-airlines",
)
.conflicts_with(&["include-airlines"])
.group(FILTERS);

pub const DEPART_TIMES: ArgumentSpec = ArgumentSpec::option(
    "depart-times",
    ValueKind::String,
    "Outbound time window by hour, 0 to 23: departure (4,18 departs from 4:00 to 18:59) or departure then \
     arrival (4,18,3,19)",
)
.group(FILTERS);

pub const CURRENCY: ArgumentSpec = ArgumentSpec::option(
    "currency",
    ValueKind::String,
    "Currency of prices, such as EUR; SerpAPI's default is USD",
)
.group(LOCALIZATION);

pub const COUNTRY: ArgumentSpec = ArgumentSpec::option(
    "gl",
    ValueKind::String,
    "Country to search from, two letters, such as us or fr",
)
.group(LOCALIZATION);

pub const LANGUAGE: ArgumentSpec =
    ArgumentSpec::option("hl", ValueKind::String, "Language of results, such as en or es-419")
        .group(LOCALIZATION);

const RAW: ArgumentSpec =
    ArgumentSpec::flag("raw", "Also return SerpAPI's response as returned, under `response`")
        .conflicts_with(&["serp-output"]);

const ARGUMENTS: &[ArgumentSpec] = &[
    ArgumentSpec::option(
        "from",
        ValueKind::String,
        "Departure airports or city kgmids (such as /m/0vzm); several joined by commas mean any \
         of them, such as CDG,ORY",
    )
    .group(ROUTE),
    ArgumentSpec::option(
        "to",
        ValueKind::String,
        "Arrival airports or city kgmids; several joined by commas mean any of them, such as \
         MXP,BGY,LIN",
    )
    .group(ROUTE),
    ArgumentSpec::option(
        "type",
        ValueKind::Choice(TRIP_TYPES),
        "Trip shape; SerpAPI's default is round. multi needs --leg",
    )
    .group(ROUTE),
    ArgumentSpec::option("depart", ValueKind::Date, "Outbound date").group(ROUTE),
    ArgumentSpec::option("return", ValueKind::Date, "Return date, for a round trip only")
        .group(ROUTE),
    ArgumentSpec::option(
        "leg",
        ValueKind::String,
        "One flight of a multi-city trip, FROM:TO:DATE[:TIMES], repeated in flight order; implies \
         --type multi. FROM and TO take several airports joined by commas",
    )
    .multiple()
    .group(ROUTE),
    ArgumentSpec::option("adults", COUNT, "Adults; SerpAPI's default is 1").group(PASSENGERS),
    ArgumentSpec::option("children", COUNT, "Children").group(PASSENGERS),
    ArgumentSpec::option("infants-in-seat", COUNT, "Infants in their own seat").group(PASSENGERS),
    ArgumentSpec::option("infants-on-lap", COUNT, "Infants on a lap").group(PASSENGERS),
    CLASS,
    MAX_STOPS,
    INCLUDE_AIRLINES,
    EXCLUDE_AIRLINES,
    ArgumentSpec::option("bags", COUNT, "Carry-on bags, at most one per seated passenger")
        .group(FILTERS),
    MAX_PRICE,
    DEPART_TIMES,
    ArgumentSpec::option(
        "return-times",
        ValueKind::String,
        "Return time window, for a round trip only, written as --depart-times",
    )
    .group(FILTERS),
    ArgumentSpec::flag("less-emissions", "Only flights with lower emissions").group(FILTERS),
    ArgumentSpec::option(
        "layover-duration",
        ValueKind::String,
        "Layover length window in minutes, shortest then longest, such as 90,330",
    )
    .group(FILTERS),
    ArgumentSpec::option(
        "exclude-conns",
        ValueKind::String,
        "Connecting airports to avoid, joined by commas, such as CDG,LHR",
    )
    .group(FILTERS),
    ArgumentSpec::option(
        "max-duration",
        ValueKind::Integer { min: 1, max: None },
        "Longest total trip, in minutes",
    )
    .group(FILTERS),
    ArgumentSpec::option(
        "sort",
        ValueKind::Choice(SORT_ORDERS),
        "Google's ordering of the results; SerpAPI's default is top",
    )
    .group(FILTERS),
    COUNTRY,
    LANGUAGE,
    CURRENCY,
    ArgumentSpec::flag(
        "show-hidden",
        "Include the results Google hides behind 'View more flights'",
    )
    .group(ADVANCED),
    ArgumentSpec::flag("deep", "Deep search: the same results as the browser, more slowly")
        .group(ADVANCED),
    ArgumentSpec::flag(
        "exclude-basic",
        "Leave out basic economy; US domestic flights with --gl us and economy only",
    )
    .group(ADVANCED),
    ArgumentSpec::option(
        "selected-flights-json",
        ValueKind::Text,
        "Pin an exact itinerary, segment by segment: SerpAPI's selected_flights_json, as text, \
         @<file>, or - for stdin",
    )
    .conflicts_with(&["departure-token", "booking-token", "leg"])
    .group(ADVANCED),
    ArgumentSpec::option(
        "departure-token",
        ValueKind::String,
        "An itinerary's departureToken: with the same search arguments, returns its return \
         flights or the next leg",
    )
    .conflicts_with(&["booking-token"])
    .group(ADVANCED),
    ArgumentSpec::option(
        "booking-token",
        ValueKind::String,
        "An itinerary's bookingToken: returns its booking options under bookingOptions",
    )
    .conflicts_with(&["departure-token"])
    .group(ADVANCED),
    ArgumentSpec::flag(
        "no-cache",
        "Always search afresh, which always costs a credit, instead of SerpAPI's free one-hour \
         cache",
    )
    .conflicts_with(&["async"])
    .group(ADVANCED),
    ArgumentSpec::flag(
        "async",
        "Return at once with status pending; read the result later with `flights archive get`",
    )
    .conflicts_with(&["no-cache"])
    .group(ADVANCED),
    ArgumentSpec::flag("zero-trace", "SerpAPI Enterprise only: keep no record of the search")
        .group(ADVANCED),
    ArgumentSpec::option(
        "serp-output",
        ValueKind::Choice(RESPONSE_FORMATS),
        "SerpAPI's response format: json (read into itineraries), or html or md, returned \
         under `body`",
    )
    .group(ADVANCED),
    ArgumentSpec::option(
        "json-restrictor",
        ValueKind::String,
        "Trim SerpAPI's response to these fields (SerpAPI's json_restrictor); see it with --raw",
    )
    .group(ADVANCED),
    RAW,
    DRY_RUN,
];

/// The errors of every command that sends a search.
pub const SEARCH_ERRORS: &[ErrorCode] = &[
    ErrorCode::InvalidArgument,
    ErrorCode::Unauthenticated,
    ErrorCode::PreconditionFailed,
    ErrorCode::Unavailable,
];

pub static COMMANDS: &[CommandSpec] = &[CommandSpec {
    id: "search",
    path: &["search"],
    summary: "Search Google Flights once: a route and dates, with every SerpAPI option",
    description: "Sends one SerpAPI Google Flights search and returns its `itineraries`, Google's \
        best flights first (`best`), each with its price, stops, duration, airlines, flights, \
        layovers, and the tokens that continue it: repeat the same search with \
        --departure-token for the return flights or the next leg, or search with \
        --booking-token for booking options. A round trip (the default --type) needs --depart \
        and --return; --type oneway needs --depart; a multi-city trip takes one --leg per \
        flight instead. Several airports joined by commas mean any of them. The arguments are \
        checked against SerpAPI's documented rules before anything is sent. A search costs one \
        SerpAPI credit, unless SerpAPI answers it from its one-hour cache, which is free; a \
        rejected request costs nothing. No flights is a completed search with a `notice`, not \
        an error. With --async the result has status `pending` and a `searchId` to read later \
        with `flights archive get`. --dry-run returns the exact `request` and sends nothing. To \
        search many dates or open-jaw cities at once, use `flights scan`.",
    arguments: ARGUMENTS,
    effect: Effect::Spends(
        "one SerpAPI search credit, unless SerpAPI answers from its one-hour cache",
    ),
    requires: &[Requirement::Network, Requirement::Credentials],
    dry_run: true,
    idempotent: false,
    csv: true,
    errors: SEARCH_ERRORS,
    examples: &[
        Example {
            summary: "Preview a nonstop round trip, cheapest first, sending nothing",
            args: &[
                "search",
                "--from",
                "AUS",
                "--to",
                "LHR",
                "--depart",
                "2027-03-10",
                "--return",
                "2027-03-20",
                "--max-stops",
                "nonstop",
                "--sort",
                "price",
                "--dry-run",
            ],
        },
        Example {
            summary: "Search the nonstop round trip",
            args: &[
                "search",
                "--from",
                "AUS",
                "--to",
                "LHR",
                "--depart",
                "2027-03-10",
                "--return",
                "2027-03-20",
                "--max-stops",
                "nonstop",
                "--sort",
                "price",
            ],
        },
        Example {
            summary: "Fly into any of Milan's three airports",
            args: &[
                "search",
                "--from",
                "AUS",
                "--to",
                "MXP,BGY,LIN",
                "--depart",
                "2027-03-10",
                "--return",
                "2027-03-20",
            ],
        },
        Example {
            summary: "An open jaw as a multi-city trip: into Paris, home from Tokyo",
            args: &["search", "--leg", "AUS:CDG:2027-03-10", "--leg", "NRT:AUS:2027-03-24"],
        },
        Example {
            summary: "Business class for two, avoiding a connection, under a price",
            args: &[
                "search",
                "--from",
                "AUS",
                "--to",
                "NRT",
                "--depart",
                "2027-03-10",
                "--return",
                "2027-03-24",
                "--class",
                "business",
                "--adults",
                "2",
                "--exclude-conns",
                "LAX",
                "--max-price",
                "4000",
            ],
        },
    ],
    synonyms: &[
        "find", "flight", "flights", "fare", "fares", "price", "ticket", "airfare", "trip", "book",
        "route", "nonstop", "multi", "city",
    ],
    output_schema: || schema_for!(SearchResult),
    run: search,
}];

fn search(invocation: &Invocation) -> Result<Response, Failure> {
    let query = query::build(&given(invocation)?, &invocation.strings("leg"))?;
    let request = request(&query);
    Endpoint::resolve(std::env::var_os(ENDPOINT_VARIABLE))?;
    if invocation.dry_run() {
        return Ok(Response::with_rows(&SearchResult::dry_run(request, caveats(&query))));
    }
    let result = match Client::from_environment()?.search(&query)? {
        Reply::Text(body) => SearchResult::page(request, body),
        Reply::Json(response) => {
            SearchResult::from_response(response, Some(request), invocation.flag("raw"))?
        }
    };
    if result.status == SearchStatus::Failed {
        return Err(Failure::unavailable(format!(
            "SerpAPI could not finish the search: {}",
            result.notice.as_deref().unwrap_or("no reason given")
        )));
    }
    Ok(Response::with_rows(&result))
}

/// The arguments given that set a SerpAPI parameter.
fn given(invocation: &Invocation) -> Result<Given, Failure> {
    let mut given = Given::new();
    for lever in LEVERS {
        let text =
            invocation.spec.arguments.iter().any(|argument| {
                argument.name == lever.argument && argument.value == ValueKind::Text
            });
        let value =
            if text { invocation.text(lever.argument)? } else { invocation.given(lever.argument) };
        if let Some(value) = value {
            given.insert(lever.argument, value);
        }
    }
    Ok(given)
}

/// The parameters as the result reports them.
pub fn request(query: &Query) -> BTreeMap<String, String> {
    query.iter().map(|(name, value)| ((*name).to_string(), value.clone())).collect()
}

fn caveats(query: &Query) -> Vec<String> {
    let mut caveats = vec![
        "Nothing was sent, so SerpAPI may still reject the parameters; a rejected request costs \
         no credit."
            .to_string(),
    ];
    caveats.push(if query.contains_key("no_cache") {
        "--no-cache makes the real search cost one credit even when SerpAPI has it cached."
            .to_string()
    } else {
        "The real search costs one credit, unless SerpAPI answers it from its one-hour cache, \
         which is free."
            .to_string()
    });
    if query.contains_key("async") {
        caveats.push(format!(
            "--async returns at once with status pending; read the result with `{NAME} archive \
             get <searchId>`."
        ));
    }
    if serpapi::api_key(std::env::var_os(API_KEY_VARIABLE)).is_none() {
        caveats.push(format!(
            "{API_KEY_VARIABLE} is not set, so the real search fails with UNAUTHENTICATED."
        ));
    }
    caveats
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_lever_is_an_argument_and_every_argument_a_lever() {
        let levers: Vec<&str> = LEVERS.iter().map(|lever| lever.argument).collect();
        let own = ["leg", "raw", "dry-run"];
        for argument in ARGUMENTS {
            assert_eq!(
                levers.contains(&argument.name),
                !own.contains(&argument.name),
                "--{} and the levers disagree",
                argument.name
            );
        }
        for lever in levers {
            assert!(ARGUMENTS.iter().any(|argument| argument.name == lever), "no --{lever}");
        }
    }

    #[test]
    fn coded_levers_offer_exactly_their_codes_choices() {
        for lever in LEVERS {
            let query::Encoding::Code { choices, .. } = lever.encoding else {
                continue;
            };
            let argument =
                ARGUMENTS.iter().find(|argument| argument.name == lever.argument).unwrap();
            assert!(argument.value == ValueKind::Choice(choices), "--{}", lever.argument);
        }
    }
}
