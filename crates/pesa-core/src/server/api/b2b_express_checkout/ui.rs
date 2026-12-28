use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tokio::sync::oneshot;

use crate::AppContext;

#[derive(Deserialize, Serialize, Debug, Clone, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum B2bExpressPromptResponse {
    Accepted { operator_id: String, pin: String },
    Cancelled,
    Timeout,
    MissingNominatedNumber,
    MerchantKycFail,
    NetworkError,
    UssdException,
}

#[derive(Deserialize, Serialize, Debug, Clone, JsonSchema)]
pub struct PendingB2bExpressPrompt {
    pub request_ref_id: String,
    pub project_id: u32,
    pub merchant_business_id: u32,
    pub merchant_business_name: String,
    pub merchant_till_number: String,
    pub vendor_name: String,
    pub vendor_paybill_number: String,
    pub amount: f64,
    pub payment_reference: String,
    pub requested_at: DateTime<Utc>,
}

#[derive(Deserialize, Serialize, Debug, Clone, JsonSchema)]
pub struct B2bExpressPromptResolvedPayload {
    pub request_ref_id: String,
    pub result: B2bExpressPromptResponse,
    pub resolved_at: DateTime<Utc>,
}

pub trait B2bExpressPromptBroker: Send + Sync {
    /// Register a pending prompt and get a receiver that resolves once with the first response.
    fn try_register(
        &self,
        prompt: PendingB2bExpressPrompt,
    ) -> anyhow::Result<oneshot::Receiver<B2bExpressPromptResponse>>;
    /// Resolve a pending prompt. Returns true when this call won the first-resolution race.
    fn resolve(
        &self,
        request_ref_id: &str,
        result: B2bExpressPromptResponse,
    ) -> anyhow::Result<bool>;
    /// Remove a pending prompt without resolving it.
    fn remove(&self, request_ref_id: &str);
    /// List prompts that are currently waiting for a response.
    fn list_pending(&self) -> Vec<PendingB2bExpressPrompt>;
    /// Maximum time the B2B Express flow waits for a prompt response.
    fn timeout(&self) -> Duration;
}

pub async fn resolve_b2b_express_prompt(
    ctx: &AppContext,
    request_ref_id: String,
    result: B2bExpressPromptResponse,
) -> anyhow::Result<bool> {
    ctx.b2b_express_prompts.resolve(&request_ref_id, result)
}

pub async fn list_pending_b2b_express_prompts(
    ctx: &AppContext,
) -> anyhow::Result<Vec<PendingB2bExpressPrompt>> {
    Ok(ctx.b2b_express_prompts.list_pending())
}
