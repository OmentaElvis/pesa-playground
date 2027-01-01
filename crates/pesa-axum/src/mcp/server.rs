use std::sync::Arc;
use std::time::Duration;

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ErrorCode,
    ErrorData as McpError, GetPromptRequestParams, GetPromptResponse, Implementation, JsonObject,
    ListPromptsResult, ListResourceTemplatesResult, ListResourcesResult, ListToolsResult,
    PaginatedRequestParams, ReadResourceRequestParams, ReadResourceResponse, ReadResourceResult,
    ResourceContents, ServerCapabilities, ServerConfig,
};
use rmcp::{RoleServer, ServerHandler, service::RequestContext};
use serde_json::{Map, Value, json};

use super::backend::McpBackend;
use super::catalog::{
    McpCatalog, ResourceCall, decode_cursor, encode_cursor, events_limit, normalized_schema_value,
    page_slice, prompt_result, search_limit,
};
use super::config::McpOptions;
use pesa_runtime::ControlError;

const SHORT_INSTRUCTIONS: &str = "Pesa Playground control server. Use runtime_health, actions_search/actions_describe/actions_call for the full contract, and events_list/events_wait for state changes. Keep list limits small.";

#[derive(Clone)]
pub struct PesaMcpServer {
    backend: McpBackend,
    catalog: Arc<McpCatalog>,
}

impl PesaMcpServer {
    pub fn new(backend: McpBackend, options: McpOptions) -> Self {
        Self {
            backend,
            catalog: Arc::new(McpCatalog::build(options)),
        }
    }

    pub fn options(&self) -> McpOptions {
        self.catalog.options
    }

    pub fn tool_count(&self) -> usize {
        self.catalog.tools.len()
    }

    pub fn catalog(&self) -> &McpCatalog {
        &self.catalog
    }

    pub async fn serve_stdio(self) -> anyhow::Result<()> {
        let (stdin, stdout) = rmcp::transport::stdio_pipes();
        let service = rmcp::service::serve_server(self, (stdin, stdout))
            .await
            .map_err(|err| anyhow::anyhow!("MCP stdio initialization failed: {err}"))?;
        service
            .waiting()
            .await
            .map_err(|err| anyhow::anyhow!("MCP stdio service failed: {err}"))?;
        Ok(())
    }

    async fn call_tool_impl(&self, params: CallToolRequestParams) -> CallToolResponse {
        let name = params.name.to_string();
        if self.catalog.find_tool(&name).is_none() {
            return unknown_tool_result(&name);
        }
        let arguments = params.arguments.unwrap_or_default();

        match name.as_str() {
            "runtime_health" => {
                let health = match self.backend.health().await {
                    Ok(health) => health,
                    Err(err) => return error_result(&err),
                };
                let mut value = health;
                if let Value::Object(map) = &mut value {
                    map.insert(
                        "mcp_profile".to_string(),
                        Value::String(self.catalog.options.profile.to_string()),
                    );
                    map.insert(
                        "mcp_read_only".to_string(),
                        Value::Bool(self.catalog.options.read_only),
                    );
                    map.insert(
                        "mcp_tools".to_string(),
                        Value::Number((self.catalog.tools.len() as u64).into()),
                    );
                }
                value_result(value)
            }
            "actions_search" => self.actions_search(&arguments).await,
            "actions_describe" => self.actions_describe(&arguments),
            "actions_call" => self.actions_call(&arguments).await,
            "events_list" => self.events_list(&arguments).await,
            "events_wait" => self.events_wait(&arguments).await,
            _ => self.call_direct_action(&name, arguments).await,
        }
    }

    fn actions_describe(&self, arguments: &JsonObject) -> CallToolResponse {
        let Some(name) = arguments.get("name").and_then(Value::as_str) else {
            return custom_error_result("invalid_args", "missing required argument 'name'");
        };
        let Some(action) = self.catalog.described_actions.get(name) else {
            return self.action_lookup_error(name);
        };
        let result = json!({
            "name": action.name,
            "description": action.description,
            "arg_names": action.arg_names,
            "args_schema": normalized_schema_value(&action.args_schema),
            "result_schema": normalized_schema_value(&action.result_schema),
            "context_required": action.context_required,
            "read_only": action.read_only,
            "destructive": action.destructive,
            "ui_only": action.ui_only,
            "exposures": action.exposures,
            "mcp_core": action.mcp_core,
            "mcp_priority": action.mcp_priority,
        });
        value_result(result)
    }

    async fn actions_search(&self, arguments: &JsonObject) -> CallToolResponse {
        let query = arguments.get("query").and_then(Value::as_str);
        let limit = search_limit(arguments.get("limit").and_then(Value::as_i64));
        let offset = match arguments.get("cursor").and_then(Value::as_str) {
            Some(cursor) => match decode_cursor(Some(cursor)) {
                Ok(offset) => offset,
                Err(message) => return custom_error_result("invalid_args", message),
            },
            None => 0,
        };
        let total = self.catalog.search_total(query);
        let actions = self.catalog.search_actions(query, offset, limit);
        let next = (offset + actions.len() < total).then(|| encode_cursor(offset + actions.len()));
        let summaries: Vec<Value> = actions
            .iter()
            .map(|action| {
                json!({
                    "name": action.name,
                    "description": action.description,
                    "read_only": action.read_only,
                    "destructive": action.destructive,
                    "mcp_core": action.mcp_core,
                    "mcp_priority": action.mcp_priority,
                })
            })
            .collect();
        value_result(json!({
            "actions": summaries,
            "total": total,
            "cursor": next,
            "has_more": next.is_some(),
        }))
    }

    async fn actions_call(&self, arguments: &JsonObject) -> CallToolResponse {
        let Some(name) = arguments.get("name").and_then(Value::as_str) else {
            return custom_error_result("invalid_args", "missing required argument 'name'");
        };
        let params = match arguments.get("arguments") {
            None | Some(Value::Null) => json!({}),
            Some(Value::Object(map)) => Value::Object(map.clone()),
            Some(_) => {
                return custom_error_result(
                    "invalid_args",
                    "argument 'arguments' must be a JSON object",
                );
            }
        };
        if self.catalog.options.read_only {
            match self.catalog.described_actions.get(name) {
                Some(action) if action.read_only => {}
                Some(_) => {
                    return custom_error_result(
                        "read_only",
                        format!("action '{name}' is not available in read-only mode"),
                    );
                }
                None => return self.action_lookup_error(name),
            }
        }
        if !self.catalog.described_actions.contains_key(name) {
            return self.action_lookup_error(name);
        }
        match self.backend.call(name, params).await {
            Ok(value) => value_result(value),
            Err(err) => error_result(&err),
        }
    }

    async fn call_direct_action(&self, name: &str, arguments: JsonObject) -> CallToolResponse {
        let Some(action) = self.catalog.described_actions.get(name) else {
            return self.action_lookup_error(name);
        };
        if self.catalog.options.read_only && !action.read_only {
            return custom_error_result(
                "read_only",
                format!("action '{name}' is not available in read-only mode"),
            );
        }
        match self.backend.call(name, Value::Object(arguments)).await {
            Ok(value) => value_result(value),
            Err(err) => error_result(&err),
        }
    }

    fn action_lookup_error(&self, name: &str) -> CallToolResponse {
        if self.catalog.options.read_only
            && pesa_actions::describe_actions()
                .iter()
                .any(|action| action.name == name && action.exposures.mcp && !action.read_only)
        {
            return custom_error_result(
                "read_only",
                format!("action '{name}' is not available in read-only mode"),
            );
        }
        custom_error_result("unknown_action", format!("unknown action: {name}"))
    }

    async fn events_list(&self, arguments: &JsonObject) -> CallToolResponse {
        let cursor = match arguments.get("cursor") {
            None | Some(Value::Null) => None,
            Some(value) => match value.as_u64() {
                Some(cursor) => Some(cursor),
                None => {
                    return custom_error_result(
                        "invalid_args",
                        "argument 'cursor' must be a non-negative integer",
                    );
                }
            },
        };
        let filter_event = arguments
            .get("event")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty());
        let limit = events_limit(arguments.get("limit").and_then(Value::as_i64));

        let (current_cursor, mut events) = match self.backend.event_history(cursor).await {
            Ok(history) => history,
            Err(err) => return error_result(&err),
        };
        if let Some(event_name) = filter_event {
            events.retain(|event| event.get("event").and_then(Value::as_str) == Some(event_name));
        }

        let has_more = events.len() > limit;
        if cursor.is_none() {
            if events.len() > limit {
                let skip = events.len() - limit;
                events.drain(0..skip);
            }
        } else if events.len() > limit {
            events.truncate(limit);
        }
        let next_cursor = events
            .last()
            .and_then(|event| event.get("seq"))
            .and_then(Value::as_u64)
            .unwrap_or_else(|| cursor.unwrap_or(current_cursor));

        value_result(json!({
            "cursor": next_cursor,
            "events": events,
            "has_more": has_more,
        }))
    }

    async fn events_wait(&self, arguments: &JsonObject) -> CallToolResponse {
        let Some(event_name) = arguments.get("event").and_then(Value::as_str) else {
            return custom_error_result("invalid_args", "missing required argument 'event'");
        };
        let cursor = match arguments.get("cursor") {
            None | Some(Value::Null) => None,
            Some(value) => match value.as_u64() {
                Some(cursor) => Some(cursor),
                None => {
                    return custom_error_result(
                        "invalid_args",
                        "argument 'cursor' must be a non-negative integer",
                    );
                }
            },
        };
        let timeout_ms = arguments
            .get("timeout_ms")
            .and_then(Value::as_i64)
            .unwrap_or(30_000)
            .clamp(1, 120_000) as u64;

        match self
            .backend
            .wait_for_event(event_name, cursor, Duration::from_millis(timeout_ms))
            .await
        {
            Ok(value) => value_result(value),
            Err(err) => error_result(&err),
        }
    }
}

impl ServerHandler for PesaMcpServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_resources()
                .enable_prompts()
                .build(),
        )
        .with_server_info(Implementation::new(
            "pesa-playground",
            env!("CARGO_PKG_VERSION"),
        ))
        .with_instructions(SHORT_INSTRUCTIONS)
    }

    async fn list_tools(
        &self,
        request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        let cursor = request.as_ref().and_then(|params| params.cursor.as_deref());
        let (page, next) = page_slice(&self.catalog.tools, cursor)
            .map_err(|message| McpError::invalid_params(message, None))?;
        let mut result = ListToolsResult::with_all_items(page);
        result.next_cursor = next;
        Ok(result)
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        Ok(self.call_tool_impl(request).await)
    }

    async fn list_resources(
        &self,
        request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, McpError> {
        let cursor = request.as_ref().and_then(|params| params.cursor.as_deref());
        let (page, next) = page_slice(&self.catalog.resources, cursor)
            .map_err(|message| McpError::invalid_params(message, None))?;
        let mut result = ListResourcesResult::with_all_items(page);
        result.next_cursor = next;
        Ok(result)
    }

    async fn list_resource_templates(
        &self,
        request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourceTemplatesResult, McpError> {
        let cursor = request.as_ref().and_then(|params| params.cursor.as_deref());
        let (page, next) = page_slice(&self.catalog.resource_templates, cursor)
            .map_err(|message| McpError::invalid_params(message, None))?;
        let mut result = ListResourceTemplatesResult::with_all_items(page);
        result.next_cursor = next;
        Ok(result)
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, McpError> {
        let call = self
            .catalog
            .resolve_resource(&request.uri)
            .map_err(|message| McpError::resource_not_found(message, None))?;
        let value = match call {
            ResourceCall::RuntimeInfo => self
                .backend
                .health()
                .await
                .map_err(|err| resource_backend_error(&err))?,
            ResourceCall::Events => {
                let (cursor, mut events) = self
                    .backend
                    .event_history(None)
                    .await
                    .map_err(|err| resource_backend_error(&err))?;
                if events.len() > 20 {
                    let skip = events.len() - 20;
                    events.drain(0..skip);
                }
                json!({ "cursor": cursor, "events": events })
            }
            ResourceCall::Action { action, params } => self
                .backend
                .call(action, params)
                .await
                .map_err(|err| resource_backend_error(&err))?,
        };
        let json = serde_json::to_string(&value)
            .map_err(|err| McpError::internal_error(err.to_string(), None))?;
        let result = ReadResourceResult::new(vec![
            ResourceContents::text(json, request.uri).with_mime_type("application/json"),
        ]);
        Ok(result.into())
    }

    async fn list_prompts(
        &self,
        request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListPromptsResult, McpError> {
        let cursor = request.as_ref().and_then(|params| params.cursor.as_deref());
        let (page, next) = page_slice(&self.catalog.prompts, cursor)
            .map_err(|message| McpError::invalid_params(message, None))?;
        let mut result = ListPromptsResult::with_all_items(page);
        result.next_cursor = next;
        Ok(result)
    }

    async fn get_prompt(
        &self,
        request: GetPromptRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<GetPromptResponse, McpError> {
        prompt_result(&request.name, request.arguments.as_ref())
            .map(Into::into)
            .ok_or_else(|| {
                McpError::invalid_params(format!("unknown prompt: {}", request.name), None)
            })
    }
}

fn value_result(value: Value) -> CallToolResponse {
    let text = serde_json::to_string(&value).unwrap_or_else(|_| "null".to_string());
    CallToolResult::success(vec![ContentBlock::text(text)]).into()
}

fn error_result(err: &ControlError) -> CallToolResponse {
    let (kind, action, message) = match err {
        ControlError::UnknownAction(message) => ("unknown_action", None, message.clone()),
        ControlError::InvalidArgs(message) => ("invalid_args", None, message.clone()),
        ControlError::Timeout(message) => ("timeout", None, message.clone()),
        ControlError::Transport(message) => ("transport", None, message.clone()),
        ControlError::Handler { action, message } => {
            ("handler", Some(action.clone()), message.clone())
        }
        ControlError::Serialization(message) => ("serialization", None, message.clone()),
        ControlError::Runtime(message) => ("runtime", None, message.clone()),
    };
    let mut error = Map::new();
    error.insert("kind".to_string(), Value::String(kind.to_string()));
    error.insert("message".to_string(), Value::String(message));
    if let Some(action) = action.filter(|value| !value.is_empty()) {
        error.insert("action".to_string(), Value::String(action));
    }
    CallToolResult::error(vec![ContentBlock::text(
        json!({ "error": error }).to_string(),
    )])
    .into()
}

fn custom_error_result(kind: &str, message: impl Into<String>) -> CallToolResponse {
    CallToolResult::error(vec![ContentBlock::text(
        json!({
            "error": {
                "kind": kind,
                "message": message.into(),
            }
        })
        .to_string(),
    )])
    .into()
}

fn unknown_tool_result(name: &str) -> CallToolResponse {
    custom_error_result("unknown_tool", format!("unknown tool: {name}"))
}

fn resource_backend_error(err: &ControlError) -> McpError {
    let kind = match err {
        ControlError::UnknownAction(_) => "unknown_action",
        ControlError::InvalidArgs(_) => "invalid_args",
        ControlError::Timeout(_) => "timeout",
        ControlError::Transport(_) => "transport",
        ControlError::Handler { .. } => "handler",
        ControlError::Serialization(_) => "serialization",
        ControlError::Runtime(_) => "runtime",
    };
    McpError::new(
        ErrorCode::INTERNAL_ERROR,
        format!("failed to read resource: {err}"),
        Some(json!({ "kind": kind })),
    )
}
