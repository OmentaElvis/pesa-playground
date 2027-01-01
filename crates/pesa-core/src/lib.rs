use crate::{app::TransactionManagerStats, sandboxes::RunningSandbox};
use dashmap::DashMap;
use sea_orm::DatabaseConnection;
use std::{
    path::PathBuf,
    sync::{Arc, RwLock},
};

pub mod accounts;
pub mod activity;
pub mod api_keys;
pub mod api_logs;
pub mod app;
pub mod app_metadata;
pub mod business;
pub mod business_operators;
pub mod callbacks;
pub mod db;
pub mod events;
pub mod info;
pub mod migrations;
pub mod projects;
pub mod request_lifecycle;
pub mod sandboxes;
pub mod self_test;
pub mod server;
pub mod settings;
pub mod system;
pub mod tests;
pub mod transaction_costs;
pub mod transaction_jobs;
pub mod transactions;
pub mod transactions_log;
pub mod utils;

pub use activity::{ActivityGuard, ActivityTracker};
pub use dashmap;

pub trait EventEmitter: Send + Sync {
    fn emit(&self, event: &events::AppEvent) -> anyhow::Result<()>;
}

#[derive(Clone)]
pub struct TransactionChannel {
    pub transaction_tx: tokio::sync::mpsc::Sender<transaction_jobs::task::ScheduledTransactionTask>,
}

#[derive(Clone)]
pub struct AppContext {
    pub db: DatabaseConnection,
    pub settings: settings::SettingsManager,
    pub events: Arc<dyn EventEmitter + Send + Sync>,
    pub stk_prompts: Arc<dyn server::api::stkpush::ui::StkPromptBroker>,
    pub b2b_express_prompts: Arc<dyn server::api::b2b_express_checkout::ui::B2bExpressPromptBroker>,
    pub running: Arc<DashMap<u32, RunningSandbox>>,
    pub app_root: PathBuf,
    pub stats: Arc<RwLock<TransactionManagerStats>>,
    pub txn_manager: TransactionChannel,
    pub request_lifecycle_manager: Arc<request_lifecycle::RequestLifecycleManager>,
    pub activity: ActivityTracker,
    pub ledger_lock: Arc<tokio::sync::Mutex<()>>,
}
