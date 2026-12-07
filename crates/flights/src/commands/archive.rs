//! `flights archive get`: a search SerpAPI stored, by its ID.

use schemars::schema_for;
use serde_json::json;

use crate::failure::{ErrorCode, Failure};
use crate::invocation::Invocation;
use crate::registry::{ArgumentSpec, CommandSpec, Effect, Example, Requirement, ValueKind};
use crate::response::Response;
use crate::search_result::SearchResult;
use crate::serpapi::Client;

pub static COMMANDS: &[CommandSpec] = &[CommandSpec {
    id: "archive.get",
    path: &["archive", "get"],
    summary: "Read a search SerpAPI stored, finished or not, by its search ID",
    description: "Returns the search with the `searchId` a `flights search` result reported, read \
        from SerpAPI's Search Archive, which keeps every search for 31 days. Reading it is free. \
        The `status` is `pending` while SerpAPI is still working on a search sent with --async, \
        `completed` with its `itineraries` once it is done (none, with a `notice`, when Google \
        found no flights), or `failed` with the reason in `notice`; a pending or failed search \
        is a successful read, not an error. `request` holds the search's parameters. --raw also \
        returns SerpAPI's response as stored.",
    arguments: &[
        ArgumentSpec::positional(
            "search-id",
            ValueKind::String,
            "The searchId of a `flights search` result, such as 5b50d58a304bda2fca30bac9",
        )
        .required(),
        ArgumentSpec::flag("raw", "Also return SerpAPI's response as stored, under `response`"),
    ],
    effect: Effect::Reads,
    requires: &[Requirement::Network, Requirement::Credentials],
    dry_run: false,
    idempotent: true,
    csv: true,
    errors: &[
        ErrorCode::InvalidArgument,
        ErrorCode::Unauthenticated,
        ErrorCode::NotFound,
        ErrorCode::Unavailable,
    ],
    examples: &[Example {
        summary: "Read an earlier search",
        args: &["archive", "get", "5b50d58a304bda2fca30bac9"],
    }],
    synonyms: &[
        "async", "pending", "status", "result", "retrieve", "fetch", "earlier", "previous",
        "stored", "history", "verify",
    ],
    output_schema: || schema_for!(SearchResult),
    run: get,
}];

fn get(invocation: &Invocation) -> Result<Response, Failure> {
    let id = invocation.string("search-id").unwrap_or_default();
    if id.is_empty() || !id.chars().all(|character| character.is_ascii_alphanumeric()) {
        return Err(Failure::invalid_argument(format!(
            "`{id}` is not a SerpAPI search ID: letters and digits, as `searchId` reports it"
        ))
        .with_details(json!({ "argument": "search-id", "value": id })));
    }
    let response = Client::from_environment()?.archived_search(&id)?;
    let result = SearchResult::from_response(response, None, invocation.flag("raw"))?;
    Ok(Response::with_rows(&result))
}
