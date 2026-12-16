use pesa_core::AppContext;
use pesa_runtime::{Runtime, RuntimeConfig, SharedRuntime};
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .setup(|app| {
            let handle = app.handle().clone();
            let app_dir = handle.path().app_data_dir().expect("failed to get app dir");

            tauri::async_runtime::block_on(async move {
                let runtime = Runtime::start(RuntimeConfig::file(app_dir))
                    .await
                    .expect("Failed to start Pesa runtime");

                let context_clone = runtime.context().clone();
                let events = runtime.events().clone();
                let runtime_arc: SharedRuntime = Arc::new(tokio::sync::Mutex::new(runtime));

                let event_handle = handle.clone();
                tauri::async_runtime::spawn(async move {
                    let mut receiver = events.subscribe_live();
                    loop {
                        match receiver.recv().await {
                            Ok(event) => {
                                if let Err(err) =
                                    event_handle.emit(&event.event, event.payload.clone())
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

                // Manage the combined state
                app.manage(TauriAppState {
                    runtime: runtime_arc,
                    context: context_clone,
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

                // Prevent the window from closing immediately
                api.prevent_close();

                tauri::async_runtime::spawn(async move {
                    println!("Shutting down Pesa runtime...");
                    let mut runtime_guard = runtime.lock().await;
                    if let Err(e) = runtime_guard.shutdown().await {
                        eprintln!("Error during Pesa runtime shutdown: {:?}", e);
                    }
                    println!("Pesa runtime shutdown complete.");
                    app_handle.exit(0);
                });
            }
        })
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            close_splashscreen,
            reboot,
            action
        ]);

    app.run(tauri::generate_context!())
        .expect("error while running tauri application");
}
