use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use anyhow::{anyhow, bail};
use chrono::{DateTime, Utc};
use pesa_core::{
    EventEmitter,
    events::{APP_EVENT_VERSION, AppEvent},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::broadcast;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RuntimeEvent {
    pub seq: u64,
    pub event: String,
    pub payload: Value,
    pub version: u32,
    pub emitted_at: DateTime<Utc>,
}

impl RuntimeEvent {
    /// Wire envelope compatible with existing UI listeners, plus cursor metadata.
    pub fn envelope(&self) -> Value {
        serde_json::json!({
            "event": self.event,
            "payload": self.payload,
            "version": self.version,
            "seq": self.seq,
            "emitted_at": self.emitted_at,
        })
    }
}

struct EventBusInner {
    sequence: AtomicU64,
    history: Mutex<VecDeque<RuntimeEvent>>,
    capacity: usize,
    sender: broadcast::Sender<RuntimeEvent>,
}

/// Per-runtime typed event bus with sequence IDs, bounded replay, and cursors.
#[derive(Clone)]
pub struct RuntimeEventBus {
    inner: Arc<EventBusInner>,
}

impl RuntimeEventBus {
    pub fn new(capacity: usize) -> Self {
        let capacity = capacity.max(1);
        let (sender, _receiver) = broadcast::channel(capacity.max(64));
        Self {
            inner: Arc::new(EventBusInner {
                sequence: AtomicU64::new(0),
                history: Mutex::new(VecDeque::new()),
                capacity,
                sender,
            }),
        }
    }

    pub fn capacity(&self) -> usize {
        self.inner.capacity
    }

    pub fn cursor(&self) -> u64 {
        self.inner.sequence.load(Ordering::SeqCst)
    }

    /// Publish an application event and return the stored runtime event with its sequence ID.
    pub fn publish(&self, event: &AppEvent) -> anyhow::Result<RuntimeEvent> {
        let payload = event.payload()?;
        let seq = self.inner.sequence.fetch_add(1, Ordering::SeqCst) + 1;
        let runtime_event = RuntimeEvent {
            seq,
            event: event.name().to_string(),
            payload,
            version: APP_EVENT_VERSION,
            emitted_at: Utc::now(),
        };

        {
            let mut history = self
                .inner
                .history
                .lock()
                .map_err(|_| anyhow!("runtime event history lock poisoned"))?;
            history.push_back(runtime_event.clone());
            while history.len() > self.inner.capacity {
                history.pop_front();
            }
        }

        let _ = self.inner.sender.send(runtime_event.clone());
        Ok(runtime_event)
    }

    /// Return the current bounded replay buffer, oldest first.
    pub fn history(&self) -> Vec<RuntimeEvent> {
        self.inner
            .history
            .lock()
            .map(|history| history.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Return buffered events with sequence IDs strictly greater than `cursor`.
    pub fn history_since(&self, cursor: Option<u64>) -> Vec<RuntimeEvent> {
        let after = cursor.unwrap_or(0);
        self.inner
            .history
            .lock()
            .map(|history| {
                history
                    .iter()
                    .filter(|event| event.seq > after)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Subscribe to future events only.
    pub fn subscribe_live(&self) -> broadcast::Receiver<RuntimeEvent> {
        self.inner.sender.subscribe()
    }

    /// Subscribe with a cursor (`None` replays the full current buffer).
    ///
    /// The subscription yields replayed events first, then live events, without
    /// duplicates. Subscribe is created before the snapshot is captured so no
    /// event can fall between snapshot and live delivery.
    pub fn subscribe_from(&self, cursor: Option<u64>) -> EventSubscription {
        let receiver = self.inner.sender.subscribe();
        let after = cursor.unwrap_or(0);
        let pending: VecDeque<RuntimeEvent> = self
            .inner
            .history
            .lock()
            .map(|history| {
                history
                    .iter()
                    .filter(|event| event.seq > after)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let last_seq = pending
            .back()
            .map(|event| event.seq)
            .unwrap_or(after);

        EventSubscription {
            pending,
            receiver,
            last_seq,
        }
    }

    /// Wait for the next event with the given canonical name.
    ///
    /// When `cursor` is `None`, only events emitted after this call are considered.
    /// When `cursor` is `Some(value)`, buffered events after that cursor are considered first.
    pub async fn wait_for_event(
        &self,
        event_name: &str,
        cursor: Option<u64>,
        timeout: Duration,
    ) -> anyhow::Result<RuntimeEvent> {
        let start_cursor = match cursor {
            Some(cursor) => cursor,
            None => self.cursor(),
        };
        let mut subscription = self.subscribe_from(Some(start_cursor));
        let deadline = tokio::time::Instant::now() + timeout;

        loop {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                bail!("Timed out waiting for event '{event_name}'");
            }

            match tokio::time::timeout(remaining, subscription.next()).await {
                Ok(Ok(event)) => {
                    if event.event == event_name {
                        return Ok(event);
                    }
                }
                Ok(Err(broadcast::error::RecvError::Closed)) => {
                    bail!("Event bus closed while waiting for '{event_name}'");
                }
                Ok(Err(broadcast::error::RecvError::Lagged(skipped))) => {
                    bail!("Subscriber lagged by {skipped} events while waiting for '{event_name}'");
                }
                Err(_) => bail!("Timed out waiting for event '{event_name}'"),
            }
        }
    }
}

impl EventEmitter for RuntimeEventBus {
    fn emit(&self, event: &AppEvent) -> anyhow::Result<()> {
        self.publish(event).map(|_| ())
    }
}

pub struct EventSubscription {
    pending: VecDeque<RuntimeEvent>,
    receiver: broadcast::Receiver<RuntimeEvent>,
    last_seq: u64,
}

impl EventSubscription {
    pub async fn next(&mut self) -> Result<RuntimeEvent, broadcast::error::RecvError> {
        if let Some(event) = self.pending.pop_front() {
            self.last_seq = self.last_seq.max(event.seq);
            return Ok(event);
        }

        loop {
            let event = self.receiver.recv().await?;
            if event.seq > self.last_seq {
                self.last_seq = event.seq;
                return Ok(event);
            }
        }
    }
}
