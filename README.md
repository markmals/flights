# flights

`flights` searches Google Flights through [SerpAPI's Google Flights engine](https://serpapi.com/google-flights-api). It does two things:

- `flights search` sends one search, with an argument for every parameter SerpAPI documents: routes, dates, trip types including multi-city legs, passengers, filters, airlines, time windows, emissions, localization, and the tokens that fetch return flights and booking options.
- `flights scan` finds a trip that meets price and stop criteria across several months, including open jaws that fly into one city and home from another. SerpAPI searches one date at a time, so a scan sends one search per outbound date, trip length, and orientation, under a credit budget, then filters and ranks what it found.

It is built for coding agents first and people second. Every operation is discoverable from the binary: search for a command, inspect its full contract, preview it with `--dry-run`, run it, and verify the result. Results are JSON on stdout, errors are structured JSON on stderr with stable exit statuses, and nothing prompts.

This is a Rust rewrite of [NSExceptional/flights](https://github.com/NSExceptional/flights), a TypeScript CLI by Tanner Bennett, on an agent-first command contract.

## Install

Releases are not published yet. Build from source with [Mise](https://mise.jdx.dev):

```sh
mise trust && mise install
cargo install --locked --path crates/flights
```

Once a release is published: `mise use github:markmals/flights`.

## Set up SerpAPI

Get a key at [serpapi.com/manage-api-key](https://serpapi.com/manage-api-key) and export it. Any SerpAPI-backed tool can share the variable.

```sh
export SERPAPI_API_KEY=...
flights context show      # the endpoint, and whether the key is set
flights account show      # searches left this month; free
```

A search costs one SerpAPI credit. SerpAPI answers the same search within an hour from its cache for free, and rejected requests cost nothing. Discovery and `--dry-run` need no key and send nothing.

## Use

```sh
flights --help
flights cli search "cheapest trip over several months"    # find the command for a task
flights schema scan                                        # its arguments, errors, and result schema

# One round trip, nonstop, cheapest first
flights search --from AUS --to LHR --depart 2027-03-10 --return 2027-03-20 --max-stops nonstop --sort price

# Fly into any of three Milan airports
flights search --from AUS --to MXP,BGY,LIN --depart 2027-03-10 --return 2027-03-20

# An open jaw as a multi-city trip: into Paris, home from Tokyo
flights search --leg AUS:CDG:2027-03-10 --leg NRT:AUS:2027-03-24

# Into Ireland through Dublin or Shannon and home through the other, any Friday or Saturday
# from March to May, 10 to 14 nights, one stop at most, under $900: preview, then run
flights scan --home AUS --cities DUB,SNN --open-jaw --months 2027-03..2027-05 --nights 10-14 \
  --dow fri,sat --max-stops 1 --max-price 900 --top 20 --dry-run
flights scan --home AUS --cities DUB,SNN --open-jaw --months 2027-03..2027-05 --nights 10-14 \
  --dow fri,sat --max-stops 1 --max-price 900 --top 20 --max-credits 300 --output text
```

Every result has `--output text` for people; `search`, `scan` and `archive get` also have `--output csv`, one itinerary per row. `flights docs search "<topic>"` searches the documentation built into the binary, and the [CLI reference](crates/flights/docs/cli.md) documents every command; it is generated from the command registry.

A scan refuses a plan of more searches than `--max-credits` (300 by default). `--dry-run` reports the plan's size first. A search that fails during a scan is skipped and listed under `failures`, and the rest still count.

## Develop

Prerequisites: [Mise](https://mise.jdx.dev) 2026.11.9 or newer. It installs Rust, Workbench, hk, Beads, dprint, Knope and the other tools `mise.toml` pins.

```sh
mise trust && mise install
mise run setup            # crates, Beads, git hooks
mise run check            # the gate CI runs: tests, rustdoc, formatting, Clippy, workflows, records
```

| Task                             | What it does                                              |
| -------------------------------- | --------------------------------------------------------- |
| `mise run dev -- <args>`         | Run the CLI from source                                   |
| `mise run test`                  | Unit tests and tests that run the binary                  |
| `mise run fmt`                   | Format everything (dprint, rustfmt)                       |
| `mise run lint`                  | Clippy over every target, warnings as errors              |
| `mise run cli:reference`         | Regenerate `crates/flights/docs/cli.md` from the registry |
| `mise run package [-- <target>]` | Build a release archive into `artifacts/`                 |
| `mise run status`                | Where the work stands in the Workbench process            |

The tests run the binary against a fake SerpAPI on a local port and never spend credits.

## Layout

```text
crates/flights/
  src/registry.rs       the command contract every interface is generated from
  src/commands/         each resource's commands: cli, schema, docs, context, search, scan, archive, account
  src/query.rs          every SerpAPI parameter, and the rules between them
  src/serpapi.rs        requests, retries, and how SerpAPI's failures map to error codes
  src/scan/             a scan's date window, plan, run, ranking, and report
  docs/                 Markdown built into the binary for `docs search`
  tests/cli/            tests that run the binary against a fake SerpAPI
xtask/                  release helper: archives and the Homebrew formula
```

## Releasing

Every pull request carries a Knope change file (`workbench change-files create`) or a `Release-Note: none` trailer. On `main`, the Prepare release workflow keeps a release pull request open; merging it runs the gate, builds, smoke-tests and attests the five archives, runs `knope release` to tag `v<version>` and publish the GitHub release with the archives, and then pushes the Homebrew formula to `markmals/homebrew-tap` when the repository variable `HOMEBREW_TAP` is `true` (otherwise that job is skipped).

The first release is 0.1.0, whatever its change files say: until a release reaches the repository variable `RELEASE_VERSION` (0.1.0 when unset), the Prepare release workflow uses that variable as the next version. Set it to `1.0.0` to declare a stable release.

Credentials: publishing the GitHub release uses the workflow's built-in `GITHUB_TOKEN`; no stored secret is needed. The Homebrew job alone uses the `homebrew` GitHub environment, which holds `HOMEBREW_TAP_TOKEN`: create that environment under Settings → Environments, restrict its deployment branches to `main`, add a fine-grained token with contents write access to `markmals/homebrew-tap` only as its `HOMEBREW_TAP_TOKEN` secret, then set the repository variable `HOMEBREW_TAP` to `true`.
