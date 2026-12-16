use crate::AppContext;
use crate::accounts::{Account, AccountType};
use anyhow::{Context, anyhow};

pub async fn create_account(
    ctx: &AppContext,
    account_type: AccountType,
    initial_balance: i64,
) -> anyhow::Result<u32> {
    let db = &ctx.db;
    let acc = Account::create_account(db, account_type, initial_balance)
        .await
        .with_context(|| "Failed to create account")?;

    Ok(acc.id)
}

pub async fn get_account(ctx: &AppContext, id: u32) -> anyhow::Result<Account> {
    let db = &ctx.db;
    Account::get_account(db, id)
        .await
        .with_context(|| "Failed to get account")?
        .ok_or_else(|| anyhow!("Account with ID {} not found", id))
}
