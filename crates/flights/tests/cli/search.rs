//! `flights search` against a fake SerpAPI.

use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::json;

use crate::support::{Answer, Fixture, KEY, assert_matches_output_schema, flights, serpapi_answer};

const ROUND_TRIP: &[&str] = &[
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
    "--class",
    "business",
];

#[test]
fn a_search_sends_every_parameter_with_the_key_and_reads_the_itineraries() {
    let fixture = Fixture::serpapi();
    let result = fixture.run(ROUND_TRIP).success();
    assert_matches_output_schema(&["search"], &result);

    let requests = fixture.requests();
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert_eq!(request.path, "/search");
    assert_eq!(request.get("engine"), Some("google_flights"));
    assert_eq!(request.get("api_key"), Some(KEY));
    assert_eq!(request.get("departure_id"), Some("AUS"));
    assert_eq!(request.get("stops"), Some("1"));
    assert_eq!(request.get("travel_class"), Some("3"));

    assert_eq!(result["status"], "completed");
    assert_eq!(result["searchId"], "fake0001");
    assert_eq!(result["request"]["return_date"], "2027-03-20");
    assert!(result["request"].get("api_key").is_none());
    let itineraries = result["itineraries"].as_array().unwrap();
    assert_eq!(itineraries.len(), 2);
    assert_eq!(itineraries[0]["best"], true);
    assert_eq!(itineraries[0]["price"], 742);
    assert_eq!(itineraries[0]["stops"], 1);
    assert_eq!(itineraries[0]["airlines"], json!(["United"]));
    assert_eq!(itineraries[0]["departureToken"], "dep-1");
    assert_eq!(itineraries[1]["best"], false);
    assert_eq!(itineraries[1]["stops"], 0);
    assert_eq!(result["priceInsights"]["price_level"], "low");
    assert!(result["response"].is_null());
}

#[test]
fn a_dry_run_sends_nothing_and_needs_no_key() {
    let fixture = Fixture::new();
    let result = fixture.run(&[ROUND_TRIP, &["--dry-run"]].concat()).success();
    assert_eq!(result["status"], "dry-run");
    assert_eq!(result["request"]["stops"], "1");
    assert_eq!(result["request"]["outbound_date"], "2027-03-10");
    assert!(result["caveats"].to_string().contains("SERPAPI_API_KEY is not set"), "{result}");
    assert_matches_output_schema(&["search"], &result);

    let with_key = Fixture::serpapi();
    with_key.run(&[ROUND_TRIP, &["--dry-run"]].concat()).success();
    assert!(with_key.requests().is_empty());
}

#[test]
fn a_search_without_a_key_fails_before_sending() {
    let error = Fixture::new().run(ROUND_TRIP).assert_failed(3, "UNAUTHENTICATED");
    assert_eq!(error["details"]["variable"], "SERPAPI_API_KEY");
    assert!(error["suggestions"].to_string().contains("--dry-run"));
}

#[test]
fn a_refused_key_is_unauthenticated() {
    let fixture =
        Fixture::answering(|_| Answer::json(401, &json!({ "error": "Invalid API key." })));
    let error = fixture.run(ROUND_TRIP).assert_failed(3, "UNAUTHENTICATED");
    assert_eq!(error["details"]["httpStatus"], 401);
}

#[test]
fn an_account_out_of_searches_fails_without_retrying() {
    let fixture = Fixture::answering(|_| {
        Answer::json(429, &json!({ "error": "Your account has run out of searches." }))
    });
    let error = fixture.run(ROUND_TRIP).assert_failed(3, "PRECONDITION_FAILED");
    assert!(error["suggestions"].to_string().contains("account show"));
    assert_eq!(fixture.requests().len(), 1);
}

#[test]
fn a_server_error_is_retried() {
    let calls = AtomicUsize::new(0);
    let fixture = Fixture::answering(move |request| {
        if calls.fetch_add(1, Ordering::SeqCst) == 0 {
            Answer::json(503, &json!({ "error": "We couldn't get valid results." }))
        } else {
            serpapi_answer(request)
        }
    });
    let result = fixture.run(ROUND_TRIP).success();
    assert_eq!(result["status"], "completed");
    assert_eq!(fixture.requests().len(), 2);
}

#[test]
fn a_rejected_request_quotes_serpapi() {
    let fixture = Fixture::answering(|_| {
        Answer::json(400, &json!({ "error": "Unsupported `LHX` arrival_id." }))
    });
    let error = fixture.run(ROUND_TRIP).assert_failed(2, "INVALID_ARGUMENT");
    assert_eq!(error["details"]["serpapiError"], "Unsupported `LHX` arrival_id.");
}

#[test]
fn no_flights_is_a_completed_search_with_a_notice() {
    let fixture = Fixture::answering(|_| {
        Answer::json(
            200,
            &json!({
                "search_metadata": { "id": "empty1", "status": "Success" },
                "error": "Google Flights hasn't returned any results for this query."
            }),
        )
    });
    let result = fixture.run(ROUND_TRIP).success();
    assert_eq!(result["status"], "completed");
    assert_eq!(result["itineraries"], json!([]));
    assert!(result["notice"].as_str().unwrap().contains("hasn't returned any results"));
}

#[test]
fn an_async_search_is_pending_until_the_archive_has_it() {
    let fixture = Fixture::answering(|request| {
        if request.path == "/search" {
            return Answer::json(
                200,
                &json!({ "search_metadata": { "id": "queued42", "status": "Processing" } }),
            );
        }
        Answer::json(200, &flights("queued42", "Success", &request.query))
    });
    let submitted = fixture.run(&[ROUND_TRIP, &["--async"]].concat()).success();
    assert_eq!(submitted["status"], "pending");
    assert_eq!(submitted["searchId"], "queued42");
    assert_eq!(fixture.requests()[0].get("async"), Some("true"));

    let read = fixture.run(&["archive", "get", "queued42"]).success();
    assert_eq!(read["status"], "completed");
    assert_eq!(read["itineraries"].as_array().unwrap().len(), 2);
    assert_eq!(fixture.requests()[1].path, "/searches/queued42.json");
}

#[test]
fn trip_rules_are_checked_before_sending() {
    let fixture = Fixture::serpapi();
    for (args, argument) in [
        (
            &["search", "--type", "oneway", "--depart", "2027-03-10", "--return", "2027-03-20"][..],
            "return",
        ),
        (&["search", "--type", "round", "--leg", "AUS:CDG:2027-03-10"][..], "leg"),
        (&["search", "--type", "multi"][..], "leg"),
        (&["search", "--from", "AUS", "--depart-times", "4"][..], "depart-times"),
    ] {
        let error = fixture.run(args).assert_failed(2, "INVALID_ARGUMENT");
        assert_eq!(error["details"]["argument"], argument, "{args:?}");
    }
    assert!(fixture.requests().is_empty());
}

#[test]
fn legs_become_a_multi_city_search() {
    let fixture = Fixture::serpapi();
    fixture
        .run(&["search", "--leg", "AUS:CDG:2027-03-10", "--leg", "NRT:AUS:2027-03-24"])
        .success();
    let request = &fixture.requests()[0];
    assert_eq!(request.get("type"), Some("3"));
    let legs: serde_json::Value =
        serde_json::from_str(request.get("multi_city_json").unwrap()).unwrap();
    assert_eq!(
        legs[1],
        json!({ "departure_id": "NRT", "arrival_id": "AUS", "date": "2027-03-24" })
    );
}

#[test]
fn csv_has_a_row_per_itinerary_and_text_a_table() {
    let fixture = Fixture::serpapi();
    let csv = fixture.run(&[ROUND_TRIP, &["--output", "csv"]].concat());
    let rows: Vec<&str> = csv.stdout.lines().collect();
    assert_eq!(rows[0], "best,price,stops,duration_min,duration,airlines,from,to");
    assert_eq!(rows[1], "true,742,1,720,12h,United,AUS,LHR");
    assert_eq!(rows.len(), 3);

    let text = fixture.run(&[ROUND_TRIP, &["--output", "text"]].concat()).stdout;
    assert!(text.contains("Best:") && text.contains("$742") && text.contains("via IAH"), "{text}");
}

#[test]
fn raw_and_page_formats_return_what_serpapi_sent() {
    let fixture = Fixture::serpapi();
    let raw = fixture.run(&[ROUND_TRIP, &["--raw"]].concat()).success();
    assert_eq!(raw["response"]["search_metadata"]["id"], "fake0001");

    let page_server =
        Fixture::answering(|_| Answer { status: 200, body: "<html>flights</html>".into() });
    let page = page_server.run(&[ROUND_TRIP, &["--serp-output", "html"]].concat()).success();
    assert_eq!(page["body"], "<html>flights</html>");
    assert_eq!(page_server.requests()[0].get("output"), Some("html"));
}

#[test]
fn selected_flights_can_be_read_from_a_file() {
    let fixture = Fixture::serpapi();
    let pinned = r#"{"outbound":[{"flight_number":"BA191","departure_id":"AUS","arrival_id":"LHR","date":"2027-03-10"}]}"#;
    std::fs::write(fixture.path("pinned.json"), pinned).unwrap();
    fixture
        .run(&["search", "--type", "oneway", "--selected-flights-json", "@pinned.json"])
        .success();
    assert_eq!(fixture.requests()[0].get("selected_flights_json"), Some(pinned));
}
