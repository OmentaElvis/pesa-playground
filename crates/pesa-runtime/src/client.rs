use std::fmt;
use std::path::Path;
use std::time::Duration;

use futures_util::StreamExt;
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

use crate::discovery::{
    RuntimeDescriptor, read_runtime_descriptor, remove_runtime_descriptor_if_matches,
    runtime_descriptor_path,
};

#[derive(Debug, Clone)]
pub enum ControlError {
    UnknownAction(String),
    InvalidArgs(String),
    Timeout(String),
    Transport(String),
    Handler { action: String, message: String },
    Serialization(String),
    Runtime(String),
}

impl fmt::Display for ControlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownAction(message) => write!(f, "{message}"),
            Self::InvalidArgs(message) => write!(f, "{message}"),
            Self::Timeout(message) => write!(f, "{message}"),
            Self::Transport(message) => write!(f, "{message}"),
            Self::Handler { action, message } if action.is_empty() => write!(f, "{message}"),
            Self::Handler { action, message } => write!(f, "action '{action}' failed: {message}"),
            Self::Serialization(message) => write!(f, "{message}"),
            Self::Runtime(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for ControlError {}

#[derive(Clone)]
pub struct ControlClient {
    base_url: String,
    http: reqwest::Client,
}

impl ControlClient {
    pub fn new(url: &str) -> Self {
        let mut base = url.trim().trim_end_matches('/').to_string();
        if !base.contains("://") {
            base = format!("http://{base}");
        }
        Self {
            base_url: base,
            http: reqwest::Client::new(),
        }
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub fn websocket_base_url(&self) -> String {
        if let Some(rest) = self.base_url.strip_prefix("https://") {
            format!("wss://{rest}")
        } else if let Some(rest) = self.base_url.strip_prefix("http://") {
            format!("ws://{rest}")
        } else {
            self.base_url.clone()
        }
    }

    async fn response_json(
        &self,
        response: reqwest::Response,
    ) -> Result<(reqwest::StatusCode, Value), ControlError> {
        let status = response.status();
        let text = response.text().await.map_err(|err| {
            if err.is_timeout() {
                ControlError::Timeout(format!("request timed out: {err}"))
            } else {
                ControlError::Transport(format!("failed to read response: {err}"))
            }
        })?;
        let value = serde_json::from_str(&text).map_err(|_| {
            let preview = text.chars().take(240).collect::<String>();
            ControlError::Transport(format!(
                "unexpected non-JSON response (HTTP {status}): {preview}"
            ))
        })?;
        Ok((status, value))
    }

    fn parse_error_body(&self, status: reqwest::StatusCode, body: &Value) -> ControlError {
        if let Some(error) = body.get("error") {
            let kind = error
                .pointer("/data/kind")
                .or_else(|| error.get("kind"))
                .and_then(Value::as_str)
                .unwrap_or("rpc_error");
            let message = error
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("unknown control server error")
                .to_string();
            return match kind {
                "unknown_action" => ControlError::UnknownAction(message),
                "invalid_args" => ControlError::InvalidArgs(message),
                "timeout" => ControlError::Timeout(message),
                "serialization" => ControlError::Serialization(message),
                "handler" => ControlError::Handler {
                    action: String::new(),
                    message,
                },
                _ => ControlError::Runtime(format!("HTTP {status}: {message}")),
            };
        }

        ControlError::Runtime(format!("HTTP {status}: {body}"))
    }

    async fn map_transport(
        &self,
        result: Result<reqwest::Response, reqwest::Error>,
    ) -> Result<reqwest::Response, ControlError> {
        result.map_err(|err| {
            if err.is_timeout() {
                ControlError::Timeout(format!("request to {} timed out: {err}", self.base_url))
            } else {
                ControlError::Transport(format!(
                    "failed to reach control server at {}: {err}",
                    self.base_url
                ))
            }
        })
    }

    pub async fn call(&self, action: &str, params: Value) -> Result<Value, ControlError> {
        let request = json!({
            "jsonrpc": "2.0",
            "method": action,
            "params": params,
            "id": 1,
        });
        let response = self
            .map_transport(
                self.http
                    .post(format!("{}/rpc", self.base_url))
                    .json(&request)
                    .send()
                    .await,
            )
            .await?;
        let (status, body) = self.response_json(response).await?;

        if let Some(error) = body.get("error") {
            return Err(self.parse_error_body(status, &json!({ "error": error })));
        }
        if !status.is_success() {
            return Err(self.parse_error_body(status, &body));
        }
        Ok(body.get("result").cloned().unwrap_or(Value::Null))
    }

    pub async fn health(&self) -> Result<Value, ControlError> {
        let response = self
            .map_transport(
                self.http
                    .get(format!("{}/health", self.base_url))
                    .timeout(Duration::from_secs(2))
                    .send()
                    .await,
            )
            .await?;
        let (status, body) = self.response_json(response).await?;
        if !status.is_success() {
            return Err(self.parse_error_body(status, &body));
        }
        Ok(body)
    }

    pub async fn events_since(&self, cursor: Option<u64>) -> Result<Value, ControlError> {
        let mut request = self.http.get(format!("{}/events", self.base_url));
        if let Some(cursor) = cursor {
            request = request.query(&[("cursor", cursor)]);
        }
        let response = self.map_transport(request.send().await).await?;
        let (status, body) = self.response_json(response).await?;
        if !status.is_success() {
            return Err(self.parse_error_body(status, &body));
        }
        Ok(body)
    }

    pub async fn wait_for_event(
        &self,
        event: &str,
        cursor: Option<u64>,
        timeout: Duration,
    ) -> Result<Value, ControlError> {
        let timeout_ms = timeout.as_millis().min(u64::MAX as u128) as u64;
        let request = json!({
            "event": event,
            "cursor": cursor,
            "timeout_ms": timeout_ms,
        });
        let response = self
            .map_transport(
                self.http
                    .post(format!("{}/events/wait", self.base_url))
                    .timeout(timeout + Duration::from_secs(5))
                    .json(&request)
                    .send()
                    .await,
            )
            .await?;
        let (status, body) = self.response_json(response).await?;
        if !status.is_success() {
            return Err(self.parse_error_body(status, &body));
        }
        Ok(body)
    }

    pub async fn tail_events<F>(
        &self,
        cursor: Option<u64>,
        max_events: Option<usize>,
        mut on_event: F,
    ) -> Result<(), ControlError>
    where
        F: FnMut(&Value),
    {
        let mut url = format!("{}/ws", self.websocket_base_url());
        if let Some(cursor) = cursor {
            url.push_str(&format!("?cursor={cursor}"));
        }

        let (mut stream, _) = tokio_tungstenite::connect_async(&url)
            .await
            .map_err(|err| {
                ControlError::Transport(format!("failed to connect event stream {url}: {err}"))
            })?;

        let mut count = 0usize;
        while let Some(message) = stream.next().await {
            let message = message
                .map_err(|err| ControlError::Transport(format!("event stream error: {err}")))?;
            match message {
                Message::Text(text) => {
                    let value: Value = serde_json::from_str(text.as_str()).map_err(|err| {
                        ControlError::Serialization(format!("invalid event payload: {err}"))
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

    pub async fn request_shutdown(&self) -> Result<Value, ControlError> {
        self.call("shutdown", Value::Null).await
    }
}

/// Return a healthy discovered runtime for the data directory, cleaning stale
/// descriptors as a side effect.
pub async fn discover_active_runtime(data_dir: &Path) -> Option<RuntimeDescriptor> {
    let descriptor = match read_runtime_descriptor(data_dir) {
        Ok(descriptor) => descriptor,
        Err(_) => {
            let _ = std::fs::remove_file(runtime_descriptor_path(data_dir));
            None
        }
    }?;

    let client = ControlClient::new(&descriptor.url);
    if client.health().await.is_ok() {
        return Some(descriptor);
    }

    let _ = remove_runtime_descriptor_if_matches(data_dir, &descriptor.url, descriptor.pid);
    None
}
