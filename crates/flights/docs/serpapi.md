# SerpAPI

Every search goes through [SerpAPI's Google Flights engine](https://serpapi.com/google-flights-api). `flights` needs a SerpAPI account and its private key.

## The key

Set `SERPAPI_API_KEY` to the key at <https://serpapi.com/manage-api-key>. No argument takes the key, and no output contains it, errors included. Any SerpAPI-backed tool can share the variable.

```sh
export SERPAPI_API_KEY=...
flights context show     # whether the key is set, without sending anything
flights account show     # whether SerpAPI accepts it, for free
```

Without a key, `search`, `scan`, `archive get`, and `account show` fail with `UNAUTHENTICATED`. Discovery, `context show`, and every `--dry-run` work without one.

## The endpoint

Requests go to `https://serpapi.com`, or to `FLIGHTS_SERPAPI_URL` when it is set, for a proxy or a test server that answers like SerpAPI. `flights context show` reports the endpoint in effect and where it came from.

## Credits and the cache

A search costs one credit from the account's monthly plan. SerpAPI keeps each search's answer for an hour: the same search, with exactly the same parameters, within that hour is answered from the cache for free. `--no-cache` skips the cache and always costs a credit. Requests SerpAPI rejects cost nothing, and so do reading the account and the archive.

`flights account show` reports `totalSearchesLeft`, this month's and this hour's usage, the hourly limit, and when the plan renews.

## Errors

SerpAPI's answers map to error codes a caller can branch on:

| SerpAPI answer                               | Error                 | Exit | What to do                                                |
| -------------------------------------------- | --------------------- | ---- | --------------------------------------------------------- |
| 400, the request is malformed                | `INVALID_ARGUMENT`    | 2    | Fix the arguments; `details.serpapiError` quotes SerpAPI. |
| 401 or 403, the key is refused               | `UNAUTHENTICATED`     | 3    | Check `SERPAPI_API_KEY`.                                  |
| 404 or 410, no such archived search          | `NOT_FOUND`           | 3    | Archived searches expire after 31 days.                   |
| 429, the account ran out of searches         | `PRECONDITION_FAILED` | 3    | Wait for the plan to renew; `flights account show`.       |
| 429 over the hourly limit, 5xx, or no answer | `UNAVAILABLE`         | 5    | Retry later.                                              |

`flights` retries throttling, server errors, and lost connections itself, three times, waiting 0.8, 1.6, then 3.2 seconds, before it reports `UNAVAILABLE`. A request that takes longer than 60 seconds counts as lost.

A search that completes with no flights is a success with an empty `itineraries` and a `notice`, never an error.
