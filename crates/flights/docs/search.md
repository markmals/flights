# Searching

`flights search` sends one SerpAPI Google Flights search and returns its itineraries. Every parameter SerpAPI documents for the `google_flights` engine has an argument; `flights schema search` lists them with their groups, accepted values, and the arguments each one conflicts with.

```sh
flights search --from AUS --to LHR --depart 2027-03-10 --return 2027-03-20 --max-stops nonstop --sort price --dry-run
flights search --from AUS --to LHR --depart 2027-03-10 --return 2027-03-20 --max-stops nonstop --sort price
```

## Trip types

A round trip is SerpAPI's default and needs `--depart` and `--return`. `--type oneway` needs `--depart` alone. A multi-city trip takes one `--leg FROM:TO:DATE[:TIMES]` per flight, in order, and no `--depart`; `--leg` implies `--type multi`, so the type can be left out:

```sh
flights search --leg AUS:CDG:2027-03-10 --leg NRT:AUS:2027-03-24
```

That is also how to search one open jaw: into Paris, home from Tokyo. To compare many dates or both directions of an open jaw, use `flights scan` (`docs/scan.md`).

`--return` and `--return-times` are only valid for a round trip; `--leg` is only valid for a multi-city trip. The command checks these rules, and the mutual exclusions SerpAPI documents, before anything is sent.

## Airports

`--from` and `--to` take IATA airport codes such as `AUS`, or a city's Google Knowledge Graph ID such as `/m/0vzm` for Austin. Several joined by commas mean any of them: `--to MXP,BGY,LIN` searches all three Milan airports at once. A leg's FROM and TO take the same lists.

## Filters

`--max-stops` is a ceiling: `nonstop`, `1` (one stop or fewer), `2`, or `any`. `--depart-times` and `--return-times` take an hour window, `4,18` for departures between 4:00 and 18:59, or four numbers to bound the arrival too. `--layover-duration 90,330` keeps layovers between 90 and 330 minutes. `--include-airlines` and `--exclude-airlines` take two-character IATA codes or `STAR_ALLIANCE`, `SKYTEAM`, `ONEWORLD`, and cannot be combined. `--max-price` is in `--currency`, which defaults to USD.

## Results

`itineraries` lists Google's best flights first (`best` is true), then the others. Each has its `price`, `stops`, `totalDuration` in minutes, `airlines`, `from` and `to`, every flight with its times and aircraft, and every layover. `priceInsights` carries Google's price level and typical range when it has one.

No flights is not an error. The search completes with an empty `itineraries` and a `notice` saying what Google reported.

`--output text` prints a table; `--output csv` prints one itinerary per row. `--raw` adds SerpAPI's response as returned under `response`, for fields `flights` does not read. `--serp-output html` or `md` asks SerpAPI for the page itself, returned under `body`.

## Return flights and booking options

A round-trip search returns outbound flights. Each carries a `departureToken`: repeat the same search with `--departure-token <token>` to get the return flights for that outbound choice, or the next leg of a multi-city trip. Each itinerary also carries a `bookingToken`; `flights search --booking-token <token>` returns its booking options under `bookingOptions`.

## Asynchronous searches

`--async` hands the search to SerpAPI and returns at once with `status` `pending` and a `searchId`. Read it with `flights archive get <searchId>` until the status is `completed`. A pending result is a successful submission, not a finished search.

`flights archive get` reads any search SerpAPI stored, finished or not, for 31 days after it ran. Reading costs nothing, so it is also how to verify a search without paying for it again.

## Previewing with dry run

`--dry-run` validates every argument, applies the trip-type rules, and returns the exact `request` the search would send, without sending it. Its `caveats` state what it cannot promise: SerpAPI may still reject the parameters, and whether the real search costs a credit depends on SerpAPI's cache.
