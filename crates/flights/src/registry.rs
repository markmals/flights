//! The command registry: the one declaration of every operation `flights` performs.
//!
//! The parser, `--help`, `flights schema`, the `flights cli search` index, and the CLI reference
//! (`docs/cli.md`) are all generated from these entries, and the tests in `tests/cli/registry.rs`
//! fail when the parser, the runtime defaults, or the examples drift from them.

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use crate::NAME;
use crate::failure::{ErrorCode, Failure};
use crate::invocation::Invocation;
use crate::response::Response;

/// One operation, declared once.
pub struct CommandSpec {
    /// Stable identifier, the command path joined with dots: `archive.get`.
    pub id: &'static str,
    /// The words after `flights`: `["archive", "get"]`.
    pub path: &'static [&'static str],
    /// One line, shown in search results and `--help` listings.
    pub summary: &'static str,
    /// Everything an agent needs to use the command correctly, in prose.
    pub description: &'static str,
    /// The command's own arguments; `--output` is added to every command.
    pub arguments: &'static [ArgumentSpec],
    pub effect: Effect,
    pub requires: &'static [Requirement],
    /// Whether the command accepts `--dry-run`. Every command that spends credits does.
    pub dry_run: bool,
    /// Whether running it twice with the same input costs and changes no more than running it
    /// once.
    pub idempotent: bool,
    /// Whether `--output csv` renders the result as rows: the commands that return itineraries.
    pub csv: bool,
    /// Every error code the command can return, besides `INTERNAL`.
    pub errors: &'static [ErrorCode],
    /// At least one example. Each one runs against a fake SerpAPI in the test suite, and its
    /// result must match `output_schema`.
    pub examples: &'static [Example],
    /// Words an agent might use for this operation that its name and summary do not contain.
    pub synonyms: &'static [&'static str],
    /// JSON Schema for the result on stdout.
    pub output_schema: fn() -> schemars::Schema,
    pub run: fn(&Invocation) -> Result<Response, Failure>,
}

/// What an operation costs.
#[derive(Clone, Copy)]
pub enum Effect {
    /// Reads local or remote state and costs nothing.
    Reads,
    /// Sends requests that spend what it names.
    Spends(&'static str),
}

/// What an operation needs at run time beyond `flights` itself.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Requirement {
    /// Network access to the SerpAPI endpoint `flights context show` reports.
    Network,
    /// A SerpAPI key in `SERPAPI_API_KEY`.
    Credentials,
}

impl Requirement {
    pub fn as_str(self) -> &'static str {
        match self {
            Requirement::Network => "network",
            Requirement::Credentials => "credentials",
        }
    }
}

#[derive(Clone, Copy)]
pub struct ArgumentSpec {
    /// Kebab-case. A flag or option is passed as `--<name>`; a positional is passed bare.
    pub name: &'static str,
    pub kind: ArgumentKind,
    pub value: ValueKind,
    pub required: bool,
    /// The value used when the argument is absent. Clap applies it, so it is the runtime default.
    pub default: Option<&'static str>,
    /// A positional or option that accepts several values.
    pub multiple: bool,
    /// Several values may also be given at once, separated by this character.
    pub delimiter: Option<char>,
    /// Arguments this one cannot be combined with.
    pub conflicts_with: &'static [&'static str],
    /// Arguments that must accompany this one.
    pub requires: &'static [&'static str],
    /// The heading `--help` lists the argument under, such as `Filters`.
    pub group: Option<&'static str>,
    pub summary: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ArgumentKind {
    Positional,
    Option,
    Flag,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ValueKind {
    String,
    /// A whole number the parser checks against its bounds.
    Integer {
        min: u64,
        max: Option<u64>,
    },
    /// A calendar date: see [`DATE_PATTERN`].
    Date,
    /// Free text, `@<path>` to read a file, or `-` to read stdin.
    Text,
    Choice(&'static [&'static str]),
    Boolean,
}

/// What a date looks like.
pub const DATE_PATTERN: &str = "^[0-9]{4}-[0-9]{2}-[0-9]{2}$";

impl ValueKind {
    pub fn type_name(self) -> &'static str {
        match self {
            ValueKind::String => "string",
            ValueKind::Integer { .. } => "integer",
            ValueKind::Date => "date",
            ValueKind::Text => "text",
            ValueKind::Choice(_) => "choice",
            ValueKind::Boolean => "boolean",
        }
    }

    pub fn accepted_values(self) -> Option<&'static [&'static str]> {
        match self {
            ValueKind::Choice(values) => Some(values),
            _ => None,
        }
    }
}

impl ArgumentSpec {
    const fn new(
        name: &'static str,
        kind: ArgumentKind,
        value: ValueKind,
        summary: &'static str,
    ) -> ArgumentSpec {
        ArgumentSpec {
            name,
            kind,
            value,
            required: false,
            default: None,
            multiple: false,
            delimiter: None,
            conflicts_with: &[],
            requires: &[],
            group: None,
            summary,
        }
    }

    pub const fn positional(
        name: &'static str,
        value: ValueKind,
        summary: &'static str,
    ) -> ArgumentSpec {
        ArgumentSpec::new(name, ArgumentKind::Positional, value, summary)
    }

    pub const fn option(
        name: &'static str,
        value: ValueKind,
        summary: &'static str,
    ) -> ArgumentSpec {
        ArgumentSpec::new(name, ArgumentKind::Option, value, summary)
    }

    pub const fn flag(name: &'static str, summary: &'static str) -> ArgumentSpec {
        ArgumentSpec::new(name, ArgumentKind::Flag, ValueKind::Boolean, summary)
    }

    pub const fn required(mut self) -> ArgumentSpec {
        self.required = true;
        self
    }

    pub const fn default(mut self, value: &'static str) -> ArgumentSpec {
        self.default = Some(value);
        self
    }

    pub const fn multiple(mut self) -> ArgumentSpec {
        self.multiple = true;
        self
    }

    /// Accepts several values, repeated or joined by `delimiter`.
    pub const fn delimited(mut self, delimiter: char) -> ArgumentSpec {
        self.multiple = true;
        self.delimiter = Some(delimiter);
        self
    }

    pub const fn conflicts_with(mut self, names: &'static [&'static str]) -> ArgumentSpec {
        self.conflicts_with = names;
        self
    }

    pub const fn requires(mut self, names: &'static [&'static str]) -> ArgumentSpec {
        self.requires = names;
        self
    }

    pub const fn group(mut self, group: &'static str) -> ArgumentSpec {
        self.group = Some(group);
        self
    }
}

pub struct Example {
    pub summary: &'static str,
    /// The arguments after `flights`.
    pub args: &'static [&'static str],
}

const OUTPUT_SUMMARY: &str =
    "Result format: JSON (compact when piped, indented on a terminal) or text for humans";

/// `--output` for a command whose result has no rows.
pub static OUTPUT: ArgumentSpec =
    ArgumentSpec::option("output", ValueKind::Choice(&["json", "text"]), OUTPUT_SUMMARY)
        .default("json");

/// `--output` for a command that returns itineraries, which `csv` renders one per row.
pub static OUTPUT_WITH_CSV: ArgumentSpec = ArgumentSpec::option(
    "output",
    ValueKind::Choice(&["json", "text", "csv"]),
    "Result format: JSON (compact when piped, indented on a terminal), text for humans, or CSV \
     with one itinerary per row",
)
.default("json");

/// The `--dry-run` flag every command that spends credits declares.
pub const DRY_RUN: ArgumentSpec = ArgumentSpec::flag(
    "dry-run",
    "Validate the input and return the result the command would produce, without sending any \
     request to SerpAPI",
);

/// The resource groups, in the order `--help` lists them, with a summary of each.
pub const RESOURCES: &[(&str, &str)] = &[
    ("cli", "Find the command for a task"),
    ("schema", "Inspect a command's full specification"),
    ("docs", "Search and read flights' documentation"),
    ("context", "Show the SerpAPI endpoint and key commands use"),
    ("search", "Search Google Flights once, with every SerpAPI option"),
    ("scan", "Find the best trip across a date window and open-jaw cities"),
    ("archive", "Read searches SerpAPI has stored"),
    ("account", "Show the SerpAPI plan and searches left"),
];

/// Every command, in the order discovery lists them.
pub fn all() -> Vec<&'static CommandSpec> {
    crate::commands::GROUPS.iter().flat_map(|group| group.iter()).collect()
}

pub fn find(path: &[&str]) -> Option<&'static CommandSpec> {
    all().into_iter().find(|command| command.path == path)
}

impl CommandSpec {
    pub fn command_line(&self) -> String {
        format!("{NAME} {}", self.path.join(" "))
    }

    pub fn effect_label(&self) -> String {
        match self.effect {
            Effect::Reads => "reads".to_string(),
            Effect::Spends(what) => format!("spends {what}"),
        }
    }

    /// `--output`, with `csv` for the commands that return itineraries.
    pub fn output_argument(&self) -> &'static ArgumentSpec {
        if self.csv { &OUTPUT_WITH_CSV } else { &OUTPUT }
    }

    /// The command's arguments followed by `--output`.
    pub fn all_arguments(&self) -> impl Iterator<Item = &'static ArgumentSpec> {
        self.arguments.iter().chain(std::iter::once(self.output_argument()))
    }

    /// The full entry `flights schema <command>` returns.
    pub fn describe(&self) -> CommandDescription {
        let errors = self
            .errors
            .iter()
            .chain(std::iter::once(&ErrorCode::Internal))
            .map(|code| ErrorDescription {
                code: code.as_str().to_string(),
                exit: code.exit_status(),
                retryable: code.retryable(),
                meaning: code.meaning().to_string(),
            })
            .collect();
        CommandDescription {
            id: self.id.to_string(),
            command: self.command_line(),
            summary: self.summary.to_string(),
            description: self.description.to_string(),
            arguments: self.all_arguments().map(ArgumentSpec::describe).collect(),
            effect: match self.effect {
                Effect::Reads => EffectDescription { kind: "reads".into(), what: None },
                Effect::Spends(what) => {
                    EffectDescription { kind: "spends".into(), what: Some(what.to_string()) }
                }
            },
            requires: self
                .requires
                .iter()
                .map(|requirement| requirement.as_str().to_string())
                .collect(),
            dry_run: self.dry_run,
            idempotent: self.idempotent,
            errors,
            examples: self
                .examples
                .iter()
                .map(|example| ExampleDescription {
                    summary: example.summary.to_string(),
                    command: example_command_line(example),
                })
                .collect(),
            output: (self.output_schema)().to_value(),
        }
    }
}

/// A command's full specification, as `flights schema <command>` returns it.
#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CommandDescription {
    /// Stable identifier: the command path joined with dots.
    pub id: String,
    /// The command to run, without arguments.
    pub command: String,
    pub summary: String,
    pub description: String,
    /// The command's own arguments, then `--output`.
    pub arguments: Vec<ArgumentDescription>,
    pub effect: EffectDescription,
    /// What the command needs besides flights: `network` is access to the SerpAPI endpoint
    /// `flights context show` reports; `credentials` is a SerpAPI key in SERPAPI_API_KEY.
    pub requires: Vec<String>,
    /// Whether the command accepts `--dry-run`.
    pub dry_run: bool,
    /// Whether running it twice with the same input costs and changes no more than running it
    /// once.
    pub idempotent: bool,
    /// Every error the command can report on stderr.
    pub errors: Vec<ErrorDescription>,
    pub examples: Vec<ExampleDescription>,
    /// JSON Schema of the result the command writes to stdout.
    pub output: Value,
}

#[derive(Serialize, JsonSchema)]
pub struct EffectDescription {
    /// `reads`, or `spends` for a command that costs SerpAPI search credits.
    pub kind: String,
    /// What a spending command costs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub what: Option<String>,
}

#[derive(Serialize, JsonSchema)]
pub struct ErrorDescription {
    pub code: String,
    /// The exit status the error sets.
    pub exit: u8,
    /// Whether retrying the same command can succeed.
    pub retryable: bool,
    pub meaning: String,
}

#[derive(Serialize, JsonSchema)]
pub struct ExampleDescription {
    pub summary: String,
    pub command: String,
}

#[derive(Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArgumentDescription {
    pub name: String,
    /// `positional`, `option`, or `flag`.
    pub kind: String,
    /// How to write it: `<query>`, `--max-price <integer>`, `--dry-run`.
    pub usage: String,
    /// `string`, `integer`, `date` (matches `pattern`), `text` (text, `@<file>`, or `-` for
    /// stdin), `choice`, or `boolean`.
    #[serde(rename = "type")]
    pub value_type: String,
    pub required: bool,
    pub default: Option<String>,
    /// Whether it accepts several values, by repeating it or joining them with `delimiter`.
    pub multiple: bool,
    /// The character that separates several values given at once.
    pub delimiter: Option<String>,
    /// The only values a `choice` accepts.
    pub accepted_values: Option<Vec<String>>,
    /// The smallest `integer` accepted.
    pub minimum: Option<u64>,
    /// The largest `integer` accepted.
    pub maximum: Option<u64>,
    /// The regular expression a `date` matches.
    pub pattern: Option<String>,
    /// Arguments it cannot be combined with.
    pub conflicts_with: Vec<String>,
    /// Arguments that must accompany it.
    pub requires: Vec<String>,
    /// The group it belongs to, such as `Filters`.
    pub group: Option<String>,
    pub summary: String,
}

pub fn example_command_line(example: &Example) -> String {
    let words: Vec<String> = example.args.iter().map(|arg| shell_word(arg)).collect();
    format!("{NAME} {}", words.join(" "))
}

fn shell_word(word: &str) -> String {
    let plain = !word.is_empty()
        && word
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "-_./@=:,".contains(character));
    if plain { word.to_string() } else { format!("'{}'", word.replace('\'', r"'\''")) }
}

impl ArgumentSpec {
    pub fn usage(&self) -> String {
        match self.kind {
            ArgumentKind::Positional => format!("<{}>", self.name),
            ArgumentKind::Option => format!("--{} <{}>", self.name, self.value.type_name()),
            ArgumentKind::Flag => format!("--{}", self.name),
        }
    }

    pub fn describe(&self) -> ArgumentDescription {
        let (minimum, maximum) = match self.value {
            ValueKind::Integer { min, max } => (Some(min), max),
            _ => (None, None),
        };
        let names = |names: &[&str]| names.iter().map(|name| (*name).to_string()).collect();
        ArgumentDescription {
            name: self.name.to_string(),
            kind: match self.kind {
                ArgumentKind::Positional => "positional",
                ArgumentKind::Option => "option",
                ArgumentKind::Flag => "flag",
            }
            .to_string(),
            usage: self.usage(),
            value_type: self.value.type_name().to_string(),
            required: self.required,
            default: self.default.map(str::to_string),
            multiple: self.multiple,
            delimiter: self.delimiter.map(String::from),
            accepted_values: self.value.accepted_values().map(names),
            minimum,
            maximum,
            pattern: (self.value == ValueKind::Date).then(|| DATE_PATTERN.to_string()),
            conflicts_with: names(self.conflicts_with),
            requires: names(self.requires),
            group: self.group.map(str::to_string),
            summary: self.summary.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn examples_quote_words_a_shell_would_split() {
        let example = Example { summary: "", args: &["docs", "search", "Bob's trip"] };
        assert_eq!(example_command_line(&example), format!("{NAME} docs search 'Bob'\\''s trip'"));
    }

    #[test]
    fn airport_lists_and_legs_need_no_quotes() {
        let example = Example { summary: "", args: &["search", "--leg", "AUS:CDG,ORY:2027-03-10"] };
        assert_eq!(
            example_command_line(&example),
            format!("{NAME} search --leg AUS:CDG,ORY:2027-03-10")
        );
    }
}
