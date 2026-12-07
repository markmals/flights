//! `flights context show`: where searches go, and whether a key is set.

use schemars::{JsonSchema, schema_for};
use serde::Serialize;

use crate::NAME;
use crate::failure::{ErrorCode, Failure};
use crate::invocation::Invocation;
use crate::registry::{CommandSpec, Effect, Example};
use crate::response::{RenderText, Response};
use crate::serpapi::{self, API_KEY_VARIABLE, ENDPOINT_VARIABLE, Endpoint, EndpointSource};

pub static COMMANDS: &[CommandSpec] = &[CommandSpec {
    id: "context.show",
    path: &["context", "show"],
    summary: "Show the SerpAPI endpoint searches go to and whether a key is set",
    description: "Reports the SerpAPI `endpoint` every command sends to (FLIGHTS_SERPAPI_URL, \
        else https://serpapi.com) and where it came from, and whether SERPAPI_API_KEY holds a \
        key, never the key itself. Sends nothing, so it cannot tell whether SerpAPI accepts \
        the key: `flights account show` checks that for free.",
    arguments: &[],
    effect: Effect::Reads,
    requires: &[],
    dry_run: false,
    idempotent: true,
    csv: false,
    errors: &[ErrorCode::InvalidArgument],
    examples: &[Example { summary: "Show where searches go", args: &["context", "show"] }],
    synonyms: &[
        "where",
        "endpoint",
        "configuration",
        "config",
        "environment",
        "key",
        "credentials",
        "token",
        "setup",
        "target",
    ],
    output_schema: || schema_for!(Context),
    run: show,
}];

/// Where commands send searches.
#[derive(Serialize, JsonSchema)]
pub struct Context {
    /// The flights version answering.
    pub version: String,
    pub serpapi: SerpApiContext,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SerpApiContext {
    /// The base URL every request goes to.
    pub endpoint: String,
    /// `default`, or `environment` when FLIGHTS_SERPAPI_URL set it.
    pub endpoint_source: EndpointSource,
    pub endpoint_variable: String,
    /// The environment variable the key is read from.
    pub api_key_variable: String,
    /// Whether it holds a key. Whether SerpAPI accepts it, `flights account show` tells.
    pub api_key_set: bool,
}

impl RenderText for Context {
    fn render_text(&self) -> String {
        let serpapi = &self.serpapi;
        let source = match serpapi.endpoint_source {
            EndpointSource::Default => "the default".to_string(),
            EndpointSource::Environment => serpapi.endpoint_variable.clone(),
        };
        let key = if serpapi.api_key_set { "is set" } else { "is not set; searches will fail" };
        format!(
            "{NAME} {}\nSerpAPI: {}\n  from {source}\n  {} {key}\n",
            self.version, serpapi.endpoint, serpapi.api_key_variable
        )
    }
}

fn show(_invocation: &Invocation) -> Result<Response, Failure> {
    let endpoint = Endpoint::resolve(std::env::var_os(ENDPOINT_VARIABLE))?;
    Ok(Response::new(&Context {
        version: env!("CARGO_PKG_VERSION").to_string(),
        serpapi: SerpApiContext {
            endpoint: endpoint.url,
            endpoint_source: endpoint.source,
            endpoint_variable: ENDPOINT_VARIABLE.to_string(),
            api_key_variable: API_KEY_VARIABLE.to_string(),
            api_key_set: serpapi::api_key(std::env::var_os(API_KEY_VARIABLE)).is_some(),
        },
    }))
}
