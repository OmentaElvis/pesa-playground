use std::time::Duration;

use serde_json::{Value, json};

use crate::error::CliError;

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
    ) -> Result<(reqwest::StatusCode, Value), CliError> {
        let status = response.status();
        let text = response.text().await.map_err(|err| {
            if err.is_timeout() {
                CliError::Timeout(format!("request timed out: {err}"))
            } else {
                CliError::Transport(format!("failed to read response: {err}"))
            }
        })?;
        let value = serde_json::from_str(&text).map_err(|_| {
            let preview = text.chars().take(240).collect::<String>();
            CliError::Transport(format!(
                "unexpected non-JSON response (HTTP {status}): {preview}"
            ))
        })?;
        Ok((status, value))
    }

    fn parse_error_body(&self, status: reqwest::StatusCode, body: &Value) -> CliError {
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
                "unknown_action" => CliError::UnknownAction(message),
                "invalid_args" => CliError::InvalidArgs(message),
                "timeout" => CliError::Timeout(message),
                "serialization" => CliError::Serialization(message),
                "handler" => CliError::Handler {
                    action: String::new(),
                    message,
                },
                _ => CliError::Runtime(format!("HTTP {status}: {message}")),
            };
        }

        CliError::Runtime(format!("HTTP {status}: {body}"))
    }

    async fn map_transport(
        &self,
        result: Result<reqwest::Response, reqwest::Error>,
    ) -> Result<reqwest::Response, CliError> {
        result.map_err(|err| {
            if err.is_timeout() {
                CliError::Timeout(format!("request to {} timed out: {err}", self.base_url))
            } else {
                CliError::Transport(format!(
                    "failed to reach control server at {}: {err}",
                    self.base_url
                ))
            }
        })
    }

    pub async fn call(&self, action: &str, params: Value) -> Result<Value, CliError> {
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

    pub async fn health(&self) -> Result<Value, CliError> {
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

    pub async fn events_since(&self, cursor: Option<u64>) -> Result<Value, CliError> {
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
    ) -> Result<Value, CliError> {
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

    pub async fn request_shutdown(&self) -> Result<Value, CliError> {
        self.call("shutdown", Value::Null).await
    }
}
