#![cfg(feature = "cli")]

use std::process::Stdio;
use std::time::Duration;

use serde_json::Value;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};

struct TestServer {
    child: Child,
    url: String,
    ready: Value,
}

impl TestServer {
    async fn start(extra_args: &[String]) -> Self {
        Self::start_with_env(extra_args, &[]).await
    }

    async fn start_with_env(extra_args: &[String], envs: &[(&str, &str)]) -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_pesa"));
        command
            .args(["serve", "--host", "127.0.0.1", "--port", "0", "--json"])
            .args(extra_args)
            .env_remove("PESA_BOOTSTRAP")
            .env_remove("PESA_BOOTSTRAP_FILE")
            .env_remove("PESA_BOOTSTRAP_OVERRIDE")
            .envs(envs.iter().copied())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        let mut child = command.spawn().expect("spawn pesa serve");
        let stdout = child.stdout.take().expect("server stdout");
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        tokio::time::timeout(Duration::from_secs(60), reader.read_line(&mut line))
            .await
            .expect("server readiness timeout")
            .expect("read server readiness");
        let ready: Value =
            serde_json::from_str(line.trim()).expect("server readiness must be JSON");
        assert_eq!(ready["ready"], true);
        assert_eq!(ready["type"], "ready");
        let url = ready["url"].as_str().expect("readiness url").to_string();

        tokio::spawn(async move {
            let mut line = String::new();
            while reader.read_line(&mut line).await.unwrap_or(0) > 0 {
                line.clear();
            }
        });

        Self { child, url, ready }
    }

    async fn shutdown(mut self) {
        let output = run_attached(&self.url, &["call", "shutdown"]).await;
        assert!(
            output.status.success(),
            "shutdown failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let status = tokio::time::timeout(Duration::from_secs(15), self.child.wait())
            .await
            .expect("server shutdown timeout")
            .expect("wait for server");
        assert!(status.success(), "server exited with {status}");
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        let _ = self.child.start_kill();
    }
}

async fn run_pesa(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_pesa"))
        .args(args)
        .output()
        .await
        .expect("run pesa")
}

async fn run_attached(url: &str, args: &[&str]) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_pesa"));
    command.arg("--url").arg(url).arg("--json").args(args);
    command.output().await.expect("run pesa attached")
}

fn parse_json_output(output: &std::process::Output) -> Value {
    assert!(
        output.status.success(),
        "command failed with {:?}: stdout={} stderr={}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap_or_else(|err| {
        panic!(
            "invalid json output ({err}): {}",
            String::from_utf8_lossy(&output.stdout)
        )
    })
}

async fn json_attached(url: &str, args: &[&str]) -> Value {
    let output = run_attached(url, args).await;
    parse_json_output(&output)
}

#[tokio::test(flavor = "multi_thread")]
async fn headless_server_action_event_and_stk_flow() {
    let server = TestServer::start(&["--memory".to_string()]).await;
    let url = server.url.clone();

    let health = json_attached(&url, &["health"]).await;
    assert_eq!(health["status"], "ok");
    assert_eq!(health["storage"], "memory");
    assert_eq!(health["runtime_kind"], "cli");

    let actions_output = run_pesa(&["--json", "actions", "list"]).await;
    let actions = parse_json_output(&actions_output);
    let actions = actions.as_array().expect("action list");
    assert_eq!(actions.len(), 85);
    assert!(actions.iter().any(|action| action["name"] == "create_user"));

    let schema_output = run_pesa(&["--json", "actions", "schema", "get_app_info"]).await;
    let schema = parse_json_output(&schema_output);
    assert_eq!(schema["name"], "get_app_info");
    assert!(schema["args_schema"].is_object());

    let human_list = run_pesa(&["actions", "list"]).await;
    assert!(human_list.status.success());
    let human_list_text = String::from_utf8_lossy(&human_list.stdout);
    assert!(
        human_list_text.contains("create_user <name> <phone> <balance> <pin>\t"),
        "unexpected actions list output: {human_list_text}"
    );

    let filtered_list = run_pesa(&["actions", "list", "--filter", "stk"]).await;
    assert!(filtered_list.status.success());
    let filtered_text = String::from_utf8_lossy(&filtered_list.stdout);
    assert!(filtered_text.contains("list_pending_stk_prompts"));
    assert!(!filtered_text.contains("create_user"));

    let human_schema = run_pesa(&["actions", "schema", "create_project"]).await;
    assert!(human_schema.status.success());
    let human_schema_text = String::from_utf8_lossy(&human_schema.stdout);
    assert!(human_schema_text.contains("pesa create_project input=<json>"));
    assert!(human_schema_text.contains("pesa call create_project --arg input=<json>"));
    assert!(human_schema_text.contains("business_id (required) integer (uint32)"));

    let show_alias = run_pesa(&["actions", "show", "get_users"]).await;
    assert!(show_alias.status.success());
    assert!(String::from_utf8_lossy(&show_alias.stdout).contains("Usage:"));

    let call_help = run_pesa(&["call", "--help"]).await;
    assert!(call_help.status.success());
    let call_help_text = String::from_utf8_lossy(&call_help.stdout);
    assert!(call_help_text.contains("pesa actions list"));
    assert!(call_help_text.contains("pesa actions schema <ACTION>"));

    let action_help = run_pesa(&["create_user", "--help"]).await;
    assert!(action_help.status.success());
    let action_help_text = String::from_utf8_lossy(&action_help.stdout);
    assert!(action_help_text.contains("--name <STRING>"));
    assert!(action_help_text.contains("--phone <STRING>"));

    let info = json_attached(&url, &["get_app_info"]).await;
    assert_eq!(info["version"], env!("CARGO_PKG_VERSION"));

    let user = json_attached(
        &url,
        &[
            "create_user",
            "name=Alice",
            "phone=254700000111",
            "balance=100",
            "pin=1234",
        ],
    )
    .await;
    assert_eq!(user["name"], "Alice");
    assert_eq!(user["balance"], 10000);

    let second_user = json_attached(
        &url,
        &[
            "create_user",
            "--name",
            "Bob",
            "--phone",
            "254700000112",
            "--balance",
            "50.5",
            "--pin",
            "4321",
        ],
    )
    .await;
    assert_eq!(second_user["name"], "Bob");
    assert_eq!(second_user["balance"], 5050);

    let users = json_attached(&url, &["call", "get_users"]).await;
    assert_eq!(users.as_array().unwrap().len(), 2);

    let wrapped = json_attached(&url, &["users", "list"]).await;
    assert_eq!(wrapped.as_array().unwrap().len(), 2);

    let missing_sandbox = run_attached(&url, &["sandbox", "start", "1"]).await;
    assert_eq!(missing_sandbox.status.code(), Some(1));
    let missing_sandbox_text = String::from_utf8_lossy(&missing_sandbox.stderr);
    assert!(
        missing_sandbox_text.contains("Project 1 not found"),
        "unexpected missing project error: {missing_sandbox_text}"
    );

    let business = json_attached(
        &url,
        &[
            "call",
            "create_business",
            "--args",
            r#"{"input":{"name":"Biz","short_code":"123456","initial_working_balance":1000.0,"initial_utility_balance":0.0}}"#,
        ],
    )
    .await;
    let business_id = business["id"].as_u64().expect("business id");
    assert!(business_id > 0);

    let project_args = format!(
        r#"{{"input":{{"business_id":{business_id},"name":"Proj","callback_url":null,"simulation_mode":"Realistic","stk_delay":0,"txn_delay":0,"prefix":null}}}}"#
    );
    let project = json_attached(
        &url,
        &["call", "create_project", "--args", project_args.as_str()],
    )
    .await;
    assert_eq!(project["id"], 1);

    let sandbox = json_attached(&url, &["sandbox", "start", "1"]).await;
    assert!(sandbox.as_str().unwrap().starts_with("http://127.0.0.1:"));

    let starting = json_attached(
        &url,
        &[
            "events",
            "wait",
            "sandbox_status",
            "--cursor",
            "0",
            "--timeout-ms",
            "2000",
        ],
    )
    .await;
    assert_eq!(starting["event"], "sandbox_status");
    assert_eq!(starting["payload"]["status"], "starting");

    let tail = json_attached(
        &url,
        &[
            "events",
            "tail",
            "--cursor",
            "0",
            "--max-events",
            "1",
            "--timeout-ms",
            "2000",
        ],
    )
    .await;
    assert_eq!(tail["event"], "user_created");

    let status = json_attached(&url, &["sandbox", "status", "1"]).await;
    assert_eq!(status["status"], "on");

    let running = json_attached(&url, &["sandbox", "list"]).await;
    assert_eq!(running.as_array().unwrap().len(), 1);

    let snapshot_response = reqwest::get(format!("{url}/snapshot"))
        .await
        .expect("fetch runtime snapshot");
    assert!(snapshot_response.status().is_success());
    let snapshot: Value = snapshot_response
        .json()
        .await
        .expect("parse runtime snapshot");
    assert!(snapshot["cursor"].as_u64().unwrap() >= 3);
    assert_eq!(snapshot["users"].as_array().unwrap().len(), 2);
    assert_eq!(snapshot["businesses"].as_array().unwrap().len(), 2);
    assert_eq!(snapshot["projects"].as_array().unwrap().len(), 1);
    assert_eq!(snapshot["sandboxes"].as_array().unwrap().len(), 1);
    assert!(snapshot["settings"].is_object());
    assert!(snapshot["api_logs"].is_array());
    assert!(snapshot["pending_stk_prompts"].is_array());
    assert!(snapshot["pending_b2b_express_prompts"].is_array());

    json_attached(&url, &["sandbox", "stop", "1"]).await;

    let events = json_attached(&url, &["events", "list"]).await;
    assert!(events["cursor"].as_u64().unwrap() >= 3);
    assert!(events["events"].as_array().unwrap().iter().any(|event| {
        event["event"] == "sandbox_status" && event["payload"]["status"] == "off"
    }));

    let pending = json_attached(&url, &["stk", "pending"]).await;
    assert!(pending.as_array().unwrap().is_empty());
    let resolved = json_attached(&url, &["stk", "resolve", "missing", "--cancel"]).await;
    assert_eq!(resolved, false);

    let b2b_express_pending = json_attached(&url, &["b2b-express", "pending"]).await;
    assert!(b2b_express_pending.as_array().unwrap().is_empty());
    let b2b_express_resolved =
        json_attached(&url, &["b2b-express", "resolve", "missing", "--cancel"]).await;
    assert_eq!(b2b_express_resolved, false);

    let timeout_output = run_attached(
        &url,
        &["events", "wait", "settings_updated", "--timeout-ms", "100"],
    )
    .await;
    assert_eq!(timeout_output.status.code(), Some(4));
    let timeout_error: Value =
        serde_json::from_slice(&timeout_output.stderr).expect("structured timeout error");
    assert_eq!(timeout_error["error"]["kind"], "timeout");

    server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn serve_applies_bootstrap_environment() {
    let server = TestServer::start_with_env(
        &["--memory".to_string()],
        &[
            ("PESA_BUSINESS_NAME", "Env Business"),
            ("PESA_SHORTCODE", "600777"),
            ("PESA_CONSUMER_KEY", "env-consumer-key"),
            ("PESA_CONSUMER_SECRET", "env-consumer-secret"),
            ("PESA_PASSKEY", "env-passkey"),
            ("PESA_SANDBOX_HOST", "127.0.0.1"),
            ("PESA_SANDBOX_PORT", "0"),
            ("PESA_USER_COUNT", "2"),
            ("PESA_FIRST_USER_PHONE", "254700000701"),
            ("PESA_USER_BALANCE", "300"),
            ("PESA_USER_PIN", "5678"),
        ],
    )
    .await;
    let url = server.url.clone();
    assert_eq!(
        server.ready["bootstrap"]["business"]["name"],
        "Env Business"
    );
    assert_eq!(server.ready["bootstrap"]["business"]["shortCode"], "600777");
    assert_eq!(
        server.ready["bootstrap"]["credentials"]["consumerKey"],
        "env-consumer-key"
    );
    assert_eq!(
        server.ready["bootstrap"]["credentials"]["consumerSecret"],
        "env-consumer-secret"
    );
    assert_eq!(
        server.ready["bootstrap"]["credentials"]["passkey"],
        "env-passkey"
    );
    assert_eq!(
        server.ready["bootstrap"]["users"].as_array().unwrap().len(),
        2
    );
    assert_eq!(
        server.ready["bootstrap"]["users"][0]["phone"],
        "254700000701"
    );
    assert_eq!(
        server.ready["bootstrap"]["users"][1]["phone"],
        "254700000702"
    );
    assert!(
        server.ready["bootstrap"]["sandbox"]["url"]
            .as_str()
            .unwrap()
            .starts_with("http://127.0.0.1:")
    );

    let users = json_attached(&url, &["call", "get_users"]).await;
    let users = users.as_array().unwrap();
    assert_eq!(users.len(), 2);
    assert!(
        users
            .iter()
            .all(|user| user["balance"] == 30000 && user["pin"] == "5678")
    );

    let project_id = server.ready["bootstrap"]["project"]["id"].as_u64().unwrap();
    let project = json_attached(
        &url,
        &[
            "call",
            "get_project",
            "--args",
            &format!(r#"{{"id":{project_id}}}"#),
        ],
    )
    .await;
    assert_eq!(project["consumer_key"], "env-consumer-key");
    assert_eq!(project["consumer_secret"], "env-consumer-secret");
    assert_eq!(project["passkey"], "env-passkey");

    let sandboxes = json_attached(&url, &["sandbox", "list"]).await;
    assert_eq!(sandboxes.as_array().unwrap().len(), 1);
    assert_eq!(sandboxes[0]["status"], "on");

    server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn file_server_persists_across_restarts() {
    let dir = tempfile::tempdir().expect("tempdir");
    let data_dir = dir.path().join("data");
    let args = vec![
        "--data-dir".to_string(),
        data_dir.to_string_lossy().to_string(),
    ];

    let server = TestServer::start(&args).await;
    let url = server.url.clone();
    let health = json_attached(&url, &["health"]).await;
    assert_eq!(health["storage"], "file");
    assert_eq!(health["data_dir"], data_dir.to_string_lossy().as_ref());
    assert_eq!(health["runtime_kind"], "cli");

    let account_id = json_attached(
        &url,
        &[
            "call",
            "create_account",
            "--args",
            r#"{"accountType":"user","initialBalance":1234}"#,
        ],
    )
    .await;
    assert!(account_id.as_u64().is_some());
    server.shutdown().await;

    let restarted = TestServer::start(&args).await;
    let url = restarted.url.clone();
    let account_args = format!(r#"{{"id":{account_id}}}"#);
    let account = json_attached(
        &url,
        &["call", "get_account", "--args", account_args.as_str()],
    )
    .await;
    assert_eq!(account["balance"], 1234);
    restarted.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn cli_auto_discovers_and_attaches_to_file_runtime() {
    let dir = tempfile::tempdir().expect("tempdir");
    let data_dir = dir.path().join("data");
    let data_dir_arg = data_dir.to_string_lossy().to_string();
    let args = vec!["--data-dir".to_string(), data_dir_arg.clone()];

    let server = TestServer::start(&args).await;
    let descriptor_path = data_dir.join("runtime.json");
    assert!(
        descriptor_path.exists(),
        "control server should publish runtime.json"
    );

    let health_output = run_pesa(&["--data-dir", &data_dir_arg, "--json", "health"]).await;
    let health = parse_json_output(&health_output);
    assert_eq!(health["control_url"], server.url);
    assert_eq!(health["data_dir"], data_dir_arg);
    assert_eq!(health["runtime_kind"], "cli");

    let created_output = run_pesa(&[
        "--data-dir",
        &data_dir_arg,
        "--json",
        "create_user",
        "name=Auto",
        "phone=254700000333",
        "balance=25",
        "pin=1234",
    ])
    .await;
    let created = parse_json_output(&created_output);
    assert_eq!(created["name"], "Auto");
    assert_eq!(created["balance"], 2500);

    let users = json_attached(&server.url, &["users", "list"]).await;
    assert_eq!(users.as_array().unwrap().len(), 1);
    assert_eq!(users[0]["name"], "Auto");
    assert!(
        descriptor_path.exists(),
        "attached CLI command must not stop the discovered runtime"
    );

    let duplicate = run_pesa(&[
        "--data-dir",
        &data_dir_arg,
        "serve",
        "--port",
        "0",
        "--json",
    ])
    .await;
    assert_eq!(duplicate.status.code(), Some(1));
    let duplicate_text = String::from_utf8_lossy(&duplicate.stderr);
    assert!(
        duplicate_text.contains("A cli runtime is already active"),
        "unexpected duplicate serve output: {duplicate_text}"
    );
    assert!(
        duplicate_text.contains("attach to it automatically without --url"),
        "duplicate serve error should not imply --url is required: {duplicate_text}"
    );

    server.shutdown().await;
    assert!(
        !descriptor_path.exists(),
        "control server should remove runtime.json on shutdown"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn live_runtime_commands_fail_cleanly_when_no_runtime_is_active() {
    let dir = tempfile::tempdir().expect("tempdir");
    let data_dir = dir.path().join("data");
    let data_dir_arg = data_dir.to_string_lossy().to_string();

    let output = run_pesa(&[
        "--data-dir",
        &data_dir_arg,
        "--json",
        "sandbox",
        "start",
        "1",
    ])
    .await;
    assert_eq!(output.status.code(), Some(1));
    let err: Value = serde_json::from_slice(&output.stderr).expect("structured error");
    assert_eq!(err["error"]["kind"], "no_runtime");
    let message = err["error"]["message"].as_str().unwrap();
    assert!(message.contains("pesa serve"));
    assert!(message.contains("automatically without --url"));
    assert!(message.contains(&data_dir_arg));
    assert!(
        !data_dir.join("database.sqlite").exists(),
        "live-only command should fail before starting an embedded runtime"
    );

    let spawn_event = run_pesa(&["--spawn", "--memory", "--json", "events", "list"]).await;
    assert_eq!(spawn_event.status.code(), Some(1));
    let spawn_err: Value = serde_json::from_slice(&spawn_event.stderr).expect("structured error");
    assert_eq!(spawn_err["error"]["kind"], "no_runtime");
    assert!(
        spawn_err["error"]["message"]
            .as_str()
            .unwrap()
            .contains("cannot use one-shot --spawn")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn spawned_runtime_runs_one_shot_command() {
    let output = run_pesa(&["--spawn", "--memory", "--json", "call", "get_app_info"]).await;
    let info = parse_json_output(&output);
    assert_eq!(info["name"], "pesa-core");
}

#[tokio::test(flavor = "multi_thread")]
async fn self_test_command_reports_structured_result() {
    let output = run_pesa(&[
        "--memory",
        "--json",
        "self-test",
        "--mode",
        "fresh",
        "--timeout-secs",
        "120",
    ])
    .await;
    let result = parse_json_output(&output);
    assert_eq!(result["status"], "passed");
    assert_eq!(result["mode"], "Fresh");
    assert!(result["events"].as_array().unwrap().len() > 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn invalid_action_args_exit_with_structured_error() {
    let output = run_pesa(&["--memory", "--json", "call", "get_project", "--args", "{}"]).await;
    assert_eq!(output.status.code(), Some(2));
    let err: Value = serde_json::from_slice(&output.stderr).expect("structured error");
    assert_eq!(err["error"]["kind"], "invalid_args");
}

#[tokio::test(flavor = "multi_thread")]
async fn unknown_action_includes_discovery_hint() {
    let output = run_pesa(&["--memory", "--json", "call", "not_a_real_action"]).await;
    assert_eq!(output.status.code(), Some(2));
    let err: Value = serde_json::from_slice(&output.stderr).expect("structured error");
    assert_eq!(err["error"]["kind"], "unknown_action");
    let message = err["error"]["message"].as_str().unwrap();
    assert!(message.contains("pesa actions list"));
    assert!(message.contains("pesa actions schema <ACTION>"));
}
