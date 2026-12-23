use std::sync::Arc;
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
use serde_json::json;
use tokio_util::sync::CancellationToken;

use super::config::McpGate;
use super::server::PesaMcpServer;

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
