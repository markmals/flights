//! The commands that read SerpAPI for free, and where requests go.

use serde_json::json;

use crate::support::{Answer, Fixture, KEY, assert_matches_output_schema, flights};

#[test]
fn archive_get_reads_a_stored_search_and_its_request() {
    let fixture = Fixture::serpapi();
    let result = fixture.run(&["archive", "get", "5b50d58a304bda2fca30bac9"]).success();
    assert_matches_output_schema(&["archive", "get"], &result);
    assert_eq!(result["status"], "completed");
    assert_eq!(result["searchId"], "5b50d58a304bda2fca30bac9");
    assert_eq!(result["itineraries"].as_array().unwrap().len(), 2);
    assert_eq!(fixture.requests()[0].path, "/searches/5b50d58a304bda2fca30bac9.json");
}

#[test]
fn a_pending_or_failed_search_is_a_successful_read() {
    for (serpapi, status) in [("Queued", "pending"), ("Error", "failed")] {
        let fixture = Fixture::answering(move |_| {
            let mut stored = flights("abc", serpapi, &Default::default());
            stored["error"] = json!("Proxy timeout.");
            Answer::json(200, &stored)
        });
        let result = fixture.run(&["archive", "get", "abc"]).success();
        assert_eq!(result["status"], status);
    }
}

#[test]
fn an_unknown_or_expired_search_is_not_found() {
    for status in [404, 410] {
        let fixture =
            Fixture::answering(move |_| Answer::json(status, &json!({ "error": "Gone" })));
        fixture.run(&["archive", "get", "abc"]).assert_failed(3, "NOT_FOUND");
    }
}

#[test]
fn a_search_id_cannot_reach_another_path() {
    let fixture = Fixture::serpapi();
    let error = fixture.run(&["archive", "get", "../account"]).assert_failed(2, "INVALID_ARGUMENT");
    assert_eq!(error["details"]["argument"], "search-id");
    assert!(fixture.requests().is_empty());
}

#[test]
fn account_show_reports_searches_left_without_the_key() {
    let fixture = Fixture::serpapi();
    let result = fixture.run(&["account", "show"]).success();
    assert_matches_output_schema(&["account", "show"], &result);
    assert_eq!(result["totalSearchesLeft"], 180);
    assert_eq!(result["hourlyLimit"], 50);
    assert_eq!(result["plan"], "Free Plan");
    assert_eq!(fixture.requests()[0].path, "/account.json");
    assert_eq!(fixture.requests()[0].get("api_key"), Some(KEY));
}

#[test]
fn context_show_reports_the_endpoint_and_whether_a_key_is_set() {
    let mut fixture = Fixture::new();
    let without = fixture.run(&["context", "show"]).success();
    assert_matches_output_schema(&["context", "show"], &without);
    assert_eq!(without["serpapi"]["endpoint"], "http://127.0.0.1:9");
    assert_eq!(without["serpapi"]["endpointSource"], "environment");
    assert_eq!(without["serpapi"]["apiKeySet"], false);
    assert_eq!(without["version"], env!("CARGO_PKG_VERSION"));

    fixture.set_env("SERPAPI_API_KEY", Some(KEY));
    fixture.set_env("FLIGHTS_SERPAPI_URL", None);
    let with = fixture.run(&["context", "show"]).success();
    assert_eq!(with["serpapi"]["apiKeySet"], true);
    assert_eq!(with["serpapi"]["endpoint"], "https://serpapi.com");
    assert_eq!(with["serpapi"]["endpointSource"], "default");

    fixture.set_env("FLIGHTS_SERPAPI_URL", Some("serpapi.com"));
    let error = fixture.run(&["context", "show"]).assert_failed(2, "INVALID_ARGUMENT");
    assert_eq!(error["details"]["variable"], "FLIGHTS_SERPAPI_URL");
}
