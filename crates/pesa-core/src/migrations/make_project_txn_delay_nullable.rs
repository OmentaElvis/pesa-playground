use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let db = manager.get_connection();
        db.execute_unprepared("ALTER TABLE projects ADD COLUMN txn_delay_override INTEGER NULL")
            .await?;
        db.execute_unprepared("UPDATE projects SET txn_delay_override = txn_delay")
            .await?;
        db.execute_unprepared("ALTER TABLE projects DROP COLUMN txn_delay")
            .await?;
        db.execute_unprepared("ALTER TABLE projects RENAME COLUMN txn_delay_override TO txn_delay")
            .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let db = manager.get_connection();
        db.execute_unprepared("ALTER TABLE projects ADD COLUMN txn_delay_required INTEGER NULL")
            .await?;
        db.execute_unprepared("UPDATE projects SET txn_delay_required = COALESCE(txn_delay, 0)")
            .await?;
        db.execute_unprepared("ALTER TABLE projects DROP COLUMN txn_delay")
            .await?;
        db.execute_unprepared(
            "ALTER TABLE projects RENAME COLUMN txn_delay_required TO txn_delay",
        )
        .await?;
        Ok(())
    }
}
