---
title: A Vision for Flights
updated: 2026-12-07
---

# A Vision for Flights

## Introduction

Flights answers flight questions that Google Flights' own interface makes tedious: the cheapest way into a country through one city and home through another, on any weekend across three months, under a price and a stop limit. It reaches Google Flights through SerpAPI, which searches one route and date at a time and charges per search, so the tool's job is to turn a question into the fewest searches that answer it and to rank what comes back. It is built for coding agents acting for a traveler first, and for the traveler at a terminal second.

## Goals

- Every SerpAPI Google Flights parameter is reachable, so no question needs a different tool.
- A question that spans dates or cities is one command, with its cost known before anything is spent.
- An agent that has never seen the tool can find, check, preview, run and verify any operation from the binary alone.
- No search is spent by accident: credits are spent only by commands that say so, within a stated budget.

## Minimum viable product

`flights search` sends any single Google Flights search SerpAPI supports and returns its itineraries with the tokens that continue it. `flights scan` searches a date window and open-jaw orientations under a credit budget, filters on what SerpAPI cannot, and ranks the results. Both preview with `--dry-run`, and every command is discoverable through `cli search`, `schema`, `docs search` and `context show`.

## Design principles

- **Cost is part of the contract.** Every command declares whether it spends credits; those that do accept `--dry-run`, and a scan refuses a plan over its budget.
- **Fail before spending.** Rules SerpAPI documents between parameters are checked locally, so a malformed request never reaches SerpAPI.
- **Partial is not failed.** A scan reports what it found and which searches failed, rather than discarding good results for one bad date.
- **The key stays out of sight.** Credentials come from the environment only and never appear in arguments, results or errors.

## Beyond the minimum

- Caching answers locally beyond SerpAPI's one-hour cache, so repeated scans across days cost less. It needs a store and an expiry policy the minimum avoids.
- Price tracking over time, re-running a saved scan and reporting changes. It needs scheduling and persistence.
- Other flight sources besides SerpAPI. The registry would carry a provider per command.

## Non-goals

- Booking flights. Booking options are returned as SerpAPI reports them; purchasing happens with the airline or agent.
- A graphical interface. The command contract serves agents and terminals; another interface can be built on it.

## Revision history

| Date       | Change                                                        | Related proposal |
| ---------- | ------------------------------------------------------------- | ---------------- |
| 2026-12-07 | Created this vision for the Rust rewrite of the original CLI. | N/A              |
