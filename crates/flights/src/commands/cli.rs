//! `flights cli search`: finding the command for a task.

use schemars::{JsonSchema, schema_for};
use serde::Serialize;

use crate::NAME;
use crate::discovery::{self, Page};
use crate::failure::{ErrorCode, Failure};
use crate::invocation::Invocation;
use crate::registry::{self, ArgumentSpec, CommandSpec, Effect, Example, ValueKind};
use crate::response::{RenderText, Response};

pub static COMMANDS: &[CommandSpec] = &[CommandSpec {
    id: "cli.search",
    path: &["cli", "search"],
    summary: "Find the flights command for a task described in plain words",
    description: "Ranks every command against the query by its name, summary, description, \
        arguments, and declared synonyms, and returns the best matches with the exact command to \
        run and whether it reads or spends SerpAPI credits. Runs locally and never sends \
        anything. Inspect a match with `flights schema <command>` before running it.",
    arguments: &[
        ArgumentSpec::positional(
            "query",
            ValueKind::String,
            "What you want to do, in plain words; several words need no quotes",
        )
        .required()
        .multiple(),
        SEARCH_LIMIT,
        SEARCH_CURSOR,
    ],
    effect: Effect::Reads,
    requires: &[],
    dry_run: false,
    idempotent: true,
    csv: false,
    errors: &[ErrorCode::InvalidArgument],
    examples: &[
        Example {
            summary: "Find how to search a flight",
            args: &["cli", "search", "find a flight to London"],
        },
        Example {
            summary: "Find how to search several months, three matches at most",
            args: &["cli", "search", "cheapest trip over several months", "--limit", "3"],
        },
    ],
    synonyms: &["find", "discover", "lookup", "help", "commands", "which", "how"],
    output_schema: || schema_for!(Page<CommandMatch>),
    run: search_commands,
}];

/// `--limit` for the searches: few, ranked matches.
pub const SEARCH_LIMIT: ArgumentSpec = ArgumentSpec::option(
    "limit",
    ValueKind::Integer { min: 1, max: Some(20) },
    "The most matches to return",
)
.default("5");

/// `--cursor` for the searches.
pub const SEARCH_CURSOR: ArgumentSpec = ArgumentSpec::option(
    "cursor",
    ValueKind::String,
    "Resume after a previous page: the nextCursor it returned",
);

/// One command that fits the query.
#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CommandMatch {
    /// The exact command to run, without its arguments.
    pub command: String,
    /// The registry identifier, such as `archive.get`.
    pub id: String,
    pub summary: String,
    /// `reads`, or `spends <what>`.
    pub effect: String,
    /// Relevance from 0 to 1.
    pub score: f64,
}

impl RenderText for Page<CommandMatch> {
    fn render_text(&self) -> String {
        if self.items.is_empty() {
            return format!(
                "No command matches. Try other words, or `{NAME} schema` for the list."
            );
        }
        let width = self.items.iter().map(|item| item.command.len()).max().unwrap_or(0);
        let mut text = String::new();
        for item in &self.items {
            text.push_str(&format!("{:width$}  {}\n", item.command, item.summary));
        }
        if self.has_more {
            text.push_str("More matches follow; pass --cursor with nextCursor or raise --limit.\n");
        }
        text
    }
}

fn search_commands(invocation: &Invocation) -> Result<Response, Failure> {
    let query = invocation.strings("query").join(" ");
    let limit = invocation.integer("limit").unwrap_or(5);
    let page = discovery::page(rank(&query), invocation.string("cursor").as_deref(), limit)?;
    Ok(Response::new(&page))
}

/// Every command with a positive score for `query`, best first, ties in registry order.
pub fn rank(query: &str) -> Vec<CommandMatch> {
    let terms = discovery::query_words(query);
    let mut scored: Vec<(f64, &CommandSpec)> = registry::all()
        .into_iter()
        .map(|command| (score(command, &terms), command))
        .filter(|(score, _)| *score > 0.0)
        .collect();
    scored.sort_by(|left, right| right.0.total_cmp(&left.0));
    scored
        .into_iter()
        .map(|(score, command)| CommandMatch {
            command: command.command_line(),
            id: command.id.to_string(),
            summary: command.summary.to_string(),
            effect: command.effect_label(),
            score: discovery::rounded(score),
        })
        .collect()
}

/// The share of query words the command matches, each weighted by where it matched.
fn score(command: &CommandSpec, terms: &[String]) -> f64 {
    if terms.is_empty() {
        return 0.0;
    }
    let path: Vec<String> = command.path.iter().flat_map(|word| discovery::words(word)).collect();
    let synonyms: Vec<String> =
        command.synonyms.iter().flat_map(|word| discovery::words(word)).collect();
    let summary = discovery::words(command.summary);
    let arguments: Vec<String> = command
        .arguments
        .iter()
        .flat_map(|argument| discovery::words(&format!("{} {}", argument.name, argument.summary)))
        .collect();
    let description = discovery::words(command.description);

    let fields: [(&[String], f64); 5] =
        [(&path, 1.0), (&synonyms, 0.8), (&summary, 0.7), (&arguments, 0.4), (&description, 0.3)];
    let total: f64 = terms
        .iter()
        .map(|term| {
            fields
                .iter()
                .map(|(words, weight)| discovery::best_match(term, words) * weight)
                .fold(0.0, f64::max)
        })
        .sum();
    total / f64::from(u32::try_from(terms.len()).unwrap_or(u32::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn top(query: &str) -> String {
        rank(query).first().map(|item| item.id.clone()).unwrap_or_default()
    }

    #[test]
    fn ranks_the_intended_command_first() {
        assert_eq!(top("search flights from Austin to London"), "search");
        assert_eq!(top("cheapest trip across several months"), "scan");
        assert_eq!(top("open jaw into one city and home from another"), "scan");
        assert_eq!(top("how many searches do I have left"), "account.show");
        assert_eq!(top("get the result of an async search"), "archive.get");
        assert_eq!(top("which endpoint and api key are used"), "context.show");
        assert_eq!(top("find a command"), "cli.search");
        assert_eq!(top("search the documentation"), "docs.search");
        assert_eq!(top("read a documentation file"), "docs.show");
    }

    #[test]
    fn returns_nothing_for_unrelated_words() {
        assert!(rank("zebra xylophone").is_empty());
    }
}
