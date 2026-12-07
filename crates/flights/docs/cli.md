# CLI reference

`flights` is an agent-first command-line tool that searches Google Flights through SerpAPI. This page is generated from the command registry by `mise run cli:reference`; do not edit it by hand.

Every command follows one contract:

- **Results** are JSON on stdout, whether or not stdout is a terminal: compact when piped, indented on a terminal. `--output text` renders the same result for people, and `--output csv` renders the itineraries of `search`, `scan`, and `archive get` one per row. Warnings and errors go to stderr.
- **Credits.** `search` and `scan` spend SerpAPI search credits: one per search, unless SerpAPI answers from its one-hour cache, which is free. Every other command is free; discovery, `context show`, and `--dry-run` send nothing at all.
- **Dry runs.** Every command that spends credits accepts `--dry-run`, which validates the input and returns the result the command would produce, with `status` `dry-run`, the exact request or plan, and the `caveats` it cannot promise, without sending anything.
- **Statuses.** A search result's `status` is `completed`, `pending` (sent with `--async`; read it later with `flights archive get`), or `dry-run`. A scan's is `completed`, `partial` (some searches failed; `failures` lists them), or `dry-run`.
- **Collections** of discovery results return `items`, `hasMore`, and `nextCursor`; pass `nextCursor` back as `--cursor` until `hasMore` is false. A scan reports `matches` beside the `items` that `--top` and `--per-date` kept.
- **Failures** write one JSON document to stderr and exit with the code's status (see below). Nothing is written to stdout.
- **No command prompts.** Missing input fails at once with `INVALID_ARGUMENT`.
- **Credentials** come from `SERPAPI_API_KEY` only, never an argument, and never appear in output. Requests go to `FLIGHTS_SERPAPI_URL`, else `https://serpapi.com`. `flights context show` prints both without sending anything.

Discover a command with `flights cli search "<task>"`, inspect it with `flights schema <command>`, preview it with `--dry-run`, run it, and verify the result: `flights archive get <searchId>` reads any search again for free.
## Errors

| Code | Exit | Retryable | Meaning |
| --- | --- | --- | --- |
| `INVALID_ARGUMENT` | 2 | no | Input is missing, malformed, or inconsistent, or SerpAPI rejected it; `details` names the argument and what it accepts. A rejected request costs no credit. |
| `UNAUTHENTICATED` | 3 | no | SERPAPI_API_KEY is not set, or SerpAPI refused the key it holds. |
| `NOT_FOUND` | 3 | no | A named command or document does not exist, or SerpAPI's archive holds no search with that ID (archived searches expire after 31 days). |
| `PRECONDITION_FAILED` | 3 | no | The SerpAPI account has no searches left this month; `flights account show` reports the plan and its renewal date. |
| `UNAVAILABLE` | 5 | yes | SerpAPI is unreachable, throttled past its hourly limit, or failing, even after retries; run the same command again later. |
| `INTERNAL` | 70 | no | A defect in flights itself, such as a SerpAPI response it cannot read, or a stdout that cannot take the result; `message` says which. |

Every failure writes this document to stderr:

```json
{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "title": "ErrorDocument",
  "description": "What a failing command writes to stderr, as one JSON document.",
  "type": "object",
  "properties": {
    "error": {
      "$ref": "#/$defs/ErrorBody"
    }
  },
  "required": [
    "error"
  ],
  "$defs": {
    "ErrorBody": {
      "type": "object",
      "properties": {
        "code": {
          "description": "Stable code; branch on this, not on the message.",
          "$ref": "#/$defs/ErrorCode"
        },
        "message": {
          "description": "One sentence for a person.",
          "type": "string"
        },
        "retryable": {
          "description": "Whether running the same command again, unchanged, can succeed.",
          "type": "boolean"
        },
        "details": {
          "description": "Facts about the failure, such as the argument, the value, or SerpAPI's HTTP status."
        },
        "suggestions": {
          "description": "Commands or changes that recover from the failure, most useful first.",
          "type": "array",
          "items": {
            "type": "string"
          }
        }
      },
      "required": [
        "code",
        "message",
        "retryable",
        "details",
        "suggestions"
      ]
    },
    "ErrorCode": {
      "description": "A stable error code. Codes, exit statuses, and retryability are part of the CLI contract.",
      "oneOf": [
        {
          "description": "Input is missing, malformed, or inconsistent, or SerpAPI rejected it.",
          "type": "string",
          "const": "INVALID_ARGUMENT"
        },
        {
          "description": "No SerpAPI key is set, or SerpAPI refused it.",
          "type": "string",
          "const": "UNAUTHENTICATED"
        },
        {
          "description": "A named command, document, or archived search does not exist.",
          "type": "string",
          "const": "NOT_FOUND"
        },
        {
          "description": "The SerpAPI account has no searches left.",
          "type": "string",
          "const": "PRECONDITION_FAILED"
        },
        {
          "description": "SerpAPI is unreachable, throttled, or failing; retrying can succeed.",
          "type": "string",
          "const": "UNAVAILABLE"
        },
        {
          "description": "A defect in `flights` itself, or a stdout that cannot take the result.",
          "type": "string",
          "const": "INTERNAL"
        }
      ]
    }
  }
}
```

## Commands

### `cli`

Find the command for a task.

#### `flights cli search`

Find the flights command for a task described in plain words.

Ranks every command against the query by its name, summary, description, arguments, and declared synonyms, and returns the best matches with the exact command to run and whether it reads or spends SerpAPI credits. Runs locally and never sends anything. Inspect a match with `flights schema <command>` before running it.

- **Effect:** reads only, free
- **Requires:** nothing beyond `flights`
- **Dry run:** no
- **Idempotent:** yes
- **Errors:** `INVALID_ARGUMENT`, `INTERNAL`

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `<query>` | string, repeatable | yes | — | What you want to do, in plain words; several words need no quotes |
| `--limit <integer>` | integer, 1–20 | no | `5` | The most matches to return |
| `--cursor <string>` | string | no | — | Resume after a previous page: the nextCursor it returned |
| `--output <choice>` | `json`, `text` | no | `json` | Result format: JSON (compact when piped, indented on a terminal) or text for humans |

Examples:

```sh
# Find how to search a flight
flights cli search 'find a flight to London'
# Find how to search several months, three matches at most
flights cli search 'cheapest trip over several months' --limit 3
```

Result schema:

```json
{
  "type": "object",
  "properties": {
    "items": {
      "type": "array",
      "items": {
        "$ref": "#/$defs/CommandMatch"
      }
    },
    "hasMore": {
      "type": "boolean",
      "description": "Whether more items follow this page."
    },
    "nextCursor": {
      "type": [
        "string",
        "null"
      ],
      "description": "Pass as `--cursor` to get the next page; null when there is none."
    }
  },
  "required": [
    "items",
    "hasMore"
  ],
  "description": "One page of a collection.",
  "title": "Page",
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$defs": {
    "CommandMatch": {
      "type": "object",
      "properties": {
        "command": {
          "type": "string",
          "description": "The exact command to run, without its arguments."
        },
        "id": {
          "type": "string",
          "description": "The registry identifier, such as `archive.get`."
        },
        "summary": {
          "type": "string"
        },
        "effect": {
          "type": "string",
          "description": "`reads`, or `spends <what>`."
        },
        "score": {
          "type": "number",
          "format": "double",
          "description": "Relevance from 0 to 1."
        }
      },
      "required": [
        "command",
        "id",
        "summary",
        "effect",
        "score"
      ],
      "description": "One command that fits the query."
    }
  }
}
```

### `schema`

Inspect a command's full specification.

#### `flights schema`

Show a command's arguments, defaults, effects, errors, examples, and output schema.

With no command, lists every command with its summary and effect. With a command path such as `archive get` (or its identifier, `archive.get`), returns that command's full registry entry: each argument with its type, whether it is required, its default, its accepted values or bounds, and the arguments it conflicts with or requires; whether it reads or spends SerpAPI credits and what it requires; whether it supports --dry-run and is idempotent; the error codes it can return with their exit statuses; examples; and the JSON Schema of its result. Never sends anything.

- **Effect:** reads only, free
- **Requires:** nothing beyond `flights`
- **Dry run:** no
- **Idempotent:** yes
- **Errors:** `NOT_FOUND`, `INTERNAL`

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `<command>` | string, repeatable | no | — | The command path, such as `scan` or `archive get`; omit to list every command |
| `--output <choice>` | `json`, `text` | no | `json` | Result format: JSON (compact when piped, indented on a terminal) or text for humans |

Examples:

```sh
# List every command
flights schema
# Inspect the scan
flights schema scan
# Inspect reading an archived search
flights schema archive get
```

Result schema:

```json
{
  "anyOf": [
    {
      "$ref": "#/$defs/CommandList",
      "description": "With no command: every command."
    },
    {
      "$ref": "#/$defs/CommandDescription",
      "description": "With a command: its full specification."
    }
  ],
  "title": "SchemaResult",
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$defs": {
    "CommandList": {
      "type": "object",
      "properties": {
        "items": {
          "type": "array",
          "items": {
            "$ref": "#/$defs/CommandSummary"
          }
        }
      },
      "required": [
        "items"
      ]
    },
    "CommandSummary": {
      "type": "object",
      "properties": {
        "command": {
          "type": "string"
        },
        "id": {
          "type": "string"
        },
        "summary": {
          "type": "string"
        },
        "effect": {
          "type": "string",
          "description": "`reads`, or `spends <what>`."
        }
      },
      "required": [
        "command",
        "id",
        "summary",
        "effect"
      ]
    },
    "CommandDescription": {
      "type": "object",
      "properties": {
        "id": {
          "type": "string",
          "description": "Stable identifier: the command path joined with dots."
        },
        "command": {
          "type": "string",
          "description": "The command to run, without arguments."
        },
        "summary": {
          "type": "string"
        },
        "description": {
          "type": "string"
        },
        "arguments": {
          "type": "array",
          "items": {
            "$ref": "#/$defs/ArgumentDescription"
          },
          "description": "The command's own arguments, then `--output`."
        },
        "effect": {
          "$ref": "#/$defs/EffectDescription"
        },
        "requires": {
          "type": "array",
          "items": {
            "type": "string"
          },
          "description": "What the command needs besides flights: `network` is access to the SerpAPI endpoint\n`flights context show` reports; `credentials` is a SerpAPI key in SERPAPI_API_KEY."
        },
        "dryRun": {
          "type": "boolean",
          "description": "Whether the command accepts `--dry-run`."
        },
        "idempotent": {
          "type": "boolean",
          "description": "Whether running it twice with the same input costs and changes no more than running it\nonce."
        },
        "errors": {
          "type": "array",
          "items": {
            "$ref": "#/$defs/ErrorDescription"
          },
          "description": "Every error the command can report on stderr."
        },
        "examples": {
          "type": "array",
          "items": {
            "$ref": "#/$defs/ExampleDescription"
          }
        },
        "output": {
          "description": "JSON Schema of the result the command writes to stdout."
        }
      },
      "required": [
        "id",
        "command",
        "summary",
        "description",
        "arguments",
        "effect",
        "requires",
        "dryRun",
        "idempotent",
        "errors",
        "examples",
        "output"
      ],
      "description": "A command's full specification, as `flights schema <command>` returns it."
    },
    "ArgumentDescription": {
      "type": "object",
      "properties": {
        "name": {
          "type": "string"
        },
        "kind": {
          "type": "string",
          "description": "`positional`, `option`, or `flag`."
        },
        "usage": {
          "type": "string",
          "description": "How to write it: `<query>`, `--max-price <integer>`, `--dry-run`."
        },
        "type": {
          "type": "string",
          "description": "`string`, `integer`, `date` (matches `pattern`), `text` (text, `@<file>`, or `-` for\nstdin), `choice`, or `boolean`."
        },
        "required": {
          "type": "boolean"
        },
        "default": {
          "type": [
            "string",
            "null"
          ]
        },
        "multiple": {
          "type": "boolean",
          "description": "Whether it accepts several values, by repeating it or joining them with `delimiter`."
        },
        "delimiter": {
          "type": [
            "string",
            "null"
          ],
          "description": "The character that separates several values given at once."
        },
        "acceptedValues": {
          "type": [
            "array",
            "null"
          ],
          "items": {
            "type": "string"
          },
          "description": "The only values a `choice` accepts."
        },
        "minimum": {
          "type": [
            "integer",
            "null"
          ],
          "format": "uint64",
          "minimum": 0,
          "description": "The smallest `integer` accepted."
        },
        "maximum": {
          "type": [
            "integer",
            "null"
          ],
          "format": "uint64",
          "minimum": 0,
          "description": "The largest `integer` accepted."
        },
        "pattern": {
          "type": [
            "string",
            "null"
          ],
          "description": "The regular expression a `date` matches."
        },
        "conflictsWith": {
          "type": "array",
          "items": {
            "type": "string"
          },
          "description": "Arguments it cannot be combined with."
        },
        "requires": {
          "type": "array",
          "items": {
            "type": "string"
          },
          "description": "Arguments that must accompany it."
        },
        "group": {
          "type": [
            "string",
            "null"
          ],
          "description": "The group it belongs to, such as `Filters`."
        },
        "summary": {
          "type": "string"
        }
      },
      "required": [
        "name",
        "kind",
        "usage",
        "type",
        "required",
        "multiple",
        "conflictsWith",
        "requires",
        "summary"
      ]
    },
    "EffectDescription": {
      "type": "object",
      "properties": {
        "kind": {
          "type": "string",
          "description": "`reads`, or `spends` for a command that costs SerpAPI search credits."
        },
        "what": {
          "type": [
            "string",
            "null"
          ],
          "description": "What a spending command costs."
        }
      },
      "required": [
        "kind"
      ]
    },
    "ErrorDescription": {
      "type": "object",
      "properties": {
        "code": {
          "type": "string"
        },
        "exit": {
          "type": "integer",
          "format": "uint8",
          "minimum": 0,
          "maximum": 255,
          "description": "The exit status the error sets."
        },
        "retryable": {
          "type": "boolean",
          "description": "Whether retrying the same command can succeed."
        },
        "meaning": {
          "type": "string"
        }
      },
      "required": [
        "code",
        "exit",
        "retryable",
        "meaning"
      ]
    },
    "ExampleDescription": {
      "type": "object",
      "properties": {
        "summary": {
          "type": "string"
        },
        "command": {
          "type": "string"
        }
      },
      "required": [
        "summary",
        "command"
      ]
    }
  }
}
```

### `docs`

Search and read flights' documentation.

#### `flights docs search`

Search flights' documentation: searching, scanning, SerpAPI, and the CLI reference.

Ranks every section of the Markdown compiled into this binary against the query and returns the best matches: the document `path`, its `title`, the `section` heading, an `excerpt` of the best-matching paragraph, and a `score`. Read a whole document with `flights docs show <path>`. Runs offline and never sends anything.

- **Effect:** reads only, free
- **Requires:** nothing beyond `flights`
- **Dry run:** no
- **Idempotent:** yes
- **Errors:** `INVALID_ARGUMENT`, `INTERNAL`

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `<query>` | string, repeatable | yes | — | The topic, in plain words; several words need no quotes |
| `--limit <integer>` | integer, 1–20 | no | `5` | The most matches to return |
| `--cursor <string>` | string | no | — | Resume after a previous page: the nextCursor it returned |
| `--output <choice>` | `json`, `text` | no | `json` | Result format: JSON (compact when piped, indented on a terminal) or text for humans |

Examples:

```sh
# Learn how a scan spends credits
flights docs search 'credits budget'
```

Result schema:

```json
{
  "type": "object",
  "properties": {
    "items": {
      "type": "array",
      "items": {
        "$ref": "#/$defs/SectionMatch"
      }
    },
    "hasMore": {
      "type": "boolean",
      "description": "Whether more items follow this page."
    },
    "nextCursor": {
      "type": [
        "string",
        "null"
      ],
      "description": "Pass as `--cursor` to get the next page; null when there is none."
    }
  },
  "required": [
    "items",
    "hasMore"
  ],
  "description": "One page of a collection.",
  "title": "Page",
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$defs": {
    "SectionMatch": {
      "type": "object",
      "properties": {
        "path": {
          "type": "string",
          "description": "The document, for `flights docs show <path>`."
        },
        "title": {
          "type": "string",
          "description": "The document's title."
        },
        "section": {
          "type": "string",
          "description": "The heading of the matching section."
        },
        "excerpt": {
          "type": "string",
          "description": "The paragraph of the section that best matches the query, shortened to 400 characters."
        },
        "score": {
          "type": "number",
          "format": "double",
          "description": "Relevance from 0 to 1."
        }
      },
      "required": [
        "path",
        "title",
        "section",
        "excerpt",
        "score"
      ],
      "description": "One section that matches the query."
    }
  }
}
```

#### `flights docs show`

Print one documentation file in full.

Returns the Markdown of one document compiled into this binary, by the `path` that `flights docs search` reports, such as `docs/scan.md`. `--output text` prints the Markdown alone. Never sends anything.

- **Effect:** reads only, free
- **Requires:** nothing beyond `flights`
- **Dry run:** no
- **Idempotent:** yes
- **Errors:** `NOT_FOUND`, `INTERNAL`

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `<path>` | string | yes | — | The document, as `docs search` names it: `docs/scan.md` |
| `--output <choice>` | `json`, `text` | no | `json` | Result format: JSON (compact when piped, indented on a terminal) or text for humans |

Examples:

```sh
# Read how scans work
flights docs show docs/scan.md
```

Result schema:

```json
{
  "type": "object",
  "properties": {
    "path": {
      "type": "string"
    },
    "title": {
      "type": "string"
    },
    "markdown": {
      "type": "string",
      "description": "The document's Markdown."
    }
  },
  "required": [
    "path",
    "title",
    "markdown"
  ],
  "description": "A whole document.",
  "title": "DocumentContent",
  "$schema": "https://json-schema.org/draft/2020-12/schema"
}
```

### `context`

Show the SerpAPI endpoint and key commands use.

#### `flights context show`

Show the SerpAPI endpoint searches go to and whether a key is set.

Reports the SerpAPI `endpoint` every command sends to (FLIGHTS_SERPAPI_URL, else https://serpapi.com) and where it came from, and whether SERPAPI_API_KEY holds a key, never the key itself. Sends nothing, so it cannot tell whether SerpAPI accepts the key: `flights account show` checks that for free.

- **Effect:** reads only, free
- **Requires:** nothing beyond `flights`
- **Dry run:** no
- **Idempotent:** yes
- **Errors:** `INVALID_ARGUMENT`, `INTERNAL`

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `--output <choice>` | `json`, `text` | no | `json` | Result format: JSON (compact when piped, indented on a terminal) or text for humans |

Examples:

```sh
# Show where searches go
flights context show
```

Result schema:

```json
{
  "type": "object",
  "properties": {
    "version": {
      "type": "string",
      "description": "The flights version answering."
    },
    "serpapi": {
      "$ref": "#/$defs/SerpApiContext"
    }
  },
  "required": [
    "version",
    "serpapi"
  ],
  "description": "Where commands send searches.",
  "title": "Context",
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$defs": {
    "SerpApiContext": {
      "type": "object",
      "properties": {
        "endpoint": {
          "type": "string",
          "description": "The base URL every request goes to."
        },
        "endpointSource": {
          "$ref": "#/$defs/EndpointSource",
          "description": "`default`, or `environment` when FLIGHTS_SERPAPI_URL set it."
        },
        "endpointVariable": {
          "type": "string"
        },
        "apiKeyVariable": {
          "type": "string",
          "description": "The environment variable the key is read from."
        },
        "apiKeySet": {
          "type": "boolean",
          "description": "Whether it holds a key. Whether SerpAPI accepts it, `flights account show` tells."
        }
      },
      "required": [
        "endpoint",
        "endpointSource",
        "endpointVariable",
        "apiKeyVariable",
        "apiKeySet"
      ]
    },
    "EndpointSource": {
      "type": "string",
      "enum": [
        "default",
        "environment"
      ],
      "description": "Where the endpoint came from."
    }
  }
}
```

### `search`

Search Google Flights once, with every SerpAPI option.

#### `flights search`

Search Google Flights once: a route and dates, with every SerpAPI option.

Sends one SerpAPI Google Flights search and returns its `itineraries`, Google's best flights first (`best`), each with its price, stops, duration, airlines, flights, layovers, and the tokens that continue it: repeat the same search with --departure-token for the return flights or the next leg, or search with --booking-token for booking options. A round trip (the default --type) needs --depart and --return; --type oneway needs --depart; a multi-city trip takes one --leg per flight instead. Several airports joined by commas mean any of them. The arguments are checked against SerpAPI's documented rules before anything is sent. A search costs one SerpAPI credit, unless SerpAPI answers it from its one-hour cache, which is free; a rejected request costs nothing. No flights is a completed search with a `notice`, not an error. With --async the result has status `pending` and a `searchId` to read later with `flights archive get`. --dry-run returns the exact `request` and sends nothing. To search many dates or open-jaw cities at once, use `flights scan`.

- **Effect:** spends one SerpAPI search credit, unless SerpAPI answers from its one-hour cache
- **Requires:** `network`, `credentials`
- **Dry run:** yes
- **Idempotent:** no
- **Errors:** `INVALID_ARGUMENT`, `UNAUTHENTICATED`, `PRECONDITION_FAILED`, `UNAVAILABLE`, `INTERNAL`

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `--from <string>` | string | no | — | Departure airports or city kgmids (such as /m/0vzm); several joined by commas mean any of them, such as CDG,ORY |
| `--to <string>` | string | no | — | Arrival airports or city kgmids; several joined by commas mean any of them, such as MXP,BGY,LIN |
| `--type <choice>` | `round`, `oneway`, `multi` | no | — | Trip shape; SerpAPI's default is round. multi needs --leg |
| `--depart <date>` | date, `YYYY-MM-DD` | no | — | Outbound date |
| `--return <date>` | date, `YYYY-MM-DD` | no | — | Return date, for a round trip only |
| `--leg <string>` | string, repeatable | no | — | One flight of a multi-city trip, FROM:TO:DATE[:TIMES], repeated in flight order; implies --type multi. FROM and TO take several airports joined by commas |
| `--adults <integer>` | integer, at least 0 | no | — | Adults; SerpAPI's default is 1 |
| `--children <integer>` | integer, at least 0 | no | — | Children |
| `--infants-in-seat <integer>` | integer, at least 0 | no | — | Infants in their own seat |
| `--infants-on-lap <integer>` | integer, at least 0 | no | — | Infants on a lap |
| `--class <choice>` | `economy`, `premium`, `business`, `first` | no | — | Cabin; SerpAPI's default is economy |
| `--max-stops <choice>` | `any`, `nonstop`, `1`, `2` | no | — | Most stops: any, nonstop, 1 (one or fewer), or 2 (two or fewer) |
| `--include-airlines <string>` | string | no | — | Only these airlines or alliances: two-character IATA codes or STAR_ALLIANCE, SKYTEAM, ONEWORLD, joined by commas. Not with --exclude-airlines |
| `--exclude-airlines <string>` | string | no | — | Not these airlines or alliances, written as for --include-airlines. Not with --include-airlines |
| `--bags <integer>` | integer, at least 0 | no | — | Carry-on bags, at most one per seated passenger |
| `--max-price <integer>` | integer, at least 0 | no | — | Highest ticket price, in --currency |
| `--depart-times <string>` | string | no | — | Outbound time window by hour, 0 to 23: departure (4,18 departs from 4:00 to 18:59) or departure then arrival (4,18,3,19) |
| `--return-times <string>` | string | no | — | Return time window, for a round trip only, written as --depart-times |
| `--less-emissions` | boolean | no | — | Only flights with lower emissions |
| `--layover-duration <string>` | string | no | — | Layover length window in minutes, shortest then longest, such as 90,330 |
| `--exclude-conns <string>` | string | no | — | Connecting airports to avoid, joined by commas, such as CDG,LHR |
| `--max-duration <integer>` | integer, at least 1 | no | — | Longest total trip, in minutes |
| `--sort <choice>` | `top`, `price`, `departure`, `arrival`, `duration`, `emissions` | no | — | Google's ordering of the results; SerpAPI's default is top |
| `--gl <string>` | string | no | — | Country to search from, two letters, such as us or fr |
| `--hl <string>` | string | no | — | Language of results, such as en or es-419 |
| `--currency <string>` | string | no | — | Currency of prices, such as EUR; SerpAPI's default is USD |
| `--show-hidden` | boolean | no | — | Include the results Google hides behind 'View more flights' |
| `--deep` | boolean | no | — | Deep search: the same results as the browser, more slowly |
| `--exclude-basic` | boolean | no | — | Leave out basic economy; US domestic flights with --gl us and economy only |
| `--selected-flights-json <text>` | text | no | — | Pin an exact itinerary, segment by segment: SerpAPI's selected_flights_json, as text, @<file>, or - for stdin. Not with --departure-token, --booking-token, --leg |
| `--departure-token <string>` | string | no | — | An itinerary's departureToken: with the same search arguments, returns its return flights or the next leg. Not with --booking-token |
| `--booking-token <string>` | string | no | — | An itinerary's bookingToken: returns its booking options under bookingOptions. Not with --departure-token |
| `--no-cache` | boolean | no | — | Always search afresh, which always costs a credit, instead of SerpAPI's free one-hour cache. Not with --async |
| `--async` | boolean | no | — | Return at once with status pending; read the result later with `flights archive get`. Not with --no-cache |
| `--zero-trace` | boolean | no | — | SerpAPI Enterprise only: keep no record of the search |
| `--serp-output <choice>` | `json`, `html`, `md` | no | — | SerpAPI's response format: json (read into itineraries), or html or md, returned under `body` |
| `--json-restrictor <string>` | string | no | — | Trim SerpAPI's response to these fields (SerpAPI's json_restrictor); see it with --raw |
| `--raw` | boolean | no | — | Also return SerpAPI's response as returned, under `response`. Not with --serp-output |
| `--dry-run` | boolean | no | — | Validate the input and return the result the command would produce, without sending any request to SerpAPI |
| `--output <choice>` | `json`, `text`, `csv` | no | `json` | Result format: JSON (compact when piped, indented on a terminal), text for humans, or CSV with one itinerary per row |

Examples:

```sh
# Preview a nonstop round trip, cheapest first, sending nothing
flights search --from AUS --to LHR --depart 2027-03-10 --return 2027-03-20 --max-stops nonstop --sort price --dry-run
# Search the nonstop round trip
flights search --from AUS --to LHR --depart 2027-03-10 --return 2027-03-20 --max-stops nonstop --sort price
# Fly into any of Milan's three airports
flights search --from AUS --to MXP,BGY,LIN --depart 2027-03-10 --return 2027-03-20
# An open jaw as a multi-city trip: into Paris, home from Tokyo
flights search --leg AUS:CDG:2027-03-10 --leg NRT:AUS:2027-03-24
# Business class for two, avoiding a connection, under a price
flights search --from AUS --to NRT --depart 2027-03-10 --return 2027-03-24 --class business --adults 2 --exclude-conns LAX --max-price 4000
```

Result schema:

```json
{
  "type": "object",
  "properties": {
    "status": {
      "$ref": "#/$defs/SearchStatus"
    },
    "searchId": {
      "type": [
        "string",
        "null"
      ],
      "description": "SerpAPI's ID for the search: `flights archive get <searchId>` reads it again, free, for\n31 days. Null for a dry run."
    },
    "request": {
      "type": "object",
      "additionalProperties": {
        "type": "string"
      },
      "description": "The SerpAPI parameters of the search, never the API key."
    },
    "itineraries": {
      "type": "array",
      "items": {
        "$ref": "#/$defs/Itinerary"
      },
      "description": "Google's best flights first, then the others."
    },
    "priceInsights": {
      "description": "Google's price insight as SerpAPI returns it: `lowest_price`, `price_level`,\n`typical_price_range`, `price_history`."
    },
    "bookingOptions": {
      "description": "The booking options of a search with --booking-token, as SerpAPI returns them."
    },
    "notice": {
      "type": [
        "string",
        "null"
      ],
      "description": "What SerpAPI reported instead of results, such as no flights for the query, or why the\nsearch failed."
    },
    "body": {
      "type": [
        "string",
        "null"
      ],
      "description": "The page itself, for a search with --serp-output html or md."
    },
    "response": {
      "description": "SerpAPI's response as returned, with --raw."
    },
    "caveats": {
      "type": "array",
      "items": {
        "type": "string"
      },
      "description": "What a dry run cannot promise about the real one."
    }
  },
  "required": [
    "status",
    "request",
    "itineraries",
    "caveats"
  ],
  "description": "One search and what it found.",
  "title": "SearchResult",
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$defs": {
    "SearchStatus": {
      "oneOf": [
        {
          "type": "string",
          "const": "dry-run",
          "description": "Nothing was sent; the result shows the request a real run sends."
        },
        {
          "type": "string",
          "const": "pending",
          "description": "SerpAPI accepted the search and has not finished it; read it later with\n`flights archive get <searchId>`."
        },
        {
          "type": "string",
          "const": "completed",
          "description": "SerpAPI finished the search. No itineraries means Google found none; `notice` says so."
        },
        {
          "type": "string",
          "const": "failed",
          "description": "SerpAPI could not finish the search; `notice` says why. Only an archived search reports\nthis: a failing `flights search` exits with an error instead."
        }
      ],
      "description": "Where a search stands."
    },
    "Itinerary": {
      "type": "object",
      "properties": {
        "best": {
          "type": "boolean",
          "description": "Whether Google Flights ranks it among the best flights; the others follow them."
        },
        "price": {
          "type": [
            "number",
            "null"
          ],
          "description": "The price in the search's currency; null when Google shows none."
        },
        "stops": {
          "type": "integer",
          "format": "uint",
          "minimum": 0,
          "description": "Stops between the first departure and the last arrival."
        },
        "totalDuration": {
          "type": [
            "integer",
            "null"
          ],
          "format": "uint64",
          "minimum": 0,
          "description": "Minutes from the first departure to the last arrival."
        },
        "airlines": {
          "type": "array",
          "items": {
            "type": "string"
          },
          "description": "The operating airlines, in flight order, each once."
        },
        "from": {
          "type": [
            "string",
            "null"
          ],
          "description": "The first flight's departure airport code."
        },
        "to": {
          "type": [
            "string",
            "null"
          ],
          "description": "The last flight's arrival airport code."
        },
        "flights": {
          "type": "array",
          "items": {
            "$ref": "#/$defs/Flight"
          }
        },
        "layovers": {
          "type": "array",
          "items": {
            "$ref": "#/$defs/Layover"
          }
        },
        "type": {
          "type": [
            "string",
            "null"
          ],
          "description": "Google's label for the itinerary, such as `Round trip`."
        },
        "extensions": {
          "type": "array",
          "items": {
            "type": "string"
          },
          "description": "Google's notes, such as `Checked baggage for a fee`."
        },
        "carbonEmissions": {
          "anyOf": [
            {
              "$ref": "#/$defs/CarbonEmissions"
            },
            {
              "type": "null"
            }
          ]
        },
        "departureToken": {
          "type": [
            "string",
            "null"
          ],
          "description": "Repeat the search with `--departure-token <this>` for the return flights, or the next\nleg of a multi-city trip."
        },
        "bookingToken": {
          "type": [
            "string",
            "null"
          ],
          "description": "Search with `--booking-token <this>` for this itinerary's booking options."
        }
      },
      "required": [
        "best",
        "stops",
        "airlines",
        "flights",
        "layovers",
        "extensions"
      ],
      "description": "One priced itinerary."
    },
    "Flight": {
      "type": "object",
      "properties": {
        "airline": {
          "type": [
            "string",
            "null"
          ]
        },
        "flightNumber": {
          "type": [
            "string",
            "null"
          ]
        },
        "departure": {
          "anyOf": [
            {
              "$ref": "#/$defs/Airport"
            },
            {
              "type": "null"
            }
          ]
        },
        "arrival": {
          "anyOf": [
            {
              "$ref": "#/$defs/Airport"
            },
            {
              "type": "null"
            }
          ]
        },
        "duration": {
          "type": [
            "integer",
            "null"
          ],
          "format": "uint64",
          "minimum": 0,
          "description": "Minutes in the air."
        },
        "airplane": {
          "type": [
            "string",
            "null"
          ]
        },
        "travelClass": {
          "type": [
            "string",
            "null"
          ]
        },
        "legroom": {
          "type": [
            "string",
            "null"
          ]
        },
        "overnight": {
          "type": "boolean"
        },
        "oftenDelayed": {
          "type": "boolean",
          "description": "Whether the flight is often delayed by more than 30 minutes."
        },
        "extensions": {
          "type": "array",
          "items": {
            "type": "string"
          }
        }
      },
      "required": [
        "overnight",
        "oftenDelayed",
        "extensions"
      ],
      "description": "One flight of an itinerary."
    },
    "Airport": {
      "type": "object",
      "properties": {
        "id": {
          "type": [
            "string",
            "null"
          ],
          "description": "The IATA code, such as `CDG`."
        },
        "name": {
          "type": [
            "string",
            "null"
          ]
        },
        "time": {
          "type": [
            "string",
            "null"
          ],
          "description": "Local time, `YYYY-MM-DD HH:MM`."
        }
      }
    },
    "Layover": {
      "type": "object",
      "properties": {
        "id": {
          "type": [
            "string",
            "null"
          ],
          "description": "The IATA code of the layover airport."
        },
        "name": {
          "type": [
            "string",
            "null"
          ]
        },
        "duration": {
          "type": [
            "integer",
            "null"
          ],
          "format": "uint64",
          "minimum": 0,
          "description": "Minutes on the ground."
        },
        "overnight": {
          "type": "boolean"
        }
      },
      "required": [
        "overnight"
      ]
    },
    "CarbonEmissions": {
      "type": "object",
      "properties": {
        "thisFlight": {
          "type": [
            "integer",
            "null"
          ],
          "format": "int64"
        },
        "typicalForThisRoute": {
          "type": [
            "integer",
            "null"
          ],
          "format": "int64"
        },
        "differencePercent": {
          "type": [
            "integer",
            "null"
          ],
          "format": "int64",
          "description": "How this itinerary compares with the typical one, in percent."
        }
      },
      "description": "Grams of CO2 per passenger."
    }
  }
}
```

### `scan`

Find the best trip across a date window and open-jaw cities.

#### `flights scan`

Find the best trip across a date window and open-jaw cities, under a credit budget.

SerpAPI searches one date at a time, so a scan sends one search per outbound date in the window (--months, or --from-date and --to-date, optionally only on --dow weekdays), per trip length (--nights; without it, one-way trips), per orientation. Orientations are each of --cities as a straight trip; with --open-jaw and two cities, into each and home from the other, as multi-city trips (--baseline adds the straight round trips); or the fixed open jaw --into and --out-of. Every search shares the server-side filters and asks for the cheapest first. A scan refuses a plan of more searches than --max-credits (default 300); each search costs at most one credit, and repeats within an hour are free. Found itineraries pass the local filters SerpAPI lacks (--exact-stops, --max-total-duration, --max-layover, and --max-price again), lose duplicates, and are ranked by --sort; --top and --per-date keep fewer, and `matches` counts all that passed. A search that fails is skipped and listed under `failures`, with status `partial`; a refused key or an account out of searches stops the scan, and `notRun` counts what was not sent. When every search fails, the scan fails with the first error. --dry-run returns the plan, every planned trip included, and sends nothing.

- **Effect:** spends one SerpAPI search credit per planned search, at most --max-credits; cached repeats are free
- **Requires:** `network`, `credentials`
- **Dry run:** yes
- **Idempotent:** no
- **Errors:** `INVALID_ARGUMENT`, `UNAUTHENTICATED`, `PRECONDITION_FAILED`, `UNAVAILABLE`, `INTERNAL`

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `--home <string>` | string | yes | — | Home airports; several joined by commas mean any of them, such as AUS or JFK,EWR |
| `--cities <string>` | string, repeatable or joined by `,` | no | — | Destination airports or city kgmids: a straight trip to each, or with --open-jaw the two ends of an open jaw |
| `--open-jaw` | boolean | no | — | With two --cities, fly into one and home from the other, searching both ways round. Needs --cities |
| `--baseline` | boolean | no | — | With --open-jaw, also search the straight round trip to each city, for comparison. Needs --open-jaw |
| `--into <string>` | string | no | — | A fixed open jaw: always fly into this city. Not with --cities, --open-jaw. Needs --out-of |
| `--out-of <string>` | string | no | — | A fixed open jaw: always fly home from this city. Not with --cities, --open-jaw. Needs --into |
| `--months <string>` | string | no | — | Outbound window by month, YYYY-MM or YYYY-MM..YYYY-MM, such as 2027-03..2027-05. Not with --from-date, --to-date |
| `--from-date <date>` | date, `YYYY-MM-DD` | no | — | First outbound date of the window. Needs --to-date |
| `--to-date <date>` | date, `YYYY-MM-DD` | no | — | Last outbound date of the window. Needs --from-date |
| `--nights <string>` | string | no | — | Trip length in nights, N or LO-HI such as 10-14; without it, the scan is one way |
| `--dow <choice>` | `mon`, `tue`, `wed`, `thu`, `fri`, `sat`, `sun`, repeatable or joined by `,` | no | — | Only outbound dates on these weekdays |
| `--depart-times <string>` | string | no | — | Outbound time window by hour, 0 to 23: departure (4,18 departs from 4:00 to 18:59) or departure then arrival (4,18,3,19) |
| `--max-price <integer>` | integer, at least 0 | no | — | Highest ticket price, in --currency |
| `--max-stops <choice>` | `any`, `nonstop`, `1`, `2` | no | — | Most stops: any, nonstop, 1 (one or fewer), or 2 (two or fewer) |
| `--class <choice>` | `economy`, `premium`, `business`, `first` | no | — | Cabin; SerpAPI's default is economy |
| `--include-airlines <string>` | string | no | — | Only these airlines or alliances: two-character IATA codes or STAR_ALLIANCE, SKYTEAM, ONEWORLD, joined by commas. Not with --exclude-airlines |
| `--exclude-airlines <string>` | string | no | — | Not these airlines or alliances, written as for --include-airlines. Not with --include-airlines |
| `--currency <string>` | string | no | — | Currency of prices, such as EUR; SerpAPI's default is USD |
| `--gl <string>` | string | no | — | Country to search from, two letters, such as us or fr |
| `--hl <string>` | string | no | — | Language of results, such as en or es-419 |
| `--exact-stops <integer>` | integer, at least 0 | no | — | Exactly this many stops; --max-stops is only a ceiling |
| `--max-total-duration <integer>` | integer, at least 1 | no | — | Longest trip from first departure to last arrival, in minutes |
| `--max-layover <integer>` | integer, at least 0 | no | — | Longest single layover, in minutes |
| `--max-credits <integer>` | integer, at least 1 | no | `300` | Refuse a plan of more searches than this |
| `--concurrency <integer>` | integer, 1–32 | no | `6` | Searches in flight at once |
| `--sort <choice>` | `price`, `duration`, `stops` | no | `price` | Rank by price, duration, or stops |
| `--top <integer>` | integer, at least 0 | no | — | Keep only the best this many; `matches` still counts them all |
| `--per-date` | boolean | no | — | Keep only the cheapest itinerary of each outbound date |
| `--dry-run` | boolean | no | — | Validate the input and return the result the command would produce, without sending any request to SerpAPI |
| `--output <choice>` | `json`, `text`, `csv` | no | `json` | Result format: JSON (compact when piped, indented on a terminal), text for humans, or CSV with one itinerary per row |

Examples:

```sh
# Preview an open jaw into Ireland over three months, sending nothing
flights scan --home AUS --cities DUB,SNN --open-jaw --months 2027-03..2027-05 --nights 10-14 --dow fri,sat --max-stops 1 --max-price 900 --top 20 --dry-run
# Scan the open jaw over two weekend departures
flights scan --home AUS --cities DUB,SNN --open-jaw --from-date 2027-03-05 --to-date 2027-03-06 --nights 10 --max-stops 1 --top 5
# The cheapest one-way flight to London or Paris on each Friday in March
flights scan --home AUS --cities LHR,CDG --months 2027-03 --dow fri --per-date
```

Result schema:

```json
{
  "type": "object",
  "properties": {
    "status": {
      "$ref": "#/$defs/ScanStatus"
    },
    "plan": {
      "$ref": "#/$defs/PlanSummary"
    },
    "currency": {
      "type": "string",
      "description": "The currency of every price: --currency, else USD."
    },
    "sent": {
      "type": "integer",
      "format": "uint",
      "minimum": 0,
      "description": "Searches sent, failed ones included; each cost at most one credit."
    },
    "matches": {
      "type": "integer",
      "format": "uint",
      "minimum": 0,
      "description": "Itineraries that passed the filters, before --top and --per-date."
    },
    "items": {
      "type": "array",
      "items": {
        "$ref": "#/$defs/ScanHit"
      },
      "description": "The itineraries kept, best first."
    },
    "failures": {
      "type": "array",
      "items": {
        "$ref": "#/$defs/ScanFailure"
      }
    },
    "notRun": {
      "type": "integer",
      "format": "uint",
      "minimum": 0,
      "description": "Searches not sent because a refused key or an empty account stopped the scan."
    },
    "caveats": {
      "type": "array",
      "items": {
        "type": "string"
      },
      "description": "What a dry run cannot promise about the real one."
    }
  },
  "required": [
    "status",
    "plan",
    "currency",
    "sent",
    "matches",
    "items",
    "failures",
    "notRun",
    "caveats"
  ],
  "description": "A scan: its plan, and what it found.",
  "title": "ScanResult",
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$defs": {
    "ScanStatus": {
      "oneOf": [
        {
          "type": "string",
          "const": "dry-run",
          "description": "Nothing was sent; `plan.trips` lists every search the real scan sends."
        },
        {
          "type": "string",
          "const": "completed",
          "description": "Every planned search was sent and answered."
        },
        {
          "type": "string",
          "const": "partial",
          "description": "Some searches failed or were not sent; `failures` and `notRun` say which, and the\nitineraries are from the rest."
        }
      ],
      "description": "Where a scan stands."
    },
    "PlanSummary": {
      "type": "object",
      "properties": {
        "searches": {
          "type": "integer",
          "format": "uint",
          "minimum": 0,
          "description": "Searches in the plan; the real scan costs at most this many credits."
        },
        "maxCredits": {
          "type": "integer",
          "format": "uint64",
          "minimum": 0
        },
        "outboundDates": {
          "type": "integer",
          "format": "uint",
          "minimum": 0,
          "description": "Outbound dates in the window, after --dow."
        },
        "byOrientation": {
          "type": "array",
          "items": {
            "$ref": "#/$defs/OrientationCount"
          }
        },
        "trips": {
          "type": [
            "array",
            "null"
          ],
          "items": {
            "$ref": "#/$defs/PlannedTrip"
          },
          "description": "Every planned search, for a dry run; null otherwise."
        }
      },
      "required": [
        "searches",
        "maxCredits",
        "outboundDates",
        "byOrientation"
      ]
    },
    "OrientationCount": {
      "type": "object",
      "properties": {
        "orientation": {
          "type": "string"
        },
        "searches": {
          "type": "integer",
          "format": "uint",
          "minimum": 0
        }
      },
      "required": [
        "orientation",
        "searches"
      ]
    },
    "PlannedTrip": {
      "type": "object",
      "properties": {
        "outboundDate": {
          "type": "string"
        },
        "returnDate": {
          "type": [
            "string",
            "null"
          ]
        },
        "nights": {
          "type": [
            "integer",
            "null"
          ],
          "format": "uint32",
          "minimum": 0
        },
        "orientation": {
          "type": "string"
        }
      },
      "required": [
        "outboundDate",
        "orientation"
      ]
    },
    "ScanHit": {
      "type": "object",
      "properties": {
        "outboundDate": {
          "type": "string"
        },
        "returnDate": {
          "type": [
            "string",
            "null"
          ],
          "description": "Null for a one-way scan."
        },
        "nights": {
          "type": [
            "integer",
            "null"
          ],
          "format": "uint32",
          "minimum": 0,
          "description": "Nights between the outbound and return dates; null for a one-way scan."
        },
        "orientation": {
          "type": "string",
          "description": "Which city the trip flies into and out of: `in DUB / out SNN`, `RT DUB`, or the\ndestination of a straight trip."
        },
        "itinerary": {
          "$ref": "#/$defs/Itinerary"
        }
      },
      "required": [
        "outboundDate",
        "orientation",
        "itinerary"
      ],
      "description": "One itinerary a scan found, with the trip it was found for."
    },
    "Itinerary": {
      "type": "object",
      "properties": {
        "best": {
          "type": "boolean",
          "description": "Whether Google Flights ranks it among the best flights; the others follow them."
        },
        "price": {
          "type": [
            "number",
            "null"
          ],
          "description": "The price in the search's currency; null when Google shows none."
        },
        "stops": {
          "type": "integer",
          "format": "uint",
          "minimum": 0,
          "description": "Stops between the first departure and the last arrival."
        },
        "totalDuration": {
          "type": [
            "integer",
            "null"
          ],
          "format": "uint64",
          "minimum": 0,
          "description": "Minutes from the first departure to the last arrival."
        },
        "airlines": {
          "type": "array",
          "items": {
            "type": "string"
          },
          "description": "The operating airlines, in flight order, each once."
        },
        "from": {
          "type": [
            "string",
            "null"
          ],
          "description": "The first flight's departure airport code."
        },
        "to": {
          "type": [
            "string",
            "null"
          ],
          "description": "The last flight's arrival airport code."
        },
        "flights": {
          "type": "array",
          "items": {
            "$ref": "#/$defs/Flight"
          }
        },
        "layovers": {
          "type": "array",
          "items": {
            "$ref": "#/$defs/Layover"
          }
        },
        "type": {
          "type": [
            "string",
            "null"
          ],
          "description": "Google's label for the itinerary, such as `Round trip`."
        },
        "extensions": {
          "type": "array",
          "items": {
            "type": "string"
          },
          "description": "Google's notes, such as `Checked baggage for a fee`."
        },
        "carbonEmissions": {
          "anyOf": [
            {
              "$ref": "#/$defs/CarbonEmissions"
            },
            {
              "type": "null"
            }
          ]
        },
        "departureToken": {
          "type": [
            "string",
            "null"
          ],
          "description": "Repeat the search with `--departure-token <this>` for the return flights, or the next\nleg of a multi-city trip."
        },
        "bookingToken": {
          "type": [
            "string",
            "null"
          ],
          "description": "Search with `--booking-token <this>` for this itinerary's booking options."
        }
      },
      "required": [
        "best",
        "stops",
        "airlines",
        "flights",
        "layovers",
        "extensions"
      ],
      "description": "One priced itinerary."
    },
    "Flight": {
      "type": "object",
      "properties": {
        "airline": {
          "type": [
            "string",
            "null"
          ]
        },
        "flightNumber": {
          "type": [
            "string",
            "null"
          ]
        },
        "departure": {
          "anyOf": [
            {
              "$ref": "#/$defs/Airport"
            },
            {
              "type": "null"
            }
          ]
        },
        "arrival": {
          "anyOf": [
            {
              "$ref": "#/$defs/Airport"
            },
            {
              "type": "null"
            }
          ]
        },
        "duration": {
          "type": [
            "integer",
            "null"
          ],
          "format": "uint64",
          "minimum": 0,
          "description": "Minutes in the air."
        },
        "airplane": {
          "type": [
            "string",
            "null"
          ]
        },
        "travelClass": {
          "type": [
            "string",
            "null"
          ]
        },
        "legroom": {
          "type": [
            "string",
            "null"
          ]
        },
        "overnight": {
          "type": "boolean"
        },
        "oftenDelayed": {
          "type": "boolean",
          "description": "Whether the flight is often delayed by more than 30 minutes."
        },
        "extensions": {
          "type": "array",
          "items": {
            "type": "string"
          }
        }
      },
      "required": [
        "overnight",
        "oftenDelayed",
        "extensions"
      ],
      "description": "One flight of an itinerary."
    },
    "Airport": {
      "type": "object",
      "properties": {
        "id": {
          "type": [
            "string",
            "null"
          ],
          "description": "The IATA code, such as `CDG`."
        },
        "name": {
          "type": [
            "string",
            "null"
          ]
        },
        "time": {
          "type": [
            "string",
            "null"
          ],
          "description": "Local time, `YYYY-MM-DD HH:MM`."
        }
      }
    },
    "Layover": {
      "type": "object",
      "properties": {
        "id": {
          "type": [
            "string",
            "null"
          ],
          "description": "The IATA code of the layover airport."
        },
        "name": {
          "type": [
            "string",
            "null"
          ]
        },
        "duration": {
          "type": [
            "integer",
            "null"
          ],
          "format": "uint64",
          "minimum": 0,
          "description": "Minutes on the ground."
        },
        "overnight": {
          "type": "boolean"
        }
      },
      "required": [
        "overnight"
      ]
    },
    "CarbonEmissions": {
      "type": "object",
      "properties": {
        "thisFlight": {
          "type": [
            "integer",
            "null"
          ],
          "format": "int64"
        },
        "typicalForThisRoute": {
          "type": [
            "integer",
            "null"
          ],
          "format": "int64"
        },
        "differencePercent": {
          "type": [
            "integer",
            "null"
          ],
          "format": "int64",
          "description": "How this itinerary compares with the typical one, in percent."
        }
      },
      "description": "Grams of CO2 per passenger."
    },
    "ScanFailure": {
      "type": "object",
      "properties": {
        "outboundDate": {
          "type": "string"
        },
        "returnDate": {
          "type": [
            "string",
            "null"
          ]
        },
        "orientation": {
          "type": "string"
        },
        "code": {
          "$ref": "#/$defs/ErrorCode"
        },
        "message": {
          "type": "string"
        }
      },
      "required": [
        "outboundDate",
        "orientation",
        "code",
        "message"
      ],
      "description": "A search of the scan that failed."
    },
    "ErrorCode": {
      "oneOf": [
        {
          "type": "string",
          "const": "INVALID_ARGUMENT",
          "description": "Input is missing, malformed, or inconsistent, or SerpAPI rejected it."
        },
        {
          "type": "string",
          "const": "UNAUTHENTICATED",
          "description": "No SerpAPI key is set, or SerpAPI refused it."
        },
        {
          "type": "string",
          "const": "NOT_FOUND",
          "description": "A named command, document, or archived search does not exist."
        },
        {
          "type": "string",
          "const": "PRECONDITION_FAILED",
          "description": "The SerpAPI account has no searches left."
        },
        {
          "type": "string",
          "const": "UNAVAILABLE",
          "description": "SerpAPI is unreachable, throttled, or failing; retrying can succeed."
        },
        {
          "type": "string",
          "const": "INTERNAL",
          "description": "A defect in `flights` itself, or a stdout that cannot take the result."
        }
      ],
      "description": "A stable error code. Codes, exit statuses, and retryability are part of the CLI contract."
    }
  }
}
```

### `archive`

Read searches SerpAPI has stored.

#### `flights archive get`

Read a search SerpAPI stored, finished or not, by its search ID.

Returns the search with the `searchId` a `flights search` result reported, read from SerpAPI's Search Archive, which keeps every search for 31 days. Reading it is free. The `status` is `pending` while SerpAPI is still working on a search sent with --async, `completed` with its `itineraries` once it is done (none, with a `notice`, when Google found no flights), or `failed` with the reason in `notice`; a pending or failed search is a successful read, not an error. `request` holds the search's parameters. --raw also returns SerpAPI's response as stored.

- **Effect:** reads only, free
- **Requires:** `network`, `credentials`
- **Dry run:** no
- **Idempotent:** yes
- **Errors:** `INVALID_ARGUMENT`, `UNAUTHENTICATED`, `NOT_FOUND`, `UNAVAILABLE`, `INTERNAL`

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `<search-id>` | string | yes | — | The searchId of a `flights search` result, such as 5b50d58a304bda2fca30bac9 |
| `--raw` | boolean | no | — | Also return SerpAPI's response as stored, under `response` |
| `--output <choice>` | `json`, `text`, `csv` | no | `json` | Result format: JSON (compact when piped, indented on a terminal), text for humans, or CSV with one itinerary per row |

Examples:

```sh
# Read an earlier search
flights archive get 5b50d58a304bda2fca30bac9
```

Result schema:

```json
{
  "type": "object",
  "properties": {
    "status": {
      "$ref": "#/$defs/SearchStatus"
    },
    "searchId": {
      "type": [
        "string",
        "null"
      ],
      "description": "SerpAPI's ID for the search: `flights archive get <searchId>` reads it again, free, for\n31 days. Null for a dry run."
    },
    "request": {
      "type": "object",
      "additionalProperties": {
        "type": "string"
      },
      "description": "The SerpAPI parameters of the search, never the API key."
    },
    "itineraries": {
      "type": "array",
      "items": {
        "$ref": "#/$defs/Itinerary"
      },
      "description": "Google's best flights first, then the others."
    },
    "priceInsights": {
      "description": "Google's price insight as SerpAPI returns it: `lowest_price`, `price_level`,\n`typical_price_range`, `price_history`."
    },
    "bookingOptions": {
      "description": "The booking options of a search with --booking-token, as SerpAPI returns them."
    },
    "notice": {
      "type": [
        "string",
        "null"
      ],
      "description": "What SerpAPI reported instead of results, such as no flights for the query, or why the\nsearch failed."
    },
    "body": {
      "type": [
        "string",
        "null"
      ],
      "description": "The page itself, for a search with --serp-output html or md."
    },
    "response": {
      "description": "SerpAPI's response as returned, with --raw."
    },
    "caveats": {
      "type": "array",
      "items": {
        "type": "string"
      },
      "description": "What a dry run cannot promise about the real one."
    }
  },
  "required": [
    "status",
    "request",
    "itineraries",
    "caveats"
  ],
  "description": "One search and what it found.",
  "title": "SearchResult",
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$defs": {
    "SearchStatus": {
      "oneOf": [
        {
          "type": "string",
          "const": "dry-run",
          "description": "Nothing was sent; the result shows the request a real run sends."
        },
        {
          "type": "string",
          "const": "pending",
          "description": "SerpAPI accepted the search and has not finished it; read it later with\n`flights archive get <searchId>`."
        },
        {
          "type": "string",
          "const": "completed",
          "description": "SerpAPI finished the search. No itineraries means Google found none; `notice` says so."
        },
        {
          "type": "string",
          "const": "failed",
          "description": "SerpAPI could not finish the search; `notice` says why. Only an archived search reports\nthis: a failing `flights search` exits with an error instead."
        }
      ],
      "description": "Where a search stands."
    },
    "Itinerary": {
      "type": "object",
      "properties": {
        "best": {
          "type": "boolean",
          "description": "Whether Google Flights ranks it among the best flights; the others follow them."
        },
        "price": {
          "type": [
            "number",
            "null"
          ],
          "description": "The price in the search's currency; null when Google shows none."
        },
        "stops": {
          "type": "integer",
          "format": "uint",
          "minimum": 0,
          "description": "Stops between the first departure and the last arrival."
        },
        "totalDuration": {
          "type": [
            "integer",
            "null"
          ],
          "format": "uint64",
          "minimum": 0,
          "description": "Minutes from the first departure to the last arrival."
        },
        "airlines": {
          "type": "array",
          "items": {
            "type": "string"
          },
          "description": "The operating airlines, in flight order, each once."
        },
        "from": {
          "type": [
            "string",
            "null"
          ],
          "description": "The first flight's departure airport code."
        },
        "to": {
          "type": [
            "string",
            "null"
          ],
          "description": "The last flight's arrival airport code."
        },
        "flights": {
          "type": "array",
          "items": {
            "$ref": "#/$defs/Flight"
          }
        },
        "layovers": {
          "type": "array",
          "items": {
            "$ref": "#/$defs/Layover"
          }
        },
        "type": {
          "type": [
            "string",
            "null"
          ],
          "description": "Google's label for the itinerary, such as `Round trip`."
        },
        "extensions": {
          "type": "array",
          "items": {
            "type": "string"
          },
          "description": "Google's notes, such as `Checked baggage for a fee`."
        },
        "carbonEmissions": {
          "anyOf": [
            {
              "$ref": "#/$defs/CarbonEmissions"
            },
            {
              "type": "null"
            }
          ]
        },
        "departureToken": {
          "type": [
            "string",
            "null"
          ],
          "description": "Repeat the search with `--departure-token <this>` for the return flights, or the next\nleg of a multi-city trip."
        },
        "bookingToken": {
          "type": [
            "string",
            "null"
          ],
          "description": "Search with `--booking-token <this>` for this itinerary's booking options."
        }
      },
      "required": [
        "best",
        "stops",
        "airlines",
        "flights",
        "layovers",
        "extensions"
      ],
      "description": "One priced itinerary."
    },
    "Flight": {
      "type": "object",
      "properties": {
        "airline": {
          "type": [
            "string",
            "null"
          ]
        },
        "flightNumber": {
          "type": [
            "string",
            "null"
          ]
        },
        "departure": {
          "anyOf": [
            {
              "$ref": "#/$defs/Airport"
            },
            {
              "type": "null"
            }
          ]
        },
        "arrival": {
          "anyOf": [
            {
              "$ref": "#/$defs/Airport"
            },
            {
              "type": "null"
            }
          ]
        },
        "duration": {
          "type": [
            "integer",
            "null"
          ],
          "format": "uint64",
          "minimum": 0,
          "description": "Minutes in the air."
        },
        "airplane": {
          "type": [
            "string",
            "null"
          ]
        },
        "travelClass": {
          "type": [
            "string",
            "null"
          ]
        },
        "legroom": {
          "type": [
            "string",
            "null"
          ]
        },
        "overnight": {
          "type": "boolean"
        },
        "oftenDelayed": {
          "type": "boolean",
          "description": "Whether the flight is often delayed by more than 30 minutes."
        },
        "extensions": {
          "type": "array",
          "items": {
            "type": "string"
          }
        }
      },
      "required": [
        "overnight",
        "oftenDelayed",
        "extensions"
      ],
      "description": "One flight of an itinerary."
    },
    "Airport": {
      "type": "object",
      "properties": {
        "id": {
          "type": [
            "string",
            "null"
          ],
          "description": "The IATA code, such as `CDG`."
        },
        "name": {
          "type": [
            "string",
            "null"
          ]
        },
        "time": {
          "type": [
            "string",
            "null"
          ],
          "description": "Local time, `YYYY-MM-DD HH:MM`."
        }
      }
    },
    "Layover": {
      "type": "object",
      "properties": {
        "id": {
          "type": [
            "string",
            "null"
          ],
          "description": "The IATA code of the layover airport."
        },
        "name": {
          "type": [
            "string",
            "null"
          ]
        },
        "duration": {
          "type": [
            "integer",
            "null"
          ],
          "format": "uint64",
          "minimum": 0,
          "description": "Minutes on the ground."
        },
        "overnight": {
          "type": "boolean"
        }
      },
      "required": [
        "overnight"
      ]
    },
    "CarbonEmissions": {
      "type": "object",
      "properties": {
        "thisFlight": {
          "type": [
            "integer",
            "null"
          ],
          "format": "int64"
        },
        "typicalForThisRoute": {
          "type": [
            "integer",
            "null"
          ],
          "format": "int64"
        },
        "differencePercent": {
          "type": [
            "integer",
            "null"
          ],
          "format": "int64",
          "description": "How this itinerary compares with the typical one, in percent."
        }
      },
      "description": "Grams of CO2 per passenger."
    }
  }
}
```

### `account`

Show the SerpAPI plan and searches left.

#### `flights account show`

Show the SerpAPI plan, searches left this month, and the hourly limit.

Reads SerpAPI's Account API, which is free, and returns the plan, the searches left this month (`planSearchesLeft`, plus `extraCredits`, together `totalSearchesLeft`), this month's and this hour's usage, the hourly limit, and when the plan renews. Check it before a large `flights scan`. Never returns the key. Fields SerpAPI leaves out are null.

- **Effect:** reads only, free
- **Requires:** `network`, `credentials`
- **Dry run:** no
- **Idempotent:** yes
- **Errors:** `INVALID_ARGUMENT`, `UNAUTHENTICATED`, `UNAVAILABLE`, `INTERNAL`

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `--output <choice>` | `json`, `text` | no | `json` | Result format: JSON (compact when piped, indented on a terminal) or text for humans |

Examples:

```sh
# Show the searches left
flights account show
```

Result schema:

```json
{
  "type": "object",
  "properties": {
    "email": {
      "type": [
        "string",
        "null"
      ]
    },
    "status": {
      "type": [
        "string",
        "null"
      ],
      "description": "Such as `Active`."
    },
    "plan": {
      "type": [
        "string",
        "null"
      ]
    },
    "planRenewalDate": {
      "type": [
        "string",
        "null"
      ],
      "description": "`YYYY-MM-DD`; null without a monthly plan."
    },
    "searchesPerMonth": {
      "type": [
        "integer",
        "null"
      ],
      "format": "int64"
    },
    "planSearchesLeft": {
      "type": [
        "integer",
        "null"
      ],
      "format": "int64"
    },
    "extraCredits": {
      "type": [
        "integer",
        "null"
      ],
      "format": "int64"
    },
    "totalSearchesLeft": {
      "type": [
        "integer",
        "null"
      ],
      "format": "int64",
      "description": "What `flights scan --max-credits` can spend this month."
    },
    "thisMonthUsage": {
      "type": [
        "integer",
        "null"
      ],
      "format": "int64"
    },
    "thisHourSearches": {
      "type": [
        "integer",
        "null"
      ],
      "format": "int64"
    },
    "lastHourSearches": {
      "type": [
        "integer",
        "null"
      ],
      "format": "int64"
    },
    "hourlyLimit": {
      "type": [
        "integer",
        "null"
      ],
      "format": "int64",
      "description": "Searches per hour before SerpAPI throttles."
    }
  },
  "description": "The SerpAPI account, without its key.",
  "title": "Account",
  "$schema": "https://json-schema.org/draft/2020-12/schema"
}
```
