#![cfg(all(feature = "cli", feature = "mcp"))]

use std::process::Stdio;
use std::time::Duration;

use base64::{Engine, engine::general_purpose};
use chrono::Utc;
use pesa_axum::mcp::{McpHostConfig, McpOptions};
use pesa_axum::{ControlServerConfig, start_control_server};
use pesa_runtime::RuntimeConfig;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

struct McpProcess {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl McpProcess {
    async fn start(args: &[&str]) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_pesa"))
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn pesa mcp");
        let stdin = child.stdin.take().expect("mcp stdin");
        let stdout = child.stdout.take().expect("mcp stdout");
        let mut process = Self {
            child,
            stdin: Some(stdin),
            stdout: BufReader::new(stdout),
            next_id: 1,
        };
        process.initialize().await;
        process
    }

    async fn send(&mut self, value: Value) {
        let line = serde_json::to_string(&value).expect("serialize mcp message");
        let stdin = self.stdin.as_mut().expect("mcp stdin open");
        stdin
            .write_all(format!("{line}\n").as_bytes())
            .await
            .expect("write mcp message");
        stdin.flush().await.expect("flush mcp message");
    }

    async fn read_message(&mut self) -> Value {
        let mut line = String::new();
        // Debug builds generate a 2048-bit RSA keypair while starting an owned
        // runtime. Startup can exceed 20 seconds when cargo test runs several
        // runtime-owning MCP tests in parallel.
        let read = tokio::time::timeout(Duration::from_secs(60), self.stdout.read_line(&mut line))
            .await
            .expect("mcp response timeout")
            .expect("read mcp response");
        assert!(read > 0, "mcp process closed stdout");
        serde_json::from_str(line.trim()).unwrap_or_else(|err| {
            panic!("stdout must contain only MCP JSON-RPC messages ({err}): {line}")
        })
    }

    async fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        self.send(json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        }))
        .await;
        let response = self.read_message().await;
        assert_eq!(response["id"], id, "unexpected MCP response: {response}");
        response
    }

    async fn initialize(&mut self) {
        let response = self
            .request(
                "initialize",
                json!({
                    "protocolVersion": "2025-06-18",
                    "capabilities": {},
                    "clientInfo": { "name": "pesa-test", "version": "1.0" }
                }),
            )
            .await;
        assert_eq!(response["result"]["serverInfo"]["name"], "pesa-playground");
        assert!(
            response["result"]["instructions"]
                .as_str()
                .is_some_and(|text| !text.is_empty())
        );
        self.send(json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized",
            "params": {}
        }))
        .await;
    }

    async fn call_tool(&mut self, name: &str, arguments: Value) -> Value {
        let response = self
            .request(
                "tools/call",
                json!({ "name": name, "arguments": arguments }),
            )
            .await;
        assert!(
            response.get("error").is_none(),
            "protocol error: {response}"
        );
        response["result"].clone()
    }

    async fn call_tool_json(&mut self, name: &str, arguments: Value) -> Value {
        let result = self.call_tool(name, arguments).await;
        assert_ne!(result["isError"], true, "tool call failed: {result}");
        let text = result["content"][0]["text"]
            .as_str()
            .expect("tool text content");
        serde_json::from_str(text)
            .unwrap_or_else(|err| panic!("tool result must be compact JSON ({err}): {text}"))
    }

    async fn close(mut self) -> std::process::Output {
        drop(self.stdin.take());
        let status = tokio::time::timeout(Duration::from_secs(20), self.child.wait())
            .await
            .expect("mcp process wait timeout")
            .expect("wait for mcp process");
        assert!(status.success(), "mcp process exited with {status}");
        let mut stderr = self.child.stderr.take().expect("stderr");
        let mut text = String::new();
        use tokio::io::AsyncReadExt;
        stderr.read_to_string(&mut text).await.expect("read stderr");
        std::process::Output {
            status,
            stdout: Vec::new(),
            stderr: text.into_bytes(),
        }
    }
}

impl Drop for McpProcess {
    fn drop(&mut self) {
        let _ = self.child.start_kill();
    }
}

async fn callback_listener() -> (u16, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind callback");
    let port = listener.local_addr().unwrap().port();
    let handle = tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            tokio::spawn(async move {
                use tokio::io::AsyncReadExt;
                let mut buffer = [0_u8; 4096];
                let _ = socket.read(&mut buffer).await;
                let response = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}";
                let _ = socket.write_all(response).await;
            });
        }
    });
    (port, handle)
}

async fn stk_request(
    sandbox_url: &str,
    project: &Value,
    phone: &str,
    short_code: &str,
    callback_url: String,
) -> Value {
    let token_input = format!(
        "{}:{}",
        project["consumer_key"].as_str().unwrap(),
        project["consumer_secret"].as_str().unwrap()
    );
    let basic = general_purpose::STANDARD.encode(token_input);
    let client = reqwest::Client::new();
    let auth: Value = client
        .get(format!(
            "{sandbox_url}/oauth/v1/generate?grant_type=client_credentials"
        ))
        .header("Authorization", format!("Basic {basic}"))
        .send()
        .await
        .expect("request oauth token")
        .json()
        .await
        .expect("parse oauth token");
    let token = auth["access_token"].as_str().expect("access token");
    let timestamp = Utc::now().format("%Y%m%d%H%M%S").to_string();
    let password = general_purpose::STANDARD.encode(format!(
        "{}{}{}",
        short_code,
        project["passkey"].as_str().unwrap(),
        timestamp
    ));
    let response = client
        .post(format!("{sandbox_url}/mpesa/stkpush/v1/processrequest"))
        .header("Authorization", format!("Bearer {token}"))
        .json(&json!({
            "BusinessShortCode": short_code,
            "Password": password,
            "Timestamp": timestamp,
            "TransactionType": "CustomerPayBillOnline",
            "Amount": "10",
            "PartyA": phone,
            "PartyB": short_code,
            "PhoneNumber": phone,
            "CallBackURL": callback_url,
            "AccountReference": "MCP test",
            "TransactionDesc": "MCP test",
        }))
        .send()
        .await
        .expect("send stk request");
    let status = response.status();
    let body: Value = response.json().await.expect("parse stk response");
    assert_eq!(status, 200, "stk request failed: {body}");
    body
}

#[tokio::test(flavor = "multi_thread")]
async fn headless_mcp_stdio_flow_and_token_surface() {
    let mut mcp = McpProcess::start(&["--memory", "mcp"]).await;

    let tools = mcp.request("tools/list", json!({})).await;
    let tools = tools["result"]["tools"].as_array().expect("tools");
    assert_eq!(tools.len(), 25);
    let names: Vec<&str> = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        &names[..6],
        &[
            "runtime_health",
            "actions_search",
            "actions_describe",
            "actions_call",
            "events_list",
            "events_wait",
        ]
    );
    assert!(tools.iter().all(|tool| {
        tool["description"]
            .as_str()
            .is_some_and(|text| text.chars().count() <= 160)
    }));

    let health = mcp.call_tool_json("runtime_health", json!({})).await;
    assert_eq!(health["runtime_kind"], "cli");
    assert_eq!(health["storage"], "memory");
    assert_eq!(health["mcp_profile"], "core");
    assert_eq!(health["mcp_tools"], 25);

    let search = mcp
        .call_tool_json("actions_search", json!({"query": "stk", "limit": 2}))
        .await;
    assert_eq!(search["actions"].as_array().unwrap().len(), 2);
    assert_eq!(search["actions"][0]["name"], "list_pending_stk_prompts");

    let described = mcp
        .call_tool_json("actions_describe", json!({"name": "create_user"}))
        .await;
    assert_eq!(described["name"], "create_user");
    assert!(described["args_schema"]["properties"]["phone"].is_object());

    let business = mcp
        .call_tool_json(
            "create_business",
            json!({
                "input": {
                    "name": "MCP Biz",
                    "short_code": "600111",
                    "initial_working_balance": 1000.0,
                    "initial_utility_balance": 0.0
                }
            }),
        )
        .await;
    let business_id = business["id"].as_u64().unwrap();
    assert!(business_id > 0);

    let paybill = mcp
        .call_tool_json(
            "actions_call",
            json!({
                "name": "create_paybill_account",
                "arguments": {
                    "input": {
                        "business_id": business_id,
                        "paybill_number": 600111,
                        "response_type": null,
                        "validation_url": null,
                        "confirmation_url": null
                    }
                }
            }),
        )
        .await;
    assert_eq!(paybill["paybill_number"], 600111);

    let project = mcp
        .call_tool_json(
            "create_project",
            json!({
                "input": {
                    "business_id": business_id,
                    "name": "MCP Project",
                    "simulation_mode": "Realistic",
                    "stk_delay": 0,
                    "txn_delay": 0,
                    "prefix": null
                }
            }),
        )
        .await;
    let project_id = project["id"].as_u64().unwrap();
    assert_eq!(project_id, 1);

    let user = mcp
        .call_tool_json(
            "create_user",
            json!({
                "name": "Alice",
                "phone": "254700000111",
                "balance": 100.0,
                "pin": "1234"
            }),
        )
        .await;
    assert_eq!(user["name"], "Alice");

    let sandbox_url = mcp
        .call_tool_json(
            "start_sandbox",
            json!({"projectId": project_id, "host": "127.0.0.1"}),
        )
        .await;
    let sandbox_url = sandbox_url.as_str().expect("sandbox url").to_string();
    assert!(sandbox_url.starts_with("http://127.0.0.1:"));

    let (callback_port, callback_handle) = callback_listener().await;
    let stk = stk_request(
        &sandbox_url,
        &project,
        "254700000111",
        "600111",
        format!("http://127.0.0.1:{callback_port}/callback"),
    )
    .await;
    let checkout_id = stk["CheckoutRequestID"]
        .as_str()
        .expect("checkout id")
        .to_string();

    let event = mcp
        .call_tool_json(
            "events_wait",
            json!({"event": "stk_push", "cursor": 0, "timeout_ms": 5000}),
        )
        .await;
    assert_eq!(event["event"], "stk_push");
    let cursor = event["seq"].as_u64().expect("event seq");

    let pending = mcp
        .call_tool_json("list_pending_stk_prompts", json!({}))
        .await;
    let pending = pending.as_array().expect("pending prompts");
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0]["checkout_id"], checkout_id);

    let resource = mcp
        .request("resources/read", json!({"uri": "pesa://projects/1"}))
        .await;
    let resource_text = resource["result"]["contents"][0]["text"]
        .as_str()
        .expect("resource text");
    let resource_json: Value = serde_json::from_str(resource_text).expect("resource json");
    assert_eq!(resource_json["consumer_key"], project["consumer_key"]);

    let resolved = mcp
        .call_tool_json(
            "resolve_stk_prompt",
            json!({
                "checkoutId": checkout_id,
                "result": {"accepted": {"pin": "1234"}}
            }),
        )
        .await;
    assert_eq!(resolved, true);

    let transaction_event = mcp
        .call_tool_json(
            "events_wait",
            json!({"event": "new_transaction", "cursor": cursor, "timeout_ms": 5000}),
        )
        .await;
    assert_eq!(transaction_event["event"], "new_transaction");

    let recent = mcp
        .call_tool_json("get_recent_transactions", json!({"limit": 5}))
        .await;
    assert!(!recent.as_array().unwrap().is_empty());

    let logs = mcp
        .call_tool_json("list_api_logs", json!({"filter": {"limit": 10}}))
        .await;
    assert!(!logs.as_array().unwrap().is_empty());

    let events = mcp
        .call_tool_json("events_list", json!({"cursor": 0, "limit": 5}))
        .await;
    assert_eq!(events["events"].as_array().unwrap().len(), 5);
    assert_eq!(events["has_more"], true);
    let next_cursor = events["cursor"].as_u64().expect("next cursor");
    let next_page = mcp
        .call_tool_json("events_list", json!({"cursor": next_cursor, "limit": 5}))
        .await;
    let first_seq = next_page["events"][0]["seq"].as_u64().unwrap();
    assert!(first_seq > next_cursor);

    let prompts = mcp.request("prompts/list", json!({})).await;
    assert_eq!(prompts["result"]["prompts"].as_array().unwrap().len(), 3);
    let prompt = mcp
        .request(
            "prompts/get",
            json!({"name": "complete_stk_push", "arguments": {"checkout_id": checkout_id}}),
        )
        .await;
    assert!(
        prompt["result"]["messages"][0]["content"]["text"]
            .as_str()
            .unwrap()
            .contains(&checkout_id)
    );

    let output = mcp.close().await;
    assert_eq!(output.stderr.len(), 0, "unexpected stderr output");
    callback_handle.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn mcp_read_only_and_full_profile_pagination() {
    let mut mcp = McpProcess::start(&["--memory", "mcp", "--read-only"]).await;
    let tools = mcp.request("tools/list", json!({})).await;
    let tools = tools["result"]["tools"].as_array().unwrap();
    assert!(
        tools
            .iter()
            .all(|tool| tool["annotations"]["readOnlyHint"] == true
                || tool["name"] == "actions_call")
    );
    let denied = mcp
        .call_tool(
            "actions_call",
            json!({"name": "create_user", "arguments": {"name": "A", "phone": "1", "balance": 1.0, "pin": "1234"}}),
        )
        .await;
    assert_eq!(denied["isError"], true);
    let denied_json: Value =
        serde_json::from_str(denied["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(denied_json["error"]["kind"], "read_only");
    mcp.close().await;

    let mut mcp = McpProcess::start(&["--memory", "mcp", "--profile", "full"]).await;
    let mut names = Vec::new();
    let mut cursor: Option<String> = None;
    let mut pages = 0;
    loop {
        let params = match &cursor {
            Some(cursor) => json!({"cursor": cursor}),
            None => json!({}),
        };
        let response = mcp.request("tools/list", params).await;
        let page = response["result"]["tools"].as_array().unwrap();
        for tool in page {
            names.push(tool["name"].as_str().unwrap().to_string());
        }
        pages += 1;
        cursor = response["result"]["nextCursor"]
            .as_str()
            .map(str::to_string);
        if cursor.is_none() {
            break;
        }
    }
    assert_eq!(pages, 4);
    assert_eq!(names.len(), 91);
    assert_eq!(
        names.iter().collect::<std::collections::HashSet<_>>().len(),
        91
    );
    assert_eq!(names[6], "get_businesses");
    assert!(names.contains(&"delete_business".to_string()));
    mcp.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn mcp_file_stdio_hosts_discovery_runtime_and_cleans_up() {
    let dir = tempfile::tempdir().expect("tempdir");
    let data_dir = dir.path().join("data");
    let data_dir_arg = data_dir.to_string_lossy().to_string();

    let mut mcp = McpProcess::start(&["--data-dir", &data_dir_arg, "mcp"]).await;
    let health = mcp.call_tool_json("runtime_health", json!({})).await;
    assert_eq!(health["storage"], "file");
    assert_eq!(health["runtime_kind"], "cli");

    let descriptor_path = data_dir.join("runtime.json");
    let descriptor: Value =
        serde_json::from_slice(&std::fs::read(&descriptor_path).expect("runtime descriptor"))
            .expect("descriptor json");
    assert_eq!(descriptor["kind"], "cli");
    let url = descriptor["url"].as_str().unwrap().to_string();

    let output = Command::new(env!("CARGO_BIN_EXE_pesa"))
        .args(["--url", &url, "--json", "health"])
        .output()
        .await
        .expect("health command");
    assert!(output.status.success(), "attached health failed");
    let health: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(health["runtime_kind"], "cli");

    mcp.close().await;
    assert!(
        !descriptor_path.exists(),
        "stdio mcp should remove descriptor when it owns the runtime"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn mcp_attaches_to_active_runtime_and_shares_events() {
    let mut server = start_control_server(ControlServerConfig {
        runtime: RuntimeConfig::memory(),
        kind: pesa_runtime::RuntimeKind::Cli,
        host: "127.0.0.1".to_string(),
        port: 0,
        webroot: None,
        mcp: McpHostConfig::disabled(),
        bootstrap: None,
    })
    .await
    .expect("start control server");
    let url = server.url();

    let mut mcp = McpProcess::start(&["--url", &url, "mcp"]).await;
    let health = mcp.call_tool_json("runtime_health", json!({})).await;
    assert_eq!(health["control_url"], url);

    let user = mcp
        .call_tool_json(
            "create_user",
            json!({
                "name": "From MCP",
                "phone": "254700000222",
                "balance": 20.0,
                "pin": "1234"
            }),
        )
        .await;
    assert_eq!(user["name"], "From MCP");

    let client = pesa_runtime::ControlClient::new(&url);
    let users = client
        .call("get_users", json!({}))
        .await
        .expect("get users");
    assert_eq!(users.as_array().unwrap().len(), 1);

    client
        .call(
            "create_user",
            json!({
                "name": "From UI",
                "phone": "254700000333",
                "balance": 30.0,
                "pin": "1234"
            }),
        )
        .await
        .expect("create user via control plane");
    let events = mcp
        .call_tool_json("events_list", json!({"event": "user_created", "cursor": 0}))
        .await;
    let events = events["events"].as_array().expect("events");
    assert_eq!(events.len(), 2);
    assert_eq!(events[1]["payload"]["name"], "From UI");

    mcp.close().await;
    assert_eq!(client.health().await.expect("server alive")["status"], "ok");
    server.shutdown().await.expect("shutdown server");
}

#[tokio::test(flavor = "multi_thread")]
async fn mcp_http_endpoint_and_desktop_gate_toggle() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_pesa"))
        .args(["--memory", "serve", "--port", "0", "--json", "--mcp"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn serve --mcp");
    let stdout = child.stdout.take().unwrap();
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    tokio::time::timeout(Duration::from_secs(60), reader.read_line(&mut line))
        .await
        .expect("readiness timeout")
        .expect("readiness read");
    let ready: Value = serde_json::from_str(line.trim()).unwrap();
    assert_eq!(ready["mcp_enabled"], true);
    let mcp_url = ready["mcp_url"].as_str().unwrap().to_string();
    let control_url = ready["url"].as_str().unwrap().to_string();

    let client = reqwest::Client::new();
    let init = client
        .post(&mcp_url)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream")
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "http-test", "version": "1.0"}
            }
        }))
        .send()
        .await
        .expect("mcp initialize");
    assert_eq!(init.status(), 200);
    let session = init
        .headers()
        .get("mcp-session-id")
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let rejected = client
        .post(&mcp_url)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream")
        .header("Origin", "https://evil.example")
        .json(&json!({"jsonrpc": "2.0", "id": 1, "method": "ping", "params": {}}))
        .send()
        .await
        .expect("origin request");
    assert_eq!(rejected.status(), 403);

    let stats = client
        .post(&mcp_url)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream")
        .json(&json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}}));
    let stats = match &session {
        Some(session) => stats.header("Mcp-Session-Id", session),
        None => stats,
    };
    let response = stats.send().await.expect("tools list");
    assert_eq!(response.status(), 200);

    let shutdown = pesa_runtime::ControlClient::new(&control_url);
    shutdown
        .call("shutdown", Value::Null)
        .await
        .expect("shutdown");
    let status = tokio::time::timeout(Duration::from_secs(15), child.wait())
        .await
        .expect("serve shutdown timeout")
        .expect("wait serve");
    assert!(status.success());

    let mut server = start_control_server(ControlServerConfig {
        runtime: RuntimeConfig::memory(),
        kind: pesa_runtime::RuntimeKind::Desktop,
        host: "127.0.0.1".to_string(),
        port: 0,
        webroot: None,
        mcp: McpHostConfig::follow_settings(McpOptions::default()),
        bootstrap: None,
    })
    .await
    .expect("start desktop-like server");
    let url = server.url();
    assert_eq!(server.mcp_status().enabled, false);
    let disabled = client
        .post(format!("{url}/mcp"))
        .header("Content-Type", "application/json")
        .json(&json!({"jsonrpc": "2.0", "id": 1, "method": "ping", "params": {}}))
        .send()
        .await
        .expect("disabled mcp");
    assert_eq!(disabled.status(), 404);

    let control = pesa_runtime::ControlClient::new(&url);
    control
        .call(
            "set_settings",
            json!({
                "settings": {
                    "theme": "dark",
                    "server_log_level": "Info",
                    "encryption_keys": null,
                    "custom_keymaps": null,
                    "mcp_enabled": true
                }
            }),
        )
        .await
        .expect("enable mcp setting");
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if server.mcp_status().enabled {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("mcp gate live enable timeout");
    assert_eq!(server.mcp_status().url, Some(format!("{url}/mcp")));
    let health = control.health().await.unwrap();
    assert_eq!(health["mcp_enabled"], true);
    assert_eq!(health["mcp_url"], format!("{url}/mcp"));

    control
        .call(
            "set_settings",
            json!({
                "settings": {
                    "theme": "dark",
                    "server_log_level": "Info",
                    "encryption_keys": null,
                    "custom_keymaps": null,
                    "mcp_enabled": false
                }
            }),
        )
        .await
        .expect("disable mcp setting");
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if !server.mcp_status().enabled {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("mcp gate live disable timeout");
    assert_eq!(server.mcp_status().url, None);
    server.shutdown().await.expect("shutdown server");
}
