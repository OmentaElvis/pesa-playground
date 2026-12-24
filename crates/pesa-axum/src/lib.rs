use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
#[cfg(feature = "ws")]
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::{Request, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router, middleware};
#[cfg(feature = "ws")]
use futures_util::{SinkExt, StreamExt};
use log::info;
use pesa_core::AppContext;
use pesa_runtime::{
    BootstrapConfig, BootstrapResult, Runtime, RuntimeConfig, RuntimeDescriptor, RuntimeEventBus,
    RuntimeKind, SharedRuntime, StorageConfig, read_runtime_descriptor,
    remove_runtime_descriptor_if_matches, write_runtime_descriptor,
};
#[cfg(feature = "ws")]
use pesa_runtime::{EventSubscription, RuntimeEvent};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::net::{TcpListener, TcpStream};
#[cfg(any(feature = "mcp", feature = "ws"))]
use tokio::sync::broadcast;
use tokio::sync::{Mutex, watch};
use tokio::task::JoinHandle;
#[cfg(feature = "webroot")]
use tower_http::cors::CorsLayer;
#[cfg(feature = "webroot")]
use tower_http::services::{ServeDir, ServeFile};

pub mod mcp;

use mcp::{McpGate, McpHostConfig, McpOptions, McpStatus};
#[derive(Debug, Clone)]
pub struct ControlServerConfig {
    pub runtime: RuntimeConfig,
    pub kind: RuntimeKind,
    pub host: String,
    pub port: u16,
    pub webroot: Option<PathBuf>,
    pub mcp: McpHostConfig,
    pub bootstrap: Option<BootstrapConfig>,
}

impl ControlServerConfig {
    pub fn memory() -> Self {
        Self {
            runtime: RuntimeConfig::memory(),
            kind: RuntimeKind::Axum,
            host: "127.0.0.1".to_string(),
            port: 3000,
            webroot: None,
            mcp: McpHostConfig::disabled(),
            bootstrap: None,
        }
    }

    pub fn file(data_dir: impl Into<PathBuf>) -> Self {
        Self {
            runtime: RuntimeConfig::file(data_dir),
            kind: RuntimeKind::Axum,
            host: "127.0.0.1".to_string(),
            port: 3000,
            webroot: None,
            mcp: McpHostConfig::disabled(),
            bootstrap: None,
        }
    }

    pub fn with_mcp(mut self, mcp: McpHostConfig) -> Self {
        self.mcp = mcp;
        self
    }

    pub fn with_mcp_enabled(mut self, enabled: bool, options: McpOptions) -> Self {
        self.mcp = McpHostConfig {
            enabled,
            follow_settings: false,
            options,
        };
        self
    }

    pub fn with_kind(mut self, kind: RuntimeKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn with_host(mut self, host: impl Into<String>) -> Self {
        self.host = host.into();
        self
    }

    pub fn with_port(mut self, port: u16) -> Self {
        self.port = port;
        self
    }

    pub fn with_webroot(mut self, webroot: impl Into<PathBuf>) -> Self {
        self.webroot = Some(webroot.into());
        self
    }

    pub fn with_bootstrap(mut self, bootstrap: Option<BootstrapConfig>) -> Self {
        self.bootstrap = bootstrap;
        self
    }
}

#[derive(Debug, Clone)]
enum StorageDescription {
    Memory,
    File { data_dir: PathBuf },
}

impl StorageDescription {
    fn from_config(config: &RuntimeConfig) -> Self {
        match &config.storage {
            StorageConfig::Memory => Self::Memory,
            StorageConfig::File { data_dir } => Self::File {
                data_dir: data_dir.clone(),
            },
        }
    }

    fn kind(&self) -> &'static str {
        match self {
            Self::Memory => "memory",
            Self::File { .. } => "file",
        }
    }

    fn data_dir(&self) -> Option<String> {
        match self {
            Self::Memory => None,
            Self::File { data_dir } => Some(data_dir.to_string_lossy().to_string()),
        }
    }
}

#[derive(Clone)]
pub struct ControlServerState {
    runtime: SharedRuntime,
    pub core_context: Arc<AppContext>,
    pub events: Arc<RuntimeEventBus>,
    shutdown_tx: watch::Sender<bool>,
    local_addr: SocketAddr,
    storage: StorageDescription,
    kind: RuntimeKind,
    mcp_gate: McpGate,
    #[cfg(feature = "mcp")]
    mcp_router: Router,
}

impl ControlServerState {
    pub fn storage_kind(&self) -> &'static str {
        self.storage.kind()
    }

    pub fn runtime_kind(&self) -> RuntimeKind {
        self.kind
    }

    pub fn data_dir(&self) -> Option<String> {
        self.storage.data_dir()
    }

    pub fn control_url(&self) -> String {
        format!("http://{}", self.local_addr)
    }

    pub fn mcp_status(&self) -> McpStatus {
        self.mcp_gate.status(&self.control_url())
    }
}

pub struct ControlServer {
    local_addr: SocketAddr,
    advertised_addr: SocketAddr,
    storage: StorageDescription,
    kind: RuntimeKind,
    runtime: SharedRuntime,
    context: Arc<AppContext>,
    events: Arc<RuntimeEventBus>,
    shutdown_tx: watch::Sender<bool>,
    done_tx: watch::Sender<bool>,
    task: JoinHandle<anyhow::Result<()>>,
    mcp_gate: McpGate,
    bootstrap_result: Option<BootstrapResult>,
}

impl ControlServer {
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    pub fn advertised_addr(&self) -> SocketAddr {
        self.advertised_addr
    }

    pub fn url(&self) -> String {
        format!("http://{}", self.advertised_addr)
    }

    pub fn host(&self) -> String {
        self.advertised_addr.ip().to_string()
    }

    pub fn port(&self) -> u16 {
        self.advertised_addr.port()
    }

    pub fn storage_kind(&self) -> &'static str {
        self.storage.kind()
    }

    pub fn runtime_kind(&self) -> RuntimeKind {
        self.kind
    }

    pub fn mcp_gate(&self) -> McpGate {
        self.mcp_gate.clone()
    }

    pub fn mcp_status(&self) -> McpStatus {
        self.mcp_gate.status(&self.url())
    }

    pub fn data_dir(&self) -> Option<String> {
        self.storage.data_dir()
    }

    pub fn runtime(&self) -> SharedRuntime {
        self.runtime.clone()
    }

    pub fn context(&self) -> Arc<AppContext> {
        self.context.clone()
    }

    pub fn events(&self) -> &Arc<RuntimeEventBus> {
        &self.events
    }

    pub fn bootstrap_result(&self) -> Option<&BootstrapResult> {
        self.bootstrap_result.as_ref()
    }

    pub fn request_shutdown(&self) {
        let _ = self.shutdown_tx.send(true);
    }

    /// The current completion state, or a receiver that changes to `true` once
    /// the HTTP server and its runtime have fully stopped.
    pub fn done_receiver(&self) -> watch::Receiver<bool> {
        self.done_tx.subscribe()
    }

    /// Wait for the server task to finish. This is cancel-safe so it can be
    /// polled inside `tokio::select!` alongside a signal handler.
    pub async fn wait(&mut self) -> anyhow::Result<()> {
        (&mut self.task)
            .await
            .context("control server task panicked")?
    }

    /// Request shutdown and wait for the runtime and server to stop cleanly.
    pub async fn shutdown(&mut self) -> anyhow::Result<()> {
        self.request_shutdown();
        self.wait().await
    }
}

fn advertised_addr(addr: SocketAddr) -> SocketAddr {
    if addr.ip().is_unspecified() {
        let ip = match addr.ip() {
            IpAddr::V4(_) => IpAddr::V4(Ipv4Addr::LOCALHOST),
            IpAddr::V6(_) => IpAddr::V6(Ipv6Addr::LOCALHOST),
        };
        SocketAddr::new(ip, addr.port())
    } else {
        addr
    }
}

async fn ensure_data_dir_available(data_dir: &Path) -> anyhow::Result<()> {
    let existing = match read_runtime_descriptor(data_dir) {
        Ok(descriptor) => descriptor,
        Err(err) => {
            info!(
                "Ignoring unreadable runtime descriptor in {}: {err:?}",
                data_dir.display()
            );
            let _ = std::fs::remove_file(pesa_runtime::runtime_descriptor_path(data_dir));
            None
        }
    };

    if let Some(existing) = existing {
        let live = tokio::time::timeout(
            Duration::from_millis(300),
            TcpStream::connect((existing.host.as_str(), existing.port)),
        )
        .await
        .is_ok_and(|result| result.is_ok());

        if live {
            anyhow::bail!(
                "A {} runtime is already active for {} at {} (pid {}). Pesa Playground commands attach to it automatically without --url; use a different --data-dir or --memory to start an isolated runtime",
                existing.kind,
                data_dir.display(),
                existing.url,
                existing.pid
            );
        }

        let _ = remove_runtime_descriptor_if_matches(data_dir, &existing.url, existing.pid);
    }

    Ok(())
}

pub async fn start_control_server(config: ControlServerConfig) -> anyhow::Result<ControlServer> {
    let storage = StorageDescription::from_config(&config.runtime);
    if let StorageDescription::File { data_dir } = &storage {
        ensure_data_dir_available(data_dir).await?;
    }

    let listener = TcpListener::bind((config.host.as_str(), config.port))
        .await
        .with_context(|| {
            format!(
                "Failed to bind control server on {}:{}",
                config.host, config.port
            )
        })?;
    let local_addr = listener
        .local_addr()
        .context("Failed to read bound address")?;
    let advertised = advertised_addr(local_addr);

    let mut runtime = Runtime::start(config.runtime)
        .await
        .context("Failed to start Pesa Playground runtime")?;
    let bootstrap_result = if let Some(bootstrap) = &config.bootstrap {
        match runtime.apply_bootstrap(bootstrap).await {
            Ok(result) => Some(result),
            Err(err) => {
                let _ = runtime.shutdown().await;
                return Err(err).context("Failed to apply startup bootstrap");
            }
        }
    } else {
        None
    };
    if let Some(result) = &bootstrap_result {
        info!(
            "Applied startup bootstrap: business {} ({}), project {}, sandbox {}",
            result.business.id,
            result.business.short_code,
            result.project.id,
            result
                .sandbox
                .as_ref()
                .map(|sandbox| sandbox.url.as_str())
                .unwrap_or("not started")
        );
    }
    let runtime_arc = Arc::new(Mutex::new(runtime));
    let (context, events) = {
        let guard = runtime_arc.lock().await;
        (guard.context().clone(), guard.events().clone())
    };

    let initial_mcp_enabled = if config.mcp.follow_settings {
        context.settings.get().await.mcp_enabled
    } else {
        config.mcp.enabled
    };
    let mcp_gate = McpGate::new(
        initial_mcp_enabled && cfg!(feature = "mcp"),
        config.mcp.options,
    );
    #[cfg(feature = "mcp")]
    let (mcp_cancel, mcp_router) = {
        use mcp::{McpBackend, McpRuntimeInfo, PesaMcpServer, build_http_router};

        let mcp_cancel = tokio_util::sync::CancellationToken::new();
        let mcp_server = PesaMcpServer::new(
            McpBackend::runtime(
                context.clone(),
                events.clone(),
                McpRuntimeInfo::new(
                    config.kind.as_str(),
                    storage.kind(),
                    storage.data_dir(),
                    format!("http://{advertised}"),
                ),
            ),
            config.mcp.options,
        );
        let mcp_router = build_http_router(mcp_server, mcp_gate.clone(), mcp_cancel.clone());
        if config.mcp.follow_settings {
            let gate = mcp_gate.clone();
            let mut receiver = events.subscribe_live();
            let cancel = mcp_cancel.clone();
            tokio::spawn(async move {
                loop {
                    tokio::select! {
                        _ = cancel.cancelled() => break,
                        message = receiver.recv() => match message {
                            Ok(event) if event.event == "settings_updated" => {
                                if let Some(enabled) = event.payload.get("mcp_enabled").and_then(Value::as_bool) {
                                    gate.set_enabled(enabled);
                                }
                            }
                            Ok(_) => {}
                            Err(broadcast::error::RecvError::Lagged(_)) => {}
                            Err(broadcast::error::RecvError::Closed) => break,
                        }
                    }
                }
            });
        }
        (mcp_cancel, mcp_router)
    };

    let advertised_url = format!("http://{advertised}");
    let descriptor = match &storage {
        StorageDescription::File { data_dir } => {
            let descriptor = RuntimeDescriptor::new(
                config.kind,
                advertised_url.clone(),
                advertised.ip().to_string(),
                advertised.port(),
                "file",
                Some(data_dir.to_string_lossy().to_string()),
            );
            if let Err(err) = write_runtime_descriptor(data_dir, &descriptor) {
                let mut guard = runtime_arc.lock().await;
                let _ = guard.shutdown().await;
                return Err(err).context("Failed to publish runtime descriptor");
            }
            Some((data_dir.clone(), descriptor))
        }
        StorageDescription::Memory => None,
    };

    let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
    let (done_tx, _) = watch::channel(false);
    let state = ControlServerState {
        runtime: runtime_arc.clone(),
        core_context: context.clone(),
        events: events.clone(),
        shutdown_tx: shutdown_tx.clone(),
        local_addr: advertised,
        storage: storage.clone(),
        kind: config.kind,
        mcp_gate: mcp_gate.clone(),
        #[cfg(feature = "mcp")]
        mcp_router,
    };

    let app = build_router(state.clone(), config.webroot);
    let task_state = state;
    let task_done_tx = done_tx.clone();
    let task_descriptor = descriptor;
    let task = tokio::spawn(async move {
        let graceful = async move {
            loop {
                if *shutdown_rx.borrow() {
                    break;
                }
                if shutdown_rx.changed().await.is_err() {
                    break;
                }
            }
            #[cfg(feature = "mcp")]
            mcp_cancel.cancel();
        };

        let serve_result = axum::serve(listener, app.into_make_service())
            .with_graceful_shutdown(graceful)
            .await;

        let shutdown_result = {
            let mut runtime = task_state.runtime.lock().await;
            runtime.shutdown().await
        };

        if let Some((data_dir, descriptor)) = task_descriptor
            && let Err(err) =
                remove_runtime_descriptor_if_matches(&data_dir, &descriptor.url, descriptor.pid)
        {
            info!("Failed to remove runtime descriptor: {err:?}");
        }

        let _ = task_done_tx.send(true);
        serve_result.context("control server failed")?;
        shutdown_result.context("runtime shutdown failed")
    });

    Ok(ControlServer {
        local_addr,
        advertised_addr: advertised,
        storage,
        kind: config.kind,
        runtime: runtime_arc,
        context,
        events,
        shutdown_tx,
        done_tx,
        task,
        mcp_gate,
        bootstrap_result,
    })
}

pub fn build_router(state: ControlServerState, webroot: Option<PathBuf>) -> Router {
    #[cfg(not(feature = "webroot"))]
    let _ = webroot;
    #[cfg(feature = "mcp")]
    let mcp_router = state.mcp_router.clone();
    #[allow(unused_mut)]
    let mut app = Router::new()
        .route("/health", get(health_handler))
        .route("/snapshot", get(snapshot_handler))
        .route("/rpc", post(rpc_handler))
        .route("/events", get(events_handler))
        .route("/events/wait", post(events_wait_handler));

    #[cfg(feature = "ws")]
    {
        app = app.route("/ws", get(ws_handler));
    }

    #[allow(unused_mut)]
    let mut app = app
        .with_state(state)
        .layer(middleware::from_fn(log_requests));

    #[cfg(feature = "webroot")]
    {
        app = app.layer(CorsLayer::permissive());
    }

    #[cfg(feature = "mcp")]
    {
        app = app.merge(mcp_router);
    }

    #[cfg(feature = "webroot")]
    if let Some(webroot) = webroot {
        app = app.fallback_service(
            ServeDir::new(webroot.clone())
                .not_found_service(ServeFile::new(webroot.join("index.html"))),
        );
    }

    app
}

async fn health_handler(State(state): State<ControlServerState>) -> Json<Value> {
    let mcp = state.mcp_status();
    Json(json!({
        "status": "ok",
        "service": "pesa-control",
        "version": env!("CARGO_PKG_VERSION"),
        "runtime_kind": state.runtime_kind().as_str(),
        "storage": state.storage_kind(),
        "data_dir": state.data_dir(),
        "control_url": state.control_url(),
        "event_cursor": state.events.cursor(),
        "events": state.events.capacity(),
        "mcp_enabled": mcp.enabled,
        "mcp_url": mcp.url,
        "mcp_profile": mcp.profile,
        "mcp_read_only": mcp.read_only,
    }))
}

async fn snapshot_handler(State(state): State<ControlServerState>) -> Response {
    match pesa_runtime::build_snapshot(&state.core_context, &state.events).await {
        Ok(snapshot) => Json(snapshot).into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({
                "error": {
                    "kind": "snapshot",
                    "message": err.to_string(),
                }
            })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
struct EventsQuery {
    cursor: Option<u64>,
}

async fn events_handler(
    State(state): State<ControlServerState>,
    Query(query): Query<EventsQuery>,
) -> Json<Value> {
    let events = state.events.history_since(query.cursor);
    Json(json!({
        "cursor": state.events.cursor(),
        "events": events,
    }))
}

#[derive(Deserialize)]
struct EventsWaitRequest {
    event: String,
    #[serde(default)]
    cursor: Option<u64>,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn events_wait_handler(
    State(state): State<ControlServerState>,
    Json(request): Json<EventsWaitRequest>,
) -> (StatusCode, Json<Value>) {
    let timeout = Duration::from_millis(request.timeout_ms.unwrap_or(30_000));
    match state
        .events
        .wait_for_event(&request.event, request.cursor, timeout)
        .await
    {
        Ok(event) => (StatusCode::OK, Json(json!(event))),
        Err(err) if err.to_string().starts_with("Timed out") => (
            StatusCode::REQUEST_TIMEOUT,
            Json(json!({
                "error": {
                    "kind": "timeout",
                    "message": err.to_string(),
                }
            })),
        ),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({
                "error": {
                    "kind": "event_bus",
                    "message": err.to_string(),
                }
            })),
        ),
    }
}

#[cfg(feature = "ws")]
#[derive(Deserialize)]
struct WsQuery {
    cursor: Option<u64>,
}

#[cfg(feature = "ws")]
enum WsSubscription {
    Live(broadcast::Receiver<RuntimeEvent>),
    Cursor(EventSubscription),
}

#[cfg(feature = "ws")]
async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<ControlServerState>,
    Query(query): Query<WsQuery>,
) -> Response {
    let subscription = match query.cursor {
        Some(cursor) => WsSubscription::Cursor(state.events.subscribe_from(Some(cursor))),
        None => WsSubscription::Live(state.events.subscribe_live()),
    };
    ws.on_upgrade(move |socket| handle_socket(socket, subscription))
}

#[cfg(feature = "ws")]
async fn handle_socket(socket: WebSocket, subscription: WsSubscription) {
    let (mut ws_sender, mut ws_receiver) = socket.split();

    let mut send_task = tokio::spawn(async move {
        match subscription {
            WsSubscription::Live(mut receiver) => {
                while let Ok(event) = receiver.recv().await {
                    if ws_sender
                        .send(Message::Text(event.envelope().to_string().into()))
                        .await
                        .is_err()
                    {
                        break;
                    }
                }
            }
            WsSubscription::Cursor(mut subscription) => {
                while let Ok(event) = subscription.next().await {
                    if ws_sender
                        .send(Message::Text(event.envelope().to_string().into()))
                        .await
                        .is_err()
                    {
                        break;
                    }
                }
            }
        }
    });

    let mut recv_task = tokio::spawn(async move {
        while let Some(Ok(Message::Text(text))) = ws_receiver.next().await {
            info!("Received from WebSocket: {}", text);
        }
    });

    tokio::select! {
        _ = (&mut send_task) => recv_task.abort(),
        _ = (&mut recv_task) => send_task.abort(),
    }
}

#[derive(Deserialize)]
struct RpcRequest {
    method: String,
    #[serde(default)]
    params: Option<Value>,
    #[serde(default)]
    id: Value,
}

fn rpc_error(code: i32, kind: &str, message: String, id: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "error": {
            "code": code,
            "message": message,
            "data": { "kind": kind },
        },
        "id": id,
    })
}

async fn rpc_handler(
    State(state): State<ControlServerState>,
    Json(payload): Json<RpcRequest>,
) -> (StatusCode, Json<Value>) {
    let params = payload.params.clone().unwrap_or(Value::Null);

    let response = if matches!(payload.method.as_str(), "reboot" | "shutdown") {
        let _ = state.shutdown_tx.send(true);
        json!({
            "jsonrpc": "2.0",
            "result": "shutdown initiated",
            "id": payload.id,
        })
    } else {
        match pesa_actions::dispatch(&state.core_context, &payload.method, params).await {
            Ok(result) => json!({
                "jsonrpc": "2.0",
                "result": result,
                "id": payload.id,
            }),
            Err(err) => {
                let (code, kind) = match &err {
                    pesa_actions::ActionError::UnknownAction(_) => (-32601, "unknown_action"),
                    pesa_actions::ActionError::InvalidArgs { .. } => (-32602, "invalid_args"),
                    pesa_actions::ActionError::Handler { .. } => (-32000, "handler"),
                    pesa_actions::ActionError::Serialization { .. } => (-32000, "serialization"),
                };
                rpc_error(code, kind, err.to_string(), payload.id)
            }
        }
    };

    (StatusCode::OK, Json(response))
}

async fn log_requests(mut req: Request<axum::body::Body>, next: middleware::Next) -> Response {
    let start = std::time::Instant::now();
    let method = req.method().clone();
    let uri = req.uri().clone();

    let mut rpc_method = None;

    if uri.path() == "/rpc" {
        let (parts, body) = req.into_parts();
        let bytes = axum::body::to_bytes(body, usize::MAX)
            .await
            .unwrap_or_default();

        if let Ok(json_body) = serde_json::from_slice::<Value>(&bytes)
            && let Some(method_name) = json_body["method"].as_str()
        {
            rpc_method = Some(method_name.to_string());
        }
        req = Request::from_parts(parts, axum::body::Body::from(bytes));
    }

    let response = next.run(req).await;

    let duration = start.elapsed();
    match rpc_method {
        Some(rpc_method) => info!(
            "{} {} ({}) -> {} ({:?})",
            method,
            uri,
            rpc_method,
            response.status(),
            duration
        ),
        None => info!(
            "{} {} -> {} ({:?})",
            method,
            uri,
            response.status(),
            duration
        ),
    }

    response
}

pub async fn wait_for_shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("failed to install signal handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }

    info!("Signal received, starting graceful shutdown");
}

pub async fn run_control_server(config: ControlServerConfig) -> anyhow::Result<()> {
    let mut server = start_control_server(config).await?;
    info!("listening on {}", server.local_addr());

    tokio::select! {
        result = server.wait() => return result,
        _ = wait_for_shutdown_signal() => {}
    }

    server.shutdown().await
}
