use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let db = manager.get_connection();
        db.execute_unprepared("ALTER TABLE projects ADD COLUMN stk_prompt TEXT NULL")
            .await?;
        db.execute_unprepared("ALTER TABLE projects ADD COLUMN b2b_express_prompt TEXT NULL")
            .await?;
        db.execute_unprepared("ALTER TABLE projects DROP COLUMN callback_url")
            .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let db = manager.get_connection();
        db.execute_unprepared("ALTER TABLE projects DROP COLUMN b2b_express_prompt")
            .await?;
        db.execute_unprepared("ALTER TABLE projects DROP COLUMN stk_prompt")
            .await?;
        db.execute_unprepared("ALTER TABLE projects ADD COLUMN callback_url TEXT NULL")
            .await?;
        Ok(())
    }
}
