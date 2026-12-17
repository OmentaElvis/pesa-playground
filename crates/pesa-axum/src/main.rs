use clap::Parser;
use log::error;
use pesa_axum::{ControlServerConfig, run_control_server};
use pesa_runtime::{RuntimeConfig, RuntimeKind, default_data_dir};
use std::path::PathBuf;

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
}

#[tokio::main]
async fn main() {
    unsafe {
        std::env::set_var("RUST_LOG", "info,sqlx=warn");
    }
    env_logger::init();

    let cli_args = CliArgs::parse();

    let runtime_config = if cli_args.memory {
        RuntimeConfig::memory()
    } else {
        let data_dir = cli_args.data_dir.unwrap_or_else(default_data_dir);
        RuntimeConfig::file(data_dir)
    };

    let config = ControlServerConfig {
        runtime: runtime_config,
        kind: RuntimeKind::Axum,
        host: cli_args.address,
        port: cli_args.port,
        webroot: Some(cli_args.webroot),
    };

    if let Err(err) = run_control_server(config).await {
        error!("Control server error: {:?}", err);
        std::process::exit(1);
    }
}
