use std::sync::Arc;
use std::time::Duration;

use pesa_actions::ActionError;
use pesa_core::AppContext;
use pesa_runtime::{ControlClient, ControlError, RuntimeEvent, RuntimeEventBus};
use serde_json::{Value, json};

#[derive(Debug, Clone)]
pub struct McpRuntimeInfo {
    pub runtime_kind: String,
    pub storage: String,
    pub data_dir: Option<String>,
    pub control_url: String,
}

impl McpRuntimeInfo {
    pub fn new(
        runtime_kind: impl Into<String>,
        storage: impl Into<String>,
        data_dir: Option<String>,
        control_url: impl Into<String>,
    ) -> Self {
        Self {
            runtime_kind: runtime_kind.into(),
            storage: storage.into(),
            data_dir,
            control_url: control_url.into(),
        }
    }
}

#[derive(Clone)]
pub struct RuntimeBackend {
    context: Arc<AppContext>,
    events: Arc<RuntimeEventBus>,
    info: Arc<McpRuntimeInfo>,
}

impl RuntimeBackend {
    pub fn new(
        context: Arc<AppContext>,
        events: Arc<RuntimeEventBus>,
        info: McpRuntimeInfo,
    ) -> Self {
        Self {
            context,
            events,
            info: Arc::new(info),
        }
    }
}

#[derive(Clone)]
pub struct RemoteBackend {
    client: ControlClient,
}

impl RemoteBackend {
    pub fn new(client: ControlClient) -> Self {
        Self { client }
    }
}

#[derive(Clone)]
pub enum McpBackend {
    Runtime(RuntimeBackend),
    Remote(RemoteBackend),
}

fn map_action_error(err: ActionError) -> ControlError {
    match err {
        ActionError::UnknownAction(message) => ControlError::UnknownAction(message),
        ActionError::InvalidArgs { action, message } => ControlError::InvalidArgs(format!(
            "invalid arguments for action '{action}': {message}"
        )),
        ActionError::Handler { action, source } => ControlError::Handler {
            action,
            message: source.to_string(),
        },
        ActionError::Serialization { action, message } => ControlError::Serialization(format!(
            "failed to serialize result of action '{action}': {message}"
        )),
    }
}

impl McpBackend {
    pub fn runtime(
        context: Arc<AppContext>,
        events: Arc<RuntimeEventBus>,
        info: McpRuntimeInfo,
    ) -> Self {
        Self::Runtime(RuntimeBackend::new(context, events, info))
    }

    pub fn remote(client: ControlClient) -> Self {
        Self::Remote(RemoteBackend::new(client))
    }

    pub async fn health(&self) -> Result<Value, ControlError> {
        match self {
            Self::Runtime(backend) => Ok(json!({
                "status": "ok",
                "service": "pesa-control",
                "version": env!("CARGO_PKG_VERSION"),
                "runtime_kind": backend.info.runtime_kind,
                "storage": backend.info.storage,
                "data_dir": backend.info.data_dir,
                "control_url": backend.info.control_url,
                "event_cursor": backend.events.cursor(),
                "events": backend.events.capacity(),
            })),
            Self::Remote(backend) => backend.client.health().await,
        }
    }

    pub async fn call(&self, action: &str, params: Value) -> Result<Value, ControlError> {
        match self {
            Self::Runtime(backend) => {
                pesa_actions::dispatch(backend.context.as_ref(), action, params)
                    .await
                    .map_err(map_action_error)
            }
            Self::Remote(backend) => backend.client.call(action, params).await,
        }
    }

    pub async fn events_since(&self, cursor: Option<u64>) -> Result<Value, ControlError> {
        match self {
            Self::Runtime(backend) => Ok(json!({
                "cursor": backend.events.cursor(),
                "events": backend.events.history_since(cursor),
            })),
            Self::Remote(backend) => backend.client.events_since(cursor).await,
        }
    }

    pub async fn wait_for_event(
        &self,
        event: &str,
        cursor: Option<u64>,
        timeout: Duration,
    ) -> Result<Value, ControlError> {
        match self {
            Self::Runtime(backend) => {
                let runtime_event = backend
                    .events
                    .wait_for_event(event, cursor, timeout)
                    .await
                    .map_err(|err| {
                        if err.to_string().starts_with("Timed out") {
                            ControlError::Timeout(err.to_string())
                        } else {
                            ControlError::Runtime(err.to_string())
                        }
                    })?;
                runtime_event_to_value(runtime_event)
            }
            Self::Remote(backend) => backend.client.wait_for_event(event, cursor, timeout).await,
        }
    }

    pub async fn event_history(
        &self,
        cursor: Option<u64>,
    ) -> Result<(u64, Vec<Value>), ControlError> {
        let value = self.events_since(cursor).await?;
        let current = value.get("cursor").and_then(Value::as_u64).unwrap_or(0);
        let events = value
            .get("events")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        Ok((current, events))
    }
}

fn runtime_event_to_value(event: RuntimeEvent) -> Result<Value, ControlError> {
    serde_json::to_value(event).map_err(|err| ControlError::Serialization(err.to_string()))
}
