use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use pesa_actions::{ActionError, describe_actions, events::describe_events};
use pesa_core::EventEmitter;
use pesa_core::app::PesaApp;
use pesa_core::events::{APP_EVENT_NAMES, APP_EVENT_VERSION, AppEvent};
use pesa_core::server::api::b2b_express_checkout::ui::{
    B2bExpressPromptBroker, B2bExpressPromptResponse, PendingB2bExpressPrompt,
};
use pesa_core::server::api::stkpush::ui::{PendingStkPrompt, StkPromptBroker, UserResponse};
use pesa_core::settings::SettingsManager;
use pesa_core::tests::TestDb;
use serde_json::{Value, json};

const EXPECTED_ACTION_COUNT: usize = 85;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates directory")
        .parent()
        .expect("workspace root")
        .to_path_buf()
}

#[test]
fn action_descriptors_are_unique_and_well_formed() {
    let actions = describe_actions();
    assert_eq!(actions.len(), EXPECTED_ACTION_COUNT);

    let mut names = HashSet::new();
    for action in &actions {
        assert!(
            names.insert(action.name.clone()),
            "duplicate action name: {}",
            action.name
        );
        assert!(
            !action.name.is_empty()
                && action
                    .name
                    .chars()
                    .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_'),
            "action name is not canonical snake_case: {}",
            action.name
        );
        assert!(
            !action.description.trim().is_empty(),
            "action '{}' is missing a description",
            action.name
        );
        assert!(
            action.args_schema.is_object(),
            "action '{}' has a non-object args schema",
            action.name
        );
        assert!(
            action.result_schema.is_object(),
            "action '{}' has a non-object result schema",
            action.name
        );
        assert!(
            !action.ui_only,
            "action '{}' unexpectedly marked ui_only",
            action.name
        );
        assert!(
            action.exposures.rpc && action.exposures.ui,
            "action '{}' is not exposed through both RPC and UI adapters",
            action.name
        );
        if action.mcp_core {
            assert!(
                action.exposures.mcp,
                "core MCP action '{}' must also be MCP exposed",
                action.name
            );
            assert!(
                action.mcp_priority < 1000,
                "core MCP action '{}' must have a priority below non-core tools",
                action.name
            );
        }
    }

    assert_eq!(
        names.len(),
        EXPECTED_ACTION_COUNT,
        "every action must be registered exactly once"
    );
}

#[test]
fn event_descriptors_match_core_event_contract() {
    let events = describe_events();
    assert_eq!(
        events.len(),
        APP_EVENT_NAMES.len(),
        "event descriptors must cover every core event"
    );

    let descriptor_names: Vec<&str> = events.iter().map(|event| event.name.as_str()).collect();
    assert_eq!(descriptor_names, APP_EVENT_NAMES);

    let unique: HashSet<&str> = descriptor_names.iter().copied().collect();
    assert_eq!(unique.len(), descriptor_names.len(), "duplicate event name");

    let contract = pesa_actions::events::event_contract();
    assert_eq!(contract.version, APP_EVENT_VERSION);
    assert_eq!(contract.events.len(), events.len());

    for event in &events {
        assert!(
            !event.description.trim().is_empty(),
            "event '{}' is missing a description",
            event.name
        );
        assert!(
            event.payload_schema.is_object(),
            "event '{}' has a non-object payload schema",
            event.name
        );
        assert_eq!(
            pesa_actions::events::event_schema_for(&event.name),
            Some(event.payload_schema.clone())
        );
    }
}

#[test]
fn checked_in_contract_artifacts_are_fresh() {
    let root = workspace_root();

    let expected_actions =
        serde_json::to_string_pretty(&pesa_actions::schema::action_contract_json()).unwrap() + "\n";
    let actual_actions =
        fs::read_to_string(root.join("schema/actions.json")).expect("schema/actions.json");
    assert_eq!(
        actual_actions, expected_actions,
        "schema/actions.json is stale; run `cargo run -q -p pesa-actions --bin export_contract`"
    );

    let expected_events =
        serde_json::to_string_pretty(&pesa_actions::schema::event_contract_json()).unwrap() + "\n";
    let actual_events =
        fs::read_to_string(root.join("schema/events.json")).expect("schema/events.json");
    assert_eq!(
        actual_events, expected_events,
        "schema/events.json is stale; run `cargo run -q -p pesa-actions --bin export_contract`"
    );

    let expected_ts = pesa_actions::ts::generate_typescript();
    for path in [
        "web/src/lib/generated/contract.ts",
        "packages/client/src/generated/contract.ts",
    ] {
        let actual_ts =
            fs::read_to_string(root.join(path)).unwrap_or_else(|_| panic!("{path} is missing"));
        assert_eq!(
            actual_ts, expected_ts,
            "{path} is stale; run `cargo run -q -p pesa-actions --bin export_contract`"
        );
    }
}

#[test]
fn adapters_use_shared_dispatch_and_removed_scope_is_absent() {
    let root = workspace_root();

    assert!(!root.join("crates/pesa-lua").exists());
    assert!(!root.join("crates/pesa-ratatui").exists());

    let workspace = fs::read_to_string(root.join("Cargo.toml")).unwrap();
    assert!(!workspace.contains("pesa-lua"));
    assert!(!workspace.contains("pesa-ratatui"));

    let axum = fs::read_to_string(root.join("crates/pesa-axum/src/lib.rs")).unwrap();
    let tauri = fs::read_to_string(root.join("crates/pesa-tauri/src/lib.rs")).unwrap();
    let provider = fs::read_to_string(root.join("web/src/lib/tauri/api-provider.ts")).unwrap();

    assert!(
        axum.contains("pesa_actions::dispatch"),
        "Axum RPC handler must delegate to the shared action dispatcher"
    );
    assert!(
        tauri.contains("pesa_actions::dispatch"),
        "Tauri action command must delegate to the shared action dispatcher"
    );
    assert!(
        tauri.contains("tauri::generate_handler!") && tauri.contains("action"),
        "Tauri must expose the generic action command"
    );
    assert!(
        provider.contains("invoke<T>('action'"),
        "Tauri frontend provider must route actions through the generic command"
    );

    for source in [&axum, &tauri] {
        assert!(!source.contains("pesa_lua"));
        assert!(!source.contains("ScriptManager"));
        assert!(!source.contains("scripts_"));
    }

    let api = fs::read_to_string(root.join("web/src/lib/api.ts")).unwrap();
    let generated = fs::read_to_string(root.join("web/src/lib/generated/contract.ts")).unwrap();
    assert!(api.contains("export * from './generated/contract'"));
    assert!(!generated.contains("createActionInvoker"));
    assert!(!generated.contains("ACTION_METADATA"));
    assert!(generated.contains("export const provideInvoke"));
    assert!(generated.contains("export async function getAccount("));
    assert!(generated.contains("export async function transfer("));
}

struct NoopEventManager;

impl EventEmitter for NoopEventManager {
    fn emit(&self, _event: &AppEvent) -> anyhow::Result<()> {
        Ok(())
    }
}

struct NoopB2bExpressPromptBroker;

impl B2bExpressPromptBroker for NoopB2bExpressPromptBroker {
    fn try_register(
        &self,
        _prompt: PendingB2bExpressPrompt,
    ) -> anyhow::Result<tokio::sync::oneshot::Receiver<B2bExpressPromptResponse>> {
        anyhow::bail!("NoopB2bExpressPromptBroker does not accept prompts")
    }

    fn resolve(
        &self,
        _request_ref_id: &str,
        _result: B2bExpressPromptResponse,
    ) -> anyhow::Result<bool> {
        Ok(false)
    }

    fn remove(&self, _request_ref_id: &str) {}

    fn list_pending(&self) -> Vec<PendingB2bExpressPrompt> {
        Vec::new()
    }

    fn timeout(&self) -> std::time::Duration {
        std::time::Duration::from_secs(30)
    }
}

struct NoopStkPromptBroker;

impl StkPromptBroker for NoopStkPromptBroker {
    fn try_register(
        &self,
        _prompt: PendingStkPrompt,
    ) -> anyhow::Result<tokio::sync::oneshot::Receiver<UserResponse>> {
        anyhow::bail!("NoopStkPromptBroker does not accept prompts")
    }

    fn resolve(&self, _checkout_id: &str, _result: UserResponse) -> anyhow::Result<bool> {
        Ok(false)
    }

    fn remove(&self, _checkout_id: &str) {}

    fn list_pending(&self) -> Vec<PendingStkPrompt> {
        Vec::new()
    }

    fn timeout(&self) -> std::time::Duration {
        std::time::Duration::from_secs(30)
    }
}

#[tokio::test]
async fn dispatch_round_trips_actions_and_reports_errors() {
    let db = TestDb::in_memory().await.expect("in-memory test db");
    let dir = tempfile::tempdir().expect("temp dir");
    let settings = SettingsManager::new(dir.path().join("settings.json"))
        .await
        .expect("settings manager");
    let event_manager = Arc::new(NoopEventManager);
    let mut app = PesaApp::new(
        db.conn.clone(),
        settings,
        event_manager,
        Arc::new(NoopStkPromptBroker),
        Arc::new(NoopB2bExpressPromptBroker),
        dir.path(),
    )
    .await
    .expect("test app");

    let expected =
        serde_json::to_value(pesa_core::info::get_app_info().await.expect("app info")).unwrap();
    let result = pesa_actions::dispatch(app.context.as_ref(), "get_app_info", Value::Null)
        .await
        .expect("dispatch get_app_info");
    assert_eq!(result, expected);

    let generated = pesa_actions::dispatch(app.context.as_ref(), "generate_user", json!({}))
        .await
        .expect("dispatch generate_user");
    assert!(generated.get("phone").is_some());
    assert!(generated.get("name").is_some());

    let err = pesa_actions::dispatch(app.context.as_ref(), "does_not_exist", Value::Null)
        .await
        .unwrap_err();
    assert!(matches!(err, ActionError::UnknownAction(ref name) if name == "does_not_exist"));

    let err = pesa_actions::dispatch(app.context.as_ref(), "get_project", json!({}))
        .await
        .unwrap_err();
    assert!(matches!(
        err,
        ActionError::InvalidArgs { ref action, .. } if action == "get_project"
    ));

    let err = pesa_actions::dispatch(
        app.context.as_ref(),
        "get_project",
        json!({"id": "not-a-number"}),
    )
    .await
    .unwrap_err();
    assert!(matches!(
        err,
        ActionError::InvalidArgs { ref action, .. } if action == "get_project"
    ));

    app.shutdown().await.expect("clean shutdown");
}
