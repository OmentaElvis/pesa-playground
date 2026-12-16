use std::{sync::Arc, time::Duration};

use anyhow::anyhow;
use chrono::Utc;
use dashmap::{DashMap, mapref::entry::Entry};
use pesa_core::{
    EventEmitter,
    events::AppEvent,
    server::api::stkpush::ui::{
        PendingStkPrompt, StkPromptBroker, StkPromptResolvedPayload, UserResponse,
    },
};
use tokio::sync::oneshot;

use crate::event_bus::RuntimeEventBus;

#[derive(Debug, Clone)]
pub enum AutoStkResponse {
    Accepted { pin: String },
    Cancelled,
    Offline,
    Timeout,
    Failed(String),
}

impl AutoStkResponse {
    fn into_user_response(self) -> UserResponse {
        match self {
            AutoStkResponse::Accepted { pin } => UserResponse::Accepted { pin },
            AutoStkResponse::Cancelled => UserResponse::Cancelled,
            AutoStkResponse::Offline => UserResponse::Offline,
            AutoStkResponse::Timeout => UserResponse::Timeout,
            AutoStkResponse::Failed(reason) => UserResponse::Failed(reason),
        }
    }
}

#[derive(Debug, Clone)]
pub struct StkPromptPolicy {
    pub timeout: Duration,
    pub auto_response: Option<AutoStkResponse>,
    pub auto_response_delay: Duration,
}

impl Default for StkPromptPolicy {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(30),
            auto_response: None,
            auto_response_delay: Duration::ZERO,
        }
    }
}

struct PendingEntry {
    prompt: PendingStkPrompt,
    sender: oneshot::Sender<UserResponse>,
}

struct BrokerInner {
    pending: DashMap<String, PendingEntry>,
    policy: StkPromptPolicy,
    events: Arc<RuntimeEventBus>,
}

/// Runtime-owned STK prompt broker. Each runtime instance has its own pending map.
#[derive(Clone)]
pub struct RuntimeStkPromptBroker {
    inner: Arc<BrokerInner>,
}

impl RuntimeStkPromptBroker {
    pub fn new(policy: StkPromptPolicy, events: Arc<RuntimeEventBus>) -> Self {
        Self {
            inner: Arc::new(BrokerInner {
                pending: DashMap::new(),
                policy,
                events,
            }),
        }
    }

    pub fn policy(&self) -> &StkPromptPolicy {
        &self.inner.policy
    }

    pub fn clear_pending(&self) {
        self.inner.pending.clear();
    }
}

impl StkPromptBroker for RuntimeStkPromptBroker {
    fn try_register(
        &self,
        prompt: PendingStkPrompt,
    ) -> anyhow::Result<oneshot::Receiver<UserResponse>> {
        let checkout_id = prompt.checkout_id.clone();
        let (tx, rx) = oneshot::channel();

        match self.inner.pending.entry(checkout_id.clone()) {
            Entry::Occupied(_) => {
                return Err(anyhow!("STK prompt already pending: {checkout_id}"));
            }
            Entry::Vacant(slot) => {
                slot.insert(PendingEntry {
                    prompt,
                    sender: tx,
                });
            }
        }

        if let Some(auto_response) = self.inner.policy.auto_response.clone() {
            let broker = self.clone();
            let delay = self.inner.policy.auto_response_delay;
            tokio::spawn(async move {
                if !delay.is_zero() {
                    tokio::time::sleep(delay).await;
                }
                let _ = broker.resolve(&checkout_id, auto_response.into_user_response());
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

    fn timeout(&self) -> Duration {
        self.inner.policy.timeout
    }
}
