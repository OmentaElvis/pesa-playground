use serde_json::{Value, json};

use crate::{
    AppContext,
    accounts::user_profiles::User,
    api_logs::ApiLog,
    sandboxes::SandboxStatusPayload,
    self_test::emitter::{
        TestFinishPayload, TestPlanPayload, TestProgressLogPayload, TestStartPayload,
        TestStepUpdatePayload,
    },
    server::api::{
        b2b_express_checkout::ui::{B2bExpressPromptResolvedPayload, PendingB2bExpressPrompt},
        stkpush::{task::StkpushEvent, ui::StkPromptResolvedPayload},
    },
    settings::models::AppSettings,
    transactions_log::FullTransactionLog,
};

pub const APP_EVENT_VERSION: u32 = 1;

pub const EVENT_TRANSACTION_CREATED: &str = "new_transaction";
pub const EVENT_USER_CREATED: &str = "user_created";
pub const EVENT_SETTINGS_UPDATED: &str = "settings_updated";
pub const EVENT_API_LOG_CREATED: &str = "new_api_log";
pub const EVENT_STK_PUSH_REQUESTED: &str = "stk_push";
pub const EVENT_STK_PUSH_RESOLVED: &str = "stk_push_resolved";
pub const EVENT_B2B_EXPRESS_PROMPT: &str = "b2b_express_prompt";
pub const EVENT_B2B_EXPRESS_PROMPT_RESOLVED: &str = "b2b_express_prompt_resolved";
pub const EVENT_SANDBOX_STATUS_CHANGED: &str = "sandbox_status";
pub const EVENT_SELF_TEST_STARTED: &str = "self_test_start";
pub const EVENT_SELF_TEST_PLAN: &str = "self_test_plan";
pub const EVENT_SELF_TEST_STEP_UPDATED: &str = "self_test_step_update";
pub const EVENT_SELF_TEST_FINISHED: &str = "self_test_finish";
pub const EVENT_SELF_TEST_PROGRESS_LOG: &str = "self_test_progress_log";

pub const APP_EVENT_NAMES: &[&str] = &[
    EVENT_TRANSACTION_CREATED,
    EVENT_USER_CREATED,
    EVENT_SETTINGS_UPDATED,
    EVENT_API_LOG_CREATED,
    EVENT_STK_PUSH_REQUESTED,
    EVENT_STK_PUSH_RESOLVED,
    EVENT_B2B_EXPRESS_PROMPT,
    EVENT_B2B_EXPRESS_PROMPT_RESOLVED,
    EVENT_SANDBOX_STATUS_CHANGED,
    EVENT_SELF_TEST_STARTED,
    EVENT_SELF_TEST_PLAN,
    EVENT_SELF_TEST_STEP_UPDATED,
    EVENT_SELF_TEST_FINISHED,
    EVENT_SELF_TEST_PROGRESS_LOG,
];

#[derive(Debug, Clone)]
pub enum AppEvent {
    TransactionCreated(FullTransactionLog),
    UserCreated(User),
    SettingsUpdated(AppSettings),
    ApiLogCreated(ApiLog),
    StkPushRequested(StkpushEvent),
    StkPushPromptResolved(StkPromptResolvedPayload),
    B2bExpressPromptRequested(PendingB2bExpressPrompt),
    B2bExpressPromptResolved(B2bExpressPromptResolvedPayload),
    SandboxStatusChanged(SandboxStatusPayload),
    SelfTestStarted(TestStartPayload),
    SelfTestPlan(TestPlanPayload),
    SelfTestStepUpdated(TestStepUpdatePayload),
    SelfTestFinished(TestFinishPayload),
    SelfTestProgressLog(TestProgressLogPayload),
}

impl AppEvent {
    pub fn name(&self) -> &'static str {
        match self {
            AppEvent::TransactionCreated(_) => EVENT_TRANSACTION_CREATED,
            AppEvent::UserCreated(_) => EVENT_USER_CREATED,
            AppEvent::SettingsUpdated(_) => EVENT_SETTINGS_UPDATED,
            AppEvent::ApiLogCreated(_) => EVENT_API_LOG_CREATED,
            AppEvent::StkPushRequested(_) => EVENT_STK_PUSH_REQUESTED,
            AppEvent::StkPushPromptResolved(_) => EVENT_STK_PUSH_RESOLVED,
            AppEvent::B2bExpressPromptRequested(_) => EVENT_B2B_EXPRESS_PROMPT,
            AppEvent::B2bExpressPromptResolved(_) => EVENT_B2B_EXPRESS_PROMPT_RESOLVED,
            AppEvent::SandboxStatusChanged(_) => EVENT_SANDBOX_STATUS_CHANGED,
            AppEvent::SelfTestStarted(_) => EVENT_SELF_TEST_STARTED,
            AppEvent::SelfTestPlan(_) => EVENT_SELF_TEST_PLAN,
            AppEvent::SelfTestStepUpdated(_) => EVENT_SELF_TEST_STEP_UPDATED,
            AppEvent::SelfTestFinished(_) => EVENT_SELF_TEST_FINISHED,
            AppEvent::SelfTestProgressLog(_) => EVENT_SELF_TEST_PROGRESS_LOG,
        }
    }

    pub fn payload(&self) -> anyhow::Result<Value> {
        match self {
            AppEvent::TransactionCreated(payload) => Ok(json!(payload)),
            AppEvent::UserCreated(payload) => Ok(json!(payload)),
            AppEvent::SettingsUpdated(payload) => Ok(json!(payload)),
            AppEvent::ApiLogCreated(payload) => Ok(json!(payload)),
            AppEvent::StkPushRequested(payload) => Ok(json!(payload)),
            AppEvent::StkPushPromptResolved(payload) => Ok(json!(payload)),
            AppEvent::B2bExpressPromptRequested(payload) => Ok(json!(payload)),
            AppEvent::B2bExpressPromptResolved(payload) => Ok(json!(payload)),
            AppEvent::SandboxStatusChanged(payload) => Ok(json!(payload)),
            AppEvent::SelfTestStarted(payload) => Ok(json!(payload)),
            AppEvent::SelfTestPlan(payload) => Ok(json!(payload)),
            AppEvent::SelfTestStepUpdated(payload) => Ok(json!(payload)),
            AppEvent::SelfTestFinished(payload) => Ok(json!(payload)),
            AppEvent::SelfTestProgressLog(payload) => Ok(json!(payload)),
        }
    }

    pub fn envelope(&self) -> anyhow::Result<Value> {
        Ok(json!({
            "event": self.name(),
            "payload": self.payload()?,
            "version": APP_EVENT_VERSION,
        }))
    }
}

#[derive(Debug)]
pub enum DomainEvent {
    TransactionCreated(FullTransactionLog),
}

pub struct DomainEventDispatcher;

impl DomainEventDispatcher {
    pub fn dispatch_events(context: &AppContext, events: Vec<DomainEvent>) -> anyhow::Result<()> {
        for event in events {
            Self::dispatch(context, event)?;
        }
        Ok(())
    }

    fn dispatch(context: &AppContext, event: DomainEvent) -> anyhow::Result<()> {
        match event {
            DomainEvent::TransactionCreated(log) => {
                context.events.emit(&AppEvent::TransactionCreated(log))?;
            }
        }
        Ok(())
    }
}
