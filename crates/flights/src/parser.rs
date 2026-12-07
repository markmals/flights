//! The Clap parser, generated from the registry.

use clap::builder::{PossibleValuesParser, RangedU64ValueParser};
use clap::{Arg, ArgAction, Command};

use crate::NAME;
use crate::dates;
use crate::registry::{self, ArgumentKind, ArgumentSpec, CommandSpec, RESOURCES, ValueKind};

const ORIENTATION: &str = "\
Flights searches Google Flights through SerpAPI: one search with every SerpAPI option, or a scan \
of a date window and open-jaw cities under a credit budget. Searches spend SerpAPI credits and \
need SERPAPI_API_KEY; discovering, inspecting, and previewing with --dry-run need neither.

Results are JSON on stdout; diagnostics and structured errors go to stderr. Pass --output text \
for a human rendering.";

const DISCOVERY: &str = "\
Discover before you run:
  flights cli search \"<task>\"     find the command for a task
  flights schema <command>        arguments, defaults, effects, errors, examples
  flights docs search \"<topic>\"   search the concepts and the CLI reference
  flights context show            the SerpAPI endpoint, and whether a key is set

Commands that spend credits accept --dry-run, which sends nothing. No command prompts.";

pub fn build() -> Command {
    let mut root = Command::new(NAME)
        .version(env!("CARGO_PKG_VERSION"))
        .about(ORIENTATION)
        .after_help(DISCOVERY)
        .subcommand_required(true)
        .disable_help_subcommand(true);

    let commands = registry::all();
    for (resource, summary) in RESOURCES {
        let members: Vec<&CommandSpec> =
            commands.iter().copied().filter(|command| command.path[0] == *resource).collect();
        root = match members.as_slice() {
            [] => root,
            [single] if single.path.len() == 1 => root.subcommand(leaf(single)),
            _ => {
                let mut group = Command::new(*resource)
                    .about(*summary)
                    .subcommand_required(true)
                    .disable_help_subcommand(true);
                for member in members {
                    group = group.subcommand(leaf(member));
                }
                root.subcommand(group)
            }
        };
    }
    root
}

fn leaf(spec: &CommandSpec) -> Command {
    let name = *spec.path.last().expect("a command path has at least one word");
    let mut command = Command::new(name)
        .about(spec.summary)
        .long_about(format!("{}\n\n{}", spec.summary, spec.description))
        .after_help(examples_help(spec));
    for argument in spec.all_arguments() {
        command = command.arg(clap_arg(argument));
    }
    command
}

fn examples_help(spec: &CommandSpec) -> String {
    let mut help = format!("Effect: {}\n\nExamples:", spec.effect_label());
    for example in spec.examples {
        help.push_str(&format!(
            "\n  {}\n      {}",
            registry::example_command_line(example),
            example.summary
        ));
    }
    help
}

fn clap_arg(spec: &ArgumentSpec) -> Arg {
    let mut arg = Arg::new(spec.name).help(spec.summary);
    arg = match spec.kind {
        ArgumentKind::Positional => arg.value_name(spec.name.to_uppercase()),
        ArgumentKind::Option => {
            arg.long(spec.name).value_name(spec.value.type_name().to_uppercase())
        }
        ArgumentKind::Flag => arg.long(spec.name),
    };
    arg = match spec.value {
        ValueKind::Boolean => arg.action(ArgAction::SetTrue),
        ValueKind::Integer { min, max } => arg
            .value_parser(RangedU64ValueParser::<u64>::new().range(min..=max.unwrap_or(u64::MAX))),
        ValueKind::Date => arg.value_parser(parse_date),
        ValueKind::Choice(values) => {
            arg.value_parser(PossibleValuesParser::new(values.iter().copied()))
        }
        ValueKind::String | ValueKind::Text => arg,
    };
    if let Some(group) = spec.group {
        arg = arg.help_heading(group);
    }
    arg = arg.conflicts_with_all(spec.conflicts_with);
    for required in spec.requires {
        arg = arg.requires(*required);
    }
    if spec.kind != ArgumentKind::Flag {
        arg = arg.required(spec.required);
        if spec.multiple {
            arg = match spec.kind {
                ArgumentKind::Positional => arg.num_args(if spec.required { 1.. } else { 0.. }),
                _ => arg.action(ArgAction::Append),
            };
        }
        if let Some(delimiter) = spec.delimiter {
            arg = arg.value_delimiter(delimiter);
        }
        if let Some(default) = spec.default {
            arg = arg.default_value(default);
        }
    }
    arg
}

/// Accepts a calendar date written `YYYY-MM-DD`.
fn parse_date(value: &str) -> Result<String, String> {
    match dates::parse(value) {
        Some(_) => Ok(value.to_string()),
        None => Err("use a calendar date written YYYY-MM-DD, such as 2027-03-10".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_generated_parser_is_well_formed() {
        build().debug_assert();
    }
}
