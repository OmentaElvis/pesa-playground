# Pesa CLI (`pesa`)

`pesa` is the command-line interface for Pesa Playground. It can run its own
local runtime or attach to an active one, including the desktop app or a
headless server, to control businesses, projects, users, sandboxes, STK prompts,
transactions, logs, events, and self-tests. Its actions and events come from the
same versioned contract used across Pesa clients.

Build it from the repository root:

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

# Nested arguments use JSON flags or --args
pesa create_project --args '{"input":{"business_id":1,"name":"Demo","callback_url":null,"simulation_mode":"Realistic","stk_delay":0,"txn_delay":0,"prefix":null}}'
pesa create_project --input '{"business_id":1,"name":"Demo","callback_url":null,"simulation_mode":"Realistic","stk_delay":0,"txn_delay":0,"prefix":null}'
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
`start_sandbox` and `list_pending_stk_prompts`) require an active runtime and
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
identify which runtime is active. `pesa serve --json` readiness output also
includes `"runtime_kind":"cli"`.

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

With `--json`, stdout is a newline-delimited JSON stream. The first line is a
compact readiness object:

```json
{"type":"ready","ready":true,"url":"http://127.0.0.1:43609","host":"127.0.0.1","port":43609,"runtime_kind":"cli","storage":"memory","data_dir":null,"version":"1.4.1","health_url":"http://127.0.0.1:43609/health","rpc_url":"http://127.0.0.1:43609/rpc","events_url":"http://127.0.0.1:43609/events","events_wait_url":"http://127.0.0.1:43609/events/wait","websocket_url":"ws://127.0.0.1:43609/ws"}
```

Subsequent stdout lines are NDJSON `sandbox_status` events. Logs are written to
stderr. Without `--json`, readiness is printed as readable text.

### `pesa health`

Read control server readiness, active runtime kind (`desktop`, `cli`, `axum`, or
`embedded` for local one-shot mode), storage mode, event cursor, and event buffer
size.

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
    "callback_url": null,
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

### `pesa self-test`

Run the built-in self-test suite and wait for its finish event.

```bash
pesa --memory self-test
pesa --memory --json self-test --mode fresh --timeout-secs 120
pesa --memory self-test --mode clone
```

The command exits nonzero unless the suite finishes with status `passed`. With
`--json`, the result includes the finish reason and all `self_test_*` events.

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
pesa --url "$url" call create_project --args '{"input":{"business_id":1,"name":"Demo Project","callback_url":null,"simulation_mode":"Realistic","stk_delay":0,"txn_delay":0,"prefix":null}}'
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

## Control servers and attached clients

A running `pesa serve`, `pesa-axum`, or the desktop app exposes a loopback
control server and publishes its address in `runtime.json` under its data
directory:

- `GET /health`
- `POST /rpc` with JSON-RPC requests such as `{"jsonrpc":"2.0","id":1,"method":"get_app_info","params":{}}`
- `GET /events?cursor=<seq>`
- `POST /events/wait` with `{"event":"sandbox_status","cursor":0,"timeout_ms":5000}`
- `GET /ws?cursor=<seq>` for live events; with a cursor it replays buffered events and then streams live without duplicates

RPC methods `reboot` and `shutdown` gracefully stop the runtime and server and
can be called with `pesa --url http://127.0.0.1:3000 call shutdown`. RPC errors
include `data.kind` values such as `unknown_action`, `invalid_args`, `handler`,
and `serialization`.

The desktop app and the web build use the same runtime/contract too. When the
desktop app is running on the shared data directory, a `pesa` command attaches
to its control server automatically; actions from the CLI update the desktop UI
and desktop actions are visible to CLI waits and event streams.
