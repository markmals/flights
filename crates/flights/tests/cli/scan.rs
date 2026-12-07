//! `flights scan` against a fake SerpAPI.

use serde_json::json;

use crate::support::{Answer, Fixture, assert_matches_output_schema, serpapi_answer};

/// Two outbound dates, one trip length, both open-jaw orientations: four searches.
const OPEN_JAW: &[&str] = &[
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
];

#[test]
fn a_dry_run_returns_the_plan_and_sends_nothing() {
    let fixture = Fixture::new();
    let result = fixture.run(&[OPEN_JAW, &["--dry-run"]].concat()).success();
    assert_eq!(result["status"], "dry-run");
    assert_eq!(result["plan"]["searches"], 4);
    assert_eq!(result["plan"]["outboundDates"], 2);
    assert_eq!(
        result["plan"]["byOrientation"],
        json!([
            { "orientation": "in DUB / out SNN", "searches": 2 },
            { "orientation": "in SNN / out DUB", "searches": 2 }
        ])
    );
    assert_eq!(
        result["plan"]["trips"][0],
        json!({ "outboundDate": "2027-03-05", "returnDate": "2027-03-15", "nights": 10, "orientation": "in DUB / out SNN" })
    );
    assert!(result["caveats"].to_string().contains("SERPAPI_API_KEY is not set"));
    assert_matches_output_schema(&["scan"], &result);
}

#[test]
fn a_plan_over_budget_is_refused_with_its_size() {
    let fixture = Fixture::serpapi();
    let error = fixture
        .run(&[OPEN_JAW, &["--max-credits", "3"]].concat())
        .assert_failed(2, "INVALID_ARGUMENT");
    assert_eq!(error["details"]["plannedSearches"], 4);
    assert_eq!(error["details"]["argument"], "max-credits");
    assert!(error["suggestions"][0].as_str().unwrap().contains("--max-credits 4"));
    assert!(fixture.requests().is_empty());
}

#[test]
fn a_scan_sends_its_plan_and_ranks_what_it_found() {
    let fixture = Fixture::serpapi();
    let result = fixture.run(&[OPEN_JAW, &["--top", "3"]].concat()).success();
    assert_matches_output_schema(&["scan"], &result);
    assert_eq!(result["status"], "completed");
    assert_eq!(result["sent"], 4);
    assert_eq!(result["matches"], 8);
    let items = result["items"].as_array().unwrap();
    assert_eq!(items.len(), 3);
    let prices: Vec<u64> =
        items.iter().map(|item| item["itinerary"]["price"].as_u64().unwrap()).collect();
    assert!(prices.is_sorted(), "{prices:?}");
    assert_eq!(items[0]["orientation"], "in DUB / out SNN");
    assert_eq!(items[0]["returnDate"], "2027-03-15");

    let requests = fixture.requests();
    assert_eq!(requests.len(), 4);
    for request in &requests {
        assert_eq!(request.get("type"), Some("3"));
        assert_eq!(request.get("sort_by"), Some("2"));
        assert_eq!(request.get("stops"), Some("2"));
    }
}

#[test]
fn local_filters_apply_what_serpapi_cannot() {
    let fixture = Fixture::serpapi();
    let result = fixture.run(&[OPEN_JAW, &["--exact-stops", "0"]].concat()).success();
    let items = result["items"].as_array().unwrap();
    assert_eq!(result["matches"], 4);
    assert!(items.iter().all(|item| item["itinerary"]["stops"] == 0));

    let per_date = fixture.run(&[OPEN_JAW, &["--per-date"]].concat()).success();
    let dates: Vec<&str> = per_date["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["outboundDate"].as_str().unwrap())
        .collect();
    assert_eq!(dates.len(), 2);
    assert!(dates.contains(&"2027-03-05") && dates.contains(&"2027-03-06"));
}

#[test]
fn failed_searches_are_skipped_and_listed() {
    let fixture = Fixture::answering(|request| {
        if request
            .get("multi_city_json")
            .is_some_and(|legs| legs.contains(r#""departure_id":"AUS","arrival_id":"SNN""#))
        {
            return Answer::json(400, &json!({ "error": "Unsupported route." }));
        }
        serpapi_answer(request)
    });
    let outcome = fixture.run(OPEN_JAW);
    assert_eq!(outcome.status, 0, "{}", outcome.stderr);
    assert!(outcome.stderr.starts_with("warning: 2 of 4 searches failed"), "{}", outcome.stderr);
    let result = outcome.json();
    assert_eq!(result["status"], "partial");
    let failures = result["failures"].as_array().unwrap();
    assert_eq!(failures.len(), 2);
    assert_eq!(failures[0]["orientation"], "in SNN / out DUB");
    assert_eq!(failures[0]["code"], "INVALID_ARGUMENT");
    assert!(
        result["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["orientation"] == "in DUB / out SNN")
    );
}

#[test]
fn a_refused_key_stops_the_scan() {
    let fixture =
        Fixture::answering(|_| Answer::json(401, &json!({ "error": "Invalid API key." })));
    let error = fixture
        .run(&[OPEN_JAW, &["--concurrency", "1"]].concat())
        .assert_failed(3, "UNAUTHENTICATED");
    assert_eq!(error["details"]["plannedSearches"], 4);
    assert_eq!(error["details"]["failedSearches"], 1);
    assert_eq!(fixture.requests().len(), 1);
}

#[test]
fn a_scan_needs_a_window_a_destination_and_nights_for_an_open_jaw() {
    let fixture = Fixture::new();
    let cases: [(&[&str], &str); 3] = [
        (&["scan", "--home", "AUS", "--cities", "DUB", "--dry-run"], "date window"),
        (&["scan", "--home", "AUS", "--months", "2027-03", "--dry-run"], "destination"),
        (
            &[
                "scan",
                "--home",
                "AUS",
                "--cities",
                "DUB,SNN",
                "--open-jaw",
                "--months",
                "2027-03",
                "--dry-run",
            ],
            "--nights",
        ),
    ];
    for (args, needs) in cases {
        let error = fixture.run(args).assert_failed(2, "INVALID_ARGUMENT");
        assert!(error["message"].as_str().unwrap().contains(needs), "{args:?}: {error}");
    }
}

#[test]
fn csv_has_the_trip_and_the_itinerary_in_each_row() {
    let fixture = Fixture::serpapi();
    let csv = fixture.run(&[OPEN_JAW, &["--top", "1", "--output", "csv"]].concat()).stdout;
    let rows: Vec<&str> = csv.lines().collect();
    assert_eq!(
        rows[0],
        "outbound_date,return_date,nights,orientation,price,stops,duration_min,duration,airlines,from,to"
    );
    assert_eq!(rows[1], "2027-03-05,2027-03-15,10,in DUB / out SNN,742,1,720,12h,United,AUS,LHR");
}
