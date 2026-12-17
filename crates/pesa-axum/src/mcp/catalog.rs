use std::collections::BTreeMap;
use std::str::FromStr;
use std::sync::Arc;

use pesa_actions::{ActionDescriptor, describe_actions};
use rmcp::model::{
    GetPromptResult, JsonObject, Prompt, PromptArgument, PromptMessage, Resource, ResourceTemplate,
    Role, Tool, ToolAnnotations,
};
use serde_json::{Map, Value, json};

pub const PAGE_SIZE: usize = 25;
const SEARCH_DEFAULT_LIMIT: usize = 10;
const SEARCH_MAX_LIMIT: usize = 25;
const EVENTS_DEFAULT_LIMIT: usize = 20;
const EVENTS_MAX_LIMIT: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpProfile {
    Core,
    Full,
}

impl McpProfile {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Core => "core",
            Self::Full => "full",
        }
    }
}

impl FromStr for McpProfile {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.to_ascii_lowercase().as_str() {
            "core" => Ok(Self::Core),
            "full" => Ok(Self::Full),
            other => Err(format!(
                "invalid MCP profile '{other}': expected 'core' or 'full'"
            )),
        }
    }
}

impl std::fmt::Display for McpProfile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct McpOptions {
    pub profile: McpProfile,
    pub read_only: bool,
}

impl Default for McpOptions {
    fn default() -> Self {
        Self {
            profile: McpProfile::Core,
            read_only: false,
        }
    }
}

#[derive(Debug, Clone)]
pub enum ResourceCall {
    RuntimeInfo,
    Events,
    Action { action: &'static str, params: Value },
}

struct ResourceRoute {
    uri: &'static str,
    name: &'static str,
    description: &'static str,
}

struct ResourceTemplateRoute {
    uri_template: &'static str,
    name: &'static str,
    description: &'static str,
}

const STATIC_RESOURCES: &[ResourceRoute] = &[
    ResourceRoute {
        uri: "pesa://runtime/info",
        name: "runtime_info",
        description: "Current runtime health, storage, and cursor.",
    },
    ResourceRoute {
        uri: "pesa://businesses",
        name: "businesses",
        description: "All businesses.",
    },
    ResourceRoute {
        uri: "pesa://projects",
        name: "projects",
        description: "All projects with credentials.",
    },
    ResourceRoute {
        uri: "pesa://users",
        name: "users",
        description: "All sandbox users.",
    },
    ResourceRoute {
        uri: "pesa://sandboxes",
        name: "sandboxes",
        description: "Running project sandboxes.",
    },
    ResourceRoute {
        uri: "pesa://stk/pending",
        name: "pending_stk_prompts",
        description: "Pending STK push prompts.",
    },
    ResourceRoute {
        uri: "pesa://transactions/recent",
        name: "recent_transactions",
        description: "Recent transactions.",
    },
    ResourceRoute {
        uri: "pesa://api-logs/recent",
        name: "recent_api_logs",
        description: "Recent API logs.",
    },
    ResourceRoute {
        uri: "pesa://events",
        name: "events",
        description: "Recent runtime events with cursor.",
    },
];

const RESOURCE_TEMPLATES: &[ResourceTemplateRoute] = &[
    ResourceTemplateRoute {
        uri_template: "pesa://businesses/{id}",
        name: "business",
        description: "A business summary by ID.",
    },
    ResourceTemplateRoute {
        uri_template: "pesa://projects/{id}",
        name: "project",
        description: "A project with credentials by ID.",
    },
    ResourceTemplateRoute {
        uri_template: "pesa://projects/{id}/api-logs",
        name: "project_api_logs",
        description: "Recent API logs for a project.",
    },
    ResourceTemplateRoute {
        uri_template: "pesa://users/{id}",
        name: "user",
        description: "A sandbox user by ID.",
    },
    ResourceTemplateRoute {
        uri_template: "pesa://transactions/{id}",
        name: "transaction",
        description: "A transaction by ID.",
    },
    ResourceTemplateRoute {
        uri_template: "pesa://api-logs/{id}",
        name: "api_log",
        description: "An API log by ID.",
    },
];

struct CatalogTool {
    priority: u16,
    tool: Tool,
}

pub struct McpCatalog {
    pub options: McpOptions,
    pub tools: Vec<Tool>,
    pub resources: Vec<Resource>,
    pub resource_templates: Vec<ResourceTemplate>,
    pub prompts: Vec<Prompt>,
    pub callable_actions: Vec<ActionDescriptor>,
    pub described_actions: BTreeMap<String, ActionDescriptor>,
}

impl McpCatalog {
    pub fn build(options: McpOptions) -> Self {
        let mut callable_actions: Vec<ActionDescriptor> = describe_actions()
            .into_iter()
            .filter(|action| action.exposures.mcp && (!options.read_only || action.read_only))
            .collect();
        callable_actions.sort_by(|a, b| {
            (a.mcp_priority, a.name.as_str()).cmp(&(b.mcp_priority, b.name.as_str()))
        });

        let described_actions = callable_actions
            .iter()
            .map(|action| (action.name.clone(), action.clone()))
            .collect();

        let mut tools = meta_tools();

        for action in &callable_actions {
            if options.profile == McpProfile::Core && !action.mcp_core {
                continue;
            }
            let input_schema = normalize_schema(&action.args_schema);
            let tool = Tool::new(
                action.name.clone(),
                concise_description(&action.description),
                input_schema,
            )
            .with_annotations(action_annotations(action));
            tools.push(CatalogTool {
                priority: action.mcp_priority,
                tool,
            });
        }

        tools.sort_by(|a, b| {
            (a.priority, a.tool.name.as_ref()).cmp(&(b.priority, b.tool.name.as_ref()))
        });

        Self {
            options,
            tools: tools.into_iter().map(|entry| entry.tool).collect(),
            resources: STATIC_RESOURCES
                .iter()
                .map(|route| {
                    Resource::new(route.uri, route.name)
                        .with_description(route.description)
                        .with_mime_type("application/json")
                })
                .collect(),
            resource_templates: RESOURCE_TEMPLATES
                .iter()
                .map(|route| {
                    ResourceTemplate::new(route.uri_template, route.name)
                        .with_description(route.description)
                        .with_mime_type("application/json")
                })
                .collect(),
            prompts: prompt_definitions(),
            callable_actions,
            described_actions,
        }
    }

    pub fn find_tool(&self, name: &str) -> Option<&Tool> {
        self.tools.iter().find(|tool| tool.name == name)
    }

    pub fn is_direct_tool(&self, name: &str) -> bool {
        self.described_actions.contains_key(name)
    }

    pub fn search_actions(
        &self,
        query: Option<&str>,
        offset: usize,
        limit: usize,
    ) -> Vec<&ActionDescriptor> {
        let query = query
            .map(|value| value.trim().to_ascii_lowercase())
            .filter(|value| !value.is_empty());

        let mut matches: Vec<(u8, &ActionDescriptor)> = self
            .callable_actions
            .iter()
            .filter_map(|action| {
                let Some(query) = query.as_deref() else {
                    return Some((0, action));
                };
                let name = action.name.to_ascii_lowercase();
                let description = action.description.to_ascii_lowercase();
                if name == query {
                    Some((0, action))
                } else if name.starts_with(query) {
                    Some((1, action))
                } else if name.contains(query) {
                    Some((2, action))
                } else if description.contains(query) {
                    Some((3, action))
                } else {
                    None
                }
            })
            .collect();

        matches.sort_by(|(rank_a, a), (rank_b, b)| {
            (rank_a, a.mcp_priority, a.name.as_str()).cmp(&(
                rank_b,
                b.mcp_priority,
                b.name.as_str(),
            ))
        });

        matches
            .into_iter()
            .skip(offset)
            .take(limit)
            .map(|(_, action)| action)
            .collect()
    }

    pub fn search_total(&self, query: Option<&str>) -> usize {
        let query = query
            .map(|value| value.trim().to_ascii_lowercase())
            .filter(|value| !value.is_empty());
        self.callable_actions
            .iter()
            .filter(|action| match query.as_deref() {
                None => true,
                Some(query) => {
                    action.name.to_ascii_lowercase().contains(query)
                        || action.description.to_ascii_lowercase().contains(query)
                }
            })
            .count()
    }

    pub fn resolve_resource(&self, uri: &str) -> Result<ResourceCall, String> {
        match uri {
            "pesa://runtime/info" => return Ok(ResourceCall::RuntimeInfo),
            "pesa://events" => return Ok(ResourceCall::Events),
            "pesa://businesses" => {
                return Ok(ResourceCall::Action {
                    action: "get_businesses",
                    params: json!({}),
                });
            }
            "pesa://projects" => {
                return Ok(ResourceCall::Action {
                    action: "get_projects",
                    params: json!({}),
                });
            }
            "pesa://users" => {
                return Ok(ResourceCall::Action {
                    action: "get_users",
                    params: json!({}),
                });
            }
            "pesa://sandboxes" => {
                return Ok(ResourceCall::Action {
                    action: "list_running_sandboxes",
                    params: json!({}),
                });
            }
            "pesa://stk/pending" => {
                return Ok(ResourceCall::Action {
                    action: "list_pending_stk_prompts",
                    params: json!({}),
                });
            }
            "pesa://transactions/recent" => {
                return Ok(ResourceCall::Action {
                    action: "get_recent_transactions",
                    params: json!({ "limit": EVENTS_DEFAULT_LIMIT }),
                });
            }
            "pesa://api-logs/recent" => {
                return Ok(ResourceCall::Action {
                    action: "list_api_logs",
                    params: json!({ "filter": { "limit": EVENTS_DEFAULT_LIMIT } }),
                });
            }
            _ => {}
        }

        if let Some(rest) = uri.strip_prefix("pesa://projects/") {
            if let Some(id) = rest.strip_suffix("/api-logs") {
                let id = parse_u32(id, "project id")?;
                return Ok(ResourceCall::Action {
                    action: "get_project_api_logs",
                    params: json!({
                        "projectId": id,
                        "filter": { "limit": EVENTS_DEFAULT_LIMIT },
                    }),
                });
            }
            let id = parse_u32(rest, "project id")?;
            return Ok(ResourceCall::Action {
                action: "get_project",
                params: json!({ "id": id }),
            });
        }
        if let Some(rest) = uri.strip_prefix("pesa://businesses/") {
            let id = parse_u32(rest, "business id")?;
            return Ok(ResourceCall::Action {
                action: "get_business",
                params: json!({ "id": id }),
            });
        }
        if let Some(rest) = uri.strip_prefix("pesa://users/") {
            let id = parse_u32(rest, "user id")?;
            return Ok(ResourceCall::Action {
                action: "get_user",
                params: json!({ "userId": id }),
            });
        }
        if let Some(rest) = uri.strip_prefix("pesa://transactions/") {
            if !rest.is_empty() {
                return Ok(ResourceCall::Action {
                    action: "get_transaction",
                    params: json!({ "transactionId": rest }),
                });
            }
        }
        if let Some(rest) = uri.strip_prefix("pesa://api-logs/") {
            if !rest.is_empty() {
                return Ok(ResourceCall::Action {
                    action: "get_api_log",
                    params: json!({ "logId": rest }),
                });
            }
        }

        Err(format!("unknown resource URI: {uri}"))
    }
}

fn parse_u32(value: &str, label: &str) -> Result<u32, String> {
    value
        .parse::<u32>()
        .map_err(|_| format!("invalid {label} in resource URI: {value}"))
}

fn action_annotations(action: &ActionDescriptor) -> ToolAnnotations {
    ToolAnnotations::new()
        .read_only(action.read_only)
        .destructive(action.destructive)
        .idempotent(action.read_only)
        .open_world(false)
}

fn meta_annotations(read_only: bool) -> ToolAnnotations {
    ToolAnnotations::new()
        .read_only(read_only)
        .destructive(false)
        .idempotent(read_only)
        .open_world(false)
}

fn concise_description(description: &str) -> String {
    let line = description.lines().next().unwrap_or(description).trim();
    if line.chars().count() <= 160 {
        return line.to_string();
    }
    let mut truncated: String = line.chars().take(157).collect();
    truncated.push_str("...");
    truncated
}

fn schema_object(value: Value) -> Arc<JsonObject> {
    let Value::Object(map) = value else {
        panic!("MCP schema must be a JSON object");
    };
    Arc::new(map)
}

pub fn normalized_schema_value(value: &Value) -> Value {
    Value::Object((*normalize_schema(value)).clone())
}

fn normalize_schema(value: &Value) -> Arc<JsonObject> {
    let mut normalized = value.clone();
    clean_schema(&mut normalized);
    let mut map = match normalized {
        Value::Object(map) => map,
        _ => JsonObject::new(),
    };
    map.entry("type".to_string())
        .or_insert_with(|| Value::String("object".to_string()));
    map.entry("properties".to_string())
        .or_insert_with(|| Value::Object(JsonObject::new()));
    if map
        .get("required")
        .and_then(Value::as_array)
        .is_some_and(Vec::is_empty)
    {
        map.remove("required");
    }
    Arc::new(map)
}

fn clean_schema(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.remove("$schema");
            map.remove("title");
            for value in map.values_mut() {
                clean_schema(value);
            }
        }
        Value::Array(items) => {
            for item in items {
                clean_schema(item);
            }
        }
        _ => {}
    }
}

fn meta_tools() -> Vec<CatalogTool> {
    vec![
        CatalogTool {
            priority: 1,
            tool: Tool::new(
                "runtime_health",
                "Read runtime kind, storage, event cursor, and MCP mode.",
                schema_object(json!({
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false,
                })),
            )
            .with_annotations(meta_annotations(true)),
        },
        CatalogTool {
            priority: 2,
            tool: Tool::new(
                "actions_search",
                "Search contract actions; returns compact summaries ordered by priority.",
                schema_object(json!({
                    "type": "object",
                    "properties": {
                        "query": { "type": "string" },
                        "cursor": { "type": "string" },
                        "limit": {
                            "type": "integer",
                            "minimum": 1,
                            "maximum": SEARCH_MAX_LIMIT,
                            "default": SEARCH_DEFAULT_LIMIT
                        }
                    },
                    "additionalProperties": false,
                })),
            )
            .with_annotations(meta_annotations(true)),
        },
        CatalogTool {
            priority: 3,
            tool: Tool::new(
                "actions_describe",
                "Return the input and result schema for one contract action.",
                schema_object(json!({
                    "type": "object",
                    "properties": {
                        "name": { "type": "string" }
                    },
                    "required": ["name"],
                    "additionalProperties": false,
                })),
            )
            .with_annotations(meta_annotations(true)),
        },
        CatalogTool {
            priority: 4,
            tool: Tool::new(
                "actions_call",
                "Call any contract action by name with a JSON arguments object.",
                schema_object(json!({
                    "type": "object",
                    "properties": {
                        "name": { "type": "string" },
                        "arguments": {
                            "type": "object",
                            "additionalProperties": true
                        }
                    },
                    "required": ["name"],
                    "additionalProperties": false,
                })),
            )
            .with_annotations(meta_annotations(false)),
        },
        CatalogTool {
            priority: 5,
            tool: Tool::new(
                "events_list",
                "List buffered runtime events after an optional cursor.",
                schema_object(json!({
                    "type": "object",
                    "properties": {
                        "cursor": { "type": "integer", "minimum": 0 },
                        "event": { "type": "string" },
                        "limit": {
                            "type": "integer",
                            "minimum": 1,
                            "maximum": EVENTS_MAX_LIMIT,
                            "default": EVENTS_DEFAULT_LIMIT
                        }
                    },
                    "additionalProperties": false,
                })),
            )
            .with_annotations(meta_annotations(true)),
        },
        CatalogTool {
            priority: 6,
            tool: Tool::new(
                "events_wait",
                "Wait for a named runtime event and return it.",
                schema_object(json!({
                    "type": "object",
                    "properties": {
                        "event": { "type": "string" },
                        "cursor": { "type": "integer", "minimum": 0 },
                        "timeout_ms": {
                            "type": "integer",
                            "minimum": 1,
                            "maximum": 120_000,
                            "default": 30_000
                        }
                    },
                    "required": ["event"],
                    "additionalProperties": false,
                })),
            )
            .with_annotations(meta_annotations(true)),
        },
    ]
}

pub fn prompt_definitions() -> Vec<Prompt> {
    vec![
        Prompt::new(
            "setup_sandbox",
            Some("Create a business, project, and sandbox for an MCP workflow."),
            None::<Vec<PromptArgument>>,
        ),
        Prompt::new(
            "complete_stk_push",
            Some("Wait for, resolve, and verify an STK push prompt."),
            Some(vec![
                PromptArgument::new("checkout_id")
                    .with_description("Optional checkout request ID to resolve.")
                    .with_required(false),
            ]),
        ),
        Prompt::new(
            "debug_failed_transaction",
            Some("Inspect a transaction, its API logs, and related events."),
            Some(vec![
                PromptArgument::new("transaction_id")
                    .with_description("Optional transaction ID to inspect.")
                    .with_required(false),
            ]),
        ),
    ]
}

pub fn prompt_result(
    name: &str,
    arguments: Option<&Map<String, Value>>,
) -> Option<GetPromptResult> {
    let arg = |key: &str| {
        arguments
            .and_then(|values| values.get(key))
            .and_then(Value::as_str)
            .filter(|value| !value.trim().is_empty())
    };
    let text = match name {
        "setup_sandbox" => "Create a test setup with create_business, create_project, and start_sandbox. Use get_project for credentials and actions_describe for any schema. Keep responses small.".to_string(),
        "complete_stk_push" => {
            let target = arg("checkout_id")
                .map(|id| format!(" for checkout_id {id}"))
                .unwrap_or_default();
            format!("Call list_pending_stk_prompts{target}, resolve the matching prompt with resolve_stk_prompt, then use events_wait for new_transaction and inspect it with get_transaction.")
        }
        "debug_failed_transaction" => {
            let target = arg("transaction_id")
                .map(|id| format!(" {id}"))
                .unwrap_or_default();
            format!("Inspect transaction{target} with get_transaction, then read list_api_logs or get_project_api_logs and events_list for related failures.")
        }
        _ => return None,
    };
    Some(GetPromptResult::new(vec![PromptMessage::new_text(
        Role::User,
        text,
    )]))
}

pub fn encode_cursor(offset: usize) -> String {
    format!("o:{offset}")
}

pub fn decode_cursor(cursor: Option<&str>) -> Result<usize, String> {
    let Some(cursor) = cursor else {
        return Ok(0);
    };
    cursor
        .strip_prefix("o:")
        .and_then(|value| value.parse::<usize>().ok())
        .ok_or_else(|| format!("invalid cursor: {cursor}"))
}

pub fn page_slice<T: Clone>(
    items: &[T],
    cursor: Option<&str>,
) -> Result<(Vec<T>, Option<String>), String> {
    let offset = decode_cursor(cursor)?;
    let end = offset.saturating_add(PAGE_SIZE).min(items.len());
    let start = offset.min(items.len());
    let page = items[start..end].to_vec();
    let next = (end < items.len()).then(|| encode_cursor(end));
    Ok((page, next))
}

pub fn clampi64(value: Option<i64>, default: usize, min: usize, max: usize) -> usize {
    let default = default.clamp(min, max);
    match value {
        Some(value) => (value.max(0) as usize).clamp(min, max),
        None => default,
    }
}

pub fn search_limit(value: Option<i64>) -> usize {
    clampi64(value, SEARCH_DEFAULT_LIMIT, 1, SEARCH_MAX_LIMIT)
}

pub fn events_limit(value: Option<i64>) -> usize {
    clampi64(value, EVENTS_DEFAULT_LIMIT, 1, EVENTS_MAX_LIMIT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    const META_TOOLS: &[&str] = &[
        "runtime_health",
        "actions_search",
        "actions_describe",
        "actions_call",
        "events_list",
        "events_wait",
    ];

    fn assert_clean_schema(value: &Value) {
        match value {
            Value::Object(map) => {
                assert!(!map.contains_key("$schema"));
                assert!(!map.contains_key("title"));
                for child in map.values() {
                    assert_clean_schema(child);
                }
            }
            Value::Array(items) => {
                for item in items {
                    assert_clean_schema(item);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn core_catalog_front_loads_meta_and_core_tools() {
        let catalog = McpCatalog::build(McpOptions::default());
        assert_eq!(catalog.tools.len(), PAGE_SIZE);
        let names: Vec<&str> = catalog
            .tools
            .iter()
            .map(|tool| tool.name.as_ref())
            .collect();
        assert_eq!(&names[..META_TOOLS.len()], META_TOOLS);
        for tool in &catalog.tools {
            assert!(
                tool.description
                    .as_ref()
                    .is_some_and(|text| !text.is_empty() && text.chars().count() <= 160)
            );
            assert_clean_schema(&Value::Object((*tool.input_schema).clone()));
        }
        let core_direct = catalog
            .tools
            .iter()
            .skip(META_TOOLS.len())
            .all(|tool| catalog.described_actions[&tool.name.to_string()].mcp_core);
        assert!(core_direct, "core page must contain only core actions");
        assert_eq!(
            catalog.search_actions(Some("stk"), 0, 10)[0].name,
            "list_pending_stk_prompts"
        );
        assert_eq!(
            catalog.search_actions(None, 0, 10)[0].name,
            "get_businesses"
        );
    }

    #[test]
    fn full_catalog_paginates_without_duplicates() {
        let catalog = McpCatalog::build(McpOptions {
            profile: McpProfile::Full,
            read_only: false,
        });
        assert_eq!(catalog.tools.len(), 89);
        let mut seen = HashSet::new();
        let mut cursor: Option<String> = None;
        let mut pages = 0;
        let mut all_names = Vec::new();
        loop {
            let (page, next) = page_slice(&catalog.tools, cursor.as_deref()).unwrap();
            assert!(!page.is_empty());
            for tool in page {
                let name = tool.name.to_string();
                assert!(seen.insert(name.clone()), "duplicate tool {name}");
                all_names.push(name);
            }
            pages += 1;
            cursor = next;
            if cursor.is_none() {
                break;
            }
        }
        assert_eq!(pages, 4);
        assert_eq!(all_names.len(), 89);
        assert!(
            all_names[..PAGE_SIZE]
                .iter()
                .any(|name| name == "start_sandbox")
        );
        assert!(
            !all_names[..PAGE_SIZE]
                .iter()
                .any(|name| name == "delete_business")
        );
        assert!(page_slice::<Tool>(&catalog.tools, Some("bad")).is_err());
    }

    #[test]
    fn read_only_catalog_filters_non_read_only_actions() {
        let catalog = McpCatalog::build(McpOptions {
            profile: McpProfile::Full,
            read_only: true,
        });
        assert!(catalog.described_actions.get("get_users").is_some());
        assert!(
            catalog
                .described_actions
                .get("resolve_stk_prompt")
                .is_none()
        );
        assert!(catalog.described_actions.get("create_user").is_none());
        assert!(
            catalog
                .described_actions
                .values()
                .all(|action| action.read_only)
        );
        assert!(
            catalog
                .tools
                .iter()
                .filter(|tool| !META_TOOLS.contains(&tool.name.as_ref()))
                .all(|tool| tool
                    .annotations
                    .as_ref()
                    .is_some_and(|a| a.read_only_hint == Some(true)))
        );
        assert_eq!(catalog.search_total(Some("create_user")), 0);
    }

    #[test]
    fn resource_routes_resolve_to_read_only_actions() {
        let actions: BTreeMap<String, ActionDescriptor> = describe_actions()
            .into_iter()
            .map(|action| (action.name.clone(), action))
            .collect();
        let uris = [
            "pesa://businesses",
            "pesa://projects",
            "pesa://users",
            "pesa://sandboxes",
            "pesa://stk/pending",
            "pesa://transactions/recent",
            "pesa://api-logs/recent",
            "pesa://businesses/1",
            "pesa://projects/1",
            "pesa://projects/1/api-logs",
            "pesa://users/1",
            "pesa://transactions/abc",
            "pesa://api-logs/abc",
        ];
        let catalog = McpCatalog::build(McpOptions::default());
        for uri in uris {
            match catalog.resolve_resource(uri).unwrap() {
                ResourceCall::Action { action, .. } => {
                    let descriptor = actions.get(action).expect("resource action exists");
                    assert!(descriptor.read_only, "{uri} must target a read-only action");
                    assert!(descriptor.exposures.mcp, "{uri} must target an MCP action");
                }
                ResourceCall::RuntimeInfo | ResourceCall::Events => {}
            }
        }
        assert!(catalog.resolve_resource("pesa://missing").is_err());
    }
}
