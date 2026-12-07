//! Every resource's commands. Each module declares its registry entries in `COMMANDS`.

use crate::registry::CommandSpec;

pub mod account;
pub mod archive;
pub mod cli;
pub mod context;
pub mod docs;
pub mod scan;
pub mod schema;
pub mod search;

/// The registry, by resource, in the order discovery lists them.
pub static GROUPS: &[&[CommandSpec]] = &[
    cli::COMMANDS,
    schema::COMMANDS,
    docs::COMMANDS,
    context::COMMANDS,
    search::COMMANDS,
    scan::COMMANDS,
    archive::COMMANDS,
    account::COMMANDS,
];
