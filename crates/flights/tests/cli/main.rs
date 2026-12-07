//! Process-level tests: each one runs the real `flights` binary, against a fake SerpAPI when it
//! sends anything.
//!
//! One test binary keeps link time down and lets every module share `support`.

mod discovery;
mod reference;
mod registry;
mod scan;
mod search;
mod serpapi;
mod support;
