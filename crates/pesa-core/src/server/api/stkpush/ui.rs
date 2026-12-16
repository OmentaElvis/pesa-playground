use chrono::{DateTime, Utc};
use rand::seq::SliceRandom;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tokio::sync::oneshot;

use crate::AppContext;

#[derive(Deserialize, Serialize, Debug, Clone, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum UserResponse {
    Accepted { pin: String },
    Cancelled,
    Offline,
    Timeout,
    Failed(String),
}

#[derive(Deserialize, Serialize, Debug, Clone, JsonSchema)]
pub struct PendingStkPrompt {
    pub checkout_id: String,
    pub project_id: u32,
    pub user_phone: String,
    pub business_name: String,
    pub amount: f64,
    pub requested_at: DateTime<Utc>,
}

#[derive(Deserialize, Serialize, Debug, Clone, JsonSchema)]
pub struct StkPromptResolvedPayload {
    pub checkout_id: String,
    pub result: UserResponse,
    pub resolved_at: DateTime<Utc>,
}

pub trait StkPromptBroker: Send + Sync {
    /// Register a pending prompt and get a receiver that resolves once with the first response.
    fn try_register(
        &self,
        prompt: PendingStkPrompt,
    ) -> anyhow::Result<oneshot::Receiver<UserResponse>>;
    /// Resolve a pending prompt. Returns true when this call won the first-resolution race.
    fn resolve(&self, checkout_id: &str, result: UserResponse) -> anyhow::Result<bool>;
    /// Remove a pending prompt without resolving it.
    fn remove(&self, checkout_id: &str);
    /// List prompts that are currently waiting for a response.
    fn list_pending(&self) -> Vec<PendingStkPrompt>;
    /// Maximum time the STK flow waits for a prompt response.
    fn timeout(&self) -> Duration;
}

#[derive(Debug, Clone)]
pub enum StkCodes {
    /// 0
    Success,
    /// 1037
    DSTimeout,
    /// 1025
    SystemError,
    /// 9999
    ErrorSendingPushRequest,
    /// 1025
    ErrorSendingPushRequest1037,
    /// 1032
    RequestCancelledByUser,
    /// 1037
    NoResponseFromUser,
    /// 1
    InsufficientBalance,
    /// 2001
    InitiatorInformationInvalid,
    /// 1019
    TransactionHasExpired,
    /// 1001
    UnableToObtainSubscriberLock,
}

impl StkCodes {
    pub fn code(&self) -> i32 {
        match self {
            StkCodes::Success => 0,
            StkCodes::DSTimeout => 1037,
            StkCodes::SystemError => 1025,
            StkCodes::ErrorSendingPushRequest => 9999,
            StkCodes::ErrorSendingPushRequest1037 => 1037,
            StkCodes::RequestCancelledByUser => 1032,
            StkCodes::NoResponseFromUser => 1037,
            StkCodes::InsufficientBalance => 1,
            StkCodes::InitiatorInformationInvalid => 2001,
            StkCodes::TransactionHasExpired => 1019,
            StkCodes::UnableToObtainSubscriberLock => 1001,
        }
    }

    pub fn message(&self) -> &'static str {
        match self {
            StkCodes::Success => "The service request is processed successfully.",
            StkCodes::DSTimeout => "DS timeout error.",
            StkCodes::SystemError => "Internal system error.",
            StkCodes::ErrorSendingPushRequest => "Error sending push request.",
            StkCodes::ErrorSendingPushRequest1037 => "DS timeout error.",
            StkCodes::RequestCancelledByUser => "Request cancelled by user.",
            StkCodes::NoResponseFromUser => "No response from the user.",
            StkCodes::InsufficientBalance => "The balance is insufficient for the transaction.",
            StkCodes::InitiatorInformationInvalid => "Initiator information is invalid.",
            StkCodes::TransactionHasExpired => "Transaction has expired.",
            StkCodes::UnableToObtainSubscriberLock => "Unable to obtain subscriber lock.",
        }
    }
}

impl StkCodes {
    pub fn random_failure() -> Self {
        use StkCodes::*;
        const FAILURES: &[StkCodes] = &[
            DSTimeout,
            SystemError,
            ErrorSendingPushRequest,
            ErrorSendingPushRequest1037,
            RequestCancelledByUser,
            InsufficientBalance,
            InitiatorInformationInvalid,
            TransactionHasExpired,
            UnableToObtainSubscriberLock,
        ];

        let mut rng = rand::thread_rng();
        FAILURES.choose(&mut rng).unwrap().clone()
    }
    pub fn random() -> Self {
        use StkCodes::*;
        const FAILURES: &[StkCodes] = &[
            Success,
            DSTimeout,
            SystemError,
            ErrorSendingPushRequest,
            ErrorSendingPushRequest1037,
            RequestCancelledByUser,
            InsufficientBalance,
            InitiatorInformationInvalid,
            TransactionHasExpired,
            UnableToObtainSubscriberLock,
        ];

        let mut rng = rand::thread_rng();
        FAILURES.choose(&mut rng).unwrap().clone()
    }
}

pub async fn resolve_stk_prompt(
    ctx: &AppContext,
    checkout_id: String,
    result: UserResponse,
) -> anyhow::Result<bool> {
    ctx.stk_prompts.resolve(&checkout_id, result)
}

pub async fn list_pending_stk_prompts(
    ctx: &AppContext,
) -> anyhow::Result<Vec<PendingStkPrompt>> {
    Ok(ctx.stk_prompts.list_pending())
}
