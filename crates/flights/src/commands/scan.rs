//! `flights scan`: the best trip across a date window and open-jaw cities, under a credit
//! budget.

use std::io::{IsTerminal, Write};

use schemars::schema_for;
use serde_json::json;

use crate::NAME;
use crate::commands::search::{
    CLASS, COUNTRY, CURRENCY, DEPART_TIMES, EXCLUDE_AIRLINES, INCLUDE_AIRLINES, LANGUAGE,
    MAX_PRICE, MAX_STOPS, SEARCH_ERRORS,
};
use crate::dates;
use crate::failure::{ErrorCode, Failure};
use crate::invocation::Invocation;
use crate::query::{self, Given};
use crate::registry::{
    ArgumentSpec, CommandSpec, DRY_RUN, Effect, Example, Requirement, ValueKind,
};
use crate::response::Response;
use crate::scan::plan::{self, Destinations, Scan};
use crate::scan::rank::{self, Filters, Ranking, SORT_KEYS, SortKey};
use crate::scan::report::{PlanSummary, ScanFailure, ScanResult, ScanStatus};
use crate::scan::run;
use crate::scan::window::{self, WEEKDAYS, Window};
use crate::serpapi::{self, API_KEY_VARIABLE, Client, ENDPOINT_VARIABLE, Endpoint};

const ROUTE: &str = "Route";
const DATES: &str = "Dates";
const AFTER: &str = "Filters applied locally";
const RUN: &str = "Run and rank";

/// The server-side filters a scan shares with `flights search`, passed to every search.
const SHARED: &[&str] = &[
    "max-price",
    "max-stops",
    "class",
    "include-airlines",
    "exclude-airlines",
    "depart-times",
    "currency",
    "gl",
    "hl",
];

const ARGUMENTS: &[ArgumentSpec] = &[
    ArgumentSpec::option(
        "home",
        ValueKind::String,
        "Home airports; several joined by commas mean any of them, such as AUS or JFK,EWR",
    )
    .required()
    .group(ROUTE),
    ArgumentSpec::option(
        "cities",
        ValueKind::String,
        "Destination airports or city kgmids: a straight trip to each, or with --open-jaw the two \
         ends of an open jaw",
    )
    .delimited(',')
    .group(ROUTE),
    ArgumentSpec::flag(
        "open-jaw",
        "With two --cities, fly into one and home from the other, searching both ways round",
    )
    .requires(&["cities"])
    .group(ROUTE),
    ArgumentSpec::flag(
        "baseline",
        "With --open-jaw, also search the straight round trip to each city, for comparison",
    )
    .requires(&["open-jaw"])
    .group(ROUTE),
    ArgumentSpec::option("into", ValueKind::String, "A fixed open jaw: always fly into this city")
        .requires(&["out-of"])
        .conflicts_with(&["cities", "open-jaw"])
        .group(ROUTE),
    ArgumentSpec::option(
        "out-of",
        ValueKind::String,
        "A fixed open jaw: always fly home from this city",
    )
    .requires(&["into"])
    .conflicts_with(&["cities", "open-jaw"])
    .group(ROUTE),
    ArgumentSpec::option(
        "months",
        ValueKind::String,
        "Outbound window by month, YYYY-MM or YYYY-MM..YYYY-MM, such as 2027-03..2027-05",
    )
    .conflicts_with(&["from-date", "to-date"])
    .group(DATES),
    ArgumentSpec::option("from-date", ValueKind::Date, "First outbound date of the window")
        .requires(&["to-date"])
        .group(DATES),
    ArgumentSpec::option("to-date", ValueKind::Date, "Last outbound date of the window")
        .requires(&["from-date"])
        .group(DATES),
    ArgumentSpec::option(
        "nights",
        ValueKind::String,
        "Trip length in nights, N or LO-HI such as 10-14; without it, the scan is one way",
    )
    .group(DATES),
    ArgumentSpec::option(
        "dow",
        ValueKind::Choice(WEEKDAYS),
        "Only outbound dates on these weekdays",
    )
    .delimited(',')
    .group(DATES),
    DEPART_TIMES,
    MAX_PRICE,
    MAX_STOPS,
    CLASS,
    INCLUDE_AIRLINES,
    EXCLUDE_AIRLINES,
    CURRENCY,
    COUNTRY,
    LANGUAGE,
    ArgumentSpec::option(
        "exact-stops",
        ValueKind::Integer { min: 0, max: None },
        "Exactly this many stops; --max-stops is only a ceiling",
    )
    .group(AFTER),
    ArgumentSpec::option(
        "max-total-duration",
        ValueKind::Integer { min: 1, max: None },
        "Longest trip from first departure to last arrival, in minutes",
    )
    .group(AFTER),
    ArgumentSpec::option(
        "max-layover",
        ValueKind::Integer { min: 0, max: None },
        "Longest single layover, in minutes",
    )
    .group(AFTER),
    ArgumentSpec::option(
        "max-credits",
        ValueKind::Integer { min: 1, max: None },
        "Refuse a plan of more searches than this",
    )
    .default("300")
    .group(RUN),
    ArgumentSpec::option(
        "concurrency",
        ValueKind::Integer { min: 1, max: Some(32) },
        "Searches in flight at once",
    )
    .default("6")
    .group(RUN),
    ArgumentSpec::option("sort", ValueKind::Choice(SORT_KEYS), "Rank by price, duration, or stops")
        .default("price")
        .group(RUN),
    ArgumentSpec::option(
        "top",
        ValueKind::Integer { min: 0, max: None },
        "Keep only the best this many; `matches` still counts them all",
    )
    .group(RUN),
    ArgumentSpec::flag("per-date", "Keep only the cheapest itinerary of each outbound date")
        .group(RUN),
    DRY_RUN,
];

pub static COMMANDS: &[CommandSpec] = &[CommandSpec {
    id: "scan",
    path: &["scan"],
    summary: "Find the best trip across a date window and open-jaw cities, under a credit budget",
    description: "SerpAPI searches one date at a time, so a scan sends one search per outbound \
        date in the window (--months, or --from-date and --to-date, optionally only on --dow \
        weekdays), per trip length (--nights; without it, one-way trips), per orientation. \
        Orientations are each of --cities as a straight trip; with --open-jaw and two cities, \
        into each and home from the other, as multi-city trips (--baseline adds the straight \
        round trips); or the fixed open jaw --into and --out-of. Every search shares the \
        server-side filters and asks for the cheapest first. A scan refuses a plan of more \
        searches than --max-credits (default 300); each search costs at most one credit, and \
        repeats within an hour are free. Found itineraries pass the local filters SerpAPI lacks \
        (--exact-stops, --max-total-duration, --max-layover, and --max-price again), lose \
        duplicates, and are ranked by --sort; --top and --per-date keep fewer, and `matches` \
        counts all that passed. A search that fails is skipped and listed under `failures`, with \
        status `partial`; a refused key or an account out of searches stops the scan, and \
        `notRun` counts what was not sent. When every search fails, the scan fails with the \
        first error. --dry-run returns the plan, every planned trip included, and sends nothing.",
    arguments: ARGUMENTS,
    effect: Effect::Spends(
        "one SerpAPI search credit per planned search, at most --max-credits; cached repeats are \
         free",
    ),
    requires: &[Requirement::Network, Requirement::Credentials],
    dry_run: true,
    idempotent: false,
    csv: true,
    errors: SEARCH_ERRORS,
    examples: &[
        Example {
            summary: "Preview an open jaw into Ireland over three months, sending nothing",
            args: &[
                "scan",
                "--home",
                "AUS",
                "--cities",
                "DUB,SNN",
                "--open-jaw",
                "--months",
                "2027-03..2027-05",
                "--nights",
                "10-14",
                "--dow",
                "fri,sat",
                "--max-stops",
                "1",
                "--max-price",
                "900",
                "--top",
                "20",
                "--dry-run",
            ],
        },
        Example {
            summary: "Scan the open jaw over two weekend departures",
            args: &[
                "scan",
                "--home",
                "AUS",
                "--cities",
                "DUB,SNN",
                "--open-jaw",
                "--from-date",
                "2027-03-05",
                "--to-date",
                "2027-03-06",
                "--nights",
                "10",
                "--max-stops",
                "1",
                "--top",
                "5",
            ],
        },
        Example {
            summary: "The cheapest one-way flight to London or Paris on each Friday in March",
            args: &[
                "scan",
                "--home",
                "AUS",
                "--cities",
                "LHR,CDG",
                "--months",
                "2027-03",
                "--dow",
                "fri",
                "--per-date",
            ],
        },
    ],
    synonyms: &[
        "cheapest", "months", "range", "flexible", "window", "weekend", "open", "jaw", "multiple",
        "dates", "budget", "compare", "best",
    ],
    output_schema: || schema_for!(ScanResult),
    run: scan,
}];

fn scan(invocation: &Invocation) -> Result<Response, Failure> {
    let scan = read_scan(invocation)?;
    let searches = plan::plan(&scan)?;
    let max_credits = invocation.integer("max-credits").unwrap_or(300);
    let summary = PlanSummary::new(&scan, &searches, max_credits, invocation.dry_run());
    if u64::try_from(searches.len()).unwrap_or(u64::MAX) > max_credits {
        return Err(over_budget(&summary));
    }
    Endpoint::resolve(std::env::var_os(ENDPOINT_VARIABLE))?;
    let currency = invocation.string("currency").unwrap_or_else(|| "USD".to_string());
    if invocation.dry_run() {
        let result = ScanResult {
            caveats: caveats(),
            ..ScanResult::new(ScanStatus::DryRun, summary, currency)
        };
        return Ok(Response::with_rows(&result));
    }
    if searches.is_empty() {
        let result = ScanResult::new(ScanStatus::Completed, summary, currency);
        return Ok(Response::with_rows(&result)
            .warn("the plan has no searches: no outbound date in the window is on --dow"));
    }

    let client = Client::from_environment()?;
    let concurrency = invocation.integer("concurrency").and_then(|n| usize::try_from(n).ok());
    let outcome = run::run(&client, &searches, concurrency.unwrap_or(6), &progress);
    if outcome.failures.len() == outcome.sent {
        return Err(every_search_failed(outcome.failures, searches.len()));
    }

    let (matches, items) = rank::rank(outcome.hits, &read_ranking(invocation));
    let failures: Vec<ScanFailure> = outcome
        .failures
        .into_iter()
        .map(|(index, failure)| ScanFailure::new(&searches[index], failure))
        .collect();
    let partial = !failures.is_empty() || outcome.not_run > 0;
    let status = if partial { ScanStatus::Partial } else { ScanStatus::Completed };
    let result = ScanResult {
        sent: outcome.sent,
        matches,
        items,
        failures,
        not_run: outcome.not_run,
        ..ScanResult::new(status, summary, currency)
    };
    let response = Response::with_rows(&result);
    if !partial {
        return Ok(response);
    }
    let mut warning = format!(
        "{} of {} searches failed; `failures` lists them",
        result.failures.len(),
        result.sent
    );
    if result.not_run > 0 {
        warning.push_str(&format!(", and {} were not sent", result.not_run));
    }
    Ok(response.warn(warning))
}

fn read_scan(invocation: &Invocation) -> Result<Scan, Failure> {
    let fixed = invocation.string("into").zip(invocation.string("out-of"));
    let destinations = Destinations::new(
        invocation.strings("cities"),
        invocation.flag("open-jaw"),
        invocation.flag("baseline"),
        fixed,
    )?;
    let weekdays =
        invocation.strings("dow").iter().filter_map(|day| window::weekday(day)).collect();
    let nights = invocation.string("nights").map(|nights| window::nights(&nights)).transpose()?;
    let shared: Given = SHARED
        .iter()
        .filter_map(|name| invocation.given(name).map(|value| (*name, value)))
        .collect();
    Ok(Scan {
        home: invocation.string("home").unwrap_or_default(),
        destinations,
        window: read_window(invocation)?,
        weekdays,
        nights,
        shared: query::encode(&shared)?,
    })
}

fn read_window(invocation: &Invocation) -> Result<Window, Failure> {
    if let Some(months) = invocation.string("months") {
        return Window::months(&months);
    }
    let from = invocation.string("from-date").as_deref().and_then(dates::parse);
    let to = invocation.string("to-date").as_deref().and_then(dates::parse);
    match from.zip(to) {
        Some((from, to)) => Window::days(from, to),
        None => Err(Failure::invalid_argument(
            "a scan needs a date window: --months, or --from-date with --to-date",
        )
        .with_details(json!({ "missing": ["--months", "--from-date", "--to-date"] }))
        .suggest(format!("{NAME} schema scan"))),
    }
}

fn read_ranking(invocation: &Invocation) -> Ranking {
    let count = |name: &str| invocation.integer(name).and_then(|n| usize::try_from(n).ok());
    Ranking {
        filters: Filters {
            exact_stops: count("exact-stops"),
            max_price: invocation.integer("max-price"),
            max_total_duration: invocation.integer("max-total-duration"),
            max_layover: invocation.integer("max-layover"),
        },
        sort: SortKey::named(&invocation.string("sort").unwrap_or_default()),
        top: count("top"),
        per_date: invocation.flag("per-date"),
    }
}

fn over_budget(summary: &PlanSummary) -> Failure {
    Failure::invalid_argument(format!(
        "the plan is {} searches, more than --max-credits {}",
        summary.searches, summary.max_credits
    ))
    .with_details(json!({
        "argument": "max-credits",
        "plannedSearches": summary.searches,
        "maxCredits": summary.max_credits,
        "outboundDates": summary.outbound_dates,
        "byOrientation": summary.by_orientation,
    }))
    .suggest(format!("Pass --max-credits {} to allow it", summary.searches))
    .suggest("Narrow the plan: a shorter window, fewer --dow weekdays, or fewer --nights")
}

/// The failure of a scan whose every search failed: the first that stopped the scan, else the
/// first.
fn every_search_failed(failures: Vec<(usize, Failure)>, planned: usize) -> Failure {
    let failed = failures.len();
    let stopping = failures.iter().position(|(_, failure)| {
        matches!(failure.code, ErrorCode::Unauthenticated | ErrorCode::PreconditionFailed)
    });
    let Some((_, failure)) = failures.into_iter().nth(stopping.unwrap_or(0)) else {
        return Failure::internal("a scan that sent nothing was reported as failing");
    };
    Failure {
        message: format!("every search of the scan failed; the first: {}", failure.message),
        details: Box::new(json!({
            "plannedSearches": planned,
            "failedSearches": failed,
            "failure": failure.details,
        })),
        ..failure
    }
}

fn caveats() -> Vec<String> {
    let mut caveats = vec![
        "Nothing was sent. Each search costs at most one credit; SerpAPI answers repeats within \
         an hour from its cache for free, so the real scan may cost less than `plan.searches`."
            .to_string(),
        "Searches SerpAPI rejects or cannot finish are skipped and listed under `failures`."
            .to_string(),
    ];
    if serpapi::api_key(std::env::var_os(API_KEY_VARIABLE)).is_none() {
        caveats.push(format!(
            "{API_KEY_VARIABLE} is not set, so the real scan fails with UNAUTHENTICATED."
        ));
    }
    caveats
}

/// Progress for a person watching a terminal; nothing when stderr is a pipe.
fn progress(done: usize, total: usize) {
    let mut stderr = std::io::stderr();
    if !stderr.is_terminal() {
        return;
    }
    let end = if done == total { "\n" } else { "" };
    let _ = write!(stderr, "\r  {done}/{total} searches{end}");
}
