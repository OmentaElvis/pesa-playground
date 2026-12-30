use super::{JobResultPayload, TransactionJob as TransactionJobModel};
use crate::{
    AppContext, TransactionChannel,
    app::TransactionManagerStats,
    events::DomainEvent,
    transaction_jobs::JobPayload,
    transactions::{
        Ledger, Transaction, TransactionEngineError, TransactionNote, TransactionStatus,
        TransactionType,
    },
    utils::identifiers::Identifiers,
};
use anyhow::{Context, Result};
use chrono::Utc;
use sea_orm::{ActiveModelTrait, ActiveValue::Set, ConnectionTrait, EntityTrait};
use std::{
    cmp::{Ordering, Reverse},
    collections::BinaryHeap,
    sync::{Arc, RwLock},
    time::Duration,
};
use tokio::{
    sync::{mpsc, oneshot},
    time::Instant,
};
use uuid::Uuid;

// In-memory job struct for the min-heap
pub struct ScheduledTransactionTask {
    /// The delay at which the transaction is to be processed.
    /// Useful for simulating slow transaction speed.
    /// If set to 0, then the request will be processed immediately instead of scheduling
    pub process_after: Instant,
    pub job_id: Uuid,
    pub identifiers: Identifiers,
    /// The source wallet/account
    pub source: Option<u32>,
    /// The destination wallet/account
    pub destination: u32,
    pub amount: i64,
    pub txn_type: TransactionType,
    pub notes: Option<TransactionNote>,
    /// Original requested delay
    pub delay: Duration,
    /// The reply path for the waiting caller
    pub reply_sender:
        oneshot::Sender<Result<(Transaction, Vec<DomainEvent>), TransactionEngineError>>,
}

// Implement PartialEq, Eq, PartialOrd, Ord for BinaryHeap to treat it as a min-heap based on process_after
impl PartialEq for ScheduledTransactionTask {
    fn eq(&self, other: &Self) -> bool {
        self.process_after == other.process_after
    }
}

impl Eq for ScheduledTransactionTask {}

impl PartialOrd for ScheduledTransactionTask {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ScheduledTransactionTask {
    fn cmp(&self, other: &Self) -> Ordering {
        self.process_after.cmp(&other.process_after)
    }
}

// The Transaction Manager (the scheduler)
pub struct TransactionManager<C: ConnectionTrait> {
    conn: C,
    receiver: mpsc::Receiver<ScheduledTransactionTask>,
    pending_jobs: BinaryHeap<std::cmp::Reverse<ScheduledTransactionTask>>,
    stats: Arc<RwLock<TransactionManagerStats>>,
    ledger_lock: Arc<tokio::sync::Mutex<()>>,
}

async fn process_single_transaction_job<C: ConnectionTrait>(
    conn: &C,
    ledger_lock: &tokio::sync::Mutex<()>,
    job: ScheduledTransactionTask,
) {
    let job_id = job.job_id;
    let result_sender = job.reply_sender;

    let transaction_result = if job.txn_type == TransactionType::Reversal {
        let original_txn_id = job
            .notes
            .as_ref()
            .and_then(|n| match n {
                TransactionNote::Reversal {
                    original_transaction_id,
                } => Some(original_transaction_id.clone()),
                _ => None,
            })
            .unwrap_or(job.identifiers.transaction_id.clone());

        Ledger::reverse_locked(
            conn,
            ledger_lock,
            &original_txn_id,
            &job.identifiers.transaction_id,
        )
        .await
    } else {
        Ledger::transfer_with_id_locked(
            conn,
            ledger_lock,
            &job.identifiers.transaction_id,
            job.source,
            job.destination,
            job.amount,
            &job.txn_type,
            job.notes.as_ref(),
        )
        .await
    };

    let status;
    let result_payload;
    let final_result;

    match transaction_result {
        Ok((txn, events)) => {
            if let Err(e) =
                attach_transaction_request_id(conn, &txn.id, &job.identifiers.request_id).await
            {
                tracing::error!(
                    target: "transactions",
                    "Failed to attach request id to transaction {}: {}",
                    txn.id,
                    e
                );
            }
            status = TransactionStatus::Completed;
            result_payload = Some(JobResultPayload::Completed(txn.clone()));
            final_result = Ok((txn, events));
        }
        Err(err) => {
            status = TransactionStatus::Failed;
            result_payload = Some(JobResultPayload::Failed {
                message: err.to_string(),
            });
            // Transaction engine errors are domain outcomes returned to the
            // caller, not infrastructure failures.
            tracing::debug!(
                target: "transactions",
                "Transaction job failed: {} - Error: {}",
                job.identifiers.transaction_id,
                err
            );
            final_result = Err(err);
        }
    };

    if let Err(e) = TransactionJobModel::update_status(conn, job_id, status, result_payload).await {
        tracing::error!(
            target: "transactions",
            "FATAL: Failed to update transaction job status in DB: {}",
            e
        );
    }

    // Send the result back to the original caller (API handler)
    if result_sender.send(final_result).is_err() {
        tracing::error!(
            target: "transactions",
            "Failed to send transaction result back to caller: channel closed"
        );
    }
}

async fn attach_transaction_request_id<C: ConnectionTrait>(
    conn: &C,
    transaction_id: &str,
    request_id: &str,
) -> Result<(), sea_orm::DbErr> {
    if let Some(model) = crate::transactions::db::Entity::find_by_id(transaction_id)
        .one(conn)
        .await?
    {
        let mut active: crate::transactions::db::ActiveModel = model.into();
        active.request_id = Set(Some(request_id.to_string()));
        active.update(conn).await?;
    }
    Ok(())
}

impl<C: ConnectionTrait> TransactionManager<C> {
    pub fn new(
        conn: C,
        receiver: mpsc::Receiver<ScheduledTransactionTask>,
        stats: Arc<RwLock<TransactionManagerStats>>,
        ledger_lock: Arc<tokio::sync::Mutex<()>>,
    ) -> Self {
        TransactionManager {
            conn,
            receiver,
            pending_jobs: BinaryHeap::new(),
            stats,
            ledger_lock,
        }
    }

    pub async fn run(&mut self, mut shutdown_rx: mpsc::Receiver<()>) -> Result<()> {
        loop {
            // Process any jobs that are currently due
            while let Some(Reverse(job)) = self.pending_jobs.peek() {
                if job.process_after <= Instant::now() {
                    let Reverse(job) = self.pending_jobs.pop().unwrap(); // Pop it from the heap
                    process_single_transaction_job(&self.conn, &self.ledger_lock, job).await;

                    // Update stats
                    let mut stats = self.stats.write().unwrap();
                    stats.processed_jobs_count += 1;
                    stats.pending_jobs_count = self.pending_jobs.len();
                } else {
                    break; // Top job is not yet due, break and wait
                }
            }

            // Determine when the next job is due or if we should wait for a new job
            let sleep_duration = if let Some(Reverse(next_job)) = self.pending_jobs.peek() {
                next_job.process_after.duration_since(Instant::now())
            } else {
                // sleep for some time: 5 minutes
                Duration::from_secs(5 * 60)
            };

            tokio::select! {
                // Listen for shutdown signal
                _ = shutdown_rx.recv() => {
                    tracing::info!("TransactionManager received shutdown signal. Exiting.");
                    // TODO: Persist pending_jobs to DB before shutting down
                    break;
                }

                // Wait for a new job to be pushed onto the channel
                Some(job) = self.receiver.recv() => {
                    // Check for immediate processing if delay is zero
                    if job.delay == Duration::ZERO {
                        // process immediately so that we dont waste cpu cycles scheduling only to be woken up immediately
                        process_single_transaction_job(&self.conn, &self.ledger_lock, job).await;
                        // Update stats
                        let mut stats = self.stats.write().unwrap();
                        stats.processed_jobs_count += 1;
                    } else {
                        // Schedule
                        self.pending_jobs.push(std::cmp::Reverse(job));
                        // Update stats
                        let mut stats = self.stats.write().unwrap();
                        stats.pending_jobs_count = self.pending_jobs.len();
                    }
                }
                // Or sleep until the next job is due
                _ = tokio::time::sleep(sleep_duration) => {
                    // This branch will trigger when sleep_duration elapses.
                    // The loop will then re-evaluate pending_jobs.
                    tracing::trace!(target: "transactions", "Transaction processing woke up after: {} ms", sleep_duration.as_millis());
                }
            }
        }
        Ok(())
    }
}

pub struct TransferConfig {
    pub identifiers: Identifiers,
    pub delay: Duration,
    pub source: Option<u32>,
    pub destination: u32,
    pub amount: i64,
    pub txn_type: TransactionType,
    pub notes: Option<TransactionNote>,
}

impl Default for TransferConfig {
    fn default() -> Self {
        Self {
            identifiers: Identifiers::new(),
            delay: Duration::from_secs(0),
            source: None,
            destination: 0,
            amount: 0,
            txn_type: TransactionType::Deposit,
            notes: None,
        }
    }
}

impl TransactionChannel {
    pub async fn transfer<C: ConnectionTrait>(
        &self,
        conn: &C,
        config: TransferConfig,
    ) -> Result<Result<(Transaction, Vec<DomainEvent>), TransactionEngineError>> {
        let process_after_utc = Utc::now() + chrono::Duration::from_std(config.delay).unwrap();

        let payload = JobPayload {
            source: config.source,
            destination: config.destination,
            amount: config.amount,
            txn_type: config.txn_type.clone(),
            notes: config.notes.clone(),
        };

        if !config.identifiers.is_tracked {
            return Ok(Err(TransactionEngineError::IdentifiersError(
                config.identifiers.request_id,
            )));
        }

        let db_job: TransactionJobModel =
            TransactionJobModel::create(conn, &config.identifiers, process_after_utc, payload)
                .await
                .context("Failed to create initial transaction job DB record")?;

        // Create the oneshot channel for the reply
        let (reply_sender, reply_receiver) = oneshot::channel();

        // Create the in-memory job to send to the manager
        let job = ScheduledTransactionTask {
            process_after: Instant::now() + config.delay,
            job_id: db_job.id,
            identifiers: config.identifiers,
            source: config.source,
            destination: config.destination,
            amount: config.amount,
            txn_type: config.txn_type,
            notes: config.notes,
            delay: config.delay,
            reply_sender,
        };

        // Send the job to the manager
        self.transaction_tx
            .send(job)
            .await
            .context("Failed to send transaction job to manager")?;

        // Await the reply and return it
        reply_receiver
            .await
            .context("Transaction manager dropped the reply channel.")
    }
}

impl AppContext {
    /// Submits a new transaction job for scheduled processing
    pub async fn transfer(
        &self,
        config: TransferConfig,
    ) -> Result<Result<(Transaction, Vec<DomainEvent>), TransactionEngineError>> {
        let res = self.transfer_atomic(&self.db, config).await?;
        Ok(res)
    }

    /// Atomic version of transfer that is supposed to be passed a db transaction instead of bare connection
    pub async fn transfer_atomic<C: ConnectionTrait>(
        &self,
        conn: &C,
        config: TransferConfig,
    ) -> Result<Result<(Transaction, Vec<DomainEvent>), TransactionEngineError>> {
        self.txn_manager.transfer(conn, config).await
    }
}
