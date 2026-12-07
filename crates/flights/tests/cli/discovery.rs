//! Discovery and the output contract every command shares.

use crate::support::{Fixture, assert_matches_output_schema};

#[test]
fn bare_flights_and_help_orient_without_failing() {
    let fixture = Fixture::new();
    for args in [&[][..], &["--help"][..]] {
        let outcome = fixture.run(args);
        assert_eq!(outcome.status, 0);
        for entry_point in
            ["cli search", "schema", "docs search", "context show", "--dry-run", "SERPAPI_API_KEY"]
        {
            assert!(outcome.stdout.contains(entry_point), "{entry_point}: {}", outcome.stdout);
        }
    }
}

#[test]
fn help_is_brief_rather_than_the_whole_catalogue() {
    let outcome = Fixture::new().run(&["--help"]);
    assert!(outcome.stdout.lines().count() < 40, "{}", outcome.stdout);
    assert!(!outcome.stdout.contains("departure-token"));
}

#[test]
fn version_names_the_release() {
    let outcome = Fixture::new().run(&["--version"]);
    assert_eq!(outcome.status, 0);
    assert_eq!(outcome.stdout.trim(), format!("{} {}", flights::NAME, env!("CARGO_PKG_VERSION")));
}

#[test]
fn cli_search_returns_a_bounded_ranked_page_with_exact_commands() {
    let result =
        Fixture::new().run(&["cli", "search", "find", "a", "flight", "to", "London"]).success();
    let items = result["items"].as_array().unwrap();
    assert!(!items.is_empty() && items.len() <= 5);
    assert_eq!(items[0]["command"], format!("{} search", flights::NAME));
    assert!(items[0]["effect"].as_str().unwrap().starts_with("spends"));
    assert!(result.get("hasMore").is_some() && result.get("nextCursor").is_some());
    assert_matches_output_schema(&["cli", "search"], &result);
}

#[test]
fn cli_search_pages_through_every_match_with_its_cursor() {
    let fixture = Fixture::new();
    let mut seen = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let mut args = vec!["cli", "search", "search", "flights", "documentation", "--limit", "2"];
        if let Some(cursor) = &cursor {
            args.extend(["--cursor", cursor.as_str()]);
        }
        let page = fixture.run(&args).success();
        for item in page["items"].as_array().unwrap() {
            seen.push(item["id"].as_str().unwrap().to_string());
        }
        if page["hasMore"] == false {
            assert!(page["nextCursor"].is_null());
            break;
        }
        cursor = Some(page["nextCursor"].as_str().unwrap().to_string());
    }
    let unique: std::collections::BTreeSet<&String> = seen.iter().collect();
    assert!(seen.len() > 2 && unique.len() == seen.len(), "{seen:?}");
}

#[test]
fn a_cursor_past_the_last_match_is_an_invalid_argument() {
    let fixture = Fixture::new();
    for search in [&["cli", "search", "search"][..], &["docs", "search", "credits"][..]] {
        let first = fixture.run(&[search, &["--limit", "1"]].concat()).success();
        assert_eq!(first["nextCursor"], "1", "{search:?}");
        fixture.run(&[search, &["--cursor", "1"]].concat()).success();
        let error = fixture
            .run(&[search, &["--cursor", "1000"]].concat())
            .assert_failed(2, "INVALID_ARGUMENT");
        assert_eq!(error["details"]["argument"], "cursor", "{search:?}");
    }
}

#[test]
fn schema_lists_every_command_and_describes_one_by_any_spelling() {
    let fixture = Fixture::new();
    let list = fixture.run(&["schema"]).success();
    let commands: Vec<&str> =
        list["items"].as_array().unwrap().iter().map(|item| item["id"].as_str().unwrap()).collect();
    for id in ["search", "scan", "archive.get", "account.show", "context.show"] {
        assert!(commands.contains(&id), "{id}: {commands:?}");
    }

    let entry = fixture.run(&["schema", "scan"]).success();
    assert_eq!(entry["id"], "scan");
    assert_eq!(entry["dryRun"], true);
    assert_eq!(entry["effect"]["kind"], "spends");
    assert_eq!(entry["requires"], serde_json::json!(["network", "credentials"]));
    let argument = |name: &str| {
        entry["arguments"]
            .as_array()
            .unwrap()
            .iter()
            .find(|argument| argument["name"] == name)
            .cloned()
            .unwrap()
    };
    assert_eq!(argument("home")["required"], true);
    assert_eq!(argument("from-date")["pattern"], flights::registry::DATE_PATTERN);
    assert_eq!(argument("from-date")["requires"], serde_json::json!(["to-date"]));
    assert_eq!(argument("months")["conflictsWith"], serde_json::json!(["from-date", "to-date"]));
    assert_eq!(argument("dow")["delimiter"], ",");
    assert_eq!(argument("max-credits")["default"], "300");
    assert!(argument("output")["acceptedValues"].to_string().contains("csv"));
    assert!(entry["output"].is_object());
    assert!(
        entry["errors"].as_array().unwrap().iter().any(|error| error["code"] == "UNAUTHENTICATED")
    );
    assert_eq!(fixture.run(&["schema", "archive.get"]).success()["id"], "archive.get");
}

#[test]
fn an_unknown_command_in_schema_is_not_found_with_suggestions() {
    let outcome = Fixture::new().run(&["schema", "archive", "delete"]);
    let error = outcome.assert_failed(3, "NOT_FOUND");
    assert!(error["suggestions"].to_string().contains("schema archive"), "{error}");
}

#[test]
fn missing_input_fails_at_once_naming_the_missing_argument() {
    let outcome = Fixture::new().run(&["scan", "--cities", "DUB"]);
    let error = outcome.assert_failed(2, "INVALID_ARGUMENT");
    assert_eq!(error["retryable"], false);
    assert!(error["details"]["missing"].to_string().contains("--home"), "{error}");
    assert!(error["details"]["arguments"].is_array());
    assert!(error["suggestions"].to_string().contains("schema scan"));
}

#[test]
fn an_unaccepted_value_lists_what_is_accepted() {
    let outcome = Fixture::new().run(&["search", "--class", "coach", "--dry-run"]);
    let error = outcome.assert_failed(2, "INVALID_ARGUMENT");
    assert!(error["details"]["acceptedValues"].to_string().contains("business"), "{error}");
}

#[test]
fn csv_is_offered_only_where_there_are_rows() {
    let outcome = Fixture::new().run(&["context", "show", "--output", "csv"]);
    let error = outcome.assert_failed(2, "INVALID_ARGUMENT");
    assert_eq!(error["details"]["acceptedValues"], serde_json::json!(["json", "text"]));
}

#[test]
fn arguments_that_conflict_name_each_other() {
    let outcome = Fixture::new().run(&[
        "search",
        "--include-airlines",
        "UA",
        "--exclude-airlines",
        "AA",
        "--dry-run",
    ]);
    let error = outcome.assert_failed(2, "INVALID_ARGUMENT");
    let pair = format!("{} {}", error["details"]["argument"], error["details"]["conflictsWith"]);
    assert!(pair.contains("include-airlines") && pair.contains("exclude-airlines"), "{error}");
}

#[test]
fn an_out_of_range_limit_is_an_invalid_argument() {
    let outcome = Fixture::new().run(&["cli", "search", "flights", "--limit", "500"]);
    let error = outcome.assert_failed(2, "INVALID_ARGUMENT");
    assert_eq!(error["details"]["value"], "500");
}

#[test]
fn a_malformed_date_is_an_invalid_argument() {
    let outcome = Fixture::new().run(&["search", "--depart", "2027-02-30", "--dry-run"]);
    let error = outcome.assert_failed(2, "INVALID_ARGUMENT");
    assert_eq!(error["details"]["value"], "2027-02-30");
}

#[test]
fn a_resource_without_an_operation_lists_its_operations() {
    let outcome = Fixture::new().run(&["archive"]);
    let error = outcome.assert_failed(2, "INVALID_ARGUMENT");
    assert!(error["details"]["commands"].to_string().contains("archive get"), "{error}");
}

#[test]
fn an_unknown_command_points_at_search() {
    let outcome = Fixture::new().run(&["frobnicate"]);
    let error = outcome.assert_failed(2, "INVALID_ARGUMENT");
    assert!(error["suggestions"].to_string().contains("cli search"), "{error}");
}

#[test]
fn a_positional_passed_as_a_flag_gets_the_right_form() {
    let outcome = Fixture::new().run(&["archive", "get", "--search-id", "abc"]);
    let error = outcome.assert_failed(2, "INVALID_ARGUMENT");
    let first = error["suggestions"][0].as_str().unwrap();
    assert_eq!(
        first,
        format!("Pass the search-id without a flag: {} archive get <search-id>", flights::NAME)
    );
}

#[test]
fn errors_list_their_fields_in_contract_order() {
    let outcome = Fixture::new().run(&["account", "show"]);
    let keys = ["\"code\"", "\"message\"", "\"retryable\"", "\"details\"", "\"suggestions\""];
    let positions: Vec<usize> = keys.iter().map(|key| outcome.stderr.find(key).unwrap()).collect();
    assert!(positions.is_sorted(), "{}", outcome.stderr);
}

#[test]
fn text_output_renders_for_people_but_errors_stay_json() {
    let fixture = Fixture::new();
    let outcome = fixture.run(&["schema", "scan", "--output", "text"]);
    assert_eq!(outcome.status, 0);
    assert!(outcome.stdout.starts_with(&format!("{} scan", flights::NAME)));
    assert!(serde_json::from_str::<serde_json::Value>(&outcome.stdout).is_err());

    fixture.run(&["schema", "no", "such", "--output", "text"]).assert_failed(3, "NOT_FOUND");
    fixture.run(&["archive", "get", "--output", "text"]).assert_failed(2, "INVALID_ARGUMENT");
}

#[test]
fn docs_search_returns_sections_to_read() {
    let fixture = Fixture::new();
    let result = fixture.run(&["docs", "search", "open", "jaw", "orientation"]).success();
    let first = &result["items"][0];
    assert_eq!(first["path"], "docs/scan.md");
    assert_eq!(first["section"], "Orientations and open jaws");
    assert!(first["excerpt"].as_str().unwrap().contains("--open-jaw"));
    assert_matches_output_schema(&["docs", "search"], &result);

    let document = fixture.run(&["docs", "show", "docs/scan.md"]).success();
    assert!(document["markdown"].as_str().unwrap().contains("## Credits and budget"));
    let text = fixture.run(&["docs", "show", "docs/scan.md", "--output", "text"]);
    assert!(text.stdout.starts_with("# Scanning"));
}

#[test]
fn docs_show_of_an_unknown_path_lists_the_documents() {
    let outcome = Fixture::new().run(&["docs", "show", "docs/nothing.md"]);
    let error = outcome.assert_failed(3, "NOT_FOUND");
    assert!(error["details"]["documents"].to_string().contains("docs/serpapi.md"), "{error}");
}
