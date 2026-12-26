use anyhow::Context;
use sea_orm::{DatabaseConnection, TransactionTrait};
use sea_orm_migration::MigratorTrait;

use crate::{
    AppContext, app::TransactionManagerStats, migrations::Migrator, sandboxes, transaction_costs,
};

async fn reset_database(db: &DatabaseConnection) -> anyhow::Result<()> {
    // Run the rollback and re-migration on one connection inside a single
    // transaction so concurrent pool connections cannot observe or trigger a
    // partially reset schema.
    let txn = db
        .begin()
        .await
        .context("Failed to start database reset transaction")?;

    Migrator::down(&txn, None)
        .await
        .context("Failed to roll back migrations")?;
    Migrator::up(&txn, None)
        .await
        .context("Failed to reset migrations")?;

    transaction_costs::init_default_costs(&txn)
        .await
        .context("Failed to re-seed default data after clearing")?;
    crate::business::Business::ensure_kra_business(&txn)
        .await
        .context("Failed to re-seed generated KRA business")?;

    txn.commit()
        .await
        .context("Failed to commit database reset transaction")?;

    Ok(())
}

pub async fn clear_all_data(context: &AppContext) -> anyhow::Result<()> {
    // 1. Stop all running sandboxes to release any file locks or running processes
    let running_sandboxes = sandboxes::ui::list_running_sandboxes(context).await?;
    for sandbox in running_sandboxes {
        sandboxes::ui::stop_sandbox(context, sandbox.project_id)
            .await
            .with_context(|| {
                format!("Failed to stop sandbox for project {}", sandbox.project_id)
            })?;
    }

    reset_database(&context.db)
        .await
        .context("Failed to reset database")?;

    Ok(())
}

pub async fn get_transaction_manager_stats(
    context: &AppContext,
) -> anyhow::Result<TransactionManagerStats> {
    match context.stats.read() {
        Ok(stats) => Ok(stats.clone()),
        Err(err) => Err(anyhow::anyhow!(
            "Failed to acquire read lock on TransactionManagerStats: {err}"
        )),
    }
}
