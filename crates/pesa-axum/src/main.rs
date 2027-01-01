use clap::Parser;
use log::error;
use pesa_axum::mcp::{McpHostConfig, McpOptions, McpProfile};
use pesa_axum::{ControlServerConfig, run_control_server};
use pesa_runtime::{RuntimeConfig, RuntimeKind, default_data_dir};
use std::path::PathBuf;
use std::str::FromStr;

fn parse_mcp_profile(value: &str) -> Result<McpProfile, String> {
    McpProfile::from_str(value)
}

#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct CliArgs {
    /// Port to listen on
    #[arg(short, long, default_value_t = 3000)]
    port: u16,

    /// Address to listen on
    #[arg(short, long, default_value = "0.0.0.0")]
    address: String,

    /// Path to the SvelteKit build output (webroot)
    #[arg(short, long, default_value = ".")]
    webroot: PathBuf,

    /// Directory for the SQLite database and settings file
    #[arg(long)]
    data_dir: Option<PathBuf>,

    /// Use an ephemeral in-memory runtime
    #[arg(long, conflicts_with = "data_dir")]
    memory: bool,

    /// Expose the MCP Streamable HTTP endpoint at /mcp
    #[arg(long)]
    mcp: bool,

    /// MCP tool profile: core or full
    #[arg(long, default_value = "core", value_parser = parse_mcp_profile)]
    mcp_profile: McpProfile,

    /// Restrict MCP to read-only actions
    #[arg(long)]
    mcp_read_only: bool,
}

#[tokio::main]
async fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info,sqlx=warn"))
        .init();

    let cli_args = CliArgs::parse();

    let runtime_config = if cli_args.memory {
        RuntimeConfig::memory()
    } else {
        let data_dir = cli_args.data_dir.unwrap_or_else(default_data_dir);
        RuntimeConfig::file(data_dir)
    };

    let options = McpOptions {
        profile: cli_args.mcp_profile,
        read_only: cli_args.mcp_read_only,
    };
    let mcp = if cli_args.mcp {
        McpHostConfig::enabled(options)
    } else {
        McpHostConfig::disabled()
    };
    let bootstrap = match pesa_runtime::BootstrapConfig::from_env() {
        Ok(config) => config,
        Err(err) => {
            error!("Invalid startup bootstrap configuration: {err:?}");
            std::process::exit(1);
        }
    };
    let config = ControlServerConfig {
        runtime: runtime_config,
        kind: RuntimeKind::Axum,
        host: cli_args.address,
        port: cli_args.port,
        webroot: Some(cli_args.webroot),
        mcp,
        bootstrap,
    };

    if let Err(err) = run_control_server(config).await {
        error!("Control server error: {:?}", err);
        std::process::exit(1);
    }
}
