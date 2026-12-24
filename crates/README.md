# Pesa Playground Backend Crates

This directory contains the Rust backend for Pesa Playground, organized as a Cargo workspace with multiple crates.

## Architecture Overview

The backend is designed with a clean separation of concerns, decoupling the core business logic from the specific API or UI framework being used.

-   **`pesa-core`**: This is the heart of the application. It is a backend-agnostic library containing all the business logic, database interactions (using `sea-orm`), data structures, and service definitions. It is shared between the other backend crates.

-   **`pesa-actions`**: The single action/event contract crate. It defines every control action and event once, exports JSON schemas and the generated TypeScript contract, and generates adapter dispatch.

-   **`pesa-runtime`**: Owns runtime lifecycle and state: persistent file or ephemeral in-memory storage, the runtime event bus with cursor replay and waits, the per-instance STK prompt broker, the data-directory runtime descriptor used by clients for discovery and attachment, the shared control HTTP/event/discovery client, and the shared startup bootstrap configuration used by CLI, Docker, desktop-adjacent servers, and the Node test runtime.

-   **`pesa-axum`**: Exposes the runtime over a loopback control server (`/health`, `/rpc`, `/events`, `/events/wait`, `/ws`) and optionally serves the built static web UI. It also owns the MCP implementation (`pesa_axum::mcp`): registry-derived tools, resources, prompts, stdio and Streamable HTTP transports, and the optional `/mcp` endpoint.

-   **`pesa-cli`**: The `pesa` command-line client for running and controlling Pesa Playground, including `pesa serve`, `pesa mcp` stdio, direct action commands, and scripted workflows. It can run its own runtime, auto-attach to a discovered active runtime (including the desktop app), or attach explicitly. See [`pesa-cli/README.md`](pesa-cli/README.md) for usage, MCP, and discovery commands.

-   **`pesa-tauri`**: The desktop client for Pesa Playground. It embeds a persistent runtime, hosts a loopback control server and discovery descriptor so other clients such as `pesa` can attach to the same runtime, exposes actions over Tauri IPC to the Svelte frontend, and provides the Settings MCP toggle.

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

## Adapters & Code Generation (`pesa-macros`)

The `pesa-axum` and `pesa-tauri` crates are intentionally lightweight. Their primary job is to translate incoming requests (HTTP or Tauri IPC) into calls to `pesa-core` functions and format the responses.

This is achieved with minimal code thanks to the `pesa-macros` crate. This crate provides macros like `generate_axum_rpc_handler` and `generate_tauri_wrappers` that automatically generate the necessary wrapper and boilerplate code.

The developer simply provides a declarative mapping:

```rust
// Example from `pesa-axum/src/main.rs`
generate_axum_rpc_handler! {
    // The name of the public-facing RPC method.
    //       |
    //       |        The arguments it accepts.
    //       |                |
    //       v                v
    create_project(input: CreateProject) => pesa_core::projects::ui::create_project,
    get_users() => pesa_core::accounts::user_profiles::ui::get_users,
    //   ^
    //   |
    //   The actual function in `pesa-core` that implements the logic.
}
```

This approach makes it trivial to expose new functionality. Once a function is written in `pesa-core`, adding a single line to the macro invocation in `pesa-axum` and/or `pesa-tauri` is all that's needed to make it accessible to the frontend.
