//! The SerpAPI client: where requests go, the key they carry, retries, and how SerpAPI's
//! failures map to error codes.
//!
//! Status codes: <https://serpapi.com/api-status-and-error-codes>.

use std::ffi::OsString;
use std::time::Duration;

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Value, json};
use ureq::Agent;

use crate::NAME;
use crate::failure::Failure;
use crate::query::Query;

/// The environment variable that holds the SerpAPI key.
pub const API_KEY_VARIABLE: &str = "SERPAPI_API_KEY";
/// The environment variable that points requests at another SerpAPI-compatible endpoint.
pub const ENDPOINT_VARIABLE: &str = "FLIGHTS_SERPAPI_URL";
pub const DEFAULT_ENDPOINT: &str = "https://serpapi.com";

/// Where the endpoint came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum EndpointSource {
    Default,
    Environment,
}

/// The SerpAPI base URL requests go to.
pub struct Endpoint {
    /// Without a trailing slash.
    pub url: String,
    pub source: EndpointSource,
}

impl Endpoint {
    /// The endpoint `FLIGHTS_SERPAPI_URL` names, else SerpAPI's own.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` when the variable is set to something other than an http or https URL.
    pub fn resolve(variable: Option<OsString>) -> Result<Endpoint, Failure> {
        let Some(value) = variable.filter(|value| !value.is_empty()) else {
            return Ok(Endpoint {
                url: DEFAULT_ENDPOINT.to_string(),
                source: EndpointSource::Default,
            });
        };
        let value = value.to_string_lossy();
        if !(value.starts_with("https://") || value.starts_with("http://")) {
            return Err(Failure::invalid_argument(format!(
                "{ENDPOINT_VARIABLE} must be an http or https URL, such as {DEFAULT_ENDPOINT}"
            ))
            .with_details(json!({ "variable": ENDPOINT_VARIABLE, "value": value }))
            .suggest(format!("unset {ENDPOINT_VARIABLE} to use {DEFAULT_ENDPOINT}")));
        }
        Ok(Endpoint {
            url: value.trim_end_matches('/').to_string(),
            source: EndpointSource::Environment,
        })
    }
}

/// The SerpAPI key `SERPAPI_API_KEY` holds, when it holds one.
pub fn api_key(variable: Option<OsString>) -> Option<String> {
    variable
        .map(|value| value.to_string_lossy().trim().to_string())
        .filter(|value| !value.is_empty())
}

/// What a successful request returned.
pub enum Reply {
    Json(Value),
    /// HTML or Markdown, for a search with `--serp-output html` or `md`.
    Text(String),
}

/// How often and how patiently a request is retried after a throttle, a server error, or a lost
/// connection.
#[derive(Clone, Copy)]
pub struct RetryPolicy {
    pub retries: u32,
    /// The first wait, doubled before each further retry.
    pub backoff: Duration,
}

impl RetryPolicy {
    pub const STANDARD: RetryPolicy =
        RetryPolicy { retries: 3, backoff: Duration::from_millis(800) };

    /// The wait before retry `attempt`, counted from 0.
    pub fn delay(self, attempt: u32) -> Duration {
        self.backoff.saturating_mul(2_u32.saturating_pow(attempt))
    }
}

/// A request's long-running ceiling, for deep searches included.
const TIMEOUT: Duration = Duration::from_secs(60);

pub struct Client {
    agent: Agent,
    endpoint: String,
    api_key: String,
    policy: RetryPolicy,
}

impl Client {
    /// A client for the endpoint and key the environment names.
    ///
    /// # Errors
    ///
    /// `UNAUTHENTICATED` when no key is set, and `INVALID_ARGUMENT` for a malformed endpoint.
    pub fn from_environment() -> Result<Client, Failure> {
        let endpoint = Endpoint::resolve(std::env::var_os(ENDPOINT_VARIABLE))?;
        let api_key = api_key(std::env::var_os(API_KEY_VARIABLE)).ok_or_else(missing_key)?;
        Ok(Client::new(endpoint.url, api_key, RetryPolicy::STANDARD))
    }

    fn new(endpoint: String, api_key: String, policy: RetryPolicy) -> Client {
        let agent = Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(TIMEOUT))
            .user_agent(format!("{NAME}/{}", env!("CARGO_PKG_VERSION")))
            .build()
            .into();
        Client { agent, endpoint, api_key, policy }
    }

    /// One Google Flights search.
    ///
    /// # Errors
    ///
    /// The failure SerpAPI's answer maps to; see [`classify`].
    pub fn search(&self, query: &Query) -> Result<Reply, Failure> {
        let mut parameters: Vec<(&str, &str)> = vec![("engine", "google_flights")];
        parameters.extend(query.iter().map(|(name, value)| (*name, value.as_str())));
        let json = query.get("output").is_none_or(|format| format == "json");
        self.get("/search", &parameters, json)
    }

    /// A search SerpAPI stored, by its `search_metadata.id`. Reading it is free.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND` when the archive holds no such search, and the failures of [`classify`].
    pub fn archived_search(&self, id: &str) -> Result<Value, Failure> {
        self.get_json(&format!("/searches/{id}.json"))
    }

    /// The account's plan and usage. Reading it is free.
    ///
    /// # Errors
    ///
    /// The failures of [`classify`].
    pub fn account(&self) -> Result<Value, Failure> {
        self.get_json("/account.json")
    }

    fn get_json(&self, path: &str) -> Result<Value, Failure> {
        match self.get(path, &[], true)? {
            Reply::Json(value) => Ok(value),
            Reply::Text(_) => Err(Failure::internal("SerpAPI answered a JSON request with text")),
        }
    }

    fn get(&self, path: &str, parameters: &[(&str, &str)], json: bool) -> Result<Reply, Failure> {
        let url = format!("{}{path}", self.endpoint);
        let mut attempt = 0;
        loop {
            let verdict = match self.send(&url, parameters) {
                Ok((status, body)) => classify(status, body),
                Err(error) => Verdict::Retry(self.redacted(&error.to_string())),
            };
            match verdict {
                Verdict::Answer(body) if json => {
                    return serde_json::from_str(&body).map(Reply::Json).map_err(|error| {
                        Failure::internal(format!("SerpAPI answered with malformed JSON: {error}"))
                    });
                }
                Verdict::Answer(body) => return Ok(Reply::Text(body)),
                Verdict::Fail(failure) => return Err(failure),
                Verdict::Retry(_) if attempt < self.policy.retries => {
                    std::thread::sleep(self.policy.delay(attempt));
                    attempt += 1;
                }
                Verdict::Retry(reason) => {
                    return Err(Failure::unavailable(format!(
                        "SerpAPI did not answer after {} attempts: {reason}",
                        attempt + 1
                    ))
                    .with_details(json!({ "attempts": attempt + 1, "reason": reason })));
                }
            }
        }
    }

    fn send(&self, url: &str, parameters: &[(&str, &str)]) -> Result<(u16, String), ureq::Error> {
        let mut response = self
            .agent
            .get(url)
            .query_pairs(parameters.iter().copied())
            .query("api_key", &self.api_key)
            .call()?;
        let status = response.status().as_u16();
        let body = response.body_mut().read_to_string()?;
        Ok((status, body))
    }

    /// `text` with the key removed, for messages that might quote the request URL.
    fn redacted(&self, text: &str) -> String {
        text.replace(&self.api_key, API_KEY_VARIABLE)
    }
}

fn missing_key() -> Failure {
    Failure::unauthenticated(format!("{API_KEY_VARIABLE} is not set"))
        .with_details(json!({ "variable": API_KEY_VARIABLE }))
        .suggest(format!("Set {API_KEY_VARIABLE} to the key at https://serpapi.com/manage-api-key"))
        .suggest("Pass --dry-run to preview without a key")
}

/// What to do with one HTTP answer.
#[derive(Debug, PartialEq)]
pub enum Verdict {
    /// A successful answer's body.
    Answer(String),
    /// Retry the same request; the reason, if no retry is left.
    Retry(String),
    Fail(Failure),
}

/// Maps SerpAPI's HTTP status, and the `error` its body carries, to what the client does.
pub fn classify(status: u16, body: String) -> Verdict {
    if (200..300).contains(&status) {
        return Verdict::Answer(body);
    }
    let error = serde_json::from_str::<Value>(&body)
        .ok()
        .and_then(|value| value.get("error").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_else(|| format!("HTTP {status}"));
    let details = json!({ "httpStatus": status, "serpapiError": error });
    let failure = match status {
        401 | 403 => Failure::unauthenticated(format!("SerpAPI refused the key: {error}")).suggest(
            format!("Check {API_KEY_VARIABLE} against https://serpapi.com/manage-api-key"),
        ),
        404 => Failure::not_found(format!("SerpAPI has no such search: {error}")),
        410 => Failure::not_found(format!(
            "SerpAPI deleted the search from its archive after 31 days: {error}"
        )),
        429 if error.contains("run out of searches") => {
            Failure::precondition(format!("The SerpAPI account has no searches left: {error}"))
                .suggest(format!("{NAME} account show"))
        }
        429 | 500..=599 => return Verdict::Retry(format!("HTTP {status}: {error}")),
        400..=499 => Failure::invalid_argument(format!("SerpAPI rejected the request: {error}"))
            .suggest("A rejected request costs no credit; correct the arguments and run it again"),
        _ => Failure::unavailable(format!("SerpAPI answered HTTP {status}: {error}")),
    };
    Verdict::Fail(failure.with_details(details))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::failure::ErrorCode;

    fn code(status: u16, error: &str) -> Option<ErrorCode> {
        match classify(status, json!({ "error": error }).to_string()) {
            Verdict::Fail(failure) => Some(failure.code),
            _ => None,
        }
    }

    #[test]
    fn maps_serpapi_statuses_to_codes_callers_branch_on() {
        assert_eq!(code(400, "Missing `departure_id`."), Some(ErrorCode::InvalidArgument));
        assert_eq!(code(401, "Invalid API key."), Some(ErrorCode::Unauthenticated));
        assert_eq!(code(403, "Forbidden"), Some(ErrorCode::Unauthenticated));
        assert_eq!(code(404, "Not found"), Some(ErrorCode::NotFound));
        assert_eq!(code(410, "Gone"), Some(ErrorCode::NotFound));
        assert_eq!(
            code(429, "Your account has run out of searches."),
            Some(ErrorCode::PreconditionFailed)
        );
    }

    #[test]
    fn retries_throttling_and_server_errors_only() {
        for status in [429, 500, 503] {
            assert!(matches!(classify(status, "{}".into()), Verdict::Retry(_)), "{status}");
        }
        assert_eq!(classify(200, "{}".into()), Verdict::Answer("{}".into()));
    }

    #[test]
    fn a_failure_carries_serpapis_own_message() {
        let Verdict::Fail(failure) = classify(400, r#"{"error":"Bad date"}"#.into()) else {
            panic!("a 400 fails");
        };
        assert!(failure.message.contains("Bad date"));
        assert_eq!(failure.details["httpStatus"], 400);
    }

    #[test]
    fn backoff_doubles_from_its_first_wait() {
        let policy = RetryPolicy { retries: 3, backoff: Duration::from_millis(800) };
        let waits: Vec<u128> = (0..3).map(|attempt| policy.delay(attempt).as_millis()).collect();
        assert_eq!(waits, [800, 1600, 3200]);
    }

    #[test]
    fn the_endpoint_defaults_to_serpapi_and_accepts_only_urls() {
        let default = Endpoint::resolve(None).unwrap();
        assert_eq!(
            (default.url.as_str(), default.source),
            (DEFAULT_ENDPOINT, EndpointSource::Default)
        );
        let local = Endpoint::resolve(Some("http://127.0.0.1:9/".into())).unwrap();
        assert_eq!(
            (local.url.as_str(), local.source),
            ("http://127.0.0.1:9", EndpointSource::Environment)
        );
        assert!(Endpoint::resolve(Some("serpapi.com".into())).is_err());
    }

    #[test]
    fn a_blank_key_is_no_key() {
        assert_eq!(api_key(Some("  ".into())), None);
        assert_eq!(api_key(Some(" key ".into())), Some("key".to_string()));
    }
}
