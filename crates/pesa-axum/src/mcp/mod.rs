mod config;

#[cfg(feature = "mcp")]
mod backend;
#[cfg(feature = "mcp")]
mod catalog;
#[cfg(feature = "mcp")]
mod host;
#[cfg(feature = "mcp")]
mod server;

pub use config::{McpGate, McpHostConfig, McpOptions, McpProfile, McpStatus};

#[cfg(feature = "mcp")]
pub use backend::{McpBackend, McpRuntimeInfo, RemoteBackend, RuntimeBackend};
#[cfg(feature = "mcp")]
pub use catalog::McpCatalog;
#[cfg(feature = "mcp")]
pub use host::build_http_router;
#[cfg(feature = "mcp")]
pub use server::PesaMcpServer;
