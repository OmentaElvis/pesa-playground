use std::time::Duration;

use chrono::Utc;
use pesa_core::{
    events::AppEvent,
    self_test::emitter::{TestFinishPayload, TestStatus},
    server::api::{
        b2b_express_checkout::ui::{
            B2bExpressPromptBroker, B2bExpressPromptResponse, PendingB2bExpressPrompt,
        },
        stkpush::ui::{PendingStkPrompt, StkPromptBroker, UserResponse},
    },
    settings::models::AppSettings,
};
use pesa_runtime::{
    AutoB2bExpressResponse, AutoStkResponse, B2bExpressPromptPolicy, Runtime, RuntimeConfig,
    RuntimeEventBus, StkPromptPolicy,
};
use serde_json::json;

fn sample_b2b_express_prompt(request_ref_id: &str) -> PendingB2bExpressPrompt {
    PendingB2bExpressPrompt {
        request_ref_id: request_ref_id.to_string(),
        project_id: 1,
        merchant_business_id: 2,
        merchant_business_name: "Merchant".to_string(),
        merchant_till_number: "123456".to_string(),
        vendor_name: "Vendor".to_string(),
        vendor_paybill_number: "654321".to_string(),
        amount: 10.0,
        payment_reference: "INV-1".to_string(),
        requested_at: Utc::now(),
    }
}

fn sample_prompt(checkout_id: &str) -> PendingStkPrompt {
    PendingStkPrompt {
        checkout_id: checkout_id.to_string(),
        project_id: 1,
        user_phone: "254700000001".to_string(),
        business_name: "Test Business".to_string(),
        amount: 10.0,
        requested_at: Utc::now(),
    }
}

#[tokio::test]
async fn file_runtime_boots_persists_and_shuts_down() {
    let temp = tempfile::tempdir().unwrap();
    let data_dir = temp.path().join("data");

    let mut runtime = Runtime::start(RuntimeConfig::file(&data_dir))
        .await
        .expect("start file runtime");

    let created = runtime
        .dispatch(
            "create_account",
            json!({"accountType": "user", "initialBalance": 1234}),
        )
        .await
        .expect("create account");
    let account_id = created.as_u64().expect("account id") as u32;

    let account = runtime
        .dispatch("get_account", json!({"id": account_id}))
        .await
        .expect("get account");
    assert_eq!(account["balance"], 1234);

    assert!(data_dir.join("database.sqlite").exists());
    assert!(data_dir.join("settings.json").exists());
    runtime.shutdown().await.expect("clean shutdown");

    let mut restarted = Runtime::start(RuntimeConfig::file(&data_dir))
        .await
        .expect("restart file runtime");
    let persisted = restarted
        .dispatch("get_account", json!({"id": account_id}))
        .await
        .expect("persisted account");
    assert_eq!(persisted["balance"], 1234);
    restarted.shutdown().await.expect("clean shutdown");
}

#[tokio::test]
async fn memory_runtimes_are_isolated_and_work_in_parallel() {
    let (mut runtime_a, mut runtime_b) = tokio::try_join!(
        Runtime::start(RuntimeConfig::memory()),
        Runtime::start(RuntimeConfig::memory())
    )
    .expect("start parallel memory runtimes");

    runtime_a
        .dispatch(
            "create_user",
            json!({"name": "Alice", "phone": "254700000010", "balance": 100.0, "pin": "1234"}),
        )
        .await
        .expect("create user in runtime a");

    let users_a = runtime_a
        .dispatch("get_users", json!({}))
        .await
        .expect("list users a");
    let users_b = runtime_b
        .dispatch("get_users", json!({}))
        .await
        .expect("list users b");
    assert_eq!(users_a.as_array().unwrap().len(), 1);
    assert!(users_b.as_array().unwrap().is_empty());

    runtime_a
        .prompt_broker()
        .try_register(sample_prompt("only-in-a"))
        .expect("register prompt in a");
    assert_eq!(runtime_a.prompts().list_pending().len(), 1);
    assert!(runtime_b.prompts().list_pending().is_empty());

    runtime_a.shutdown().await.expect("shutdown a");
    runtime_b.shutdown().await.expect("shutdown b");
}

#[tokio::test]
async fn event_bus_sequences_replays_and_waits() {
    let bus = RuntimeEventBus::new(4);

    let first = bus
        .publish(&AppEvent::SettingsUpdated(AppSettings::default()))
        .unwrap();
    let second = bus
        .publish(&AppEvent::SettingsUpdated(AppSettings::default()))
        .unwrap();
    assert_eq!(first.seq, 1);
    assert_eq!(second.seq, 2);
    assert_eq!(bus.cursor(), 2);

    let replayed = bus.history_since(Some(1));
    assert_eq!(replayed.len(), 1);
    assert_eq!(replayed[0].seq, 2);

    let mut subscription = bus.subscribe_from(Some(1));
    assert_eq!(subscription.next().await.unwrap().seq, 2);

    let waiter_bus = bus.clone();
    let publisher = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(20)).await;
        waiter_bus
            .publish(&AppEvent::SelfTestFinished(TestFinishPayload {
                status: TestStatus::Passed,
            }))
            .unwrap()
            .seq
    });
    let waited = bus
        .wait_for_event("self_test_finish", None, Duration::from_secs(1))
        .await
        .unwrap();
    assert_eq!(waited.event, "self_test_finish");
    assert_eq!(waited.seq, publisher.await.unwrap());

    let replayed_wait = bus
        .wait_for_event("self_test_finish", Some(0), Duration::from_secs(1))
        .await
        .unwrap();
    assert_eq!(replayed_wait.seq, waited.seq);

    for _ in 0..5 {
        bus.publish(&AppEvent::SettingsUpdated(AppSettings::default()))
            .unwrap();
    }
    let history = bus.history();
    assert_eq!(history.len(), 4);
    assert_eq!(history.last().unwrap().seq, bus.cursor());

    let timeout = bus
        .wait_for_event("missing_event", None, Duration::from_millis(10))
        .await
        .unwrap_err();
    assert!(timeout.to_string().contains("Timed out"));
}

#[tokio::test]
async fn runtime_prompts_resolve_first_wins_and_emit_event() {
    let policy = StkPromptPolicy {
        timeout: Duration::from_secs(5),
        auto_response: None,
        auto_response_delay: Duration::ZERO,
    };
    let mut runtime = Runtime::start(RuntimeConfig::memory().with_stk_prompt(policy))
        .await
        .expect("start runtime");

    let broker = runtime.prompt_broker();
    assert_eq!(broker.timeout(), Duration::from_secs(5));
    assert!(
        broker
            .try_register(sample_prompt("checkout-duplicate"))
            .is_ok()
    );
    assert!(
        broker
            .try_register(sample_prompt("checkout-duplicate"))
            .is_err()
    );

    let rx = broker
        .try_register(sample_prompt("checkout-race"))
        .expect("register race prompt");
    assert_eq!(broker.list_pending().len(), 2);

    let broker_a = broker.clone();
    let broker_b = broker.clone();
    let (resolved_a, resolved_b) = tokio::join!(
        async move {
            broker_a
                .resolve(
                    "checkout-race",
                    UserResponse::Accepted {
                        pin: "1234".to_string(),
                    },
                )
                .unwrap()
        },
        async move {
            broker_b
                .resolve("checkout-race", UserResponse::Cancelled)
                .unwrap()
        }
    );
    assert_eq!(u8::from(resolved_a) + u8::from(resolved_b), 1);

    let response = tokio::time::timeout(Duration::from_secs(1), rx)
        .await
        .unwrap()
        .unwrap();

    let resolved_event = runtime
        .events()
        .wait_for_event("stk_push_resolved", Some(0), Duration::from_secs(1))
        .await
        .unwrap();
    assert_eq!(resolved_event.payload["checkout_id"], "checkout-race");
    let event_result: UserResponse =
        serde_json::from_value(resolved_event.payload["result"].clone()).unwrap();
    assert_eq!(event_result, response);

    assert!(!broker.resolve("missing", UserResponse::Timeout).unwrap());
    assert_eq!(broker.list_pending().len(), 1);

    broker.remove("checkout-duplicate");
    assert!(broker.list_pending().is_empty());

    runtime.shutdown().await.expect("clean shutdown");
}

#[tokio::test]
async fn runtime_b2b_express_prompt_auto_policy_resolves_prompt() {
    let policy = B2bExpressPromptPolicy {
        timeout: Duration::from_secs(2),
        auto_response: Some(AutoB2bExpressResponse::Accepted {
            operator_id: "operator".to_string(),
            pin: "4321".to_string(),
        }),
        auto_response_delay: Duration::from_millis(10),
    };
    let mut runtime = Runtime::start(RuntimeConfig::memory().with_b2b_express_prompt(policy))
        .await
        .expect("start runtime");

    let rx = runtime
        .b2b_express_prompt_broker()
        .try_register(sample_b2b_express_prompt("express-auto-1"))
        .expect("register auto prompt");

    let response = tokio::time::timeout(Duration::from_secs(1), rx)
        .await
        .expect("auto response timeout")
        .expect("auto response channel");
    assert_eq!(
        response,
        B2bExpressPromptResponse::Accepted {
            operator_id: "operator".to_string(),
            pin: "4321".to_string(),
        }
    );

    let event = runtime
        .events()
        .wait_for_event(
            "b2b_express_prompt_resolved",
            Some(0),
            Duration::from_secs(1),
        )
        .await
        .unwrap();
    assert_eq!(event.payload["request_ref_id"], "express-auto-1");

    assert!(runtime.b2b_express_prompts().list_pending().is_empty());
    runtime.shutdown().await.expect("clean shutdown");
}

#[tokio::test]
async fn runtime_b2b_express_prompt_resolves_manually_and_tracks_idle() {
    let mut runtime = Runtime::start(RuntimeConfig::memory())
        .await
        .expect("start runtime");
    let broker = runtime.b2b_express_prompt_broker();

    let rx = broker
        .try_register(sample_b2b_express_prompt("express-manual-1"))
        .expect("register prompt");
    let status = runtime.idle_status().await.expect("idle status");
    assert!(!status.idle);
    assert_eq!(status.pending_b2b_express_prompts, 1);

    assert!(
        broker
            .resolve("express-manual-1", B2bExpressPromptResponse::Cancelled,)
            .unwrap()
    );
    assert!(
        !broker
            .resolve("express-manual-1", B2bExpressPromptResponse::Cancelled)
            .unwrap()
    );
    let response = tokio::time::timeout(Duration::from_secs(1), rx)
        .await
        .expect("manual response timeout")
        .expect("manual response channel");
    assert_eq!(response, B2bExpressPromptResponse::Cancelled);
    assert!(runtime.idle_status().await.expect("idle status").idle);

    runtime.shutdown().await.expect("clean shutdown");
}

#[tokio::test]
async fn runtime_prompt_auto_policy_resolves_prompt() {
    let policy = StkPromptPolicy {
        timeout: Duration::from_secs(2),
        auto_response: Some(AutoStkResponse::Accepted {
            pin: "4321".to_string(),
        }),
        auto_response_delay: Duration::from_millis(10),
    };
    let mut runtime = Runtime::start(RuntimeConfig::memory().with_stk_prompt(policy))
        .await
        .expect("start runtime");

    let rx = runtime
        .prompt_broker()
        .try_register(sample_prompt("auto-1"))
        .expect("register auto prompt");

    let response = tokio::time::timeout(Duration::from_secs(1), rx)
        .await
        .expect("auto response timeout")
        .expect("auto response channel");
    assert_eq!(
        response,
        UserResponse::Accepted {
            pin: "4321".to_string()
        }
    );

    let event = runtime
        .events()
        .wait_for_event("stk_push_resolved", Some(0), Duration::from_secs(1))
        .await
        .unwrap();
    assert_eq!(event.payload["checkout_id"], "auto-1");

    assert!(runtime.prompts().list_pending().is_empty());
    runtime.shutdown().await.expect("clean shutdown");
}

#[tokio::test]
async fn runtime_idle_status_tracks_activity_and_prompts() {
    let mut runtime = Runtime::start(RuntimeConfig::memory())
        .await
        .expect("start runtime");

    let initial = runtime.idle_status().await.expect("idle status");
    assert!(initial.idle);
    assert_eq!(initial.active_jobs, 0);
    assert_eq!(initial.pending_stk_prompts, 0);
    assert_eq!(initial.pending_b2b_express_prompts, 0);
    assert_eq!(initial.pending_transaction_jobs, 0);

    let guard = runtime.context().activity.begin();
    let active = runtime.idle_status().await.expect("active status");
    assert!(!active.idle);
    assert_eq!(active.active_jobs, 1);
    drop(guard);

    runtime
        .prompt_broker()
        .try_register(sample_prompt("idle-prompt"))
        .expect("register prompt");
    let with_prompt = runtime.idle_status().await.expect("prompt status");
    assert!(!with_prompt.idle);
    assert_eq!(with_prompt.pending_stk_prompts, 1);

    runtime.prompts().clear_pending();
    assert!(runtime.idle_status().await.expect("settled status").idle);
    runtime.shutdown().await.expect("clean shutdown");
}

#[tokio::test]
async fn runtime_sandbox_flows_emit_events_and_shutdown_cleans_up() {
    let mut runtime = Runtime::start(RuntimeConfig::memory())
        .await
        .expect("start runtime");

    let business = runtime
        .dispatch(
            "create_business",
            json!({
                "input": {
                    "name": "Sandbox Business",
                    "short_code": "123456",
                    "initial_working_balance": 1000.0,
                    "initial_utility_balance": 0.0
                }
            }),
        )
        .await
        .expect("create business");
    let business_id = business["id"].as_u64().expect("business id");

    let project = runtime
        .dispatch(
            "create_project",
            json!({
                "input": {
                    "business_id": business_id,
                    "name": "Sandbox Project",
                    "callback_url": null,
                    "simulation_mode": "Realistic",
                    "stk_delay": 0,
                    "txn_delay": 0,
                    "prefix": null
                }
            }),
        )
        .await
        .expect("create project");
    let project_id = project["id"].as_u64().expect("project id");

    let url = runtime
        .dispatch(
            "start_sandbox",
            json!({"projectId": project_id, "host": "127.0.0.1"}),
        )
        .await
        .expect("start sandbox");
    assert!(url.as_str().unwrap().starts_with("http://127.0.0.1:"));

    let status = runtime
        .dispatch("sandbox_status", json!({"projectId": project_id}))
        .await
        .expect("sandbox status");
    assert_eq!(status["status"], "on");

    let starting_event = runtime
        .events()
        .wait_for_event("sandbox_status", Some(0), Duration::from_secs(1))
        .await
        .expect("sandbox starting event");
    assert_eq!(starting_event.payload["status"], "starting");

    runtime
        .dispatch("stop_sandbox", json!({"projectId": project_id}))
        .await
        .expect("stop sandbox");

    let stopping_event = runtime
        .events()
        .wait_for_event(
            "sandbox_status",
            Some(starting_event.seq),
            Duration::from_secs(1),
        )
        .await
        .expect("sandbox off event");
    assert_eq!(stopping_event.payload["status"], "off");

    let status_after = runtime
        .dispatch("sandbox_status", json!({"projectId": project_id}))
        .await
        .expect("sandbox status after stop");
    assert_eq!(status_after["status"], "off");

    let running = runtime
        .dispatch("list_running_sandboxes", json!({}))
        .await
        .expect("list sandboxes");
    assert!(running.as_array().unwrap().is_empty());

    runtime.shutdown().await.expect("clean shutdown");
}
