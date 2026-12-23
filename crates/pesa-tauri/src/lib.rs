use pesa_axum::mcp::{McpHostConfig, McpOptions, McpStatus};
use pesa_axum::{ControlServer, ControlServerConfig, start_control_server};
use pesa_core::AppContext;
use pesa_runtime::{RuntimeConfig, RuntimeEventBus, RuntimeKind, SharedRuntime, default_data_dir};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};

#[tauri::command]
async fn close_splashscreen(window: tauri::Window) {
    // Close splashscreen
    if let Some(splashscreen) = window.get_webview_window("splashscreen") {
        splashscreen.close().unwrap();
    }
    // Show main window
    window.get_webview_window("main").unwrap().show().unwrap();
}

// Define the Tauri application state
pub struct TauriAppState {
    pub runtime: SharedRuntime,
    pub context: Arc<AppContext>,
    pub events: Arc<RuntimeEventBus>,
    pub control: Arc<tokio::sync::Mutex<Option<ControlServer>>>,
}

#[tauri::command]
async fn action(
    action: String,
    params: Option<serde_json::Value>,
    state: State<'_, TauriAppState>,
) -> Result<serde_json::Value, String> {
    pesa_actions::dispatch(
        state.context.as_ref(),
        &action,
        params.unwrap_or(serde_json::Value::Null),
    )
    .await
    .map_err(|err| err.to_string())
}

#[tauri::command]
async fn reboot(app_handle: AppHandle) {
    app_handle.restart();
}

#[tauri::command]
async fn runtime_snapshot(
    state: State<'_, TauriAppState>,
) -> Result<pesa_runtime::RuntimeSnapshot, String> {
    pesa_runtime::build_snapshot(&state.context, &state.events)
        .await
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn runtime_events_since(cursor: Option<u64>, state: State<'_, TauriAppState>) -> serde_json::Value {
    serde_json::json!({
        "cursor": state.events.cursor(),
        "events": state.events.history_since(cursor),
    })
}

#[tauri::command]
async fn mcp_status(state: State<'_, TauriAppState>) -> Result<McpStatus, String> {
    let enabled = state.context.settings.get().await.mcp_enabled;
    let control = state.control.lock().await;
    let server = control
        .as_ref()
        .ok_or_else(|| "Pesa Playground control server is not running".to_string())?;
    server.mcp_gate().set_enabled(enabled);
    Ok(server.mcp_status())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .setup(|app| {
            let handle = app.handle().clone();
            let data_dir = default_data_dir();

            tauri::async_runtime::block_on(async move {
                let mut config = ControlServerConfig {
                    runtime: RuntimeConfig::file(data_dir),
                    kind: RuntimeKind::Desktop,
                    host: "127.0.0.1".to_string(),
                    port: 3737,
                    webroot: None,
                    mcp: McpHostConfig::follow_settings(McpOptions::default()),
                };
                let server = match start_control_server(config.clone()).await {
                    Ok(server) => server,
                    Err(_) => {
                        config.port = 0;
                        start_control_server(config)
                            .await
                            .expect("Failed to start Pesa Playground runtime")
                    }
                };

                let runtime = server.runtime();
                let context_clone = server.context();
                let events = server.events().clone();
                let mut done_rx = server.done_receiver();
                let control = Arc::new(tokio::sync::Mutex::new(Some(server)));

                let event_handle = handle.clone();
                let forward_events = events.clone();
                tauri::async_runtime::spawn(async move {
                    let mut receiver = forward_events.subscribe_live();
                    loop {
                        match receiver.recv().await {
                            Ok(event) => {
                                if let Err(err) =
                                    event_handle.emit("runtime_event", event.envelope())
                                {
                                    eprintln!(
                                        "Failed to forward runtime event '{}': {:?}",
                                        event.event, err
                                    );
                                }
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                                eprintln!("Runtime event listener lagged by {skipped} events");
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                        }
                    }
                });

                let exit_handle = handle.clone();
                tauri::async_runtime::spawn(async move {
                    loop {
                        if *done_rx.borrow() {
                            break;
                        }
                        if done_rx.changed().await.is_err() {
                            break;
                        }
                    }
                    exit_handle.exit(0);
                });

                // Manage the combined state
                app.manage(TauriAppState {
                    runtime,
                    context: context_clone,
                    events,
                    control,
                });
            });

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() != "main" {
                    return;
                }
                let app_handle = window.app_handle().clone();
                let state = app_handle.state::<TauriAppState>();
                let runtime = state.runtime.clone();
                let control = state.control.clone();

                // Prevent the window from closing immediately
                api.prevent_close();

                tauri::async_runtime::spawn(async move {
                    println!("Shutting down Pesa Playground runtime...");
                    let server = control.lock().await.take();
                    if let Some(mut server) = server {
                        if let Err(e) = server.shutdown().await {
                            eprintln!("Error during Pesa Playground runtime shutdown: {:?}", e);
                            let mut runtime_guard = runtime.lock().await;
                            let _ = runtime_guard.shutdown().await;
                        }
                    } else {
                        let mut runtime_guard = runtime.lock().await;
                        if let Err(e) = runtime_guard.shutdown().await {
                            eprintln!("Error during Pesa Playground runtime shutdown: {:?}", e);
                        }
                    }
                    println!("Pesa Playground runtime shutdown complete.");
                    app_handle.exit(0);
                });
            }
        })
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            close_splashscreen,
            reboot,
            action,
            mcp_status,
            runtime_snapshot,
            runtime_events_since
        ]);

    app.run(tauri::generate_context!())
        .expect("error while running tauri application");
}
