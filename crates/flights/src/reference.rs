//! The CLI reference, generated from the registry and shipped as `docs/cli.md`.
//!
//! `mise run cli:reference` regenerates the file; a test fails when it is out of date.

use std::fmt::Write;

use crate::NAME;
use crate::failure::{ErrorCode, ErrorDocument};
use crate::registry::{self, ArgumentDescription, CommandDescription, RESOURCES};

const INTRODUCTION: &str = "\
`flights` is an agent-first command-line tool that searches Google Flights through SerpAPI. This \
page is generated from the command registry by `mise run cli:reference`; do not edit it by hand.

Every command follows one contract:

- **Results** are JSON on stdout, whether or not stdout is a terminal: compact when piped, \
indented on a terminal. `--output text` renders the same result for people, and `--output csv` \
renders the itineraries of `search`, `scan`, and `archive get` one per row. Warnings and errors \
go to stderr.
- **Credits.** `search` and `scan` spend SerpAPI search credits: one per search, unless SerpAPI \
answers from its one-hour cache, which is free. Every other command is free; discovery, \
`context show`, and `--dry-run` send nothing at all.
- **Dry runs.** Every command that spends credits accepts `--dry-run`, which validates the input \
and returns the result the command would produce, with `status` `dry-run`, the exact request or \
plan, and the `caveats` it cannot promise, without sending anything.
- **Statuses.** A search result's `status` is `completed`, `pending` (sent with `--async`; read \
it later with `flights archive get`), or `dry-run`. A scan's is `completed`, `partial` (some \
searches failed; `failures` lists them), or `dry-run`.
- **Collections** of discovery results return `items`, `hasMore`, and `nextCursor`; pass \
`nextCursor` back as `--cursor` until `hasMore` is false. A scan reports `matches` beside the \
`items` that `--top` and `--per-date` kept.
- **Failures** write one JSON document to stderr and exit with the code's status (see below). \
Nothing is written to stdout.
- **No command prompts.** Missing input fails at once with `INVALID_ARGUMENT`.
- **Credentials** come from `SERPAPI_API_KEY` only, never an argument, and never appear in \
output. Requests go to `FLIGHTS_SERPAPI_URL`, else `https://serpapi.com`. `flights context show` \
prints both without sending anything.

Discover a command with `flights cli search \"<task>\"`, inspect it with `flights schema \
<command>`, preview it with `--dry-run`, run it, and verify the result: `flights archive get \
<searchId>` reads any search again for free.";

/// The whole page.
///
/// # Panics
///
/// When a schema fails to serialize, which `serde_json` values never do.
pub fn render() -> String {
    let mut page = String::from("# CLI reference\n\n");
    page.push_str(INTRODUCTION);
    page.push_str(
        "\n## Errors\n\n| Code | Exit | Retryable | Meaning |\n| --- | --- | --- | --- |\n",
    );
    for code in ErrorCode::ALL {
        let _ = writeln!(
            page,
            "| `{}` | {} | {} | {} |",
            code.as_str(),
            code.exit_status(),
            if code.retryable() { "yes" } else { "no" },
            code.meaning()
        );
    }
    page.push_str("\nEvery failure writes this document to stderr:\n\n```json\n");
    page.push_str(
        &serde_json::to_string_pretty(&schemars::schema_for!(ErrorDocument))
            .expect("schemas serialize"),
    );
    page.push_str("\n```\n\n## Commands\n");
    for (resource, summary) in RESOURCES {
        let commands: Vec<CommandDescription> = registry::all()
            .into_iter()
            .filter(|command| command.path[0] == *resource)
            .map(registry::CommandSpec::describe)
            .collect();
        if commands.is_empty() {
            continue;
        }
        let _ = write!(page, "\n### `{resource}`\n\n{summary}.\n");
        for command in &commands {
            page.push_str(&command_section(command));
        }
    }
    page
}

fn command_section(command: &CommandDescription) -> String {
    let mut section = format!(
        "\n#### `{}`\n\n{}.\n\n{}\n\n",
        command.command, command.summary, command.description
    );
    let effect = match &command.effect.what {
        Some(what) => format!("spends {what}"),
        None => "reads only, free".to_string(),
    };
    let requires = if command.requires.is_empty() {
        format!("nothing beyond `{NAME}`")
    } else {
        command
            .requires
            .iter()
            .map(|requirement| format!("`{requirement}`"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let _ = writeln!(
        section,
        "- **Effect:** {effect}\n- **Requires:** {requires}\n- **Dry run:** {}\n- **Idempotent:** {}\n- **Errors:** {}\n",
        if command.dry_run { "yes" } else { "no" },
        if command.idempotent { "yes" } else { "no" },
        command
            .errors
            .iter()
            .map(|error| format!("`{}`", error.code))
            .collect::<Vec<_>>()
            .join(", ")
    );
    section.push_str(&argument_table(&command.arguments));
    section.push('\n');
    section.push_str("Examples:\n\n```sh\n");
    for example in &command.examples {
        let _ = writeln!(section, "# {}\n{}", example.summary, example.command);
    }
    section.push_str("```\n\nResult schema:\n\n```json\n");
    section.push_str(&serde_json::to_string_pretty(&command.output).unwrap_or_default());
    section.push_str("\n```\n");
    section
}

fn argument_table(arguments: &[ArgumentDescription]) -> String {
    let mut table = String::from(
        "| Argument | Type | Required | Default | Description |\n| --- | --- | --- | --- | --- |\n",
    );
    for argument in arguments {
        let value_type = match (&argument.accepted_values, argument.minimum, argument.maximum) {
            (Some(values), _, _) => {
                values.iter().map(|value| format!("`{value}`")).collect::<Vec<_>>().join(", ")
            }
            (None, Some(minimum), Some(maximum)) => format!("integer, {minimum}–{maximum}"),
            (None, Some(minimum), None) => format!("integer, at least {minimum}"),
            _ if argument.pattern.is_some() => "date, `YYYY-MM-DD`".to_string(),
            _ => argument.value_type.clone(),
        };
        let value_type = match (&argument.delimiter, argument.multiple) {
            (Some(delimiter), _) => format!("{value_type}, repeatable or joined by `{delimiter}`"),
            (None, true) => format!("{value_type}, repeatable"),
            (None, false) => value_type,
        };
        let mut summary = argument.summary.clone();
        if !argument.conflicts_with.is_empty() {
            summary.push_str(&format!(". Not with --{}", argument.conflicts_with.join(", --")));
        }
        if !argument.requires.is_empty() {
            summary.push_str(&format!(". Needs --{}", argument.requires.join(", --")));
        }
        let _ = writeln!(
            table,
            "| `{}` | {} | {} | {} | {} |",
            argument.usage,
            value_type.replace('|', "\\|"),
            if argument.required { "yes" } else { "no" },
            argument
                .default
                .as_deref()
                .map(|default| if default.is_empty() {
                    "empty".into()
                } else {
                    format!("`{default}`")
                })
                .unwrap_or_else(|| "—".into()),
            summary.replace('|', "\\|")
        );
    }
    table
}
