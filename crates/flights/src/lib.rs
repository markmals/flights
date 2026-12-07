//! Flights: an agent-first command-line tool that searches Google Flights through SerpAPI.
//!
//! The binary is a shell around [`app::run`]. Every command is declared once in the
//! [`registry`]; the parser, `--help`, `schema`, `cli search`, and the CLI reference are generated
//! from it.

pub mod app;
pub mod commands;
pub mod dates;
pub mod discovery;
pub mod docs;
pub mod failure;
pub mod invocation;
pub mod itinerary;
pub mod parser;
pub mod query;
pub mod reference;
pub mod registry;
pub mod render;
pub mod response;
pub mod scan;
pub mod search_result;
pub mod serpapi;

/// The executable's name, as commands and suggestions spell it.
pub const NAME: &str = env!("CARGO_PKG_NAME");
