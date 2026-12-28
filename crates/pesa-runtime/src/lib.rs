mod bootstrap;
#[cfg(feature = "client")]
mod client;
#[cfg(feature = "client")]
mod discovery;
mod event_bus;
mod prompts;
mod snapshot;

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Context;
use pesa_actions::ActionError;
use pesa_core::{
    AppContext,
    app::PesaApp,
    db::Database,
    server::api::{b2b_express_checkout::ui::B2bExpressPromptBroker, stkpush::ui::StkPromptBroker},
    settings::SettingsManager,
};
use serde::Serialize;
use serde_json::Value;
use tokio::sync::Mutex;

pub use bootstrap::*;
#[cfg(feature = "client")]
pub use client::{ControlClient, ControlError, discover_active_runtime};
#[cfg(feature = "client")]
pub use discovery::{
    APP_IDENTIFIER, CONTROL_SERVICE_NAME, RUNTIME_DESCRIPTOR_FILE, RUNTIME_DESCRIPTOR_VERSION,
    RuntimeDescriptor, RuntimeKind, default_data_dir, read_runtime_descriptor,
    remove_runtime_descriptor_if_matches, runtime_descriptor_path, write_runtime_descriptor,
};
pub use event_bus::{EventSubscription, RuntimeEvent, RuntimeEventBus};
pub use prompts::{
    AutoB2bExpressResponse, AutoStkResponse, B2bExpressPromptPolicy, RuntimeB2bExpressPromptBroker,
    RuntimeStkPromptBroker, StkPromptPolicy,
};
pub use snapshot::{RuntimeSnapshot, build_snapshot};

#[derive(Debug, Clone)]
pub enum StorageConfig {
    File { data_dir: PathBuf },
    Memory,
}

#[derive(Debug, Clone)]
pub struct RuntimeConfig {
    pub storage: StorageConfig,
    pub stk_prompt: StkPromptPolicy,
    pub b2b_express_prompt: B2bExpressPromptPolicy,
    pub event_buffer_capacity: usize,
}

impl RuntimeConfig {
    pub fn file(data_dir: impl Into<PathBuf>) -> Self {
        Self {
            storage: StorageConfig::File {
                data_dir: data_dir.into(),
            },
            ..Self::default()
        }
    }

    pub fn memory() -> Self {
        Self {
            storage: StorageConfig::Memory,
            ..Self::default()
        }
    }

    pub fn with_stk_prompt(mut self, policy: StkPromptPolicy) -> Self {
        self.stk_prompt = policy;
        self
    }

    pub fn with_b2b_express_prompt(mut self, policy: B2bExpressPromptPolicy) -> Self {
        self.b2b_express_prompt = policy;
        self
    }

    pub fn with_event_buffer_capacity(mut self, capacity: usize) -> Self {
        self.event_buffer_capacity = capacity;
        self
    }
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            storage: StorageConfig::Memory,
            stk_prompt: StkPromptPolicy::default(),
            b2b_express_prompt: B2bExpressPromptPolicy::default(),
            event_buffer_capacity: 1024,
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct IdleStatus {
    pub idle: bool,
    pub active_jobs: usize,
    pub pending_stk_prompts: usize,
    pub pending_b2b_express_prompts: usize,
    pub pending_transaction_jobs: usize,
}

/// Owns one complete Pesa Playground runtime instance: storage, app lifecycle, events, and prompts.
pub struct Runtime {
    app: PesaApp,
    context: Arc<AppContext>,
    events: Arc<RuntimeEventBus>,
    prompts: Arc<RuntimeStkPromptBroker>,
    b2b_express_prompts: Arc<RuntimeB2bExpressPromptBroker>,
}

impl Runtime {
    pub async fn start(config: RuntimeConfig) -> anyhow::Result<Self> {
        let (db, settings, app_root) = match &config.storage {
            StorageConfig::File { data_dir } => {
                std::fs::create_dir_all(data_dir).with_context(|| {
                    format!("Failed to create data directory {}", data_dir.display())
                })?;

                let db_path = data_dir.join("database.sqlite");
                let mut db = Database::new(&db_path)
                    .await
                    .with_context(|| format!("Failed to open database {}", db_path.display()))?;

                if let Some(backup_path) = db.init().await? {
                    tracing::warn!(
                        "Database was incompatible and has been reset. Old data backed up to: {:?}",
                        backup_path
                    );
                }

                let settings_path = data_dir.join("settings.json");
                let settings = SettingsManager::new(settings_path)
                    .await
                    .context("Failed to initialize file settings")?;

                (db, settings, data_dir.clone())
            }
            StorageConfig::Memory => {
                let mut db = Database::in_memory()
                    .await
                    .context("Failed to initialize in-memory database")?;
                db.init().await?;

                let settings = SettingsManager::in_memory()
                    .await
                    .context("Failed to initialize in-memory settings")?;

                (db, settings, PathBuf::new())
            }
        };

        let events = Arc::new(RuntimeEventBus::new(config.event_buffer_capacity));
        let prompts = Arc::new(RuntimeStkPromptBroker::new(
            config.stk_prompt,
            events.clone(),
        ));
        let b2b_express_prompts = Arc::new(RuntimeB2bExpressPromptBroker::new(
            config.b2b_express_prompt,
            events.clone(),
        ));

        let app = PesaApp::new(
            db.conn.clone(),
            settings,
            events.clone(),
            prompts.clone(),
            b2b_express_prompts.clone(),
            &app_root,
        )
        .await
        .context("Failed to create PesaApp")?;

        let context = app.context.clone();

        Ok(Self {
            app,
            context,
            events,
            prompts,
            b2b_express_prompts,
        })
    }

    pub fn context(&self) -> &Arc<AppContext> {
        &self.context
    }

    pub fn events(&self) -> &Arc<RuntimeEventBus> {
        &self.events
    }

    pub fn prompts(&self) -> &Arc<RuntimeStkPromptBroker> {
        &self.prompts
    }

    pub fn prompt_broker(&self) -> Arc<dyn StkPromptBroker> {
        self.prompts.clone()
    }

    pub fn b2b_express_prompts(&self) -> &Arc<RuntimeB2bExpressPromptBroker> {
        &self.b2b_express_prompts
    }

    pub fn b2b_express_prompt_broker(&self) -> Arc<dyn B2bExpressPromptBroker> {
        self.b2b_express_prompts.clone()
    }

    pub fn app(&self) -> &PesaApp {
        &self.app
    }

    pub async fn dispatch(&self, action: &str, params: Value) -> Result<Value, ActionError> {
        pesa_actions::dispatch(self.context.as_ref(), action, params).await
    }

    /// Report whether background runtime work has settled.
    pub async fn idle_status(&self) -> anyhow::Result<IdleStatus> {
        let stats = self.app.get_transaction_manager_stats().await;
        let active_jobs = self.context.activity.active();
        let pending_stk_prompts = self.prompts.list_pending().len();
        let pending_b2b_express_prompts = self.b2b_express_prompts.list_pending().len();
        let pending_transaction_jobs = stats.pending_jobs_count;
        Ok(IdleStatus {
            idle: active_jobs == 0
                && pending_stk_prompts == 0
                && pending_b2b_express_prompts == 0
                && pending_transaction_jobs == 0,
            active_jobs,
            pending_stk_prompts,
            pending_b2b_express_prompts,
            pending_transaction_jobs,
        })
    }

    pub async fn shutdown(&mut self) -> anyhow::Result<()> {
        let project_ids: Vec<u32> = self
            .context
            .running
            .iter()
            .map(|entry| *entry.key())
            .collect();
        for project_id in project_ids {
            if let Some((_, sandbox)) = self.context.running.remove(&project_id) {
                let _ = sandbox.shutdown.send(());
                sandbox.handle.abort();
            }
        }

        self.prompts.clear_pending();
        self.b2b_express_prompts.clear_pending();
        self.app.shutdown().await
    }
}

/// Convenience wrapper for adapters holding a shared, shutdown-capable runtime.
pub type SharedRuntime = Arc<Mutex<Runtime>>;
