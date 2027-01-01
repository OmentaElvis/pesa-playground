pub use sea_orm_migration::prelude::*;

pub mod sqlite_helpers;
pub use sqlite_helpers::{AddForeignKeyBuilder, DropForeignKeyBuilder};

mod add_project_prompt_settings;
mod add_stk_push_requests;
mod initial_schema;
mod make_project_txn_delay_nullable;
mod remove_project_stk_delay;

pub struct Migrator;
#[cfg(test)]
pub mod tests;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(initial_schema::Migration),
            Box::new(add_stk_push_requests::Migration),
            Box::new(add_project_prompt_settings::Migration),
            Box::new(make_project_txn_delay_nullable::Migration),
            Box::new(remove_project_stk_delay::Migration),
        ]
    }
}

#[cfg(test)]
mod migration_tests {
    use super::Migrator;
    use sea_orm::{ConnectionTrait, Database, DbErr, TransactionTrait};
    use sea_orm_migration::{MigratorTrait, SchemaManager};

    #[tokio::test]
    async fn test_full_up_and_down() -> Result<(), DbErr> {
        // Setup in-memory SQLite database
        let mut opts = sea_orm::ConnectOptions::from("sqlite::memory:");
        opts.max_connections(10)
            .connect_timeout(std::time::Duration::from_secs(60));
        let db = Database::connect(opts).await?;

        let txn = db.begin().await?;
        Migrator::up(&txn, None).await?;
        txn.commit().await?;
        assert!(
            !SchemaManager::new(&db)
                .has_column("projects", "stk_delay")
                .await?,
            "projects.stk_delay should be removed"
        );

        let txn = db.begin().await?;
        Migrator::down(&txn, None).await?;
        txn.commit().await?;

        Ok(())
    }

    #[tokio::test]
    async fn test_remove_project_stk_delay_drops_existing_column() -> Result<(), DbErr> {
        let mut opts = sea_orm::ConnectOptions::from("sqlite::memory:");
        opts.max_connections(10)
            .connect_timeout(std::time::Duration::from_secs(60));
        let db = Database::connect(opts).await?;

        let txn = db.begin().await?;
        Migrator::up(&txn, Some(4)).await?;
        txn.commit().await?;

        db.execute_unprepared(
            "ALTER TABLE projects ADD COLUMN stk_delay INTEGER NOT NULL DEFAULT 0",
        )
        .await?;
        assert!(
            SchemaManager::new(&db)
                .has_column("projects", "stk_delay")
                .await?
        );

        let txn = db.begin().await?;
        Migrator::up(&txn, None).await?;
        txn.commit().await?;

        assert!(
            !SchemaManager::new(&db)
                .has_column("projects", "stk_delay")
                .await?,
            "projects.stk_delay should be removed from existing databases"
        );

        Ok(())
    }
}
