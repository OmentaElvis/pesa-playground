# Pesa Playground CLI (`pesa`)

`pesa` is the command-line interface for Pesa Playground. It can run its own
local runtime or attach to an active one, including the desktop app or a
headless server, to control businesses, projects, users, sandboxes, STK Push
and B2B Express Checkout prompts, transactions, logs, events, settings, and
self-tests, or expose them to AI clients through MCP. Its actions and events
come from the same versioned contract used across Pesa Playground clients.

Install the CLI with Cargo:

```bash
cargo install --git https://github.com/OmentaElvis/pesa-playground.git pesa-cli
```

Or build it from the repository root:

```bash
cargo build -p pesa-cli
./target/debug/pesa --help
```

During development you can also run it through Cargo:

```bash
cargo run -p pesa-cli -- --help
```

## Discover and call actions

Action names, arguments, result types, and usage examples are generated from the
action contract and can be inspected from the CLI itself:

```bash
# List all actions with their wire argument names and flags
pesa actions list

# Search action names, descriptions, and argument names
pesa actions list --filter stk
pesa actions list --filter project

# Inspect one action in a readable format
pesa actions schema create_user
pesa actions schema create_project

# `show` and `describe` are aliases for `schema`
pesa actions show create_user

# Machine-readable descriptor or full contract JSON
pesa --json actions schema create_user
pesa --json actions schema
```

Every action is also a top-level CLI command with generated Clap help:

```bash
# Generated per-action help
pesa create_user --help

# Positional KEY=VALUE arguments
pesa create_user name=Alice phone=254700000111 balance=100 pin=1234

# Generated named flags
pesa create_user --name Alice --phone 254700000111 --balance 100 --pin 1234

# Generic key/value form and the canonical `call` form still work
pesa create_user --arg name=Alice --arg phone=254700000111 --arg balance=100 --arg pin=1234
pesa call create_user --arg name=Alice --arg phone=254700000111 --arg balance=100 --arg pin=1234

# Nested arguments use JSON flags or --args.
# txn_delay is an optional project override. Use null to inherit the global transaction engine delay.
pesa create_project --args '{"input":{"business_id":1,"name":"Demo","simulation_mode":"Realistic","stk_delay":0,"txn_delay":null,"prefix":null}}'
pesa create_project --input '{"business_id":1,"name":"Demo","simulation_mode":"Realistic","stk_delay":0,"txn_delay":null,"prefix":null}'
```

Top-level action arguments are camelCase on the JSON wire boundary, for example
`projectId` and `businessId`. Named flags use kebab-case with the camelCase wire
name as a visible alias, such as `--project-id` / `--projectId`. Nested DTO
fields keep the names shown in the schema (`business_id`, `simulation_mode`, and
so on). Value parsing is schema-aware: string fields such as phone numbers and
PINs stay strings, while numeric fields become JSON numbers.

## Runtime modes and discovery

By default, file-backed commands look for a running runtime in the selected data
directory. A running `pesa serve`, `pesa-axum`, or the desktop app publishes a
`runtime.json` descriptor there with its loopback control URL, PID, and storage
metadata. The CLI checks `/health`, then attaches automatically if it is live.
The desktop app and CLI therefore share one runtime when both use the same data
directory, and actions or events from either side are visible to the other.
Attached commands never stop an existing runtime.

If no live runtime is discovered, ordinary one-shot data commands start an
embedded runtime for their own execution. Commands that depend on a running
runtime (`sandbox`, `events`, `stk`, and the corresponding actions such as
`start_sandbox`, `list_pending_stk_prompts`, `list_pending_b2b_express_prompts`,
and their resolve actions) require an active runtime and
fail with a clear `no_runtime` error instead of pretending to succeed against a
process that exits immediately. Start `pesa serve` or open the desktop app, then
run the command again; it attaches automatically.

Explicit `--url` or `PESA_CONTROL_URL` always overrides discovery. Starting a
second file-backed server for the same live data directory fails with a message
that identifies the active runtime kind and URL and notes that CLI commands
attach automatically without `--url`.

| Mode | How to select | Behaviour |
| --- | --- | --- |
| Auto-attach | Default file mode when `runtime.json` resolves to a healthy server | Connects to the discovered control server and leaves it running. |
| Embedded file | Default or `--data-dir <PATH>` when no live runtime is discovered | Starts an in-process runtime using persistent SQLite storage for one-shot commands. The default directory is the platform app data directory under `net.omenta.pesaplayground`. |
| Embedded memory | `--memory` | Starts an in-process runtime with ephemeral in-memory SQLite and settings. Never auto-attaches and cannot run live-runtime-only commands. |
| Spawned | `--spawn` | Spawns an isolated `pesa serve --port 0 --json` child for this command and shuts it down afterwards. Never auto-attaches and cannot run live-runtime-only commands. |
| Attach | `--url <URL>` or `PESA_CONTROL_URL` | Connects to an explicitly specified control server. Attached commands never shut that server down. |

The runtime descriptor records its kind (`desktop`, `cli`, or `axum`), and the
`/health` endpoint and `pesa health` output include `runtime_kind` so you can
identify which runtime is active, plus `mcp_enabled`, `mcp_url`, `mcp_profile`,
and `mcp_read_only`. `pesa serve --json` readiness output also includes
`"runtime_kind":"cli"` and the same MCP fields.

`pesa mcp` is long-lived instead of one-shot: in default file mode it attaches
to a healthy discovered runtime, or starts its own runtime, hosts the normal
control server, and publishes `runtime.json` for the lifetime of the stdio
session. When the MCP client closes stdin, that owned runtime shuts down and
removes its descriptor; attached sessions leave the existing runtime running.

`--url` conflicts with `--data-dir` and `--memory`, while `--spawn` conflicts with
`--url`. An explicit `--url` takes precedence over `PESA_CONTROL_URL`.

Global flags:

```text
--url <URL>        Attach to an existing control server URL
--data-dir <PATH>  Directory for the SQLite database, settings, and runtime descriptor
--memory           Use an ephemeral in-memory embedded runtime
--spawn            Spawn an isolated headless runtime for this command
--json             Emit stable machine-readable JSON
```

## Commands

### `pesa serve`

Start a headless control server.

```bash
pesa serve --memory --host 127.0.0.1 --port 0 --json
pesa serve --data-dir ./pesa-data --host 0.0.0.0 --port 3000 --webroot web/build
```

Options:

- `--host <HOST>`: bind address, default `127.0.0.1`
- `--port <PORT>`: bind port, default `3000`; `0` allocates an available port
- `--webroot <PATH>`: optional static web root to serve, including SPA fallback
- `--mcp`: expose the MCP Streamable HTTP endpoint at `/mcp` (off by default)
- `--mcp-profile <PROFILE>`: `core` (default) or `full`
- `--mcp-read-only`: expose and allow only read-only actions through MCP

With `--json`, stdout is a newline-delimited JSON stream. The first line is a
compact readiness object:

```json
{"type":"ready","ready":true,"url":"http://127.0.0.1:43609","host":"127.0.0.1","port":43609,"runtime_kind":"cli","storage":"memory","data_dir":null,"version":"1.4.1","health_url":"http://127.0.0.1:43609/health","rpc_url":"http://127.0.0.1:43609/rpc","events_url":"http://127.0.0.1:43609/events","events_wait_url":"http://127.0.0.1:43609/events/wait","websocket_url":"ws://127.0.0.1:43609/ws","mcp_enabled":false,"mcp_url":null,"mcp_profile":"core","mcp_read_only":false,"bootstrap":null}
```

Subsequent stdout lines are NDJSON `sandbox_status` events. Logs are written to
stderr. Without `--json`, readiness is printed as readable text.

#### Startup bootstrap configuration

`pesa serve`, `pesa-axum`, the Docker image, and `pesa-test-runtime` read the
same optional bootstrap configuration from the environment. When present, the
runtime provisions the business, project, credentials, sandbox, and users before
reporting readiness.

Use `PESA_BOOTSTRAP` for inline JSON or `PESA_BOOTSTRAP_FILE` for a JSON file.
Both cannot be set at the same time. Full configuration example:

```json
{
  "business": {
    "name": "Checkout Test Business",
    "shortCode": "600001",
    "workingBalance": 100000,
    "utilityBalance": 1000,
    "paybill": {
      "validationUrl": "http://app:4000/c2b/validate",
      "confirmationUrl": "http://app:4000/c2b/confirm"
    },
    "till": {
      "number": "600001",
      "responseType": "Completed",
      "locationDescription": "Nairobi"
    }
  },
  "project": {
    "name": "Checkout Test Project",
    "prefix": "test_",
    "simulationMode": "Realistic",
    "stkDelay": 0,
    "txnDelay": 0,
    "credentials": {
      "consumerKey": "fixed-consumer-key",
      "consumerSecret": "fixed-consumer-secret",
      "passkey": "fixed-passkey"
    }
  },
  "sandbox": {
    "host": "127.0.0.1",
    "port": 8100
  },
  "users": {
    "count": 2,
    "firstPhone": "254700000111",
    "balance": 1000,
    "pin": "1234",
    "explicit": [
      {
        "name": "Alice",
        "phone": "254700000501",
        "balance": 500,
        "pin": "4321"
      }
    ]
  }
}
```

Common flat environment variables overlay `PESA_BOOTSTRAP` or
`PESA_BOOTSTRAP_FILE`:

- Business: `PESA_BUSINESS_NAME`, `PESA_SHORTCODE`, `PESA_WORKING_BALANCE`, `PESA_UTILITY_BALANCE`
- Paybill callbacks: `PESA_PAYBILL_RESPONSE_TYPE`, `PESA_PAYBILL_VALIDATION_URL`, `PESA_PAYBILL_CONFIRMATION_URL`
- Till: `PESA_TILL_NUMBER`, `PESA_TILL_RESPONSE_TYPE`, `PESA_TILL_VALIDATION_URL`, `PESA_TILL_CONFIRMATION_URL`, `PESA_TILL_LOCATION_DESCRIPTION`
- Project: `PESA_PROJECT_NAME`, `PESA_PROJECT_PREFIX`, `PESA_SIMULATION_MODE`, `PESA_STK_DELAY`, `PESA_TXN_DELAY`
- Credentials: `PESA_CONSUMER_KEY`, `PESA_CONSUMER_SECRET`, `PESA_PASSKEY`
- Sandbox: `PESA_SANDBOX_HOST`, `PESA_SANDBOX_PORT`, `PESA_SANDBOX_AUTO_START`
- Users: `PESA_USER_COUNT`, `PESA_FIRST_USER_PHONE`, `PESA_USER_BALANCE`, `PESA_USER_PIN`, `PESA_USERS_JSON`
- Lifecycle: `PESA_BOOTSTRAP_RESET`, `PESA_BOOTSTRAP_OUT`

Precedence is programmatic options (for the Node test client) or
`PESA_BOOTSTRAP_OVERRIDE` (internal), then flat `PESA_*` variables, then
`PESA_BOOTSTRAP` or `PESA_BOOTSTRAP_FILE`, then defaults. `PESA_SANDBOX_PORT`
pins the sandbox to that port and fails startup if it cannot bind; use `0` for
an OS-assigned port. `PESA_SANDBOX_AUTO_START=false` provisions everything
without starting the sandbox. `PESA_BOOTSTRAP_RESET=true` clears existing data
before applying the configuration.

Explicit credential fields are used as provided; omitted fields are generated.
Users are deterministic: `firstPhone` plus sequential phone numbers for
`count`, with configured balance and PIN, and any explicit users created exactly
as listed. File-backed runtimes reuse matching records on restart and update
configured mutable fields and explicit credentials on those records.

`project.txnDelay` sets a project-specific transaction engine delay override.
Omit it to use the global transaction engine delay from application settings.
STK Push and B2B Express Checkout prompt responses, timeouts, and auto-response
delays are configured in Settings and can be overridden per project in Project
Settings.

With `--json`, the ready line includes a `bootstrap` object with the resolved
business, project, credentials, sandbox, and users. `PESA_BOOTSTRAP_OUT` writes
the same manifest to a file for an external process. `pesa serve` and the
`pesa-axum`/Docker runtimes log a concise bootstrap summary.

For Docker, bind the sandbox inside the container with
`PESA_SANDBOX_HOST=0.0.0.0`, pin `PESA_SANDBOX_PORT`, and publish the same port
with `-p <port>:<port>`. A [Docker Compose example](../../docker/docker-compose.example.yml)
is included in the repository.

### `pesa mcp`

Run an MCP server over stdio for AI clients. Stdout carries only MCP JSON-RPC
messages; logs and errors go to stderr. `--json` and `--spawn` are rejected for
this command.

```bash
# Ephemeral runtime owned by the MCP process
pesa --memory mcp

# Attach to an active runtime discovered in the data directory, or own one
pesa --data-dir ./pesa-data mcp

# Attach explicitly and leave that runtime running after stdin closes
pesa --url http://127.0.0.1:3000 mcp

# Expose every MCP-exposed action, or restrict to read-only actions
pesa --memory mcp --profile full
pesa --memory mcp --read-only
```

The default `core` profile exposes 25 tools on the first page: priority-ordered
meta-tools (`runtime_health`, `actions_search`, `actions_describe`,
`actions_call`, `events_list`, `events_wait`) followed by the common setup,
sandbox, STK, transaction, and log actions. `--profile full` exposes all
MCP-exposed contract actions with cursor pagination. Tool descriptions stay
concise; use `actions_describe` for schemas. Results are compact JSON with
bounded list, log, and event limits.

MCP resources cover runtime info, businesses, projects with credentials, users,
sandboxes, pending STK Push prompts, pending B2B Express Checkout prompts,
transactions, API logs, and events. Workflow prompts cover sandbox setup, STK
completion, and failed transaction inspection.

Example stdio client configuration:

```json
{
  "mcpServers": {
    "pesa-playground": {
      "command": "pesa",
      "args": ["mcp"]
    }
  }
}
```

Example Streamable HTTP client configuration when `pesa serve --mcp` or the
desktop MCP toggle is enabled:

```json
{
  "mcpServers": {
    "pesa-playground": {
      "url": "http://127.0.0.1:3000/mcp"
    }
  }
}
```

The HTTP endpoint accepts loopback hosts only and rejects browser `Origin`
headers. Enabling the desktop MCP toggle in Settings takes effect without
restarting the runtime and displays the live endpoint URL and copyable config.

### `pesa health`

Read control server readiness, active runtime kind (`desktop`, `cli`, `axum`, or
`embedded` for local one-shot mode), storage mode, event cursor, event buffer
size, and MCP endpoint metadata.

```bash
pesa --url http://127.0.0.1:3000 health
pesa health
pesa --url http://127.0.0.1:3000 --json health
```

### `pesa call <ACTION>`

Call any action from the contract using the generic RPC-shaped syntax.

```bash
# Simple top-level arguments
pesa call create_user \
  --arg name=Alice \
  --arg phone=254700000111 \
  --arg balance=100 \
  --arg pin=1234

# Complex, nested, or exact string arguments
pesa call create_project --args '{
  "input": {
    "business_id": 1,
    "name": "Demo",
    "simulation_mode": "Realistic",
    "stk_delay": 0,
    "txn_delay": 0,
    "prefix": null
  }
}'

# Machine-readable result
pesa --memory --json call get_users
```

The shorter top-level form is usually more ergonomic:

```bash
pesa create_user name=Alice phone=254700000111 balance=100 pin=1234
pesa create_user --name Alice --phone 254700000111 --balance 100 --pin 1234
pesa create_user --help
```

Values are coerced using the action schema: string fields stay strings, while
numeric fields become JSON numbers. Use `--args <JSON>` or a JSON-valued flag for
nested objects and arrays. Run `pesa actions schema <ACTION>` or
`pesa <ACTION> --help` to see exact argument names and required fields. Unknown
actions exit with code `2` and print a pointer to `pesa actions list`.

### `pesa actions`

```bash
pesa actions list
pesa actions list --filter user
pesa actions schema create_user
pesa actions schema
```

### `pesa events`

Events use the envelope `{ event, payload, version, seq, emitted_at }`.

```bash
# Buffered events after an optional cursor
pesa events list
pesa events list --cursor 12

# Wait for a named event
pesa events wait sandbox_status --cursor 0 --timeout-ms 5000

# Stream events as newline-delimited JSON
pesa events tail --cursor 0 --max-events 5 --timeout-ms 5000
```

### `pesa stk`

Inspect pending STK prompts and resolve them from a script.

```bash
pesa stk pending
pesa stk resolve <checkoutId> --accept --pin 1234
pesa stk resolve <checkoutId> --cancel
pesa stk resolve <checkoutId> --offline
pesa stk resolve <checkoutId> --timeout
pesa stk resolve <checkoutId> --failed "Simulated failure"
```

Specify exactly one of `--accept`, `--cancel`, `--offline`, `--timeout`, or
`--failed`. `--accept` requires `--pin`.

### `pesa b2b-express`

Inspect pending B2B Express Checkout prompts and resolve them from a script.

```bash
pesa b2b-express pending
pesa b2b-express resolve <requestRefId> --accept --operator-id admin --pin admin
pesa b2b-express resolve <requestRefId> --cancel
pesa b2b-express resolve <requestRefId> --timeout
pesa b2b-express resolve <requestRefId> --missing-nominated-number
pesa b2b-express resolve <requestRefId> --merchant-kyc-fail
pesa b2b-express resolve <requestRefId> --network-error
pesa b2b-express resolve <requestRefId> --ussd-exception
```

Specify exactly one outcome flag. `--accept` requires `--operator-id` and `--pin`.

### `pesa self-test`

Run the built-in self-test suite and wait for its finish event.

```bash
pesa --memory self-test
pesa --memory --json self-test --mode fresh --timeout-secs 120
pesa --memory self-test --mode clone
```

The command exits nonzero unless the suite finishes with status `passed`. With
`--json`, the result includes the finish reason and all `self_test_*` events.

### Settings and prompts

Prompt behaviour and the transaction engine delay are persisted in application
settings. `get_settings` reads the current settings and `set_settings` replaces
them. `stk_prompt` and `b2b_express_prompt` control prompt response mode,
timeout, and auto-response delay; each project can store an override in Project
Settings or inherit the global value. `txn_delay` is the global transaction
engine delay in seconds, and project `txn_delay` is an optional override.

Inspect the exact schemas from the CLI:

```bash
pesa actions schema get_settings
pesa actions schema set_settings
pesa actions schema update_project
```

### `pesa sandbox`

```bash
pesa sandbox list
pesa sandbox status <projectId>
pesa sandbox start <projectId> --host 127.0.0.1
pesa sandbox stop <projectId>
```

### `pesa projects`

```bash
pesa projects list
pesa projects get <id>
pesa projects by-business <businessId>
```

### `pesa users`

```bash
pesa users list
pesa users get <userId>
pesa users by-phone <phone>
```

### `pesa transactions`

```bash
pesa transactions recent --limit 20
pesa transactions list --filter '{"limit":20,"offset":0}'
pesa transactions get <transactionId>
pesa transactions history --limit 20 --offset 0
pesa transactions history --filter '{"scope":{"type":"All","id":null},"pagination":{"limit":20,"offset":0}}'
```

### `pesa logs`

```bash
pesa logs api --limit 20
pesa logs api --project-id 1 --limit 20
pesa logs api --filter '{"status_code":200}'
pesa logs transactions --account-id 1 --limit 20 --offset 0
```

## Scripted headless workflow

```bash
#!/usr/bin/env bash
set -euo pipefail

ready_file="$(mktemp)"
pesa serve --memory --host 127.0.0.1 --port 0 --json >"$ready_file" &
server_pid=$!

for _ in $(seq 1 600); do
  if [ -s "$ready_file" ]; then break; fi
  sleep 0.1
done

url="$(python3 -c 'import json,sys; print(json.loads(open(sys.argv[1]).readline())["url"])' "$ready_file")"

pesa --url "$url" call create_business --args '{"input":{"name":"Demo Biz","short_code":"123456","initial_working_balance":1000.0,"initial_utility_balance":100.0}}'
pesa --url "$url" call create_project --args '{"input":{"business_id":1,"name":"Demo Project","simulation_mode":"Realistic","stk_delay":0,"txn_delay":null,"prefix":null}}'
pesa --url "$url" sandbox start 1
pesa --url "$url" events wait sandbox_status --cursor 0 --timeout-ms 5000
pesa --url "$url" --json projects list
pesa --url "$url" call shutdown

wait "$server_pid"
```

## Output and exit codes

Without `--json`, values are printed as readable text or pretty JSON. With
`--json`, command results are pretty JSON, streamed events are single-line NDJSON,
and errors are written to stderr as:

```json
{"error":{"kind":"invalid_args","message":"...","exit_code":2}}
```

Exit codes:

| Code | Meaning |
| --- | --- |
| `0` | Success |
| `1` | Handler, runtime, serialization, or self-test failure |
| `2` | Usage error, unknown action, or invalid arguments |
| `3` | Transport or connection failure |
| `4` | Timeout |

## Dedicated Node test runtime build

The default `pesa` binary includes the full CLI and server feature set. For the
self-contained test runtime, build the dedicated stdio binary:

```sh
cargo build --profile runtime-release -p pesa-cli \
  --no-default-features --features test-runtime --bin pesa-test-runtime
```

`pesa-test-runtime` runs in memory, speaks a marker-prefixed JSON protocol over
stdin/stdout, and excludes the CLI, MCP, WebSockets, self-test, webroot/CORS,
TLS, and control HTTP server. Feature flags in `pesa-cli` (with `pesa-axum`
providing the `mcp`, `ws`, and `webroot` server features):

- `cli`: full `pesa` CLI commands and shared control server
- `mcp`: MCP stdio/HTTP server and `rmcp`
- `ws`: WebSocket event stream at `/ws`
- `webroot`: static webroot serving and browser CORS
- `self-test`: built-in self-test suite
- `tls`: TLS support for outbound HTTP callbacks
- `test-runtime`: dedicated stdio test runtime binary

## Control servers and attached clients

A running `pesa serve`, `pesa-axum`, or the desktop app exposes a loopback
control server and publishes its address in `runtime.json` under its data
directory:

- `GET /health`
- `POST /rpc` with JSON-RPC requests such as `{"jsonrpc":"2.0","id":1,"method":"get_app_info","params":{}}`
- `GET /events?cursor=<seq>`
- `POST /events/wait` with `{"event":"sandbox_status","cursor":0,"timeout_ms":5000}`
- `GET /ws?cursor=<seq>` for live events; with a cursor it replays buffered events and then streams live without duplicates
- `/mcp` for MCP Streamable HTTP when enabled by `pesa serve --mcp`, `pesa-axum --mcp`, or the desktop Settings toggle

RPC methods `reboot` and `shutdown` gracefully stop the runtime and server and
can be called with `pesa --url http://127.0.0.1:3000 call shutdown`. RPC errors
include `data.kind` values such as `unknown_action`, `invalid_args`, `handler`,
and `serialization`.

The desktop app and the web build use the same runtime/contract too. When the
desktop app is running on the shared data directory, a `pesa` command attaches
to its control server automatically; actions from the CLI update the desktop UI
and desktop actions are visible to CLI waits and event streams. MCP clients
connected through `pesa mcp` or the enabled desktop `/mcp` endpoint use that
same runtime and event stream.
