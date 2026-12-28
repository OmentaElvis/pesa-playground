# Pesa Playground Backend Crates

This directory contains the Rust backend for Pesa Playground, organized as a Cargo workspace with multiple crates.

## Architecture Overview

The backend is designed with a clean separation of concerns, decoupling the core business logic from the specific API or UI framework being used.

-   **`pesa-core`**: This is the heart of the application. It is a backend-agnostic library containing all the business logic, database interactions (using `sea-orm`), data structures, and service definitions. It is shared between the other backend crates.

-   **`pesa-actions`**: The single action/event contract crate. It defines every control action and event once, exports JSON schemas and the generated TypeScript contract, and generates adapter dispatch.

-   **`pesa-runtime`**: Owns runtime lifecycle and state: persistent file or ephemeral in-memory storage, the runtime event bus with cursor replay and waits, the per-instance STK Push and B2B Express Checkout prompt brokers, the data-directory runtime descriptor used by clients for discovery and attachment, the shared control HTTP/event/discovery client, and the shared startup bootstrap configuration used by CLI, Docker, desktop-adjacent servers, and the Node test runtime.

-   **`pesa-axum`**: Exposes the runtime over a loopback control server (`/health`, `/rpc`, `/events`, `/events/wait`, `/ws`) and optionally serves the built static web UI. It also owns the MCP implementation (`pesa_axum::mcp`): registry-derived tools, resources, prompts, stdio and Streamable HTTP transports, and the optional `/mcp` endpoint.

-   **`pesa-cli`**: The `pesa` command-line client for running and controlling Pesa Playground, including `pesa serve`, `pesa mcp` stdio, direct action commands, prompt resolution, settings, and scripted workflows. It can run its own runtime, auto-attach to a discovered active runtime (including the desktop app), or attach explicitly. See [`pesa-cli/README.md`](pesa-cli/README.md) for usage, MCP, and discovery commands.

-   **`pesa-tauri`**: The desktop client for Pesa Playground. It embeds a persistent runtime, hosts a loopback control server and discovery descriptor so other clients such as `pesa` can attach to the same runtime, exposes actions over Tauri IPC to the Svelte frontend, and provides the Settings controls for MCP, prompt behavior, and transaction engine delay.

-   **`pesa-macros`**: A utility crate that defines procedural macros used by `pesa-actions` and the adapters for declarative action declarations, dispatch generation, and schema export.

## The Core (`pesa-core`)

All business operations are defined in `pesa-core`. Functions intended to be exposed to the outside world typically follow a standard signature:

```rust
// Example from a `ui.rs` module in pesa-core
pub async fn some_operation(
    context: &AppContext,
    arg1: Type1,
    arg2: Type2,
) -> anyhow::Result<SerializableReturnType>
```

-   `context: &AppContext`: A shared application context containing the database connection pool and an event manager.
-   `anyhow::Result`: All functions return a `Result` to handle errors gracefully.
-   `SerializableReturnType`: The success type must be serializable with `serde` so it can be sent over the API.

Some functions may not require the `AppContext` and will omit it.

## Action and Event Contract (`pesa-actions`)

All control-plane actions and events are declared once in `pesa-actions`. The crate generates the shared dispatcher used by HTTP RPC and Tauri IPC, JSON schemas, and generated TypeScript clients for the web app and the Node test library.

Action declarations include argument and result types, implementation path, and metadata such as exposure, MCP ordering, read-only, and destructive markers. Events declare canonical names, payload schemas, and versions.

After changing actions or events, regenerate all checked-in artifacts:

```bash
cargo run -q -p pesa-actions --bin export_contract
```

The exporter updates:

- `schema/actions.json`
- `schema/events.json`
- `web/src/lib/generated/contract.ts`
- `packages/client/src/generated/contract.ts`

Do not edit generated files by hand. `cargo test -p pesa-actions --test contract` verifies that checked-in artifacts are current and that action/event metadata is complete.

See [`TESTING.md`](../TESTING.md) for the full API development checklist and contract workflow.

## Adapters

`pesa-axum` and `pesa-tauri` are intentionally lightweight. They call the shared `pesa_actions::dispatch` function instead of maintaining separate action mappings. Public sandbox API routes live in `pesa-core::server::api`, while control-plane actions are exposed through the generated contract.
