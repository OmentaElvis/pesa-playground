use pesa_core::{AppContext, AppEventManager, app::PesaApp, db, events::AppEvent, settings};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, Runtime, State, WindowEvent};
use tokio::sync::{Mutex, broadcast};

const WEBSOCKET_CHANNEL_CAPACITY: usize = 100;

#[tauri::command]
async fn close_splashscreen(window: tauri::Window) {
    // Close splashscreen
    if let Some(splashscreen) = window.get_webview_window("splashscreen") {
        splashscreen.close().unwrap();
    }
    // Show main window
    window.get_webview_window("main").unwrap().show().unwrap();
}

pub struct TauriEventManager<R: Runtime> {
    pub app_handle: tauri::AppHandle<R>,
    pub sender: broadcast::Sender<serde_json::Value>,
}

impl<R: Runtime> AppEventManager for TauriEventManager<R> {
    fn emit(&self, event: &AppEvent) -> anyhow::Result<()> {
        // Emit to Tauri frontend
        self.app_handle.emit(event.name(), event.payload()?)?;
        // Broadcast the full envelope internally
        let _ = self.sender.send(event.envelope()?);
        Ok(())
    }
}

// Define the Tauri application state
pub struct TauriAppState {
    pub app: Arc<Mutex<PesaApp>>,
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
            let db_path = app_dir.join("database.sqlite");
            let settings_path = app_dir.join("settings.json");

            tauri::async_runtime::block_on(async move {
                let mut db = db::Database::new(&db_path)
                    .await
                    .expect("Failed to initialize database");

                match db.init().await {
                    Ok(Some(backup_path)) => {
                        eprintln!("WARNING: Database was incompatible and has been reset. Old data backed up to: {:?}", backup_path);
                    }
                    Ok(None) => {}
                    Err(err) => {
                        eprintln!("Database error: {:?}", err);
                    }
                }

                let settings_manager = settings::SettingsManager::new(settings_path).await.unwrap();

                let (event_sender, _event_receiver) =
                    broadcast::channel(WEBSOCKET_CHANNEL_CAPACITY);
                let event_manager = Arc::new(TauriEventManager {
                    app_handle: handle.clone(),
                    sender: event_sender.clone(),
                });

                let pesa_app =
                    PesaApp::new(db.conn.clone(), settings_manager, event_manager, &app_dir)
                        .await
                        .expect("Failed to create PesaApp");

                let context_clone = pesa_app.context.clone();
                let app_arc = Arc::new(Mutex::new(pesa_app));

                // Manage the combined state
                app.manage(TauriAppState {
                    app: app_arc,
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
                let app = state.app.clone();

                // Prevent the window from closing immediately
                api.prevent_close();

                tauri::async_runtime::spawn(async move {
                    println!("Shutting down PesaApp...");
                    let mut app_guard = app.lock().await;
                    if let Err(e) = app_guard.shutdown().await {
                        eprintln!("Error during PesaApp shutdown: {:?}", e);
                    }
                    println!("PesaApp shutdown complete.");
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
