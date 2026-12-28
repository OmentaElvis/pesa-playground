mod connection;
mod error;

use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use clap::{
    Arg, ArgAction, ArgMatches, Args, CommandFactory, FromArgMatches, Parser, Subcommand, ValueEnum,
};
use pesa_axum::mcp::McpHostConfig;
#[cfg(feature = "mcp")]
use pesa_axum::mcp::{McpBackend, McpOptions, McpProfile, McpRuntimeInfo, PesaMcpServer};
use pesa_axum::{ControlServerConfig, start_control_server, wait_for_shutdown_signal};
#[cfg(feature = "mcp")]
use pesa_runtime::{ControlClient, Runtime, RuntimeConfig};
use pesa_runtime::{RuntimeKind, discover_active_runtime};
use serde_json::{Value, json};
#[cfg(feature = "mcp")]
use std::str::FromStr;

use connection::{RuntimeConnection, StorageSelection};
use error::CliError;

#[derive(Parser, Debug)]
#[command(
    name = "pesa",
    version,
    about = "Pesa Playground CLI",
    long_about = "Control Pesa Playground from the terminal.\n\nManage businesses, projects, users, sandboxes, STK prompts, transactions, logs, events, and self-tests from a terminal, scripts, or AI agents. Pesa Playground runs its own local runtime when needed, or attaches automatically to an active Pesa Playground runtime (desktop app, CLI server, or axum control server) using the shared data directory.\n\nActions can be invoked directly as top-level commands (`pesa create_user ...`) or through `pesa call create_user ...`. Discover actions with `pesa actions list` and inspect arguments with `pesa actions schema <ACTION>`. Run `pesa mcp` for an MCP stdio server or `pesa serve --mcp` to expose MCP over HTTP.",
    after_help = "Examples:\n  pesa actions list\n  pesa actions schema create_user\n  pesa create_user name=Alice phone=254700000111 balance=100 pin=1234\n  pesa create_user --name Alice --phone 254700000111 --balance 100 --pin 1234\n  pesa get_app_info --json\n  pesa --memory self-test\n  pesa serve --memory --port 0 --json\n  pesa serve --memory --port 0 --mcp\n  pesa --memory mcp"
)]
struct Cli {
    /// Attach to an existing control server URL
    #[arg(
        long,
        global = true,
        value_name = "URL",
        conflicts_with_all = ["data_dir", "memory"]
    )]
    url: Option<String>,

    /// Directory for the SQLite database and settings file
    #[arg(long, global = true, value_name = "PATH", conflicts_with = "memory")]
    data_dir: Option<PathBuf>,

    /// Use an ephemeral in-memory embedded runtime
    #[arg(long, global = true, conflicts_with = "data_dir")]
    memory: bool,

    /// Spawn an isolated headless runtime for this command
    #[arg(long, global = true, conflicts_with = "url")]
    spawn: bool,

    /// Emit stable machine-readable JSON
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Start a headless control server
    Serve(ServeArgs),
    /// Run an MCP server over stdio for AI clients
    #[cfg(feature = "mcp")]
    Mcp(McpArgs),
    /// Read control server health and readiness state
    Health,
    /// Call any action from the generated contract
    #[command(
        long_about = "Call an action from the action contract.\n\nAction names, arguments, result schemas, and usage examples are discoverable without reading source code:\n\n  pesa actions list\n  pesa actions schema <ACTION>\n\nTop-level action commands are also accepted, so `pesa create_user ...` is equivalent to `pesa call create_user ...`. Positional `KEY=VALUE` arguments are also accepted.\n\nUse --arg KEY=VALUE for simple top-level arguments. Values are coerced using the action schema (string fields stay strings, numeric fields become numbers). Use --args JSON for nested objects, arrays, or exact JSON values.",
        after_help = "Examples:\n  pesa actions schema create_user\n  pesa create_user name=Alice phone=254700000111 balance=100 pin=1234\n  pesa call create_user --arg name=Alice --arg phone=254700000111 --arg balance=100 --arg pin=1234\n  pesa call create_project --args '{\"input\":{\"business_id\":1,\"name\":\"Demo\",\"callback_url\":null,\"simulation_mode\":\"Realistic\",\"stk_delay\":0,\"txn_delay\":0,\"prefix\":null}}'\n  pesa --url http://127.0.0.1:3000 --json get_app_info"
    )]
    Call(CallArgs),
    /// Inspect the action contract
    Actions(ActionsArgs),
    /// Query, wait for, or stream runtime events
    Events(EventsArgs),
    /// Inspect and resolve pending STK prompts
    Stk(StkArgs),
    /// Inspect and resolve pending B2B Express Checkout prompts
    B2bExpress(B2bExpressArgs),
    /// Run the built-in self-test suite
    SelfTest(SelfTestArgs),
    /// Inspect and control project sandboxes
    Sandbox(SandboxArgs),
    /// Inspect projects
    Projects(ProjectsArgs),
    /// Inspect sandbox users
    Users(UsersArgs),
    /// Inspect transactions
    Transactions(TransactionsArgs),
    /// Inspect API logs and transaction logs
    Logs(LogsArgs),
}

#[derive(Args, Debug)]
struct ServeArgs {
    /// Address to bind
    #[arg(long, default_value = "127.0.0.1")]
    host: String,

    /// Port to bind (0 allocates an available port)
    #[arg(long, default_value_t = 3000)]
    port: u16,

    /// Optional static web root to serve
    #[cfg(feature = "webroot")]
    #[arg(long, value_name = "PATH")]
    webroot: Option<PathBuf>,

    /// Expose the MCP Streamable HTTP endpoint at /mcp
    #[cfg(feature = "mcp")]
    #[arg(long)]
    mcp: bool,

    /// MCP tool profile: core or full
    #[cfg(feature = "mcp")]
    #[arg(long, default_value = "core", value_parser = parse_mcp_profile)]
    mcp_profile: McpProfile,

    /// Restrict MCP to read-only actions
    #[cfg(feature = "mcp")]
    #[arg(long)]
    mcp_read_only: bool,
}

#[cfg(feature = "mcp")]
fn parse_mcp_profile(value: &str) -> Result<McpProfile, String> {
    McpProfile::from_str(value)
}

#[cfg(feature = "mcp")]
#[derive(Args, Debug)]
struct McpArgs {
    /// MCP tool profile: core or full
    #[arg(long, default_value = "core", value_parser = parse_mcp_profile)]
    profile: McpProfile,

    /// Restrict MCP to read-only actions
    #[arg(long)]
    read_only: bool,
}

#[derive(Args, Debug)]
struct CallArgs {
    /// Action name from the contract (see `pesa actions list`)
    #[arg(value_name = "ACTION")]
    action: String,

    /// JSON object of action arguments (use for nested objects or exact strings)
    #[arg(long, value_name = "JSON", conflicts_with = "arg")]
    args: Option<String>,

    /// Repeatable top-level KEY=VALUE argument (VALUE parsed as JSON when possible)
    #[arg(long = "arg", value_name = "KEY=VALUE", conflicts_with = "args")]
    arg: Vec<String>,
}

#[derive(Args, Debug)]
struct ActionsArgs {
    #[command(subcommand)]
    command: ActionsCommand,
}

#[derive(Subcommand, Debug)]
enum ActionsCommand {
    /// List actions with their wire arguments and descriptions
    List {
        /// Filter by action name, description, or argument name
        #[arg(long, value_name = "TEXT")]
        filter: Option<String>,
    },
    /// Print a readable action reference or the full JSON contract
    #[command(aliases = ["show", "describe"])]
    Schema {
        /// Action name to inspect (omit to print the full contract JSON)
        #[arg(value_name = "ACTION")]
        action: Option<String>,
    },
}

#[derive(Args, Debug)]
struct EventsArgs {
    #[command(subcommand)]
    command: EventsCommand,
}

#[derive(Subcommand, Debug)]
enum EventsCommand {
    /// List buffered events after an optional cursor
    List {
        #[arg(long)]
        cursor: Option<u64>,
    },
    /// Wait for a named event
    Wait {
        event: String,
        #[arg(long)]
        cursor: Option<u64>,
        #[arg(long, default_value_t = 30_000)]
        timeout_ms: u64,
    },
    /// Stream events as newline-delimited JSON
    Tail {
        #[arg(long)]
        cursor: Option<u64>,
        #[arg(long)]
        max_events: Option<usize>,
        #[arg(long)]
        timeout_ms: Option<u64>,
    },
}

#[derive(Args, Debug)]
struct StkArgs {
    #[command(subcommand)]
    command: StkCommand,
}

#[derive(Subcommand, Debug)]
enum StkCommand {
    /// List pending STK push prompts
    Pending,
    /// Resolve a pending STK push prompt
    Resolve {
        checkout_id: String,
        #[arg(long)]
        accept: bool,
        #[arg(long)]
        pin: Option<String>,
        #[arg(long)]
        cancel: bool,
        #[arg(long)]
        offline: bool,
        #[arg(long)]
        timeout: bool,
        #[arg(long)]
        failed: Option<String>,
    },
}

#[derive(Args, Debug)]
struct B2bExpressArgs {
    #[command(subcommand)]
    command: B2bExpressCommand,
}

#[derive(Subcommand, Debug)]
enum B2bExpressCommand {
    /// List pending B2B Express Checkout prompts
    Pending,
    /// Resolve a pending B2B Express Checkout prompt
    Resolve {
        request_ref_id: String,
        #[arg(long)]
        accept: bool,
        #[arg(long)]
        operator_id: Option<String>,
        #[arg(long)]
        pin: Option<String>,
        #[arg(long)]
        cancel: bool,
        #[arg(long)]
        timeout: bool,
        #[arg(long)]
        missing_nominated_number: bool,
        #[arg(long)]
        merchant_kyc_fail: bool,
        #[arg(long)]
        network_error: bool,
        #[arg(long)]
        ussd_exception: bool,
    },
}

#[derive(Args, Debug)]
struct SelfTestArgs {
    /// Database mode for the self-test context
    #[arg(long, value_enum, default_value_t = SelfTestMode::Fresh)]
    mode: SelfTestMode,

    /// Maximum seconds to wait for self-test completion
    #[arg(long, default_value_t = 300)]
    timeout_secs: u64,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum SelfTestMode {
    Fresh,
    Clone,
}

impl SelfTestMode {
    fn wire_value(self) -> &'static str {
        match self {
            Self::Fresh => "Fresh",
            Self::Clone => "Clone",
        }
    }
}

#[derive(Args, Debug)]
struct SandboxArgs {
    #[command(subcommand)]
    command: SandboxCommand,
}

#[derive(Subcommand, Debug)]
enum SandboxCommand {
    /// List running sandboxes
    List,
    /// Read sandbox status.
    Status { project_id: u32 },
    /// Start a sandbox for a project
    Start {
        project_id: u32,
        #[arg(long)]
        host: Option<String>,
    },
    /// Stop a running sandbox
    Stop { project_id: u32 },
}

#[derive(Args, Debug)]
struct ProjectsArgs {
    #[command(subcommand)]
    command: ProjectsCommand,
}

#[derive(Subcommand, Debug)]
enum ProjectsCommand {
    /// List all projects
    List,
    /// Get a project with credentials
    Get { id: u32 },
    /// List projects for a business
    ByBusiness { business_id: u32 },
}

#[derive(Args, Debug)]
struct UsersArgs {
    #[command(subcommand)]
    command: UsersCommand,
}

#[derive(Subcommand, Debug)]
enum UsersCommand {
    /// List sandbox users
    List,
    /// Get a sandbox user
    Get { user_id: u32 },
    /// Find a user by phone number
    ByPhone { phone: String },
}

#[derive(Args, Debug)]
struct TransactionsArgs {
    #[command(subcommand)]
    command: TransactionsCommand,
}

#[derive(Subcommand, Debug)]
enum TransactionsCommand {
    /// List transactions matching an optional filter JSON object
    List {
        #[arg(long, value_name = "JSON")]
        filter: Option<String>,
    },
    /// List recent transactions
    Recent {
        #[arg(long, default_value_t = 20)]
        limit: u64,
    },
    /// Get a transaction by ID
    Get { transaction_id: String },
    /// Query transaction history with an optional filter JSON object
    History {
        #[arg(long, value_name = "JSON")]
        filter: Option<String>,
        #[arg(long, default_value_t = 20)]
        limit: u64,
        #[arg(long, default_value_t = 0)]
        offset: u64,
    },
}

#[derive(Args, Debug)]
struct LogsArgs {
    #[command(subcommand)]
    command: LogsCommand,
}

#[derive(Subcommand, Debug)]
enum LogsCommand {
    /// List API logs, optionally for a project
    Api {
        #[arg(long)]
        project_id: Option<u32>,
        #[arg(long)]
        limit: Option<u64>,
        #[arg(long, value_name = "JSON")]
        filter: Option<String>,
    },
    /// List full transaction logs for an account
    Transactions {
        #[arg(long)]
        account_id: u32,
        #[arg(long)]
        limit: Option<u64>,
        #[arg(long)]
        offset: Option<u64>,
    },
}

struct CliOptions {
    url: Option<String>,
    data_dir: Option<PathBuf>,
    memory: bool,
    spawn: bool,
    json: bool,
}

impl CliOptions {
    fn storage(&self) -> StorageSelection {
        if self.memory {
            StorageSelection::Memory
        } else if let Some(path) = &self.data_dir {
            StorageSelection::File(path.clone())
        } else {
            StorageSelection::File(pesa_runtime::default_data_dir())
        }
    }

    fn attach_url(&self) -> Option<String> {
        self.url.clone().or_else(|| {
            std::env::var("PESA_CONTROL_URL")
                .ok()
                .filter(|url| !url.is_empty())
        })
    }
}

#[derive(Clone, Copy)]
struct Output {
    json: bool,
}

impl Output {
    fn value(&self, value: &Value) -> Result<(), CliError> {
        if self.json {
            println!(
                "{}",
                serde_json::to_string_pretty(value)
                    .map_err(|err| CliError::Serialization(err.to_string()))?
            );
        } else {
            print_human_value(value);
        }
        Ok(())
    }

    fn event_line(&self, event: &Value) {
        if self.json {
            if let Ok(serialized) = serde_json::to_string(event) {
                println!("{serialized}");
            }
        } else {
            let seq = event.get("seq").and_then(Value::as_u64).unwrap_or(0);
            let name = event
                .get("event")
                .and_then(Value::as_str)
                .unwrap_or("event");
            let payload = event.get("payload").cloned().unwrap_or(Value::Null);
            println!("[{seq}] {name} {payload}");
        }
        let _ = std::io::stdout().flush();
    }

    fn ready_line(&self, value: &Value) -> Result<(), CliError> {
        if self.json {
            println!(
                "{}",
                serde_json::to_string(value)
                    .map_err(|err| CliError::Serialization(err.to_string()))?
            );
        } else {
            let url = value.get("url").and_then(Value::as_str).unwrap_or("");
            println!("Pesa Playground control server ready at {url}");
            match value.get("storage").and_then(Value::as_str) {
                Some("memory") => println!("Storage: memory"),
                Some("file") => {
                    let dir = value
                        .get("data_dir")
                        .and_then(Value::as_str)
                        .unwrap_or("unknown");
                    println!("Storage: file ({dir})");
                }
                _ => {}
            }
            if let Some(health) = value.get("health_url").and_then(Value::as_str) {
                println!("Health: {health}");
            }
            if value.get("mcp_enabled").and_then(Value::as_bool) == Some(true)
                && let Some(mcp_url) = value.get("mcp_url").and_then(Value::as_str)
            {
                println!("MCP: {mcp_url}");
            }
        }
        std::io::stdout()
            .flush()
            .map_err(|err| CliError::Runtime(format!("failed to flush stdout: {err}")))
    }
}

fn print_human_value(value: &Value) {
    match value {
        Value::Null => println!("ok"),
        Value::String(value) => println!("{value}"),
        Value::Bool(value) => println!("{value}"),
        Value::Number(value) => println!("{value}"),
        other => match serde_json::to_string_pretty(other) {
            Ok(pretty) => println!("{pretty}"),
            Err(_) => println!("{other}"),
        },
    }
}

fn parse_json_arg(label: &str, raw: &str) -> Result<Value, CliError> {
    serde_json::from_str(raw)
        .map_err(|err| CliError::InvalidArgs(format!("invalid JSON for {label}: {err}")))
}

fn schema_allows_null(root: &Value, schema: &Value) -> bool {
    let resolved = resolve_schema(root, schema);
    match resolved.get("type") {
        Some(Value::String(ty)) => ty == "null",
        Some(Value::Array(types)) => types.iter().any(|ty| ty.as_str() == Some("null")),
        _ => false,
    }
}

fn schema_is_string_like(root: &Value, schema: &Value) -> bool {
    let resolved = resolve_schema(root, schema);
    if resolved.get("enum").is_some() {
        return true;
    }

    match resolved.get("type") {
        Some(Value::String(ty)) => ty == "string",
        Some(Value::Array(types)) => {
            types.iter().any(|ty| ty.as_str() == Some("string"))
                && !types
                    .iter()
                    .any(|ty| matches!(ty.as_str(), Some("number" | "integer" | "boolean")))
        }
        _ => false,
    }
}

fn parse_arg_value(
    descriptor: Option<&pesa_actions::ActionDescriptor>,
    key: &str,
    raw_value: &str,
) -> Value {
    let Some(descriptor) = descriptor else {
        return serde_json::from_str(raw_value)
            .unwrap_or_else(|_| Value::String(raw_value.to_string()));
    };

    let property_schema = action_wire_args(descriptor)
        .into_iter()
        .find(|(wire_name, _, _)| wire_name == key)
        .and_then(|(_, _, schema)| schema);
    let Some(property_schema) = property_schema else {
        return serde_json::from_str(raw_value)
            .unwrap_or_else(|_| Value::String(raw_value.to_string()));
    };

    if raw_value == "null" && schema_allows_null(&descriptor.args_schema, property_schema) {
        return Value::Null;
    }

    if schema_is_string_like(&descriptor.args_schema, property_schema) {
        if let Ok(Value::String(value)) = serde_json::from_str(raw_value) {
            return Value::String(value);
        }
        return Value::String(raw_value.to_string());
    }

    serde_json::from_str(raw_value).unwrap_or_else(|_| Value::String(raw_value.to_string()))
}

fn parse_call_params(action: &str, args: &CallArgs) -> Result<Value, CliError> {
    let mut params = match &args.args {
        Some(raw) => parse_json_arg("--args", raw)?,
        None => json!({}),
    };

    if !args.arg.is_empty() {
        let descriptor = pesa_actions::describe_actions()
            .into_iter()
            .find(|descriptor| descriptor.name == action);
        let object = params.as_object_mut().ok_or_else(|| {
            CliError::InvalidArgs("--arg requires --args to be a JSON object".to_string())
        })?;
        for item in &args.arg {
            let (key, raw_value) = item.split_once('=').ok_or_else(|| {
                CliError::InvalidArgs(format!("invalid --arg '{item}': expected KEY=VALUE"))
            })?;
            if key.is_empty() {
                return Err(CliError::InvalidArgs(
                    "invalid --arg: key cannot be empty".to_string(),
                ));
            }
            let value = parse_arg_value(descriptor.as_ref(), key, raw_value);
            object.insert(key.to_string(), value);
        }
    }

    Ok(params)
}

fn parse_filter(raw: Option<&str>) -> Result<Value, CliError> {
    match raw {
        Some(raw) => parse_json_arg("--filter", raw),
        None => Ok(json!({})),
    }
}

fn build_stk_response(
    accept: bool,
    pin: Option<&str>,
    cancel: bool,
    offline: bool,
    timeout: bool,
    failed: Option<&str>,
) -> Result<Value, CliError> {
    let selected = [accept, cancel, offline, timeout, failed.is_some()]
        .into_iter()
        .filter(|selected| *selected)
        .count();
    if selected != 1 {
        return Err(CliError::Usage(
            "specify exactly one of --accept, --cancel, --offline, --timeout, or --failed"
                .to_string(),
        ));
    }

    if accept {
        let pin =
            pin.ok_or_else(|| CliError::Usage("--accept requires --pin <PIN>".to_string()))?;
        return Ok(json!({ "accepted": { "pin": pin } }));
    }
    if pin.is_some() {
        return Err(CliError::Usage(
            "--pin can only be used with --accept".to_string(),
        ));
    }
    if cancel {
        Ok(json!("cancelled"))
    } else if offline {
        Ok(json!("offline"))
    } else if timeout {
        Ok(json!("timeout"))
    } else {
        Ok(json!({ "failed": failed.unwrap_or_default() }))
    }
}

fn build_b2b_express_response(
    accept: bool,
    operator_id: Option<&str>,
    pin: Option<&str>,
    cancel: bool,
    timeout: bool,
    missing_nominated_number: bool,
    merchant_kyc_fail: bool,
    network_error: bool,
    ussd_exception: bool,
) -> Result<Value, CliError> {
    let selected = [
        accept,
        cancel,
        timeout,
        missing_nominated_number,
        merchant_kyc_fail,
        network_error,
        ussd_exception,
    ]
    .into_iter()
    .filter(|selected| *selected)
    .count();
    if selected != 1 {
        return Err(CliError::Usage(
            "specify exactly one of --accept, --cancel, --timeout, --missing-nominated-number, --merchant-kyc-fail, --network-error, or --ussd-exception".to_string(),
        ));
    }

    if accept {
        let operator_id = operator_id
            .ok_or_else(|| CliError::Usage("--accept requires --operator-id <ID>".to_string()))?;
        let pin =
            pin.ok_or_else(|| CliError::Usage("--accept requires --pin <PIN>".to_string()))?;
        return Ok(json!({
            "accepted": {
                "operator_id": operator_id,
                "pin": pin,
            }
        }));
    }
    if operator_id.is_some() || pin.is_some() {
        return Err(CliError::Usage(
            "--operator-id and --pin can only be used with --accept".to_string(),
        ));
    }

    if cancel {
        Ok(json!("cancelled"))
    } else if timeout {
        Ok(json!("timeout"))
    } else if missing_nominated_number {
        Ok(json!("missing_nominated_number"))
    } else if merchant_kyc_fail {
        Ok(json!("merchant_kyc_fail"))
    } else if network_error {
        Ok(json!("network_error"))
    } else {
        Ok(json!("ussd_exception"))
    }
}

fn snake_to_camel(name: &str) -> String {
    let mut result = String::new();
    let mut uppercase_next = false;

    for (index, ch) in name.chars().enumerate() {
        if ch == '_' {
            uppercase_next = true;
            continue;
        }

        if uppercase_next {
            result.extend(ch.to_uppercase());
            uppercase_next = false;
        } else if index == 0 {
            result.extend(ch.to_lowercase());
        } else {
            result.push(ch);
        }
    }

    result
}

fn required_property_names(schema: &Value) -> Vec<&str> {
    schema
        .get("required")
        .and_then(Value::as_array)
        .map(|values| values.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default()
}

fn resolve_schema<'a>(root: &'a Value, schema: &'a Value) -> &'a Value {
    if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
        let name = reference.rsplit('/').next().unwrap_or(reference);
        for defs_key in ["$defs", "definitions"] {
            if let Some(resolved) = root.get(defs_key).and_then(|defs| defs.get(name)) {
                return resolved;
            }
        }
    }
    schema
}

fn schema_short_type(root: &Value, schema: &Value) -> String {
    let resolved = resolve_schema(root, schema);

    if resolved.get("enum").is_some() {
        return "enum".to_string();
    }

    if let Some(types) = resolved.get("type").and_then(Value::as_array) {
        return types
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join("|");
    }

    if let Some(ty) = resolved.get("type").and_then(Value::as_str) {
        return ty.to_string();
    }
    if resolved.get("properties").is_some() {
        return "object".to_string();
    }
    if resolved.get("items").is_some() {
        return "array".to_string();
    }
    "value".to_string()
}

fn schema_type_label(root: &Value, schema: &Value) -> String {
    let resolved = resolve_schema(root, schema);

    if let Some(values) = resolved.get("enum").and_then(Value::as_array) {
        let names = values
            .iter()
            .map(|value| {
                value
                    .as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| value.to_string())
            })
            .collect::<Vec<_>>();
        return format!("enum({})", names.join(" | "));
    }

    let ref_name = schema
        .get("$ref")
        .and_then(Value::as_str)
        .and_then(|reference| reference.rsplit('/').next());

    let mut label = match resolved.get("type") {
        Some(Value::String(ty)) => ty.clone(),
        Some(Value::Array(types)) => types
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(" | "),
        _ if resolved.get("properties").is_some() => {
            if let Some(name) = ref_name {
                format!("object ({name})")
            } else {
                "object".to_string()
            }
        }
        _ if resolved.get("items").is_some() => "array".to_string(),
        _ => "value".to_string(),
    };

    if let Some(items) = resolved.get("items") {
        label = format!("array of {}", schema_type_label(root, items));
    } else if let Some(format) = resolved.get("format").and_then(Value::as_str) {
        label = format!("{label} ({format})");
    }

    label
}

fn action_wire_args<'a>(
    descriptor: &'a pesa_actions::ActionDescriptor,
) -> Vec<(String, bool, Option<&'a Value>)> {
    let properties = descriptor
        .args_schema
        .get("properties")
        .and_then(Value::as_object);
    let required = required_property_names(&descriptor.args_schema);

    let mut names: Vec<String> = descriptor
        .arg_names
        .iter()
        .map(|arg_name| {
            if properties.is_some_and(|props| props.contains_key(arg_name)) {
                arg_name.clone()
            } else {
                snake_to_camel(arg_name)
            }
        })
        .collect();

    if names.is_empty() {
        if let Some(props) = properties {
            names = props.keys().cloned().collect();
        }
    }

    names
        .into_iter()
        .map(|key| {
            let is_required = required.iter().any(|name| *name == key);
            let property_schema = properties.and_then(|props| props.get(&key));
            (key, is_required, property_schema)
        })
        .collect()
}

fn action_signature(descriptor: &pesa_actions::ActionDescriptor) -> String {
    let mut signature = descriptor.name.clone();
    for (wire_name, is_required, _) in action_wire_args(descriptor) {
        if is_required {
            signature.push_str(&format!(" <{wire_name}>"));
        } else {
            signature.push_str(&format!(" [{wire_name}]"));
        }
    }
    signature
}

fn action_placeholder(root: &Value, schema: Option<&Value>) -> String {
    let ty = schema
        .map(|schema| schema_short_type(root, schema))
        .unwrap_or_else(|| "value".to_string());
    if ty.contains("object") || ty.contains("array") || ty == "value" {
        "json".to_string()
    } else {
        ty
    }
}

fn action_shortcut_usage_line(descriptor: &pesa_actions::ActionDescriptor) -> String {
    let mut parts = vec![format!("pesa {}", descriptor.name)];

    for (wire_name, is_required, property_schema) in action_wire_args(descriptor) {
        let placeholder = action_placeholder(&descriptor.args_schema, property_schema);
        let argument = format!("{wire_name}=<{placeholder}>");
        if is_required {
            parts.push(argument);
        } else {
            parts.push(format!("[{argument}]"));
        }
    }

    parts.join(" ")
}

fn action_usage_line(descriptor: &pesa_actions::ActionDescriptor) -> String {
    let mut parts = vec![format!("pesa call {}", descriptor.name)];

    for (wire_name, is_required, property_schema) in action_wire_args(descriptor) {
        let placeholder = action_placeholder(&descriptor.args_schema, property_schema);
        let argument = format!("--arg {wire_name}=<{placeholder}>");
        if is_required {
            parts.push(argument);
        } else {
            parts.push(format!("[{argument}]"));
        }
    }

    parts.join(" ")
}

fn print_nested_schema(root: &Value, schema: &Value, indent: usize, depth: usize) {
    if depth > 8 {
        return;
    }

    let resolved = resolve_schema(root, schema);
    if let Some(properties) = resolved.get("properties").and_then(Value::as_object) {
        let required = required_property_names(resolved);
        for (name, property_schema) in properties {
            let is_required = required.iter().any(|required_name| *required_name == name);
            print_schema_property(
                root,
                name,
                is_required,
                Some(property_schema),
                indent,
                depth + 1,
            );
        }
    } else if let Some(items) = resolved.get("items") {
        print_nested_schema(root, items, indent, depth + 1);
    }
}

fn print_schema_property(
    root: &Value,
    name: &str,
    is_required: bool,
    schema: Option<&Value>,
    indent: usize,
    depth: usize,
) {
    let padding = " ".repeat(indent);
    let requirement = if is_required { "required" } else { "optional" };

    match schema {
        Some(schema) => {
            println!(
                "{padding}{name} ({requirement}) {}",
                schema_type_label(root, schema)
            );
            print_nested_schema(root, schema, indent + 2, depth);
        }
        None => println!("{padding}{name} ({requirement}) value"),
    }
}

fn print_action_reference(descriptor: &pesa_actions::ActionDescriptor) {
    println!("{}", descriptor.name);
    println!("  {}", descriptor.description);
    println!();
    println!("Usage:");
    println!("  {}", action_shortcut_usage_line(descriptor));
    println!("  {}", action_usage_line(descriptor));

    let mut flags = Vec::new();
    if descriptor.read_only {
        flags.push("read-only");
    }
    if descriptor.destructive {
        flags.push("destructive");
    }
    if descriptor.ui_only {
        flags.push("ui-only");
    }
    if !flags.is_empty() {
        println!();
        println!("Flags: {}", flags.join(", "));
    }
    if descriptor.mcp_core {
        println!("MCP core tool: yes (priority {})", descriptor.mcp_priority);
    }

    println!();
    println!("Arguments:");
    let wire_args = action_wire_args(descriptor);
    if wire_args.is_empty() {
        println!("  (none)");
    } else {
        let properties = descriptor
            .args_schema
            .get("properties")
            .and_then(Value::as_object);
        for (wire_name, is_required, property_schema) in wire_args {
            let schema =
                property_schema.or_else(|| properties.and_then(|props| props.get(&wire_name)));
            print_schema_property(
                &descriptor.args_schema,
                &wire_name,
                is_required,
                schema,
                2,
                0,
            );
        }
    }

    println!();
    println!("Result:");
    let result_label = schema_type_label(&descriptor.result_schema, &descriptor.result_schema);
    println!("  {result_label}");
    print_nested_schema(&descriptor.result_schema, &descriptor.result_schema, 4, 0);

    println!();
    println!("Examples:");
    println!("  {}", action_shortcut_usage_line(descriptor));
    println!("  {}", action_usage_line(descriptor));
    println!("  {} --json", action_shortcut_usage_line(descriptor));

    println!();
    println!(
        "Exposures: rpc={} ui={} cli={} mcp={}",
        descriptor.exposures.rpc,
        descriptor.exposures.ui,
        descriptor.exposures.cli,
        descriptor.exposures.mcp
    );
}

fn is_known_call_name(name: &str) -> bool {
    matches!(name, "shutdown" | "reboot")
        || pesa_actions::describe_actions()
            .iter()
            .any(|descriptor| descriptor.name == name)
}

fn unknown_action_error(name: &str) -> CliError {
    CliError::UnknownAction(format!(
        "unknown action: {name}\nRun `pesa actions list` to see available actions or `pesa actions schema <ACTION>` to inspect one."
    ))
}

fn run_actions_command(args: ActionsArgs, out: Output) -> Result<(), CliError> {
    match args.command {
        ActionsCommand::List { filter } => {
            let filter = filter
                .map(|value| value.to_lowercase())
                .filter(|value| !value.is_empty());
            let actions: Vec<_> = pesa_actions::describe_actions()
                .into_iter()
                .filter(|action| match &filter {
                    None => true,
                    Some(filter) => {
                        action.name.to_lowercase().contains(filter)
                            || action.description.to_lowercase().contains(filter)
                            || action_wire_args(action)
                                .iter()
                                .any(|(wire_name, _, _)| wire_name.to_lowercase().contains(filter))
                    }
                })
                .collect();

            if out.json {
                let value = serde_json::to_value(&actions)
                    .map_err(|err| CliError::Serialization(err.to_string()))?;
                out.value(&value)?;
            } else if actions.is_empty() {
                println!(
                    "No actions matched '{}'. Run `pesa actions list` to see all actions.",
                    filter.unwrap_or_default()
                );
            } else {
                for action in actions {
                    let mut flags = Vec::new();
                    if action.read_only {
                        flags.push("read-only");
                    }
                    if action.destructive {
                        flags.push("destructive");
                    }
                    if action.ui_only {
                        flags.push("ui-only");
                    }
                    let suffix = if flags.is_empty() {
                        String::new()
                    } else {
                        format!(" [{}]", flags.join(","))
                    };
                    println!(
                        "{}{}\t{}",
                        action_signature(&action),
                        suffix,
                        action.description
                    );
                }
            }
            Ok(())
        }
        ActionsCommand::Schema { action } => {
            if let Some(name) = action {
                let descriptor = pesa_actions::describe_actions()
                    .into_iter()
                    .find(|descriptor| descriptor.name == name)
                    .ok_or_else(|| unknown_action_error(&name))?;
                if out.json {
                    let value = serde_json::to_value(descriptor)
                        .map_err(|err| CliError::Serialization(err.to_string()))?;
                    out.value(&value)
                } else {
                    print_action_reference(&descriptor);
                    Ok(())
                }
            } else {
                out.value(&pesa_actions::schema::action_contract_json())
            }
        }
    }
}

async fn run_serve(options: &CliOptions, args: ServeArgs, out: Output) -> Result<(), CliError> {
    if options.spawn {
        return Err(CliError::Usage(
            "--spawn cannot be used with serve".to_string(),
        ));
    }

    let storage = options.storage();
    #[cfg(feature = "mcp")]
    let mcp = {
        let mcp_options = McpOptions {
            profile: args.mcp_profile,
            read_only: args.mcp_read_only,
        };
        if args.mcp {
            McpHostConfig::enabled(mcp_options)
        } else {
            McpHostConfig::disabled()
        }
    };
    #[cfg(not(feature = "mcp"))]
    let mcp = McpHostConfig::disabled();
    #[cfg(feature = "webroot")]
    let webroot = args.webroot;
    #[cfg(not(feature = "webroot"))]
    let webroot = None;
    let bootstrap = pesa_runtime::BootstrapConfig::from_env()
        .map_err(|err| CliError::Runtime(err.to_string()))?;
    let config = ControlServerConfig {
        runtime: storage.runtime_config(),
        kind: RuntimeKind::Cli,
        host: args.host,
        port: args.port,
        webroot,
        mcp,
        bootstrap,
    };
    let mut server = start_control_server(config)
        .await
        .map_err(|err| CliError::Runtime(err.to_string()))?;

    let url = server.url();
    #[cfg(feature = "ws")]
    let ws_url = if let Some(rest) = url.strip_prefix("https://") {
        format!("wss://{rest}/ws")
    } else if let Some(rest) = url.strip_prefix("http://") {
        format!("ws://{rest}/ws")
    } else {
        format!("{url}/ws")
    };
    #[cfg(not(feature = "ws"))]
    let ws_url: Option<String> = None;
    let mcp_status = server.mcp_status();

    let ready = json!({
        "type": "ready",
        "ready": true,
        "url": url,
        "host": server.host(),
        "port": server.port(),
        "runtime_kind": server.runtime_kind().as_str(),
        "storage": server.storage_kind(),
        "data_dir": server.data_dir(),
        "version": env!("CARGO_PKG_VERSION"),
        "health_url": format!("{url}/health"),
        "rpc_url": format!("{url}/rpc"),
        "events_url": format!("{url}/events"),
        "events_wait_url": format!("{url}/events/wait"),
        "websocket_url": ws_url,
        "mcp_enabled": mcp_status.enabled,
        "mcp_url": mcp_status.url,
        "mcp_profile": mcp_status.profile,
        "mcp_read_only": mcp_status.read_only,
        "bootstrap": server.bootstrap_result(),
    });
    out.ready_line(&ready)?;

    let mut event_receiver = server.events().subscribe_live();
    let json_events = out.json;
    let printer = tokio::spawn(async move {
        while let Ok(event) = event_receiver.recv().await {
            if event.event != "sandbox_status" {
                continue;
            }
            if json_events {
                let line = json!({
                    "type": "event",
                    "event": event.event,
                    "payload": event.payload,
                });
                if let Ok(serialized) = serde_json::to_string(&line) {
                    println!("{serialized}");
                    let _ = std::io::stdout().flush();
                }
            } else {
                let payload = &event.payload;
                let status = payload
                    .get("status")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown");
                if matches!(status, "starting" | "on") {
                    let project_id = payload
                        .get("project_id")
                        .and_then(Value::as_u64)
                        .unwrap_or(0);
                    let host = payload.get("host").and_then(Value::as_str).unwrap_or("");
                    let port = payload.get("port").and_then(Value::as_u64).unwrap_or(0);
                    println!("Sandbox project {project_id} at http://{host}:{port} ({status})");
                    let _ = std::io::stdout().flush();
                }
            }
        }
    });

    tokio::select! {
        result = server.wait() => {
            printer.abort();
            result.map_err(|err| CliError::Runtime(err.to_string()))?;
            return Ok(());
        }
        _ = wait_for_shutdown_signal() => {}
    }

    printer.abort();
    server
        .shutdown()
        .await
        .map_err(|err| CliError::Runtime(err.to_string()))
}

#[cfg(feature = "mcp")]
async fn run_mcp(options: &CliOptions, args: McpArgs) -> Result<(), CliError> {
    if options.spawn {
        return Err(CliError::Usage(
            "--spawn cannot be used with mcp".to_string(),
        ));
    }
    if options.json {
        return Err(CliError::Usage(
            "--json cannot be used with mcp; stdout is reserved for MCP protocol messages"
                .to_string(),
        ));
    }

    let mcp_options = McpOptions {
        profile: args.profile,
        read_only: args.read_only,
    };
    let storage = options.storage();

    if let Some(url) = options.attach_url() {
        let server = PesaMcpServer::new(McpBackend::remote(ControlClient::new(&url)), mcp_options);
        return server
            .serve_stdio()
            .await
            .map_err(|err| CliError::Runtime(format!("MCP stdio server failed: {err}")));
    }

    if let StorageSelection::File(data_dir) = &storage {
        if let Some(descriptor) = discover_active_runtime(data_dir).await {
            let server = PesaMcpServer::new(
                McpBackend::remote(ControlClient::new(&descriptor.url)),
                mcp_options,
            );
            return server
                .serve_stdio()
                .await
                .map_err(|err| CliError::Runtime(format!("MCP stdio server failed: {err}")));
        }

        let bootstrap = pesa_runtime::BootstrapConfig::from_env()
            .map_err(|err| CliError::Runtime(err.to_string()))?;
        let mut control = start_control_server(ControlServerConfig {
            runtime: storage.runtime_config(),
            kind: RuntimeKind::Cli,
            host: "127.0.0.1".to_string(),
            port: 0,
            webroot: None,
            mcp: McpHostConfig::disabled(),
            bootstrap,
        })
        .await
        .map_err(|err| CliError::Runtime(err.to_string()))?;

        let backend = McpBackend::runtime(
            control.context(),
            control.events().clone(),
            McpRuntimeInfo::new(
                control.runtime_kind().as_str(),
                control.storage_kind(),
                control.data_dir(),
                control.url(),
            ),
        );
        let mcp_server = PesaMcpServer::new(backend, mcp_options);
        let stdio_result = tokio::select! {
            result = mcp_server.serve_stdio() => Some(result),
            result = control.wait() => {
                result.map_err(|err| CliError::Runtime(format!(
                    "runtime stopped while MCP was active: {err}"
                )))?;
                return Err(CliError::Runtime(
                    "runtime stopped while MCP was active".to_string(),
                ));
            }
        };

        control
            .shutdown()
            .await
            .map_err(|err| CliError::Runtime(format!("runtime shutdown failed: {err}")))?;
        return stdio_result
            .expect("stdio branch produces a result")
            .map_err(|err| CliError::Runtime(format!("MCP stdio server failed: {err}")));
    }

    let mut runtime = Runtime::start(RuntimeConfig::memory())
        .await
        .map_err(|err| CliError::Runtime(format!("failed to start embedded runtime: {err}")))?;
    let backend = McpBackend::runtime(
        runtime.context().clone(),
        runtime.events().clone(),
        McpRuntimeInfo::new("cli", "memory", None, "stdio"),
    );
    let mcp_server = PesaMcpServer::new(backend, mcp_options);
    let stdio_result = mcp_server.serve_stdio().await;
    runtime
        .shutdown()
        .await
        .map_err(|err| CliError::Runtime(format!("runtime shutdown failed: {err}")))?;
    stdio_result.map_err(|err| CliError::Runtime(format!("MCP stdio server failed: {err}")))
}

async fn build_connection(
    options: &CliOptions,
    require_active_runtime: bool,
) -> Result<RuntimeConnection, CliError> {
    let storage = options.storage();
    if options.spawn {
        if require_active_runtime {
            return Err(CliError::NoRuntime(
                "This command needs an active Pesa Playground runtime and cannot use one-shot --spawn. Start a runtime with `pesa serve` or open the Pesa Playground desktop app, then run the command again; the CLI attaches automatically without --url.".to_string(),
            ));
        }
        return RuntimeConnection::spawn(storage).await;
    }
    if let Some(url) = options.attach_url() {
        return Ok(RuntimeConnection::remote(&url));
    }

    if let StorageSelection::File(data_dir) = &storage {
        if let Some(descriptor) = discover_active_runtime(data_dir).await {
            return Ok(RuntimeConnection::remote(&descriptor.url));
        }
    }

    if require_active_runtime {
        let location = match &storage {
            StorageSelection::File(data_dir) => {
                format!(" for data directory {}", data_dir.display())
            }
            StorageSelection::Memory => String::new(),
        };
        return Err(CliError::NoRuntime(format!(
            "No active Pesa Playground runtime found{location}. This command needs a running runtime; start one with `pesa serve` or open the Pesa Playground desktop app, then run the command again. The CLI attaches automatically without --url."
        )));
    }

    RuntimeConnection::local(storage).await
}

fn requires_active_runtime(command: &Command) -> bool {
    match command {
        Command::Sandbox(_) | Command::Events(_) | Command::Stk(_) | Command::B2bExpress(_) => true,
        Command::Call(args) => matches!(
            args.action.as_str(),
            "start_sandbox"
                | "stop_sandbox"
                | "sandbox_status"
                | "list_running_sandboxes"
                | "list_pending_stk_prompts"
                | "resolve_stk_prompt"
                | "list_pending_b2b_express_prompts"
                | "resolve_b2b_express_prompt"
        ),
        _ => false,
    }
}

async fn run_self_test(
    connection: &RuntimeConnection,
    args: SelfTestArgs,
    out: Output,
) -> Result<(), CliError> {
    let mode = args.mode.wire_value();
    let cursor = connection.cursor().await?;
    connection
        .call("run_self_tests", json!({ "mode": mode }))
        .await?;

    let finish = connection
        .wait_for_event(
            "self_test_finish",
            Some(cursor),
            Duration::from_secs(args.timeout_secs),
        )
        .await?;
    let status = finish
        .pointer("/payload/status")
        .and_then(Value::as_str)
        .unwrap_or("unknown")
        .to_string();

    let all = connection.events_since(Some(cursor)).await?;
    let events: Vec<Value> = all
        .get("events")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|event| {
            event
                .get("event")
                .and_then(Value::as_str)
                .is_some_and(|name| name.starts_with("self_test_"))
        })
        .collect();

    let summary = json!({
        "status": status,
        "mode": mode,
        "finish": finish.get("payload").cloned().unwrap_or(Value::Null),
        "events": events,
    });

    if out.json {
        out.value(&summary)?;
    } else {
        println!("Self-test status: {status}");
        for event in summary["events"].as_array().into_iter().flatten() {
            if event.get("event").and_then(Value::as_str) == Some("self_test_step_update") {
                let name = event
                    .pointer("/payload/name")
                    .and_then(Value::as_str)
                    .unwrap_or("step");
                let step_status = event
                    .pointer("/payload/status")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown");
                let message = event
                    .pointer("/payload/message")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if step_status != "running" {
                    if message.is_empty() {
                        println!("  {name}: {step_status}");
                    } else {
                        println!("  {name}: {step_status} - {message}");
                    }
                }
            }
        }
    }

    if status == "passed" {
        Ok(())
    } else {
        Err(CliError::SelfTestFailed(format!(
            "self-test finished with status {status}"
        )))
    }
}

async fn run_with_connection(
    connection: &RuntimeConnection,
    command: Command,
    out: Output,
) -> Result<(), CliError> {
    match command {
        Command::Serve(_) | Command::Actions(_) => Err(CliError::Usage(
            "command does not use a runtime connection".to_string(),
        )),
        #[cfg(feature = "mcp")]
        Command::Mcp(_) => Err(CliError::Usage(
            "command does not use a runtime connection".to_string(),
        )),
        Command::Health => {
            let health = connection.health().await?;
            out.value(&health)
        }
        Command::Call(args) => {
            let params = parse_call_params(&args.action, &args)?;
            let result = connection.call(&args.action, params).await?;
            out.value(&result)
        }
        Command::Events(args) => match args.command {
            EventsCommand::List { cursor } => {
                let result = connection.events_since(cursor).await?;
                out.value(&result)
            }
            EventsCommand::Wait {
                event,
                cursor,
                timeout_ms,
            } => {
                let result = connection
                    .wait_for_event(&event, cursor, Duration::from_millis(timeout_ms))
                    .await?;
                out.event_line(&result);
                Ok(())
            }
            EventsCommand::Tail {
                cursor,
                max_events,
                timeout_ms,
            } => {
                let timeout = timeout_ms.map(Duration::from_millis);
                connection
                    .tail_events(cursor, max_events, timeout, |event| {
                        out.event_line(event);
                    })
                    .await
            }
        },
        Command::Stk(args) => match args.command {
            StkCommand::Pending => {
                let result = connection
                    .call("list_pending_stk_prompts", json!({}))
                    .await?;
                out.value(&result)
            }
            StkCommand::Resolve {
                checkout_id,
                accept,
                pin,
                cancel,
                offline,
                timeout,
                failed,
            } => {
                let response = build_stk_response(
                    accept,
                    pin.as_deref(),
                    cancel,
                    offline,
                    timeout,
                    failed.as_deref(),
                )?;
                let result = connection
                    .call(
                        "resolve_stk_prompt",
                        json!({
                            "checkoutId": checkout_id,
                            "result": response,
                        }),
                    )
                    .await?;
                out.value(&result)
            }
        },
        Command::B2bExpress(args) => match args.command {
            B2bExpressCommand::Pending => {
                let result = connection
                    .call("list_pending_b2b_express_prompts", json!({}))
                    .await?;
                out.value(&result)
            }
            B2bExpressCommand::Resolve {
                request_ref_id,
                accept,
                operator_id,
                pin,
                cancel,
                timeout,
                missing_nominated_number,
                merchant_kyc_fail,
                network_error,
                ussd_exception,
            } => {
                let response = build_b2b_express_response(
                    accept,
                    operator_id.as_deref(),
                    pin.as_deref(),
                    cancel,
                    timeout,
                    missing_nominated_number,
                    merchant_kyc_fail,
                    network_error,
                    ussd_exception,
                )?;
                let result = connection
                    .call(
                        "resolve_b2b_express_prompt",
                        json!({
                            "requestRefId": request_ref_id,
                            "result": response,
                        }),
                    )
                    .await?;
                out.value(&result)
            }
        },
        Command::SelfTest(args) => run_self_test(connection, args, out).await,
        Command::Sandbox(args) => {
            let result = match args.command {
                SandboxCommand::List => {
                    connection.call("list_running_sandboxes", json!({})).await?
                }
                SandboxCommand::Status { project_id } => {
                    connection
                        .call("sandbox_status", json!({ "projectId": project_id }))
                        .await?
                }
                SandboxCommand::Start { project_id, host } => {
                    connection
                        .call(
                            "start_sandbox",
                            json!({ "projectId": project_id, "host": host }),
                        )
                        .await?
                }
                SandboxCommand::Stop { project_id } => {
                    connection
                        .call("stop_sandbox", json!({ "projectId": project_id }))
                        .await?
                }
            };
            out.value(&result)
        }
        Command::Projects(args) => {
            let result = match args.command {
                ProjectsCommand::List => connection.call("get_projects", json!({})).await?,
                ProjectsCommand::Get { id } => {
                    connection.call("get_project", json!({ "id": id })).await?
                }
                ProjectsCommand::ByBusiness { business_id } => {
                    connection
                        .call(
                            "get_projects_by_business_id",
                            json!({ "businessId": business_id }),
                        )
                        .await?
                }
            };
            out.value(&result)
        }
        Command::Users(args) => {
            let result = match args.command {
                UsersCommand::List => connection.call("get_users", json!({})).await?,
                UsersCommand::Get { user_id } => {
                    connection
                        .call("get_user", json!({ "userId": user_id }))
                        .await?
                }
                UsersCommand::ByPhone { phone } => {
                    connection
                        .call("get_user_by_phone", json!({ "phone": phone }))
                        .await?
                }
            };
            out.value(&result)
        }
        Command::Transactions(args) => {
            let result = match args.command {
                TransactionsCommand::List { filter } => {
                    let filter = parse_filter(filter.as_deref())?;
                    connection
                        .call("list_transactions", json!({ "filter": filter }))
                        .await?
                }
                TransactionsCommand::Recent { limit } => {
                    connection
                        .call("get_recent_transactions", json!({ "limit": limit }))
                        .await?
                }
                TransactionsCommand::Get { transaction_id } => {
                    connection
                        .call(
                            "get_transaction",
                            json!({ "transactionId": transaction_id }),
                        )
                        .await?
                }
                TransactionsCommand::History {
                    filter,
                    limit,
                    offset,
                } => {
                    let filter = match filter {
                        Some(raw) => parse_json_arg("--filter", &raw)?,
                        None => json!({
                            "scope": { "type": "All", "id": null },
                            "pagination": { "limit": limit, "offset": offset },
                        }),
                    };
                    connection
                        .call("get_transaction_history", json!({ "filter": filter }))
                        .await?
                }
            };
            out.value(&result)
        }
        Command::Logs(args) => {
            let result = match args.command {
                LogsCommand::Api {
                    project_id,
                    limit,
                    filter,
                } => {
                    let mut filter = parse_filter(filter.as_deref())?;
                    if let Some(limit) = limit {
                        if let Some(object) = filter.as_object_mut() {
                            object.insert("limit".to_string(), json!(limit));
                        } else {
                            return Err(CliError::InvalidArgs(
                                "--filter must be a JSON object".to_string(),
                            ));
                        }
                    }
                    match project_id {
                        Some(project_id) => {
                            connection
                                .call(
                                    "get_project_api_logs",
                                    json!({
                                        "projectId": project_id,
                                        "filter": filter,
                                    }),
                                )
                                .await?
                        }
                        None => {
                            connection
                                .call("list_api_logs", json!({ "filter": filter }))
                                .await?
                        }
                    }
                }
                LogsCommand::Transactions {
                    account_id,
                    limit,
                    offset,
                } => {
                    connection
                        .call(
                            "list_full_transaction_logs",
                            json!({
                                "accountId": account_id,
                                "limit": limit,
                                "offset": offset,
                            }),
                        )
                        .await?
                }
            };
            out.value(&result)
        }
    }
}

async fn run(cli: Cli) -> Result<(), CliError> {
    let Cli {
        url,
        data_dir,
        memory,
        spawn,
        json,
        command,
    } = cli;
    let options = CliOptions {
        url,
        data_dir,
        memory,
        spawn,
        json,
    };
    let out = Output { json: options.json };

    match command {
        Command::Serve(args) => run_serve(&options, args, out).await,
        #[cfg(feature = "mcp")]
        Command::Mcp(args) => run_mcp(&options, args).await,
        Command::Actions(args) => run_actions_command(args, out),
        other => {
            if let Command::Call(args) = &other
                && !is_known_call_name(&args.action)
            {
                return Err(unknown_action_error(&args.action));
            }
            let require_active = requires_active_runtime(&other);
            let mut connection = build_connection(&options, require_active).await?;
            let command_result = run_with_connection(&connection, other, out).await;
            let shutdown_result = connection.shutdown().await;
            command_result?;
            shutdown_result
        }
    }
}

fn wire_to_flag_name(name: &str) -> String {
    let mut flag = String::new();
    for ch in name.chars() {
        if ch.is_uppercase() {
            flag.push('-');
            flag.push(ch.to_ascii_lowercase());
        } else if ch == '_' {
            flag.push('-');
        } else {
            flag.push(ch);
        }
    }
    flag
}

fn shortcut_named_arg_id(wire_name: &str) -> String {
    format!("action_arg_{wire_name}")
}

fn build_action_subcommand(descriptor: &pesa_actions::ActionDescriptor) -> clap::Command {
    let reserved_flags = [
        "arg", "args", "url", "data-dir", "memory", "spawn", "json", "help", "version",
    ];
    let mut command = clap::Command::new(descriptor.name.clone())
        .about(descriptor.description.clone())
        .long_about(format!(
            "{}\n\nShortcut for `pesa call {}`. Run `pesa actions schema {}` for the full result schema and examples.",
            descriptor.description, descriptor.name, descriptor.name
        ))
        .hide(true)
        .arg(
            Arg::new("args")
                .long("args")
                .value_name("JSON")
                .help("JSON object of action arguments"),
        )
        .arg(
            Arg::new("arg")
                .long("arg")
                .value_name("KEY=VALUE")
                .action(ArgAction::Append)
                .help("Repeatable top-level KEY=VALUE argument"),
        )
        .arg(
            Arg::new("pairs")
                .value_name("KEY=VALUE")
                .action(ArgAction::Append)
                .num_args(0..)
                .help("Positional KEY=VALUE action arguments"),
        );

    for (wire_name, is_required, property_schema) in action_wire_args(descriptor) {
        let flag_name = wire_to_flag_name(&wire_name);
        if reserved_flags.contains(&flag_name.as_str()) {
            continue;
        }

        let type_label = property_schema
            .map(|schema| schema_type_label(&descriptor.args_schema, schema))
            .unwrap_or_else(|| "value".to_string());
        let requirement = if is_required { "required" } else { "optional" };
        let mut arg = Arg::new(shortcut_named_arg_id(&wire_name))
            .long(flag_name.clone())
            .value_name(type_label.to_uppercase())
            .action(ArgAction::Set)
            .allow_hyphen_values(true)
            .help(format!("{requirement}; type {type_label}"));

        if flag_name != wire_name {
            arg = arg.visible_alias(wire_name.clone());
        }

        command = command.arg(arg);
    }

    command
}

fn build_command() -> clap::Command {
    let mut command = Cli::command();
    for descriptor in pesa_actions::describe_actions() {
        command = command.subcommand(build_action_subcommand(&descriptor));
    }
    command
}

fn params_from_action_matches(
    descriptor: &pesa_actions::ActionDescriptor,
    matches: &ArgMatches,
) -> Result<Value, CliError> {
    let mut params = match matches.get_one::<String>("args") {
        Some(raw) => {
            let value: Value = serde_json::from_str(raw)
                .map_err(|err| CliError::InvalidArgs(format!("invalid JSON for --args: {err}")))?;
            if !value.is_object() {
                return Err(CliError::InvalidArgs(
                    "--args must be a JSON object".to_string(),
                ));
            }
            value
        }
        None => json!({}),
    };

    let object = params
        .as_object_mut()
        .expect("action params initialized as object");

    for (wire_name, _, _) in action_wire_args(descriptor) {
        let id = shortcut_named_arg_id(&wire_name);
        if let Some(raw_value) = matches.get_one::<String>(&id) {
            object.insert(
                wire_name.clone(),
                parse_arg_value(Some(descriptor), &wire_name, raw_value),
            );
        }
    }

    if let Some(pairs) = matches.get_many::<String>("pairs") {
        for pair in pairs {
            let (key, raw_value) = pair.split_once('=').ok_or_else(|| {
                CliError::InvalidArgs(format!("invalid argument '{pair}': expected KEY=VALUE"))
            })?;
            if key.is_empty() {
                return Err(CliError::InvalidArgs(
                    "argument key cannot be empty".to_string(),
                ));
            }
            object.insert(
                key.to_string(),
                parse_arg_value(Some(descriptor), key, raw_value),
            );
        }
    }

    if let Some(arg_values) = matches.get_many::<String>("arg") {
        for item in arg_values {
            let (key, raw_value) = item.split_once('=').ok_or_else(|| {
                CliError::InvalidArgs(format!("invalid --arg '{item}': expected KEY=VALUE"))
            })?;
            if key.is_empty() {
                return Err(CliError::InvalidArgs(
                    "invalid --arg: key cannot be empty".to_string(),
                ));
            }
            object.insert(
                key.to_string(),
                parse_arg_value(Some(descriptor), key, raw_value),
            );
        }
    }

    Ok(params)
}

fn parse_cli() -> Result<Cli, (bool, CliError)> {
    let matches = build_command().get_matches();
    let sub_name = matches
        .subcommand_name()
        .expect("clap requires a subcommand or action");

    let Some(descriptor) = pesa_actions::describe_actions()
        .into_iter()
        .find(|descriptor| descriptor.name == sub_name)
    else {
        return Ok(Cli::from_arg_matches(&matches).unwrap_or_else(|err| err.exit()));
    };

    let (_, sub_matches) = matches
        .subcommand()
        .expect("clap requires a subcommand or action");
    let url = matches
        .get_one::<String>("url")
        .cloned()
        .or_else(|| sub_matches.get_one::<String>("url").cloned());
    let data_dir = matches
        .get_one::<PathBuf>("data_dir")
        .cloned()
        .or_else(|| sub_matches.get_one::<PathBuf>("data_dir").cloned());
    let memory = matches.get_flag("memory") || sub_matches.get_flag("memory");
    let spawn = matches.get_flag("spawn") || sub_matches.get_flag("spawn");
    let json = matches.get_flag("json") || sub_matches.get_flag("json");

    let params = params_from_action_matches(&descriptor, sub_matches).map_err(|err| (json, err))?;
    let serialized = serde_json::to_string(&params)
        .map_err(|err| (json, CliError::Serialization(err.to_string())))?;
    let command = Command::Call(CallArgs {
        action: descriptor.name,
        args: Some(serialized),
        arg: Vec::new(),
    });

    Ok(Cli {
        url,
        data_dir,
        memory,
        spawn,
        json,
        command,
    })
}

fn report_and_exit_error(err: &CliError, json_output: bool) -> ! {
    if json_output {
        eprintln!(
            "{}",
            serde_json::to_string(&err.to_json()).unwrap_or_else(|_| {
                json!({ "error": { "kind": err.kind(), "message": err.message() } }).to_string()
            })
        );
    } else {
        eprintln!("error: {err}");
    }
    std::process::exit(err.exit_code());
}

#[tokio::main]
async fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn,sqlx=warn"))
        .init();

    let cli = match parse_cli() {
        Ok(cli) => cli,
        Err((json_output, err)) => report_and_exit_error(&err, json_output),
    };
    let json_output = cli.json;
    if let Err(err) = run(cli).await {
        report_and_exit_error(&err, json_output);
    }
}
