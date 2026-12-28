use serde::{Deserialize, Serialize};
use serde_json::Value;

use pesa_core::events::{
    APP_EVENT_VERSION, EVENT_API_LOG_CREATED, EVENT_B2B_EXPRESS_PROMPT,
    EVENT_B2B_EXPRESS_PROMPT_RESOLVED, EVENT_SANDBOX_STATUS_CHANGED, EVENT_SELF_TEST_FINISHED,
    EVENT_SELF_TEST_PLAN, EVENT_SELF_TEST_PROGRESS_LOG, EVENT_SELF_TEST_STARTED,
    EVENT_SELF_TEST_STEP_UPDATED, EVENT_SETTINGS_UPDATED, EVENT_STK_PUSH_REQUESTED,
    EVENT_STK_PUSH_RESOLVED, EVENT_TRANSACTION_CREATED, EVENT_USER_CREATED,
};

use crate::EventDescriptor;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventContract {
    pub version: u32,
    pub events: Vec<EventDescriptor>,
}

fn schema_for<T: schemars::JsonSchema>() -> Value {
    serde_json::to_value(schemars::schema_for!(T))
        .expect("failed to serialize event payload schema")
}

pub fn describe_events() -> Vec<EventDescriptor> {
    vec![
        EventDescriptor {
            name: EVENT_TRANSACTION_CREATED.to_string(),
            description: "A ledger transaction was created.".to_string(),
            payload_schema: schema_for::<pesa_core::transactions_log::FullTransactionLog>(),
        },
        EventDescriptor {
            name: EVENT_USER_CREATED.to_string(),
            description: "A sandbox user was created.".to_string(),
            payload_schema: schema_for::<pesa_core::accounts::user_profiles::User>(),
        },
        EventDescriptor {
            name: EVENT_SETTINGS_UPDATED.to_string(),
            description: "Application settings were updated.".to_string(),
            payload_schema: schema_for::<pesa_core::settings::models::AppSettings>(),
        },
        EventDescriptor {
            name: EVENT_API_LOG_CREATED.to_string(),
            description: "A sandbox API request log entry was recorded.".to_string(),
            payload_schema: schema_for::<pesa_core::api_logs::ApiLog>(),
        },
        EventDescriptor {
            name: EVENT_STK_PUSH_REQUESTED.to_string(),
            description: "An STK push prompt is waiting for a user response.".to_string(),
            payload_schema: schema_for::<pesa_core::server::api::stkpush::task::StkpushEvent>(),
        },
        EventDescriptor {
            name: EVENT_STK_PUSH_RESOLVED.to_string(),
            description: "A pending STK push prompt was resolved.".to_string(),
            payload_schema: schema_for::<
                pesa_core::server::api::stkpush::ui::StkPromptResolvedPayload,
            >(),
        },
        EventDescriptor {
            name: EVENT_B2B_EXPRESS_PROMPT.to_string(),
            description: "A B2B Express Checkout prompt is waiting for a merchant response."
                .to_string(),
            payload_schema: schema_for::<
                pesa_core::server::api::b2b_express_checkout::ui::PendingB2bExpressPrompt,
            >(),
        },
        EventDescriptor {
            name: EVENT_B2B_EXPRESS_PROMPT_RESOLVED.to_string(),
            description: "A pending B2B Express Checkout prompt was resolved.".to_string(),
            payload_schema: schema_for::<
                pesa_core::server::api::b2b_express_checkout::ui::B2bExpressPromptResolvedPayload,
            >(),
        },
        EventDescriptor {
            name: EVENT_SANDBOX_STATUS_CHANGED.to_string(),
            description: "A project sandbox changed lifecycle state.".to_string(),
            payload_schema: schema_for::<pesa_core::sandboxes::SandboxStatusPayload>(),
        },
        EventDescriptor {
            name: EVENT_SELF_TEST_STARTED.to_string(),
            description: "The self-test suite started.".to_string(),
            payload_schema: schema_for::<pesa_core::self_test::emitter::TestStartPayload>(),
        },
        EventDescriptor {
            name: EVENT_SELF_TEST_PLAN.to_string(),
            description: "The self-test suite announced its steps.".to_string(),
            payload_schema: schema_for::<pesa_core::self_test::emitter::TestPlanPayload>(),
        },
        EventDescriptor {
            name: EVENT_SELF_TEST_STEP_UPDATED.to_string(),
            description: "A self-test step changed status.".to_string(),
            payload_schema: schema_for::<pesa_core::self_test::emitter::TestStepUpdatePayload>(),
        },
        EventDescriptor {
            name: EVENT_SELF_TEST_FINISHED.to_string(),
            description: "The self-test suite finished.".to_string(),
            payload_schema: schema_for::<pesa_core::self_test::emitter::TestFinishPayload>(),
        },
        EventDescriptor {
            name: EVENT_SELF_TEST_PROGRESS_LOG.to_string(),
            description: "A self-test progress log message was emitted.".to_string(),
            payload_schema: schema_for::<pesa_core::self_test::emitter::TestProgressLogPayload>(),
        },
    ]
}

pub fn event_contract() -> EventContract {
    EventContract {
        version: APP_EVENT_VERSION,
        events: describe_events(),
    }
}

pub fn event_schema_for(name: &str) -> Option<Value> {
    describe_events()
        .into_iter()
        .find(|event| event.name == name)
        .map(|event| event.payload_schema)
}
