# Scanning a date window

SerpAPI's Google Flights engine searches one date at a time. `flights scan` turns a question like "the cheapest way into Ireland through Dublin and home from Shannon, any Friday or Saturday from March to May, 10 to 14 nights, one stop at most, under $900" into one search per outbound date, trip length, and orientation, sends them a few at a time, and ranks what they found.

```sh
flights scan --home AUS --cities DUB,SNN --open-jaw --months 2027-03..2027-05 --nights 10-14 --dow fri,sat --max-stops 1 --max-price 900 --top 20 --dry-run
```

## The plan

A scan sends one search for every combination of:

- an outbound date in the window: `--months 2027-03..2027-05`, or `--from-date` and `--to-date`, narrowed to `--dow` weekdays when given;
- a trip length from `--nights`, one number or a range such as `10-14`; without `--nights` the scan is one way;
- an orientation, described below.

So the plan's size is dates × nights × orientations. Three months of Fridays and Saturdays with five trip lengths and two orientations is about 260 searches. `plan.searches` reports the exact number and `plan.byOrientation` breaks it down.

## Orientations and open jaws

`--cities LHR,CDG` without `--open-jaw` searches a straight trip to each city: a round trip with `--nights`, one way without.

`--cities DUB,SNN --open-jaw` searches both ways round an open jaw: in through Dublin and home from Shannon (`in DUB / out SNN`), and the reverse. Each is a multi-city search: home to the first city on the outbound date, then the second city home on the return date. `--baseline` adds the straight round trip to each city (`RT DUB`, `RT SNN`) to show what the open jaw saves.

`--into DUB --out-of SNN` searches one fixed direction only. An open jaw always needs `--nights`, since it flies home from somewhere else.

## Credits and budget

Each search costs at most one SerpAPI credit. SerpAPI answers a search it ran within the last hour from its cache for free, so repeating a scan costs nothing. A search SerpAPI rejects costs nothing either.

A scan refuses a plan larger than `--max-credits`, 300 by default, with `INVALID_ARGUMENT` and the plan's size in `details.plannedSearches`. Raise the budget deliberately, or narrow the plan with a shorter window, fewer `--dow` weekdays, or fewer `--nights`. `--dry-run` returns the plan, every planned trip included under `plan.trips`, and sends nothing; `flights account show` reports how many searches the account has left.

## Filters and ranking

`--max-price`, `--max-stops`, `--class`, the airline filters, `--depart-times`, and the localization arguments go to SerpAPI with every search, and each search asks for the cheapest flights first.

SerpAPI cannot filter on some things, so the scan applies them to what comes back: `--exact-stops` (SerpAPI's `--max-stops` is only a ceiling), `--max-total-duration` in minutes, `--max-layover` for the longest single layover, and `--max-price` again. A fare Google lists under both best and other flights counts once.

`--sort price`, `duration`, or `stops` orders the rest. `--top 20` keeps the best twenty; `--per-date` keeps the cheapest of each outbound date. `matches` counts every itinerary that passed the filters, so `items` shorter than `matches` means `--top` or `--per-date` dropped some.

## Partial results

A search that fails, such as one SerpAPI keeps throttling, is skipped and listed under `failures` with its dates, orientation, and error code. The scan then reports `status` `partial` and a warning on stderr, and still returns what the other searches found.

A refused key (`UNAUTHENTICATED`) or an account out of searches (`PRECONDITION_FAILED`) stops the scan: searches not yet sent are counted in `notRun`. When every search sent fails, the scan exits with that error instead of an empty result.

## Output

`--output text` prints a table with the departure, return, orientation, price, route, stops, duration, and airlines of each itinerary. `--output csv` prints the same with one itinerary per row, for a spreadsheet.
