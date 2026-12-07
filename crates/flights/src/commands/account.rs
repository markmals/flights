//! `flights account show`: the SerpAPI plan and how many searches it has left.

use schemars::{JsonSchema, schema_for};
use serde::Serialize;
use serde_json::Value;

use crate::failure::{ErrorCode, Failure};
use crate::invocation::Invocation;
use crate::registry::{CommandSpec, Effect, Example, Requirement};
use crate::response::{RenderText, Response};
use crate::serpapi::Client;

pub static COMMANDS: &[CommandSpec] = &[CommandSpec {
    id: "account.show",
    path: &["account", "show"],
    summary: "Show the SerpAPI plan, searches left this month, and the hourly limit",
    description: "Reads SerpAPI's Account API, which is free, and returns the plan, the searches \
        left this month (`planSearchesLeft`, plus `extraCredits`, together \
        `totalSearchesLeft`), this month's and this hour's usage, the hourly limit, and when \
        the plan renews. Check it before a large `flights scan`. Never returns the key. Fields \
        SerpAPI leaves out are null.",
    arguments: &[],
    effect: Effect::Reads,
    requires: &[Requirement::Network, Requirement::Credentials],
    dry_run: false,
    idempotent: true,
    csv: false,
    errors: &[ErrorCode::InvalidArgument, ErrorCode::Unauthenticated, ErrorCode::Unavailable],
    examples: &[Example { summary: "Show the searches left", args: &["account", "show"] }],
    synonyms: &[
        "credits",
        "quota",
        "remaining",
        "left",
        "usage",
        "balance",
        "plan",
        "limit",
        "renewal",
        "billing",
    ],
    output_schema: || schema_for!(Account),
    run: show,
}];

/// The SerpAPI account, without its key.
#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub email: Option<String>,
    /// Such as `Active`.
    pub status: Option<String>,
    pub plan: Option<String>,
    /// `YYYY-MM-DD`; null without a monthly plan.
    pub plan_renewal_date: Option<String>,
    pub searches_per_month: Option<i64>,
    pub plan_searches_left: Option<i64>,
    pub extra_credits: Option<i64>,
    /// What `flights scan --max-credits` can spend this month.
    pub total_searches_left: Option<i64>,
    pub this_month_usage: Option<i64>,
    pub this_hour_searches: Option<i64>,
    pub last_hour_searches: Option<i64>,
    /// Searches per hour before SerpAPI throttles.
    pub hourly_limit: Option<i64>,
}

impl Account {
    fn from_response(response: &Value) -> Account {
        let text = |key: &str| response[key].as_str().map(str::to_string);
        let number = |key: &str| response[key].as_i64();
        Account {
            email: text("account_email"),
            status: text("account_status"),
            plan: text("plan_name"),
            plan_renewal_date: text("plan_renewal_date"),
            searches_per_month: number("searches_per_month"),
            plan_searches_left: number("plan_searches_left"),
            extra_credits: number("extra_credits"),
            total_searches_left: number("total_searches_left"),
            this_month_usage: number("this_month_usage"),
            this_hour_searches: number("this_hour_searches"),
            last_hour_searches: number("last_hour_searches"),
            hourly_limit: number("account_rate_limit_per_hour"),
        }
    }
}

impl RenderText for Account {
    fn render_text(&self) -> String {
        let number = |value: Option<i64>| value.map_or("?".to_string(), |value| value.to_string());
        format!(
            "{} ({}), {}\nSearches left: {} ({} of the plan's {} per month, {} extra)\nUsed: {} \
             this month, {} this hour (limit {} per hour)\nRenews: {}\n",
            self.plan.as_deref().unwrap_or("Unknown plan"),
            self.status.as_deref().unwrap_or("unknown status"),
            self.email.as_deref().unwrap_or("no email"),
            number(self.total_searches_left),
            number(self.plan_searches_left),
            number(self.searches_per_month),
            number(self.extra_credits),
            number(self.this_month_usage),
            number(self.this_hour_searches),
            number(self.hourly_limit),
            self.plan_renewal_date.as_deref().unwrap_or("no monthly plan"),
        )
    }
}

fn show(_invocation: &Invocation) -> Result<Response, Failure> {
    let response = Client::from_environment()?.account()?;
    Ok(Response::new(&Account::from_response(&response)))
}
