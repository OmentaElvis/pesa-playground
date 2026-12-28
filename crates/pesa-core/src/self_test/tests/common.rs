use std::time::Duration;

use anyhow::{Context, anyhow, bail};
use axum::http::{HeaderMap, HeaderValue};
use base64::{Engine, engine::general_purpose};

use crate::{
    accounts::Account,
    business::{self, BusinessSummary, CreateBusiness},
    business_operators::{self, BusinessOperator},
    projects::{self, ProjectDetails},
    self_test::{context::TestContext, events::EventWatcher},
    server::api::auth::AuthResponse,
    settings,
    transaction_jobs::{TransactionJob, ui::get_job_status},
    transactions::TransactionStatus,
    transactions_log::FullTransactionLog,
};

pub(super) fn bearer_headers(token: &str) -> anyhow::Result<HeaderMap> {
    let mut headers = HeaderMap::new();
    headers.insert(
        "Authorization",
        HeaderValue::from_str(&format!("Bearer {token}"))
            .context("Failed to create Authorization header")?,
    );
    Ok(headers)
}

pub(super) async fn get_access_token(
    context: &TestContext,
    base_url: &str,
    project: &ProjectDetails,
) -> anyhow::Result<AuthResponse> {
    let token = general_purpose::STANDARD.encode(format!(
        "{}:{}",
        project.consumer_key, project.consumer_secret
    ));

    let url = format!(
        "{}/oauth/v1/generate?grant_type=client_credentials",
        base_url
    );

    let mut headers = HeaderMap::new();
    headers.insert(
        "Authorization",
        HeaderValue::from_str(&format!("Basic {token}"))?,
    );

    let res: AuthResponse = context
        .api_client
        .get_json(&url, Some(headers))
        .await
        .context("Failed to obtain access token from server")?;

    context
        .log(&format!(
            "------- Auth Access Token -----\n token: {} \n expiry: {} \n------------------------",
            res.access_token, res.expires_in
        ))
        .await;

    Ok(res)
}

pub(super) async fn generate_security_credential(
    context: &TestContext,
    operator: &BusinessOperator,
) -> anyhow::Result<String> {
    settings::ui::generate_security_credential(&context.app_context, operator.password.clone())
        .await
        .context("Failed to generate security credential")
}

pub(super) async fn create_business(
    context: &TestContext,
    name: &str,
    short_code: &str,
    working_balance: f64,
    utility_balance: f64,
) -> anyhow::Result<BusinessSummary> {
    let business = business::ui::create_business(
        &context.app_context,
        CreateBusiness {
            name: name.to_string(),
            short_code: short_code.to_string(),
            initial_working_balance: working_balance,
            initial_utility_balance: utility_balance,
        },
    )
    .await?;
    business::ui::get_business(&context.app_context, business.id)
        .await
        .context("Failed to load created business summary")
}

pub(super) async fn create_operator(
    context: &TestContext,
    business_id: u32,
    username: &str,
    password: &str,
) -> anyhow::Result<BusinessOperator> {
    business_operators::ui::create_operator(
        &context.app_context,
        business_operators::ui::CreateOperatorPayload {
            username: username.to_string(),
            password: password.to_string(),
            business_id,
        },
    )
    .await
    .context("Failed to create test operator")
}

pub(super) async fn get_business_state(
    context: &TestContext,
    business_id: u32,
) -> anyhow::Result<BusinessSummary> {
    business::ui::get_business(&context.app_context, business_id)
        .await
        .context("Failed to get business state")
}

pub(super) fn new_transaction_watcher(
    context: &TestContext,
    timeout: Duration,
) -> EventWatcher<FullTransactionLog> {
    context
        .event_manager
        .listen_for::<FullTransactionLog>("new_transaction", timeout)
}

pub(super) async fn wait_for_transaction_job(
    context: &TestContext,
    id: &str,
    timeout: Duration,
) -> anyhow::Result<TransactionJob> {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        if let Some(job) = get_job_status(&context.app_context, id).await? {
            if job.status != TransactionStatus::Pending {
                return Ok(job);
            }
        }
        if tokio::time::Instant::now() >= deadline {
            bail!("Timed out waiting for transaction job {id}");
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

pub(super) async fn account_balance(context: &TestContext, account_id: u32) -> anyhow::Result<i64> {
    let account = Account::get_account(&context.app_context.db, account_id)
        .await
        .context("Failed to read account")?
        .ok_or_else(|| anyhow!("Account {account_id} not found"))?;
    Ok(account.balance)
}

pub(super) fn assert_balance_delta(name: &str, before: i64, after: i64, expected_delta: i64) {
    assert_eq!(
        after - before,
        expected_delta,
        "{name} balance changed by {} but expected {} (before={}, after={})",
        after - before,
        expected_delta,
        before,
        after
    );
}

// Keep project creation helper next to business/operator setup so future API
// self-tests can provision isolated fixtures without duplicating the sequence.
#[allow(dead_code)]
pub(super) async fn create_project(
    context: &TestContext,
    business_id: u32,
    name: &str,
) -> anyhow::Result<ProjectDetails> {
    projects::ui::create_project(
        &context.app_context,
        projects::CreateProject {
            business_id,
            name: name.to_string(),
            simulation_mode: projects::SimulationMode::Realistic,
            stk_delay: 0,
            txn_delay: Some(0),
            stk_prompt: None,
            b2b_express_prompt: None,
            prefix: None,
        },
    )
    .await
    .context("Failed to create test project")
}
