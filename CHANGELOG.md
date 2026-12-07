## 0.1.0 (2026-12-07)

### Features

#### Rewrite flights as an agent-first Rust command-line tool

`flights search` and `flights scan` keep every option of the TypeScript version, now in one Rust binary that writes JSON results, reports structured errors with stable exit statuses, and previews every command that spends SerpAPI credits with `--dry-run`.

- Find commands with `flights cli search`, inspect them with `flights schema`, and read the built-in documentation with `flights docs search`.
- `flights archive get` reads any search again for free, including one sent with `--async`.
- `flights account show` reports the searches left this month.
- `flights context show` reports the SerpAPI endpoint and whether a key is set.
- `--output text` and `--output csv` replace `--out table` and `--out csv`; `--raw` adds SerpAPI's response to the JSON result.
- The SerpAPI key comes only from `SERPAPI_API_KEY`; `--api-key` is gone.
- `scan --outof` is now `scan --out-of`.
- A scan reports searches that failed under `failures` with status `partial`, and stops when SerpAPI refuses the key or the account runs out of searches.
