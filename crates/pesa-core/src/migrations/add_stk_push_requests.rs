use sea_orm_migration::prelude::*;

#[derive(Iden)]
enum StkPushRequests {
    Table,
    CheckoutRequestId,
    MerchantRequestId,
    BusinessId,
    ProjectId,
    UserId,
    Amount,
    ResultCode,
    ResultDesc,
    TransactionId,
    CreatedAt,
    UpdatedAt,
}

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(StkPushRequests::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(StkPushRequests::CheckoutRequestId)
                            .string()
                            .not_null()
                            .primary_key(),
                    )
                    .col(
                        ColumnDef::new(StkPushRequests::MerchantRequestId)
                            .string()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(StkPushRequests::BusinessId)
                            .integer()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(StkPushRequests::ProjectId)
                            .integer()
                            .not_null(),
                    )
                    .col(ColumnDef::new(StkPushRequests::UserId).integer().not_null())
                    .col(
                        ColumnDef::new(StkPushRequests::Amount)
                            .big_integer()
                            .not_null(),
                    )
                    .col(ColumnDef::new(StkPushRequests::ResultCode).integer().null())
                    .col(ColumnDef::new(StkPushRequests::ResultDesc).string().null())
                    .col(
                        ColumnDef::new(StkPushRequests::TransactionId)
                            .string()
                            .null(),
                    )
                    .col(
                        ColumnDef::new(StkPushRequests::CreatedAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(StkPushRequests::UpdatedAt)
                            .timestamp_with_time_zone()
                            .null(),
                    )
                    .to_owned(),
            )
            .await?;

        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(Table::drop().table(StkPushRequests::Table).to_owned())
            .await?;

        Ok(())
    }
}
