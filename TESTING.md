# Pesa Playground Testing Guide

One rule of this project: **test anything that is testable.**

Tests cover domain behavior, generated contracts, runtime isolation, HTTP APIs, asynchronous work, callbacks, CLI and MCP flows, and the UI build. Use the layer closest to the behavior you are changing, then add integration coverage when the change crosses boundaries.

## Test layers and commands

### Core and API tests

Run the core crate tests:

```bash
cargo test -p pesa-core
```

Core tests use `TestDb::in_memory()` for an isolated SQLite database. Each test receives a fresh database with migrations and default transaction costs applied.

### Action and event contract tests

```bash
cargo test -p pesa-actions --test contract
```

These tests verify:

- action and event descriptor uniqueness and metadata
- checked-in schemas and generated TypeScript files match the Rust contract
- action dispatch round-trips and reports structured errors
- removed legacy adapters stay absent

### Runtime tests

```bash
cargo test -p pesa-runtime
```

Runtime tests cover file and memory storage, event ordering and replay, prompt resolution, sandbox lifecycle, bootstrap configuration, and parallel runtime isolation.

### Adapter tests

```bash
cargo test -p pesa-axum --lib
```

These tests cover the MCP catalog and its action, event, resource, and prompt mappings. `cargo check --workspace` verifies the Axum and Tauri adapters compile against the shared dispatch layer.

### CLI and MCP tests

```bash
cargo test -p pesa-cli --test cli
cargo test -p pesa-cli --test mcp -- --test-threads=1
```

These tests exercise readiness, JSON output, action dispatch, persistence, runtime discovery and attachment, MCP tools and resources, and live event synchronization. MCP tests share runtime discovery state and should be run with `--test-threads=1` when investigating failures.

### Web checks and builds

```bash
pnpm --dir web check
pnpm --dir web build:web
pnpm --dir web build
```

`build:web` builds the browser adapter. `build` builds the Tauri adapter. Both run generated-contract export first.

### Node test client tests

Build the dedicated test runtime and run the Node client suite:

```bash
cargo build -p pesa-cli --no-default-features --features test-runtime --bin pesa-test-runtime
PESA_BIN=target/debug/pesa-test-runtime pnpm --dir packages/client test
```

The client suite covers runtime startup and reset, bootstrap configuration, parallel isolation, STK Push and B2B Express Checkout prompts, prompt settings, idle tracking, B2B, B2C, B2B Express Checkout, Tax Remittance, and C2B helpers, callbacks, and accounting assertions.

### Workspace check

```bash
cargo check --workspace
```

## Shared test fixtures

### Rust self-tests

Pesa Playground includes a built-in diagnostic suite in `crates/pesa-core/src/self_test`. Self-tests run against a temporary or in-memory test context and exercise the real HTTP API, background jobs, and callback dispatch.

Shared helpers live in `crates/pesa-core/src/self_test/tests/common.rs` and include:

- access token acquisition and bearer headers
- business, operator, project, and security credential setup
- business state lookup
- account balance lookup and balance delta assertions
- transaction event watchers and transaction job waits

Run the full built-in diagnostic suite with:

```bash
cargo test -p pesa-core self_test::test::run
```

### Node test client resources

`packages/client` exposes runner-agnostic helpers for external application tests:

- `startPesa`, `reset`, and `stop` for runtime lifecycle
- `createBusiness`, `createUser`, and account helpers
- `pesa.b2c.setup` for B2C operator, security credential, and payout request setup
- `pesa.b2b.setup`, `pesa.b2b.kra`, and `pesa.b2b.express` for B2B payments, Tax Remittance, and B2B Express Checkout prompt handling
- `pesa.c2b.setup` and `pesa.c2b.registerUrls` for paybill or till callback setup and payments
- `pesa.accounting` for balance snapshots, diffs, and delta assertions
- `pesa.stk` for STK Push prompt handlers and manual prompt control
- `pesa.transactions.waitFor`, `pesa.events`, and `pesa.waitForIdle` for asynchronous outcomes

External application tests should let the application under test own its C2B validation and confirmation endpoints and its B2C, B2B, B2B Express Checkout, Tax Remittance, and Reversal result callbacks.

## Contract conventions

- Match documented Daraja wire field names and values exactly, including spellings such as `RecieverIdentifierType` and `Occassion`. Do not accept aliases. When live behavior is uncertain, add a concise `TODO` comment describing what must be verified.
- Keep the `packages/client` library runner-agnostic. Do not add Vitest, Playwright, or other runner modules, exports, or peer dependencies.

## Adding a Daraja API

Use this checklist when adding a new API under `crates/pesa-core/src/server/api`.

### 1. Define request, response, callback, and error models

Create the API module and define:

- incoming request fields with the exact Daraja wire names
- synchronous response payload and response fields
- callback result and error payloads
- result codes and their wire values

Keep API-specific deserialization details in the API module.

### 2. Implement synchronous or asynchronous behavior

Use a direct handler for synchronous APIs.

For asynchronous APIs, implement `PpgAsyncRequest`:

- `init` validates the request, authenticates initiator credentials, resolves database state, and returns the synchronous acknowledgement. It must not perform the long-running work.
- `execute` performs the real work and returns either the success callback payload or an API-specific error payload.
- `get_callback_url` returns the result callback URL and `get_originator_id` returns the external correlation ID.
- `api_name` identifies the operation for logs.
- `request_type` declares the request lifecycle type for the API.
- `callback_type` declares the callback log type for the API.

Use the existing operator lookup and `SecurityCredential` validation patterns for initiator-authenticated APIs.

When the API creates a real background transaction or queryable job, use `TransactionChannel`, `TransactionManager`, and `TransactionJob`. Status queries should read the actual job state. Do not simulate a background operation by returning a precomputed callback payload.

Callbacks are dispatched through `CallbackOrchestrator` by the shared async handler. Do not manage callback HTTP requests inside individual API tasks.

### 3. Extend ledger and accounting behavior

When an API moves money or changes account state:

- extend `TransactionType` and `TransactionNote` if needed
- add database migrations for new persistent models
- apply transaction costs through the existing fee configuration
- keep balance updates and transaction logs consistent
- verify success, rejection, insufficient funds, and failure outcomes do not leave partial ledger changes

### 4. Register the route and lifecycle metadata

Update all route metadata locations:

- add the path constant in `crates/pesa-core/src/request_lifecycle/paths.rs`
- register the route in `crates/pesa-core/src/server/mod.rs`
- add a `RequestType` variant in `request_lifecycle/db.rs` and map its path in `RequestType::from_path`
- for async APIs, add a `CallbackType` variant and return it from `PpgAsyncRequest::callback_type`
- return the matching `RequestType` from `PpgAsyncRequest::request_type`

Every public API path should map to a specific request type rather than `Other`, and every async API should map to a specific callback type.

### 5. Add built-in documentation

Add or update an `.svx` article under `web/src/lib/documentation` with:

- frontmatter `title`, `order`, and `summary`
- endpoint method and path
- request body and field descriptions
- synchronous response example
- success and error callback examples
- result code explanations

Update related guides such as `security-credential.svx` when an API uses a `SecurityCredential`.

### 6. Add self-test coverage

Add a test step under `crates/pesa-core/src/self_test/tests` and register it in `define_tests!`.

Use the shared helpers in `self_test/tests/common.rs`. Cover at least:

- happy path and callback payload
- validation or authentication failures
- domain failures such as insufficient funds or invalid accounts
- ledger balance and fee assertions
- query behavior when the API produces background jobs

### 7. Update the action and event contract when needed

If the API requires new control-plane actions, events, or client resource methods, declare them in `crates/pesa-actions` and regenerate the contract as described below.

### 8. Add external client coverage when useful

When third-party tests need setup or inspection helpers, add them to `packages/client` and document the integration scenario. Prefer helpers that prepare sandbox state and verify outcomes while keeping application logic inside the application under test.

### 9. Run the relevant verification

Minimum checks for an API change:

```bash
cargo test -p pesa-core
cargo test -p pesa-actions --test contract
cargo check --workspace
```

Add runtime, CLI, MCP, web, or Node client tests when the change touches those layers.

## Generated contract workflow

The Rust action and event declarations are the source of truth:

- actions and metadata: `crates/pesa-actions/src/lib.rs`
- events and payload schemas: `crates/pesa-actions/src/events.rs`
- TypeScript generator: `crates/pesa-actions/src/ts.rs`

Regenerate all checked-in contract artifacts after changing actions or events:

```bash
cargo run -q -p pesa-actions --bin export_contract
```

The same exporter is wrapped by:

```bash
pnpm --dir web gen:contract
```

The exporter writes:

- `schema/actions.json`
- `schema/events.json`
- `web/src/lib/generated/contract.ts`
- `packages/client/src/generated/contract.ts`

Do not edit generated files by hand. When adding or removing an action, update `EXPECTED_ACTION_COUNT` in `crates/pesa-actions/tests/contract.rs`. Contract tests fail if any checked-in artifact is stale.

Actions and events use camelCase at the JSON wire boundary. Rust structs and function arguments remain snake_case. Use the existing action macros and metadata attributes for exposure, MCP ordering, and read-only or destructive markers so the CLI, RPC, UI, and MCP surfaces stay aligned.
