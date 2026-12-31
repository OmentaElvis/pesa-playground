use sea_orm::{ConnectionTrait, Statement};
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

async fn has_stk_delay_column(manager: &SchemaManager<'_>) -> Result<bool, DbErr> {
    let db = manager.get_connection();
    let rows = db
        .query_all(Statement::from_string(
            db.get_database_backend(),
            "PRAGMA table_info('projects');",
        ))
        .await?;

    Ok(rows.iter().any(|row| {
        row.try_get::<String>("", "name")
            .is_ok_and(|name| name == "stk_delay")
    }))
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        if has_stk_delay_column(manager).await? {
            manager
                .get_connection()
                .execute_unprepared("ALTER TABLE projects DROP COLUMN stk_delay")
                .await?;
        }
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        if !has_stk_delay_column(manager).await? {
            manager
                .get_connection()
                .execute_unprepared(
                    "ALTER TABLE projects ADD COLUMN stk_delay INTEGER NOT NULL DEFAULT 0",
                )
                .await?;
        }
        Ok(())
    }
}
