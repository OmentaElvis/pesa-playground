use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use futures_util::StreamExt;
use pesa_runtime::{Runtime, RuntimeConfig};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio_tungstenite::tungstenite::Message;

use crate::client::ControlClient;
use crate::error::CliError;

#[derive(Debug, Clone)]
pub enum StorageSelection {
    Memory,
    File(PathBuf),
}

impl StorageSelection {
    pub fn runtime_config(&self) -> RuntimeConfig {
        match self {
            Self::Memory => RuntimeConfig::memory(),
            Self::File(path) => RuntimeConfig::file(path.clone()),
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Self::Memory => "memory",
            Self::File(_) => "file",
        }
    }

    pub fn data_dir(&self) -> Option<String> {
        match self {
            Self::Memory => None,
            Self::File(path) => Some(path.to_string_lossy().to_string()),
        }
    }
}

pub enum RuntimeConnection {
    Remote(ControlClient),
    Local {
        runtime: Runtime,
        storage: StorageSelection,
    },
    Spawned {
        client: ControlClient,
        child: Option<Child>,
    },
}

impl RuntimeConnection {
    pub fn remote(url: &str) -> Self {
        Self::Remote(ControlClient::new(url))
    }

    pub async fn local(storage: StorageSelection) -> Result<Self, CliError> {
        let runtime = Runtime::start(storage.runtime_config())
            .await
            .map_err(|err| CliError::Runtime(format!("failed to start embedded runtime: {err}")))?;
        Ok(Self::Local { runtime, storage })
    }

    pub async fn spawn(storage: StorageSelection) -> Result<Self, CliError> {
        let exe = std::env::current_exe()
            .map_err(|err| CliError::Runtime(format!("failed to resolve current executable: {err}")))?;
        let mut command = Command::new(exe);
        command
            .arg("serve")
            .arg("--host")
            .arg("127.0.0.1")
            .arg("--port")
            .arg("0")
            .arg("--json")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .env_remove("PESA_CONTROL_URL");

        match &storage {
            StorageSelection::Memory => {
                command.arg("--memory");
            }
            StorageSelection::File(path) => {
                command.arg("--data-dir").arg(path);
            }
        }

        let mut child = command
            .spawn()
            .map_err(|err| CliError::Runtime(format!("failed to spawn pesa serve: {err}")))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| CliError::Runtime("spawned server has no stdout".to_string()))?;
        let mut reader = BufReader::new(stdout);

        let mut line = String::new();
        let read_result = tokio::time::timeout(Duration::from_secs(60), async {
            reader.read_line(&mut line).await
        })
        .await;

        match read_result {
            Ok(Ok(count)) if count > 0 => {}
            Ok(Ok(_)) => {
                let _ = child.start_kill();
                return Err(CliError::Runtime(
                    "spawned server exited before reporting readiness".to_string(),
                ));
            }
            Ok(Err(err)) => {
                let _ = child.start_kill();
                return Err(CliError::Runtime(format!(
                    "failed to read readiness from spawned server: {err}"
                )));
            }
            Err(_) => {
                let _ = child.start_kill();
                return Err(CliError::Timeout(
                    "timed out waiting for spawned server readiness".to_string(),
                ));
            }
        }

        let ready: Value = serde_json::from_str(line.trim()).map_err(|err| {
            CliError::Runtime(format!(
                "invalid readiness output from spawned server: {err}: {}",
                line.trim()
            ))
        })?;
        let url = ready
            .get("url")
            .and_then(Value::as_str)
            .ok_or_else(|| CliError::Runtime("spawned readiness did not include url".to_string()))?;
        let client = ControlClient::new(url);

        tokio::spawn(async move {
            let mut line = String::new();
            while reader.read_line(&mut line).await.unwrap_or(0) > 0 {
                line.clear();
            }
        });

        Ok(Self::Spawned {
            client,
            child: Some(child),
        })
    }

    pub async fn call(&self, action: &str, params: Value) -> Result<Value, CliError> {
        match self {
            Self::Remote(client) => client.call(action, params).await,
            Self::Local { runtime, .. } => runtime.dispatch(action, params).await.map_err(CliError::from),
            Self::Spawned { client, .. } => client.call(action, params).await,
        }
    }

    pub async fn health(&self) -> Result<Value, CliError> {
        match self {
            Self::Remote(client) => client.health().await,
            Self::Local { runtime, storage } => Ok(json!({
                "status": "ok",
                "service": "pesa-control",
                "version": env!("CARGO_PKG_VERSION"),
                "runtime_kind": "embedded",
                "storage": storage.kind(),
                "data_dir": storage.data_dir(),
                "event_cursor": runtime.events().cursor(),
            })),
            Self::Spawned { client, .. } => client.health().await,
        }
    }

    pub async fn events_since(&self, cursor: Option<u64>) -> Result<Value, CliError> {
        match self {
            Self::Remote(client) => client.events_since(cursor).await,
            Self::Local { runtime, .. } => Ok(json!({
                "cursor": runtime.events().cursor(),
                "events": runtime.events().history_since(cursor),
            })),
            Self::Spawned { client, .. } => client.events_since(cursor).await,
        }
    }

    pub async fn wait_for_event(
        &self,
        event: &str,
        cursor: Option<u64>,
        timeout: Duration,
    ) -> Result<Value, CliError> {
        match self {
            Self::Remote(client) => client.wait_for_event(event, cursor, timeout).await,
            Self::Local { runtime, .. } => {
                let runtime_event = runtime
                    .events()
                    .wait_for_event(event, cursor, timeout)
                    .await
                    .map_err(|err| {
                        if err.to_string().starts_with("Timed out") {
                            CliError::Timeout(err.to_string())
                        } else {
                            CliError::Runtime(err.to_string())
                        }
                    })?;
                serde_json::to_value(runtime_event)
                    .map_err(|err| CliError::Serialization(err.to_string()))
            }
            Self::Spawned { client, .. } => client.wait_for_event(event, cursor, timeout).await,
        }
    }

    pub async fn cursor(&self) -> Result<u64, CliError> {
        match self {
            Self::Remote(client) => {
                let health = client.health().await?;
                Ok(health.get("event_cursor").and_then(Value::as_u64).unwrap_or(0))
            }
            Self::Local { runtime, .. } => Ok(runtime.events().cursor()),
            Self::Spawned { client, .. } => {
                let health = client.health().await?;
                Ok(health.get("event_cursor").and_then(Value::as_u64).unwrap_or(0))
            }
        }
    }

    pub async fn tail_events<F>(
        &self,
        cursor: Option<u64>,
        max_events: Option<usize>,
        timeout: Option<Duration>,
        mut on_event: F,
    ) -> Result<(), CliError>
    where
        F: FnMut(&Value) + Send,
    {
        if max_events == Some(0) {
            return Ok(());
        }

        let future = self.tail_events_inner(cursor, max_events, &mut on_event);
        match timeout {
            Some(duration) => tokio::time::timeout(duration, future)
                .await
                .map_err(|_| CliError::Timeout("timed out waiting for events".to_string()))?,
            None => future.await,
        }
    }

    async fn tail_events_inner<F>(
        &self,
        cursor: Option<u64>,
        max_events: Option<usize>,
        on_event: &mut F,
    ) -> Result<(), CliError>
    where
        F: FnMut(&Value),
    {
        match self {
            Self::Remote(client) => {
                tail_remote(client, cursor, max_events, on_event).await
            }
            Self::Local { runtime, .. } => {
                let start = cursor.unwrap_or_else(|| runtime.events().cursor());
                let mut subscription = runtime.events().subscribe_from(Some(start));
                let mut count = 0usize;
                while let Ok(runtime_event) = subscription.next().await {
                    let value = serde_json::to_value(runtime_event)
                        .map_err(|err| CliError::Serialization(err.to_string()))?;
                    on_event(&value);
                    count += 1;
                    if max_events.is_some_and(|max| count >= max) {
                        break;
                    }
                }
                Ok(())
            }
            Self::Spawned { client, .. } => {
                tail_remote(client, cursor, max_events, on_event).await
            }
        }
    }

    pub async fn shutdown(&mut self) -> Result<(), CliError> {
        match self {
            Self::Remote(_) => Ok(()),
            Self::Local { runtime, .. } => runtime
                .shutdown()
                .await
                .map_err(|err| CliError::Runtime(format!("runtime shutdown failed: {err}"))),
            Self::Spawned { client, child } => {
                let _ = client.request_shutdown().await;
                if let Some(mut child) = child.take() {
                    match tokio::time::timeout(Duration::from_secs(10), child.wait()).await {
                        Ok(Ok(_)) => Ok(()),
                        Ok(Err(err)) => Err(CliError::Runtime(format!(
                            "failed waiting for spawned server: {err}"
                        ))),
                        Err(_) => {
                            let _ = child.start_kill();
                            let _ = child.wait().await;
                            Err(CliError::Timeout(
                                "spawned server did not shut down cleanly".to_string(),
                            ))
                        }
                    }
                } else {
                    Ok(())
                }
            }
        }
    }
}

async fn tail_remote<F>(
    client: &ControlClient,
    cursor: Option<u64>,
    max_events: Option<usize>,
    on_event: &mut F,
) -> Result<(), CliError>
where
    F: FnMut(&Value),
{
    let mut url = format!("{}/ws", client.websocket_base_url());
    if let Some(cursor) = cursor {
        url.push_str(&format!("?cursor={cursor}"));
    }

    let (mut stream, _) = tokio_tungstenite::connect_async(&url)
        .await
        .map_err(|err| CliError::Transport(format!("failed to connect event stream {url}: {err}")))?;

    let mut count = 0usize;
    while let Some(message) = stream.next().await {
        let message = message
            .map_err(|err| CliError::Transport(format!("event stream error: {err}")))?;
        match message {
            Message::Text(text) => {
                let value: Value = serde_json::from_str(text.as_str()).map_err(|err| {
                    CliError::Serialization(format!("invalid event payload: {err}"))
                })?;
                on_event(&value);
                count += 1;
                if max_events.is_some_and(|max| count >= max) {
                    break;
                }
            }
            Message::Close(_) => break,
            _ => {}
        }
    }

    Ok(())
}
