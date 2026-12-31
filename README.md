<h1 align="center">Pesa Playground</h1>
<p align="center">
  <i>
  A local M-Pesa ecosystem simulator built for developers who need reliable, controllable test environments.
  </i><br />
  <img src="web/static/pesaplayground_logo.png" alt="Logo" />
  <br />
  <b>
    Code. Trigger. Respond. Repeat
  </b>
</p>

<p align="center">
    <a href="https://github.com/OmentaElvis/pesa-playground/actions/workflows/semantic-release.yml">
        <img src="https://github.com/OmentaElvis/pesa-playground/actions/workflows/semantic-release.yml/badge.svg" alt="Build Status" />
    </a>
    <a href="https://opensource.org/licenses/BSD-2-Clause">
        <img src="https://img.shields.io/badge/License-BSD_2--Clause-orange.svg" alt="BSD 2-Clause License" />
    </a>
</p>
<p align="center">
    <a href="https://svelte.dev/">
      <img src="https://img.shields.io/badge/sveltekit-%23f1413d.svg?style=for-the-badge&logo=svelte&logoColor=white" alt="Sveltekit"/>
    </a>
    <a href="https://tauri.app/">
      <img src="https://img.shields.io/badge/tauri-%2324C8DB.svg?style=for-the-badge&logo=tauri&logoColor=%23FFFFFF" alt="Tauri"/>
    </a>
    <a href="https://rust-lang.org/learn/get-started/">
      <img src="https://img.shields.io/badge/rust-%23000000.svg?style=for-the-badge&logo=rust&logoColor=white" />
    </a>
</p>

## 🦎 Overview

**Pesa Playground** emulates the core behaviour of the M-Pesa platform - users, tills, paybills, wallet balances, and payment flows - entirely locally on your machine.
It includes a Tauri desktop app, the headless `pesa` CLI and control server, an MCP server for AI clients, and a Node/TypeScript test client for application test suites.

The goal is to make development around M-Pesa integrations straightforward and predictable.
You run the app or runtime, point your backend to the local endpoints, and test complete payment flows end-to-end.

> **Note:** This project is currently in active development. As we implement the remaining Daraja APIs, the database schema may change between major versions.
> When this happens, your existing data will be backed up automatically and the app database will be reset.
> We do not guarantee backwards compatibility with previous versions during this phase of the project.

## ✨ Features
- **FOSS (Free and Open-Source Software)**
  Our sandbox is open-source, allowing you to inspect and modify the core code,
  understand how your requests are processed, and contribute to the project.
  This transparency makes it easier to spot bugs and collaborate with the community.
  It is also fully modular. The core is a standalone library, you can add any frontend to it. 

- **Complete Wallet Simulation**
  Create and manage users with phone numbers, balances, and transaction histories.
  <p align="center">
    <img src="web/static/docs/user_account_with_stk.png" alt="users account with stkmenu" />
  </p>

- **Transfer and Payment Flows**
  Send money between users, tills, and paybills using familiar API patterns and inbuilt Sim Toolkit.
  Pesa Playground uses a unified transaction ledger that allows emulation of MPesa transaction engine. So everything is designed to be interactible.
  Users can send money between each other, user to business and business to business. The system sees everything as an account that money can be transferred between.

- **Interactive STK Push**
  A visual prompt allows you to control how the simulated device responds.
  You can choose from various responses, including correct PIN, timeout, offline, or cancelled prompts.
  This feature enables you to test edge cases in a simulated environment, rather than in production.
  Additionally, you can see visual feedback for your STK push requests, providing transparency and eliminating the "black box" effect of identical automated replies.
  This is particularly useful for visually demonstrating the payment system of your app.
  <p align="center">
    <img src="web/static/docs/stk-push-dialog.png" alt="users stk push" />
  </p>


- **Configurable Test Behaviour**
  STK Push and B2B Express Checkout prompts can be resolved manually in the UI, CLI, MCP server, or test client, or answered automatically with global or per-project prompt settings, timeouts, and delays. Transaction engine delays can also be configured globally or overridden per project.

- **Headless Control, CLI, and MCP**
  Run Pesa Playground without a display using `pesa serve`, control runtimes from scripts with the `pesa` CLI, or connect AI clients through the embedded stdio or HTTP MCP server. The CLI and desktop app can share and control the same runtime.

- **Node/TypeScript Test Client**
  Start isolated in-memory runtimes directly from Vitest, Playwright, or Node tests. The runner-agnostic client exposes setup helpers, prompt handlers, event hooks, idle waits, and accounting assertions for application integration tests.

- **Offline-First**
  Runs entirely locally - no external services, account logins or network tunnels.

- **Clear Logging**
  Every request and transaction is logged for easy debugging and traceability.
  We provide detailed explanations for API request failures. Our API pipeline utilizes
  the Rust Serde library to automatically validate your requests, providing specific and
  informative error messages instead of generic errors when your request body fails parsing.
  ![api logs](web/static/docs/api_logs.png)

- **Inbuilt docs**
  Everything in one place. We provide built-in documentation for various implemented API endpoints.
  Our goal is to create a comprehensive, community-sourced documentation hub that captures everything we've learned so far.
  ![inbuilt docs](web/static/docs/inbuilt_docs.png)

- **Chameleon**
  Did you know their eyes are independently mobile, providing a 180-degree field of vision 
  to monitor multiple directions at once? This unique stereoscopic perspective is 
  essential for their primary daily task: catching bugs for breakfast. While most 
  species rely on blending into their environment, the chameleon changes color to 
  reflect its internal state, making it much easier to spot what is happening 
  under the surface before things move to the wild.

## 🚀 Installation

### Building from Source

To build Pesa Playground from source, you'll need a <a href="https://rustup.rs/">Rust toolchain</a> and <a href="https://pnpm.io/installation">pnpm installed</a>.

1.  **Clone the repository:**

    ```bash
    git clone https://github.com/OmentaElvis/pesa-playground.git
    cd pesa-playground
    ```
2.  **Install pnpm dependencies:**

    ```bash
    pnpm install
    ```
3.  **Build the Tauri application:**

    ```bash
    pnpm tauri build
    ```
    The binaries will be located in `target/release/bundle/`.

### 🐋 Using Docker

A prebuilt Docker image is available on [GitHub Container Registry](https://github.com/OmentaElvis/pesa-playground/pkgs/container/pesa-playground).
Good for containerized workflow.

1.  **Pull the Docker image:**

    ```bash
    docker pull ghcr.io/omentaelvis/pesa-playground:latest
    ```

2.  **Run the Docker container:**

    ```bash
    docker run --init -it --rm -p 3001:3000 -p 8001:8001 ghcr.io/omentaelvis/pesa-playground:latest
    ```
    Note: Ports `800*` are dependent on the project ID. For example, project 1 will open port `8001`.

    To start the container with predictable credentials, users, and sandbox port, set the same bootstrap environment values for Pesa Playground and the application under test:

    ```bash
    docker run --init --rm \
      -p 3001:3000 -p 8100:8100 \
      -e PESA_SANDBOX_HOST=0.0.0.0 \
      -e PESA_SANDBOX_PORT=8100 \
      -e PESA_SHORTCODE=600001 \
      -e PESA_CONSUMER_KEY=fixed-consumer-key \
      -e PESA_CONSUMER_SECRET=fixed-consumer-secret \
      -e PESA_PASSKEY=fixed-passkey \
      -e PESA_USER_COUNT=2 \
      -e PESA_FIRST_USER_PHONE=254700000111 \
      -e PESA_USER_BALANCE=1000 \
      -e PESA_USER_PIN=1234 \
      ghcr.io/omentaelvis/pesa-playground:latest
    ```

    The container logs a concise bootstrap summary and can write the resolved manifest to a shared file with `PESA_BOOTSTRAP_OUT`. See the [CLI documentation](crates/pesa-cli/README.md) for the full bootstrap configuration reference and the [Docker Compose example](docker/docker-compose.example.yml) for a Compose setup.

### Prebuilt Binaries

You can download prebuilt binaries directly from the [Releases page](https://github.com/OmentaElvis/pesa-playground/releases) on GitHub.

Available formats include:

-   AppImage (Linux x64)
-   .deb (Linux x64)
-   .rpm (Linux x64)
-   .dmg (macOS universal, Apple Silicon and Intel)
-   setup.exe (Windows x64)

The prebuilt desktop installers are currently unsigned. On macOS, allow the app in System Settings, Privacy & Security after the first launch attempt. On Windows, SmartScreen may show an Unknown publisher warning and require choosing More info before running the installer.

## 🖥️ Headless CLI

`pesa` is the command-line interface for Pesa Playground. Use it to run and
control Pesa Playground from a terminal, script, or AI agent without a UI
or display.

It can start its own persistent or in-memory runtime, auto-attach to a running
runtime discovered in the shared data directory (including the desktop app or a
headless server), or attach explicitly with `--url`. Commands that depend on a
live runtime, such as sandbox and event operations, fail clearly if no runtime
is active.

Install the CLI with Cargo:

```bash
cargo install --git https://github.com/OmentaElvis/pesa-playground.git pesa-cli
```

Or build it from a local checkout:

```bash
cargo build -p pesa-cli
./target/debug/pesa --help
```

Discover and call actions directly:

```bash
pesa actions list
pesa actions list --filter stk
pesa actions schema create_user
pesa create_user --help
pesa --memory create_user name=Alice phone=254700000111 balance=100 pin=1234
pesa --memory self-test
```

See [`crates/pesa-cli/README.md`](crates/pesa-cli/README.md) for runtime modes,
runtime discovery, all commands, headless scripted workflows, output formats,
and exit codes.

`pesa serve`, the Docker runtime, `pesa-test-runtime`, and the Node test client
share one startup bootstrap configuration. Pass `PESA_BOOTSTRAP` as JSON, set
`PESA_BOOTSTRAP_FILE` to a JSON file, or use flat variables such as
`PESA_SHORTCODE`, `PESA_CONSUMER_KEY`, `PESA_CONSUMER_SECRET`, `PESA_PASSKEY`,
`PESA_SANDBOX_PORT`, and `PESA_USER_COUNT`. The same values can be given to an
external application under test so both processes know the exact credentials,
callback URLs, generated users, and sandbox address before requests begin.

### MCP for AI clients

Pesa Playground exposes one MCP implementation from the same runtime and action contract:

- **Desktop:** open Settings and enable the MCP server toggle. The endpoint listens on loopback, is disabled by default, and the Settings card shows the live URL and copyable client configuration.
- **CLI stdio:** run `pesa mcp` for an MCP client that launches a command. It auto-attaches to an active runtime or owns a headless runtime, and supports `--memory`, `--data-dir`, `--url`, `--profile core|full`, and `--read-only`.
- **Headless HTTP:** run `pesa serve --mcp` to expose `http://127.0.0.1:<port>/mcp`.

The default `core` profile exposes the most common workflow tools plus action search, describe, and call meta-tools, with common tools ordered first and paginated. Use `--profile full` for every MCP-exposed action. See the MCP section in [`crates/pesa-cli/README.md`](crates/pesa-cli/README.md) for configuration examples.

## 🧪 Testing

Pesa Playground includes a built-in diagnostic suite that exercises the real HTTP API, background jobs, callbacks, and ledger behaviour:

```bash
pesa --memory self-test
```

See [`TESTING.md`](TESTING.md) for the test layers, commands, shared fixtures, and the checklist for adding a Daraja API.

For application integration tests, use the runner-agnostic Node/TypeScript client in [`packages/client`](packages/client/README.md). It starts isolated test runtimes, provisions businesses, projects, users, and sandboxes, and provides prompt handlers, event hooks, idle waits, and accounting assertions without depending on a specific test runner.

## 📝 Feature To-Do List

Core M-Pesa API coverage roadmap for **Pesa Playground**.
> [!NOTE]
> Daraja 3.0 was released in November 2025, at which point most of the APIs had not yet been implemented.
> As far as I know, there is no easy way to access the old documentation, so it's safe to assume that this sandbox will implement Daraja 3.0.
> We will attempt to add backwards compatibility with previous versions later.

- ✅ **Authentication** - OAuth token generation and validation
- ✅ **STK Push** - full request/response flow with interactive prompt
- ✅ STK Push Query - query the status of an STK Push request

#### Customer to Business (C2B)
- ✅ Register URL - simulate callback registration
- ✅ C2B Payment - simulate customer-initiated payment to paybill/till
- ✅ C2B Validation and Confirmation callbacks
- ✅ C2B Payment Simulation endpoint - public Daraja simulation API

#### Business to Customer (B2C)
- ✅ B2C Payment Request - simulate disbursements to mobile numbers

#### M-Pesa QR
- ✅ **Dynamic QR Code** - Generate QR codes for M-Pesa payments

#### Business to Business (B2B)
The B2B payment request endpoint supports Business Pay Bill, Business Buy Goods, and B2C Account Top Up.

- ✅ Business Pay Bill (`BusinessPayBill`)
- ✅ Business Buy Goods (`BusinessBuyGoods`)
- ✅ B2C Account Top Up (`BusinessPayToBulk`)
- ✅ Tax Remittance (`POST /mpesa/b2b/v1/remittax`, `PayTaxToKRA`)
- ✅ B2B Express Checkout (USSD Push)

#### Account Management & Queries
- ✅ Reversal Request - simulate transaction reversals
- ✅ Transaction Status - verify or track payment progress
- ✅ Balance Query - return current wallet or till balance

#### Utility & Simulation
- ✅ Configurable failure modes (timeout, insufficient funds, declined)
- ✅ Configurable STK and transaction engine delays at global and project levels
- ✅ Configurable interactive or automatic STK Push and B2B Express Checkout prompt responses
- ✅ Sandbox-to-production parity testing through the Node/TypeScript test client

#### User Interface
- ✅ Interactive transaction viewer
- ✅ Wallet editor (balances, user creation, history)
- ✅ STK Push prompt with approve, decline, cancel, offline, and timeout responses
- ✅ B2B Express Checkout merchant prompt with operator authorization and documented failure outcomes

## 🙏 Contributing

Contributions, feedback, and ideas are welcome.
Open an issue or PR to discuss improvements.
