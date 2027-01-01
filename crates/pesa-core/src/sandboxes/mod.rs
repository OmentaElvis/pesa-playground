use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub mod ui;

#[derive(Debug)]
pub struct RunningSandbox {
    pub port: u16,
    pub host: String,
    pub shutdown: tokio::sync::oneshot::Sender<()>,
    pub handle: tokio::task::JoinHandle<anyhow::Result<()>>,
}

#[derive(Serialize, JsonSchema)]
pub struct Status {
    pub project_id: u32,
    port: u16,
    error: Option<String>,
    status: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, JsonSchema)]
pub struct SandboxStatusPayload {
    pub project_id: u32,
    pub port: u16,
    pub host: String,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, JsonSchema)]
pub struct SandboxStatusResult {
    pub status: String,
    pub port: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}
