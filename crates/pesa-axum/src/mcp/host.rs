use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::any_service;
use axum::{Json, Router};
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
};
use serde::Serialize;
use serde_json::json;
use tokio_util::sync::CancellationToken;

use super::catalog::McpOptions;
use super::server::PesaMcpServer;

#[derive(Debug, Clone)]
pub struct McpHostConfig {
    pub enabled: bool,
    pub follow_settings: bool,
    pub options: McpOptions,
}

impl Default for McpHostConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            follow_settings: false,
            options: McpOptions::default(),
        }
    }
}

impl McpHostConfig {
    pub fn disabled() -> Self {
        Self::default()
    }

    pub fn enabled(options: McpOptions) -> Self {
        Self {
            enabled: true,
            follow_settings: false,
            options,
        }
    }

    pub fn follow_settings(options: McpOptions) -> Self {
        Self {
            enabled: false,
            follow_settings: true,
            options,
        }
    }
}

#[derive(Clone)]
pub struct McpGate {
    enabled: Arc<AtomicBool>,
    options: McpOptions,
}

impl McpGate {
    pub fn new(enabled: bool, options: McpOptions) -> Self {
        Self {
            enabled: Arc::new(AtomicBool::new(enabled)),
            options,
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::SeqCst)
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::SeqCst);
    }

    pub fn options(&self) -> McpOptions {
        self.options
    }

    pub fn status(&self, control_url: &str) -> McpStatus {
        let enabled = self.is_enabled();
        McpStatus {
            enabled,
            url: enabled.then(|| format!("{}/mcp", control_url.trim_end_matches('/'))),
            profile: self.options.profile.to_string(),
            read_only: self.options.read_only,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct McpStatus {
    pub enabled: bool,
    pub url: Option<String>,
    pub profile: String,
    pub read_only: bool,
}

pub fn build_http_router(
    server: PesaMcpServer,
    gate: McpGate,
    cancellation_token: CancellationToken,
) -> Router {
    let config = StreamableHttpServerConfig::default()
        .with_allowed_hosts(["localhost", "127.0.0.1", "::1"])
        .enforce_origin_validation()
        .with_sse_keep_alive(Some(Duration::from_secs(15)))
        .with_cancellation_token(cancellation_token);
    let service = StreamableHttpService::new(
        move || Ok(server.clone()),
        Arc::new(LocalSessionManager::default()),
        config,
    );

    Router::new()
        .route_service("/mcp", any_service(service))
        .layer(middleware::from_fn_with_state(gate, mcp_gate))
}

async fn mcp_gate(State(gate): State<McpGate>, request: Request, next: Next) -> Response {
    if gate.is_enabled() {
        next.run(request).await
    } else {
        (
            StatusCode::NOT_FOUND,
            Json(json!({
                "error": {
                    "kind": "mcp_disabled",
                    "message": "MCP endpoint is disabled",
                }
            })),
        )
            .into_response()
    }
}
