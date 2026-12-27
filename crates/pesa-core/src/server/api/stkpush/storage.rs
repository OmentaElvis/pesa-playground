use chrono::Utc;
use sea_orm::entity::prelude::*;
use sea_orm::{ActiveModelTrait, ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, Set};

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "stk_push_requests")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub checkout_request_id: String,
    pub merchant_request_id: String,
    pub business_id: u32,
    pub project_id: u32,
    pub user_id: u32,
    pub amount: i64,
    pub result_code: Option<i32>,
    pub result_desc: Option<String>,
    pub transaction_id: Option<String>,
    pub created_at: DateTimeUtc,
    pub updated_at: Option<DateTimeUtc>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}

#[derive(Debug, Clone)]
pub struct StkPushRequestRecord {
    pub checkout_request_id: String,
    pub merchant_request_id: String,
    pub business_id: u32,
    pub project_id: u32,
    pub user_id: u32,
    pub amount: i64,
    pub result_code: Option<i32>,
    pub result_desc: Option<String>,
    pub transaction_id: Option<String>,
    pub created_at: DateTimeUtc,
    pub updated_at: Option<DateTimeUtc>,
}

impl From<Model> for StkPushRequestRecord {
    fn from(value: Model) -> Self {
        Self {
            checkout_request_id: value.checkout_request_id,
            merchant_request_id: value.merchant_request_id,
            business_id: value.business_id,
            project_id: value.project_id,
            user_id: value.user_id,
            amount: value.amount,
            result_code: value.result_code,
            result_desc: value.result_desc,
            transaction_id: value.transaction_id,
            created_at: value.created_at,
            updated_at: value.updated_at,
        }
    }
}

pub struct CreateStkPushRequest<'a> {
    pub checkout_request_id: &'a str,
    pub merchant_request_id: &'a str,
    pub business_id: u32,
    pub project_id: u32,
    pub user_id: u32,
    pub amount: i64,
}

impl StkPushRequestRecord {
    pub async fn create<C: ConnectionTrait>(
        db: &C,
        request: CreateStkPushRequest<'_>,
    ) -> Result<Self, DbErr> {
        let model = ActiveModel {
            checkout_request_id: Set(request.checkout_request_id.to_string()),
            merchant_request_id: Set(request.merchant_request_id.to_string()),
            business_id: Set(request.business_id),
            project_id: Set(request.project_id),
            user_id: Set(request.user_id),
            amount: Set(request.amount),
            created_at: Set(Utc::now()),
            ..Default::default()
        }
        .insert(db)
        .await?;
        Ok(model.into())
    }

    pub async fn find_by_checkout_request_id<C: ConnectionTrait>(
        db: &C,
        checkout_request_id: &str,
    ) -> Result<Option<Self>, DbErr> {
        Entity::find()
            .filter(Column::CheckoutRequestId.eq(checkout_request_id))
            .one(db)
            .await
            .map(|record| record.map(Into::into))
    }

    pub async fn update_result<C: ConnectionTrait>(
        db: &C,
        checkout_request_id: &str,
        result_code: i32,
        result_desc: &str,
        transaction_id: Option<&str>,
    ) -> Result<(), DbErr> {
        let Some(record) = Entity::find()
            .filter(Column::CheckoutRequestId.eq(checkout_request_id))
            .one(db)
            .await?
        else {
            return Ok(());
        };
        let mut active: ActiveModel = record.into();
        active.result_code = Set(Some(result_code));
        active.result_desc = Set(Some(result_desc.to_string()));
        active.transaction_id = Set(transaction_id.map(str::to_string));
        active.updated_at = Set(Some(Utc::now()));
        active.update(db).await?;
        Ok(())
    }
}
