use axum::extract::{
    State,
    ws::{Message, WebSocket, WebSocketUpgrade},
};
use axum::routing::{get, post};
use axum::{
    Router,
    http::Request,
    middleware::{self, Next},
    response::Response,
};
use clap::Parser;
use futures_util::SinkExt;
use futures_util::stream::StreamExt;
use log::{error, info};
use pesa_core::{AppContext, AppEventManager, app::PesaApp, events::AppEvent};
use serde::Deserialize;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::{Mutex, broadcast};
use tower_http::cors::CorsLayer;
use tower_http::services::{ServeDir, ServeFile};

const TAURI_APP_ID: &str = "net.omenta.pesaplayground";
const WEBSOCKET_CHANNEL_CAPACITY: usize = 100;

pub struct AxumEventManager {
    sender: broadcast::Sender<serde_json::Value>,
}

impl AppEventManager for AxumEventManager {
    fn emit(&self, event: &AppEvent) -> anyhow::Result<()> {
        let _ = self.sender.send(event.envelope()?);
        Ok(())
    }
}

// AxumAppState will hold the core context and the Axum-specific event manager
#[derive(Clone)]
pub struct AxumAppState {
    #[allow(dead_code)]
    app: Arc<tokio::sync::Mutex<PesaApp>>,
    pub core_context: Arc<AppContext>,
    pub event_manager: Arc<AxumEventManager>,
}

async fn ws_handler(ws: WebSocketUpgrade, State(state): State<AxumAppState>) -> Response {
    ws.on_upgrade(|socket| handle_socket(socket, state.event_manager))
}

async fn handle_socket(socket: WebSocket, event_manager: Arc<AxumEventManager>) {
    let mut receiver = event_manager.sender.subscribe();

    // Split the WebSocket into sender and receiver halves
    let (mut ws_sender, mut ws_receiver) = socket.split();

    // Task to send events from the broadcast channel to the WebSocket client
    let mut send_task = tokio::spawn(async move {
        while let Ok(msg) = receiver.recv().await {
            if ws_sender
                .send(Message::Text(msg.to_string()))
                .await
                .is_err()
            {
                break;
            }
        }
    });

    // Task to receive messages from the WebSocket client (e.g., pings, close messages)
    let mut recv_task = tokio::spawn(async move {
        while let Some(Ok(Message::Text(text))) = ws_receiver.next().await {
            // Optionally handle incoming messages from the client
            info!("Received from WebSocket: {}", text);
        }
    });

    // If either task completes, abort the other
    tokio::select! {
        _ = (&mut send_task) => recv_task.abort(),
        _ = (&mut recv_task) => send_task.abort(),
    }
}

#[derive(Deserialize)]
struct RpcRequest {
    method: String,
    #[serde(default)]
    params: Option<serde_json::Value>,
    #[serde(default)]
    id: serde_json::Value,
}

async fn rpc_handler(
    State(state): State<AxumAppState>,
    axum::Json(payload): axum::Json<RpcRequest>,
) -> (axum::http::StatusCode, axum::Json<serde_json::Value>) {
    let params_val = payload.params.clone().unwrap_or(serde_json::Value::Null);

    let response = if payload.method == "reboot" {
        let app = state.app.clone();
        tokio::spawn(async move {
            // We lock and shutdown in a separate task
            // to allow the RPC response to be sent before the server exits.
            let mut app_guard = app.lock().await;
            if let Err(e) = app_guard.shutdown().await {
                error!("Error during graceful shutdown via reboot: {:?}", e);
            }
        });
        serde_json::json!({"jsonrpc": "2.0", "result": "reboot initiated", "id": payload.id})
    } else {
        match pesa_actions::dispatch(&state.core_context, &payload.method, params_val).await {
            Ok(result) => serde_json::json!({
                "jsonrpc": "2.0",
                "result": result,
                "id": payload.id,
            }),
            Err(err) => {
                let code = match &err {
                    pesa_actions::ActionError::UnknownAction(_) => -32601,
                    pesa_actions::ActionError::InvalidArgs { .. } => -32602,
                    pesa_actions::ActionError::Handler { .. }
                    | pesa_actions::ActionError::Serialization { .. } => -32000,
                };
                serde_json::json!({
                    "jsonrpc": "2.0",
                    "error": {"code": code, "message": err.to_string()},
                    "id": payload.id,
                })
            }
        }
    };

    (axum::http::StatusCode::OK, axum::Json(response))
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
}

async fn log_requests(mut req: Request<axum::body::Body>, next: Next) -> Response {
    let start = std::time::Instant::now();
    let method = req.method().clone();
    let uri = req.uri().clone();

    let mut rpc_method = None;

    if uri.path() == "/rpc" {
        let (parts, body) = req.into_parts();
        let bytes = axum::body::to_bytes(body, usize::MAX)
            .await
            .unwrap_or_default();

        if let Ok(json_body) = serde_json::from_slice::<serde_json::Value>(&bytes)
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

async fn shutdown_signal(app: Arc<Mutex<PesaApp>>) {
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
    app.lock().await.shutdown().await.unwrap();
}

#[tokio::main]
async fn main() {
    unsafe {
        std::env::set_var("RUST_LOG", "info,sqlx=warn");
    }
    env_logger::init();

    let cli_args = CliArgs::parse();

    let data_dir = if let Some(mut dir) = dirs::data_dir() {
        dir.push(TAURI_APP_ID);
        dir
    } else {
        PathBuf::from(".")
    };

    if !data_dir.exists()
        && let Err(e) = std::fs::create_dir_all(&data_dir)
    {
        error!("Failed to create data directory: {}", e);
        // In a real app, you might want to handle this more gracefully
        panic!("Failed to create data directory: {}", e);
    }

    let db_path = data_dir.join("database.sqlite");

    let mut db = pesa_core::db::Database::new(&db_path)
        .await
        .expect("Failed to initialize database");

    match db.init().await {
        Ok(Some(backup_path)) => {
            info!(
                "Database was incompatible and has been reset. Old data backed up to: {:?}",
                backup_path
            );
        }
        Ok(None) => {}
        Err(err) => {
            error!("Database error: {:?}", err);
        }
    }

    let (event_sender, _event_receiver) = broadcast::channel(WEBSOCKET_CHANNEL_CAPACITY);
    let axum_event_manager = Arc::new(AxumEventManager {
        sender: event_sender.clone(),
    });

    let settings_path = data_dir.join("settings.json");
    let settings_manager = pesa_core::settings::SettingsManager::new(settings_path)
        .await
        .expect("failed to init settings");

    let pesa_app = PesaApp::new(
        db.conn.clone(),
        settings_manager,
        axum_event_manager.clone(),
        &data_dir,
    )
    .await
    .expect("Failed to create PesaApp");

    let app_arc = Arc::new(Mutex::new(pesa_app));
    let context_clone = app_arc.lock().await.context.clone();

    let app_state = AxumAppState {
        app: app_arc.clone(),
        core_context: context_clone,
        event_manager: axum_event_manager,
    };

    let app = Router::new()
        .route("/rpc", post(rpc_handler))
        .route("/ws", get(ws_handler))
        .with_state(app_state)
        .fallback_service(
            ServeDir::new(cli_args.webroot.clone())
                .not_found_service(ServeFile::new(cli_args.webroot.join("index.html"))),
        )
        .layer(middleware::from_fn(log_requests))
        .layer(CorsLayer::permissive());

    let addr_str = format!("{}:{}", cli_args.address, cli_args.port);
    let addr: SocketAddr = addr_str.parse().expect("Invalid address format");
    info!("listening on {}", addr);
    axum::serve(
        tokio::net::TcpListener::bind(addr).await.unwrap(),
        app.into_make_service(),
    )
    .with_graceful_shutdown(shutdown_signal(app_arc))
    .await
    .unwrap();
}
