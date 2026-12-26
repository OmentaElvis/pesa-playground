use anyhow::{Context, Result, anyhow};
use schemars::JsonSchema;
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, ConnectionTrait, DbErr, EntityTrait,
    IntoActiveModel, PaginatorTrait, QueryFilter,
};
use serde::{Deserialize, Serialize};

use crate::accounts::paybill_accounts::{CreatePaybillAccount, PaybillAccount};
use crate::accounts::{mmf_accounts::MmfAccount, utility_accounts::UtilityAccount};
use crate::business_operators::BusinessOperator;
use crate::transactions::Ledger;
pub mod db;
pub mod ui;

pub const KRA_SHORT_CODE: &str = "572572";
pub const KRA_BUSINESS_NAME: &str = "Kenya Revenue Authority";

#[derive(Serialize, Deserialize, Debug, Clone, JsonSchema)]
pub struct Business {
    pub id: u32,
    pub name: String,
    pub short_code: String,
    pub charges_amount: i64,
}
impl From<&db::Model> for Business {
    fn from(value: &db::Model) -> Self {
        Self {
            id: value.id,
            name: value.name.clone(),
            short_code: value.short_code.clone(),
            charges_amount: value.charges_amount,
        }
    }
}

impl Business {
    pub fn is_kra(&self) -> bool {
        self.short_code == KRA_SHORT_CODE
    }

    /// Ensures the reserved KRA business exists. The shortcode itself identifies it.
    pub async fn ensure_kra_business<C>(conn: &C) -> Result<Business>
    where
        C: ConnectionTrait,
    {
        if let Some(existing) = Business::get_by_short_code(conn, KRA_SHORT_CODE).await? {
            return Ok(existing);
        }

        Business::create(
            conn,
            CreateBusiness {
                name: KRA_BUSINESS_NAME.to_string(),
                short_code: KRA_SHORT_CODE.to_string(),
                initial_working_balance: 0.0,
                initial_utility_balance: 5_318_008.0,
            },
        )
        .await
    }

    pub async fn create<C>(conn: &C, input: CreateBusiness) -> Result<Business>
    where
        C: ConnectionTrait,
    {
        // verify shortcode is valid
        let shortcodes = db::Entity::find()
            .filter(db::Column::ShortCode.eq(input.short_code.clone()))
            .count(conn)
            .await?;

        if shortcodes > 0 {
            return Err(anyhow!(
                "Shortcode ({}) is already used by another business.",
                input.short_code
            ));
        }

        // 1. Create a generic business entity
        let created_business = db::ActiveModel {
            name: Set(input.name.clone()),
            short_code: Set(input.short_code.clone()),
            charges_amount: Set(0),
            ..Default::default()
        }
        .insert(conn)
        .await
        .context("Failed to create business")?;

        // 2. Create MMF Account
        MmfAccount::create(
            conn,
            created_business.id,
            (input.initial_working_balance * 100.0) as i64,
        )
        .await?;

        // 3. Create Utility Account
        UtilityAccount::create(
            conn,
            created_business.id,
            (input.initial_utility_balance * 100.0) as i64,
        )
        .await?;

        // 4. Create the default 'admin' operator for this new business
        BusinessOperator::create(
            conn,
            "admin".to_string(),
            "admin".to_string(),
            created_business.id,
        )
        .await?;

        PaybillAccount::create(
            conn,
            CreatePaybillAccount {
                business_id: created_business.id,
                paybill_number: created_business
                    .short_code
                    .parse()
                    .context("Expected a numeric shortcode")?,
                response_type: Some(crate::server::api::c2b::ResponseType::Completed),
                validation_url: None,
                confirmation_url: None,
            },
        )
        .await
        .context("Failed to create default paybill")?;

        Ok(Business {
            id: created_business.id,
            name: created_business.name,
            short_code: created_business.short_code,
            charges_amount: created_business.charges_amount,
        })
    }
    pub async fn get_all<C>(conn: &C) -> Result<Vec<Business>>
    where
        C: ConnectionTrait,
    {
        let businesses = db::Entity::find()
            .all(conn)
            .await
            .context("Failed to fetch businesses")?;

        // Map the rows to `BusinessSummary` structs.
        let businesses: Vec<Business> = businesses.iter().map(|b| b.into()).collect();

        Ok(businesses)
    }
    pub async fn update<C>(conn: &C, id: u32, input: UpdateBusiness) -> Result<Option<Business>>
    where
        C: ConnectionTrait,
    {
        let business = db::Entity::find_by_id(id)
            .one(conn)
            .await
            .context(format!("Failed to fetch business with ID {}", id))?
            .ok_or_else(|| anyhow!("Business with ID {} not found", id))?;

        if business.short_code == KRA_SHORT_CODE {
            return Err(anyhow!(
                "Business with shortcode {} cannot be updated",
                KRA_SHORT_CODE
            ));
        }

        let mut active_model: db::ActiveModel = business.into();

        if let Some(name) = input.name {
            active_model.name = Set(name.clone());
        }
        if let Some(short_code) = input.short_code {
            active_model.short_code = Set(short_code.clone());
        }

        let updated_business = active_model
            .update(conn)
            .await
            .context(format!("Failed to update business {}", id))?;

        Ok(Some((&updated_business).into()))
    }
    pub async fn delete<C>(conn: &C, id: u32) -> Result<bool>
    where
        C: ConnectionTrait,
    {
        if let Some(business) = db::Entity::find_by_id(id).one(conn).await?
            && business.short_code == KRA_SHORT_CODE
        {
            return Err(anyhow!(
                "Business with shortcode {} cannot be deleted",
                KRA_SHORT_CODE
            ));
        }

        let result = db::Entity::delete_by_id(id)
            .exec(conn)
            .await
            .context(format!("Failed to delete business with ID {}", id))?;

        Ok(result.rows_affected > 0)
    }
    pub async fn get_summary<C>(conn: &C, id: u32) -> Result<BusinessSummary>
    where
        C: ConnectionTrait,
    {
        // Fetch the business details.
        let business = db::Entity::find_by_id(id)
            .one(conn)
            .await
            .context(format!("Failed to fetch business with ID {}", id))?
            .ok_or_else(|| anyhow!("Business with ID {} not found", id))?;

        let mmf = MmfAccount::find_by_business_id(conn, id)
            .await
            .context("Failed to fetch mmf account")?
            .context(format!("Working account for business({id}) not found."))?;

        let utility = UtilityAccount::find_by_business_id(conn, id)
            .await
            .context("Failed to fetch utility account")?
            .context(format!("Utility account for business({id}) not found."))?;

        // Return the combined business details.
        Ok(BusinessSummary {
            id: business.id,
            name: business.name.clone(),
            short_code: business.short_code.clone(),
            charges_amount: business.charges_amount,
            mmf_account: mmf,
            utility_account: utility,
        })
    }
    pub async fn settle_revenue<C>(conn: &C, business_id: u32) -> Result<()>
    where
        C: ConnectionTrait,
    {
        // 1. Fetch the business
        let business_model = db::Entity::find_by_id(business_id)
            .one(conn)
            .await?
            .ok_or_else(|| anyhow!("Business with ID {} not found", business_id))?;

        // 2. Fetch associated accounts
        let utility_account = UtilityAccount::find_by_business_id(conn, business_id)
            .await?
            .context(format!(
                "Failed to find utility account for business with id: {}",
                business_id
            ))?;

        // 3. Settle Charges Paid Account (if negative)
        if business_model.charges_amount < 0 {
            let amount_to_settle = -business_model.charges_amount as i64;
            Ledger::transfer(
                conn,
                Some(utility_account.account_id),
                0,
                amount_to_settle,
                &crate::transactions::TransactionType::ChargeSettlement,
                None,
            )
            .await?;
        }

        // 4. Sweep remaining balance from Utility Account to MMF Account
        let updated_utility_account = UtilityAccount::find_by_id(conn, utility_account.account_id)
            .await?
            .context(format!(
                "Utility account with ID {} not found after charge settlement",
                utility_account.account_id
            ))?;

        let mmf_account = MmfAccount::find_by_business_id(conn, business_id)
            .await?
            .context(format!(
                "Failed to get mmf account for business id: {}",
                business_id
            ))?;

        if updated_utility_account.balance > 0 {
            let amount_to_sweep = updated_utility_account.balance as i64;
            Ledger::transfer(
                conn,
                Some(utility_account.account_id),
                mmf_account.account_id,
                amount_to_sweep,
                &crate::transactions::TransactionType::RevenueSweep,
                None,
            )
            .await?;
        }
        Ok(())
    }

    pub async fn get_by_id<C>(conn: &C, id: u32) -> Result<Option<Business>>
    where
        C: ConnectionTrait,
    {
        let business = db::Entity::find_by_id(id).one(conn).await?;
        Ok(business.as_ref().map(|b| b.into()))
    }

    pub async fn get_by_short_code<C>(conn: &C, short_code: &str) -> Result<Option<Business>>
    where
        C: ConnectionTrait,
    {
        let business = db::Entity::find()
            .filter(db::Column::ShortCode.eq(short_code))
            .one(conn)
            .await?;
        Ok(business.as_ref().map(|b| b.into()))
    }
    pub async fn increment_charges_amount<C>(
        conn: &C,
        id: u32,
        amount: i64,
    ) -> Result<Business, DbErr>
    where
        C: ConnectionTrait,
    {
        let business = if let Some(business) = db::Entity::find_by_id(id).one(conn).await? {
            let current_amount = business.charges_amount;
            let mut business = business.into_active_model();
            business.charges_amount = Set(current_amount + amount);
            business.update(conn).await?
        } else {
            return Err(DbErr::Custom("Business not found".to_string()));
        };

        Ok(Business {
            id: business.id,
            name: business.name,
            short_code: business.short_code,
            charges_amount: business.charges_amount,
        })
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, JsonSchema)]
pub struct CreateBusiness {
    pub name: String,
    pub short_code: String,
    pub initial_working_balance: f64,
    pub initial_utility_balance: f64,
}

#[derive(Serialize, Deserialize, Debug, Default, Clone, JsonSchema)]
pub struct UpdateBusiness {
    pub name: Option<String>,
    pub short_code: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, JsonSchema)]
pub struct BusinessDetails {
    pub id: u32,
    pub name: String,
    pub short_code: String,
    pub mmf_account_id: u32,
    pub utility_account_id: u32,
    pub charges_amount: i64,
}

#[derive(Serialize, Deserialize, Debug, JsonSchema)]
pub struct BusinessSummary {
    pub id: u32,
    pub name: String,
    pub short_code: String,

    pub mmf_account: MmfAccount,
    pub utility_account: UtilityAccount,
    pub charges_amount: i64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::TestDb;

    fn create_test_business_input() -> CreateBusiness {
        CreateBusiness {
            name: "Test Business".to_string(),
            short_code: "123456".to_string(),
            initial_working_balance: 10000.0,
            initial_utility_balance: 5000.0,
        }
    }

    #[tokio::test]
    async fn test_create_business_success() {
        let db = TestDb::in_memory().await.unwrap();

        let input = create_test_business_input();
        let result = Business::create(&db.conn, input).await;

        assert!(result.is_ok());
        let business = result.unwrap();
        assert_eq!(business.name, "Test Business");
        assert_eq!(business.short_code, "123456");
        assert_eq!(business.charges_amount, 0);
        assert!(business.id > 0);

        // Verify side effects were persisted
        let mmf =
            crate::accounts::mmf_accounts::MmfAccount::find_by_business_id(&db.conn, business.id)
                .await
                .unwrap();
        assert!(mmf.is_some(), "MMF account should be created");

        let utility = crate::accounts::utility_accounts::UtilityAccount::find_by_business_id(
            &db.conn,
            business.id,
        )
        .await
        .unwrap();
        assert!(utility.is_some(), "Utility account should be created");

        let paybill = crate::accounts::paybill_accounts::PaybillAccount::get_by_business_id(
            &db.conn,
            business.id,
        )
        .await
        .unwrap();
        assert!(!paybill.is_empty(), "Paybill account should be created");

        let operator = crate::business_operators::BusinessOperator::find_by_business(
            &db.conn,
            "admin".to_string(),
            business.id,
        )
        .await
        .unwrap();
        assert!(operator.is_some(), "Business operator should be created");
        assert_eq!(operator.unwrap().username, "admin");
    }

    #[tokio::test]
    async fn test_create_business_duplicate_shortcode_fails() {
        let db = TestDb::in_memory().await.unwrap();

        let input = create_test_business_input();
        Business::create(&db.conn, input.clone()).await.unwrap();

        let result = Business::create(&db.conn, input).await;

        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(err.to_string().contains("already used"));
    }

    #[tokio::test]
    async fn test_get_all_businesses() {
        let db = TestDb::in_memory().await.unwrap();

        Business::create(&db.conn, create_test_business_input())
            .await
            .unwrap();

        let result = Business::get_all(&db.conn).await;

        assert!(result.is_ok());
        let businesses = result.unwrap();
        assert_eq!(businesses.len(), 1);
        assert_eq!(businesses[0].name, "Test Business");
    }

    #[tokio::test]
    async fn test_get_business_by_id() {
        let db = TestDb::in_memory().await.unwrap();

        let created = Business::create(&db.conn, create_test_business_input())
            .await
            .unwrap();

        let result = Business::get_by_id(&db.conn, created.id).await;

        assert!(result.is_ok());
        let business = result.unwrap();
        assert!(business.is_some());
        assert_eq!(business.unwrap().name, "Test Business");
    }

    #[tokio::test]
    async fn test_get_business_by_id_not_found() {
        let db = TestDb::in_memory().await.unwrap();

        let result = Business::get_by_id(&db.conn, 9999).await;

        assert!(result.is_ok());
        assert!(result.unwrap().is_none());
    }

    #[tokio::test]
    async fn test_get_business_by_short_code() {
        let db = TestDb::in_memory().await.unwrap();

        Business::create(&db.conn, create_test_business_input())
            .await
            .unwrap();

        let result = Business::get_by_short_code(&db.conn, "123456").await;

        assert!(result.is_ok());
        let business = result.unwrap();
        assert!(business.is_some());
        assert_eq!(business.unwrap().name, "Test Business");
    }

    #[tokio::test]
    async fn test_get_business_by_short_code_not_found() {
        let db = TestDb::in_memory().await.unwrap();

        let result = Business::get_by_short_code(&db.conn, "999999").await;

        assert!(result.is_ok());
        assert!(result.unwrap().is_none());
    }

    #[tokio::test]
    async fn test_update_business_name() {
        let db = TestDb::in_memory().await.unwrap();

        let created = Business::create(&db.conn, create_test_business_input())
            .await
            .unwrap();

        let update_input = UpdateBusiness {
            name: Some("Updated Business".to_string()),
            short_code: None,
        };

        let result = Business::update(&db.conn, created.id, update_input).await;

        assert!(result.is_ok());
        let updated = result.unwrap();
        assert!(updated.is_some());
        assert_eq!(updated.unwrap().name, "Updated Business");
    }

    #[tokio::test]
    async fn test_update_business_short_code() {
        let db = TestDb::in_memory().await.unwrap();

        let created = Business::create(&db.conn, create_test_business_input())
            .await
            .unwrap();

        let update_input = UpdateBusiness {
            name: None,
            short_code: Some("654321".to_string()),
        };

        let result = Business::update(&db.conn, created.id, update_input).await;

        assert!(result.is_ok());
        let updated = result.unwrap();
        assert!(updated.is_some());
        assert_eq!(updated.unwrap().short_code, "654321");
    }

    #[tokio::test]
    async fn test_update_business_not_found() {
        let db = TestDb::in_memory().await.unwrap();

        let update_input = UpdateBusiness {
            name: Some("Test".to_string()),
            short_code: None,
        };

        let result = Business::update(&db.conn, 9999, update_input).await;

        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_delete_business() {
        let db = TestDb::in_memory().await.unwrap();

        let created = Business::create(&db.conn, create_test_business_input())
            .await
            .unwrap();

        let result = Business::delete(&db.conn, created.id).await;

        assert!(result.is_ok());
        assert!(result.unwrap());

        // Verify it's deleted
        let verify = Business::get_by_id(&db.conn, created.id).await.unwrap();
        assert!(verify.is_none());
    }

    #[tokio::test]
    async fn test_delete_business_not_found() {
        let db = TestDb::in_memory().await.unwrap();

        let result = Business::delete(&db.conn, 9999).await;

        assert!(result.is_ok());
        assert!(!result.unwrap());
    }

    #[tokio::test]
    async fn test_get_business_summary() {
        let db = TestDb::in_memory().await.unwrap();

        let created = Business::create(&db.conn, create_test_business_input())
            .await
            .unwrap();

        let result = Business::get_summary(&db.conn, created.id).await;

        assert!(result.is_ok());
        let summary = result.unwrap();
        assert_eq!(summary.name, "Test Business");
        assert_eq!(summary.charges_amount, 0);
        assert!(summary.mmf_account.account_id > 0);
        assert!(summary.utility_account.account_id > 0);
    }

    #[tokio::test]
    async fn test_get_business_summary_not_found() {
        let db = TestDb::in_memory().await.unwrap();

        let result = Business::get_summary(&db.conn, 9999).await;

        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_increment_charges_amount() {
        let db = TestDb::in_memory().await.unwrap();

        let created = Business::create(&db.conn, create_test_business_input())
            .await
            .unwrap();

        let result = Business::increment_charges_amount(&db.conn, created.id, 500).await;

        assert!(result.is_ok());
        let updated = result.unwrap();
        assert_eq!(updated.charges_amount, 500);
    }

    #[tokio::test]
    async fn test_increment_charges_amount_multiple_times() {
        let db = TestDb::in_memory().await.unwrap();

        let created = Business::create(&db.conn, create_test_business_input())
            .await
            .unwrap();

        Business::increment_charges_amount(&db.conn, created.id, 100)
            .await
            .unwrap();
        Business::increment_charges_amount(&db.conn, created.id, 200)
            .await
            .unwrap();
        Business::increment_charges_amount(&db.conn, created.id, 300)
            .await
            .unwrap();

        let result = Business::get_by_id(&db.conn, created.id).await.unwrap();
        assert_eq!(result.unwrap().charges_amount, 600);
    }

    #[tokio::test]
    async fn test_increment_charges_amount_not_found() {
        let db = TestDb::in_memory().await.unwrap();

        let result = Business::increment_charges_amount(&db.conn, 9999, 100).await;

        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_create_business_with_zero_balances() {
        let db = TestDb::in_memory().await.unwrap();

        let input = CreateBusiness {
            name: "Zero Balance Business".to_string(),
            short_code: "000000".to_string(),
            initial_working_balance: 0.0,
            initial_utility_balance: 0.0,
        };

        let result = Business::create(&db.conn, input).await;

        assert!(result.is_ok());

        let summary = Business::get_summary(&db.conn, result.unwrap().id)
            .await
            .unwrap();
        assert_eq!(summary.mmf_account.balance, 0);
        assert_eq!(summary.utility_account.balance, 0);
    }
}
