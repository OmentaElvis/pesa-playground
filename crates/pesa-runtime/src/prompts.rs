use std::{sync::Arc, time::Duration};

use anyhow::anyhow;
use chrono::Utc;
use dashmap::{DashMap, mapref::entry::Entry};
use pesa_core::{
    EventEmitter,
    events::AppEvent,
    server::api::{
        b2b_express_checkout::ui::{
            B2bExpressPromptBroker, B2bExpressPromptResolvedPayload, B2bExpressPromptResponse,
            PendingB2bExpressPrompt,
        },
        stkpush::ui::{PendingStkPrompt, StkPromptBroker, StkPromptResolvedPayload, UserResponse},
    },
    settings::models::{
        AutoB2bExpressResponse, AutoStkResponse, B2bExpressPromptSettings, StkPromptSettings,
    },
};
use tokio::sync::oneshot;

use crate::event_bus::RuntimeEventBus;

fn stk_user_response(response: AutoStkResponse) -> UserResponse {
    match response {
        AutoStkResponse::Accepted { pin } => UserResponse::Accepted { pin },
        AutoStkResponse::Cancelled => UserResponse::Cancelled,
        AutoStkResponse::Offline => UserResponse::Offline,
        AutoStkResponse::Timeout => UserResponse::Timeout,
        AutoStkResponse::Failed(reason) => UserResponse::Failed(reason),
    }
}

fn b2b_express_prompt_response(
    response: AutoB2bExpressResponse,
) -> B2bExpressPromptResponse {
    match response {
        AutoB2bExpressResponse::Accepted { operator_id, pin } => {
            B2bExpressPromptResponse::Accepted { operator_id, pin }
        }
        AutoB2bExpressResponse::Cancelled => B2bExpressPromptResponse::Cancelled,
        AutoB2bExpressResponse::Timeout => B2bExpressPromptResponse::Timeout,
        AutoB2bExpressResponse::MissingNominatedNumber => {
            B2bExpressPromptResponse::MissingNominatedNumber
        }
        AutoB2bExpressResponse::MerchantKycFail => B2bExpressPromptResponse::MerchantKycFail,
        AutoB2bExpressResponse::NetworkError => B2bExpressPromptResponse::NetworkError,
        AutoB2bExpressResponse::UssdException => B2bExpressPromptResponse::UssdException,
    }
}

struct PendingEntry {
    prompt: PendingStkPrompt,
    sender: oneshot::Sender<UserResponse>,
}

struct BrokerInner {
    pending: DashMap<String, PendingEntry>,
    events: Arc<RuntimeEventBus>,
}

/// Runtime-owned STK prompt broker. Each runtime instance has its own pending map.
#[derive(Clone)]
pub struct RuntimeStkPromptBroker {
    inner: Arc<BrokerInner>,
}

impl RuntimeStkPromptBroker {
    pub fn new(events: Arc<RuntimeEventBus>) -> Self {
        Self {
            inner: Arc::new(BrokerInner {
                pending: DashMap::new(),
                events,
            }),
        }
    }

    pub fn clear_pending(&self) {
        self.inner.pending.clear();
    }
}

impl StkPromptBroker for RuntimeStkPromptBroker {
    fn try_register(
        &self,
        prompt: PendingStkPrompt,
        settings: StkPromptSettings,
    ) -> anyhow::Result<oneshot::Receiver<UserResponse>> {
        let checkout_id = prompt.checkout_id.clone();
        let (tx, rx) = oneshot::channel();

        match self.inner.pending.entry(checkout_id.clone()) {
            Entry::Occupied(_) => {
                return Err(anyhow!("STK prompt already pending: {checkout_id}"));
            }
            Entry::Vacant(slot) => {
                slot.insert(PendingEntry { prompt, sender: tx });
            }
        }

        if let Some(auto_response) = settings.auto_response {
            let broker = self.clone();
            let delay = Duration::from_secs(settings.auto_response_delay_secs as u64);
            tokio::spawn(async move {
                if !delay.is_zero() {
                    tokio::time::sleep(delay).await;
                }
                let _ = broker.resolve(&checkout_id, stk_user_response(auto_response));
            });
        }

        Ok(rx)
    }

    fn resolve(&self, checkout_id: &str, result: UserResponse) -> anyhow::Result<bool> {
        let Some((_, entry)) = self.inner.pending.remove(checkout_id) else {
            return Ok(false);
        };

        let _ = entry.sender.send(result.clone());

        let payload = StkPromptResolvedPayload {
            checkout_id: checkout_id.to_string(),
            result,
            resolved_at: Utc::now(),
        };
        self.inner
            .events
            .emit(&AppEvent::StkPushPromptResolved(payload))?;

        Ok(true)
    }

    fn remove(&self, checkout_id: &str) {
        self.inner.pending.remove(checkout_id);
    }

    fn list_pending(&self) -> Vec<PendingStkPrompt> {
        self.inner
            .pending
            .iter()
            .map(|entry| entry.value().prompt.clone())
            .collect()
    }
}

struct PendingB2bExpressEntry {
    prompt: PendingB2bExpressPrompt,
    sender: oneshot::Sender<B2bExpressPromptResponse>,
}

struct B2bExpressBrokerInner {
    pending: DashMap<String, PendingB2bExpressEntry>,
    events: Arc<RuntimeEventBus>,
}

/// Runtime-owned B2B Express Checkout prompt broker. Each runtime instance has its own pending map.
#[derive(Clone)]
pub struct RuntimeB2bExpressPromptBroker {
    inner: Arc<B2bExpressBrokerInner>,
}

impl RuntimeB2bExpressPromptBroker {
    pub fn new(events: Arc<RuntimeEventBus>) -> Self {
        Self {
            inner: Arc::new(B2bExpressBrokerInner {
                pending: DashMap::new(),
                events,
            }),
        }
    }

    pub fn clear_pending(&self) {
        self.inner.pending.clear();
    }
}

impl B2bExpressPromptBroker for RuntimeB2bExpressPromptBroker {
    fn try_register(
        &self,
        prompt: PendingB2bExpressPrompt,
        settings: B2bExpressPromptSettings,
    ) -> anyhow::Result<oneshot::Receiver<B2bExpressPromptResponse>> {
        let request_ref_id = prompt.request_ref_id.clone();
        let (tx, rx) = oneshot::channel();

        match self.inner.pending.entry(request_ref_id.clone()) {
            Entry::Occupied(_) => {
                return Err(anyhow!(
                    "B2B Express prompt already pending: {request_ref_id}"
                ));
            }
            Entry::Vacant(slot) => {
                slot.insert(PendingB2bExpressEntry {
                    prompt,
                    sender: tx,
                });
            }
        }

        if let Some(auto_response) = settings.auto_response {
            let broker = self.clone();
            let delay = Duration::from_secs(settings.auto_response_delay_secs as u64);
            tokio::spawn(async move {
                if !delay.is_zero() {
                    tokio::time::sleep(delay).await;
                }
                let _ = broker.resolve(
                    &request_ref_id,
                    b2b_express_prompt_response(auto_response),
                );
            });
        }

        Ok(rx)
    }

    fn resolve(
        &self,
        request_ref_id: &str,
        result: B2bExpressPromptResponse,
    ) -> anyhow::Result<bool> {
        let Some((_, entry)) = self.inner.pending.remove(request_ref_id) else {
            return Ok(false);
        };

        let _ = entry.sender.send(result.clone());

        let payload = B2bExpressPromptResolvedPayload {
            request_ref_id: request_ref_id.to_string(),
            result,
            resolved_at: Utc::now(),
        };
        self.inner
            .events
            .emit(&AppEvent::B2bExpressPromptResolved(payload))?;

        Ok(true)
    }

    fn remove(&self, request_ref_id: &str) {
        self.inner.pending.remove(request_ref_id);
    }

    fn list_pending(&self) -> Vec<PendingB2bExpressPrompt> {
        self.inner
            .pending
            .iter()
            .map(|entry| entry.value().prompt.clone())
            .collect()
    }
}
