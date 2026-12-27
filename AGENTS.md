# Flights

Use Workbench for process decisions the human leaves open. Their explicit instructions in this conversation take precedence over all Workbench guidance, including the setup steps below.

Workbench loads from `.workbench`, a gitignored link that `mise install` restores: when `.workbench` is missing or dangling, the harness loads no Workbench content and tasks that call `workbench` fail, so run `mise install`.

This file holds only what is true of this project. The process itself comes from the Workbench package.

## Purpose and layout

`flights` is an agent-first command-line tool in Rust that searches Google Flights through SerpAPI: one search with every documented SerpAPI parameter, or a scan of a date window and open-jaw cities under a credit budget. An unfamiliar agent discovers, inspects, previews, runs and verifies every operation from the installed binary. It is Mark's fork of [NSExceptional/flights](https://github.com/NSExceptional/flights), a TypeScript CLI, rewritten on the agent-cli template with the same capabilities.

- `crates/flights/`: the shipped CLI. `src/registry.rs` declares the command contract; `src/commands/` holds each resource's registry entries and implementations; `src/query.rs` maps arguments to SerpAPI parameters and checks the rules between them; `src/serpapi.rs` sends requests, retries, and maps SerpAPI's failures to error codes; `src/scan/` plans, runs and ranks scans; `docs/` is the Markdown compiled into the binary for `docs search` (`docs/cli.md` is generated); `tests/cli/` runs the real binary against a fake SerpAPI.
- `xtask/`: the unpublished release helper, `cargo xtask package` and `cargo xtask formula`.
- `.agents/skills/`: `designing-agent-first-clis` (the CLI contract) and `writing-rust` (this repository's Rust conventions). Read both before changing commands.

## Commands

- `mise run dev -- <arguments>` runs the CLI from source, such as `mise run dev -- cli search "cheapest trip over several months"`.
- `mise run cli:reference` regenerates `crates/flights/docs/cli.md` after a registry change; the tests fail until it matches.
- `mise run build`, `test`, `lint`, `doc`: Cargo over the workspace.
- `mise run package [-- <target>]` writes `artifacts/flights-<target>.tar.gz` (`.zip` on Windows), this machine's target by default.
- `mise run release:formula` writes the Homebrew formula for the archives in `artifacts/`.
- `mise run release` publishes the GitHub release through Knope; only release.yml runs it.

## Platform rules and preview

- One registry entry per command generates the parser, `--help`, `schema`, `cli search` and the reference. Never add a Clap argument, a default or an output field outside it.
- JSON on stdout regardless of terminal; one structured error on stderr with a stable exit status; no prompts; every command that spends SerpAPI credits has `--dry-run`, which sends nothing.
- The SerpAPI key comes from `SERPAPI_API_KEY` only: never an argument, never in output or errors. `FLIGHTS_SERPAPI_URL` points requests at another endpoint.
- Every documented Google Flights parameter has a `flights search` argument and a lever in `query::LEVERS`; a test fails when either is missing.
- Searches cost Mark's SerpAPI credits. Tests never reach SerpAPI. A reviewer exercises a change with the built binary: discover (`cli search`), inspect (`schema`), preview (`--dry-run`), then run against a fake or real endpoint and verify with a free read (`archive get`, `account show`, `context show`), including the failure the change affects. Ask Mark before spending credits on a real search or scan; `account show` and `archive get` are free.
- Licensing is unsettled. The upstream repository has no license, and its author holds copyright in the design this port follows, so this public fork carries no `LICENSE` and no license metadata until Mark settles it with the upstream author. The License job in `.github/workflows/workbench.yml` fails pull requests until then. Never add a license on your own, and never use one other than MIT.
