use std::{collections::HashMap, time::Duration};

use anyhow::{Context, anyhow};
use axum::http::StatusCode;
use serde_json::json;

use crate::{
    business::BusinessSummary,
    business_operators::BusinessOperator,
    projects::{Project, ProjectDetails, UpdateProject},
    self_test::{
        callback::{CallbackEntry, CallbackManager},
        context::TestContext,
        runner::TestStep,
        tests::{
            assert_balance_delta, bearer_headers, create_business, generate_security_credential,
            get_access_token, get_business_state, wait_for_transaction_job,
        },
    },
    server::api::{
        b2b::{
            B2BCallbackResponse, B2BRequest, B2BRequestResponse, CommandID as B2BCommandID,
            IdentifierType as B2BIdentifierType,
        },
        balance_query::{
            BalanceQueryCallbackResponse, BalanceQueryRequest, BalanceQueryRequestResponse,
            CommandID as BalanceCommandID, IdentifierType as BalanceIdentifierType,
        },
        transaction_status::{
            CommandID as TxnStatusCommandID, IdentifierType as TxnStatusIdentifierType,
            TxnStatusCallbackPayload, TxnStatusRequest, TxnStatusRequestResponse,
        },
    },
    transaction_costs::get_fee,
    transactions::{TransactionStatus, TransactionType},
};

pub struct B2BStatusBalanceTest;

impl TestStep for B2BStatusBalanceTest {
    async fn run(
        &self,
        context: &mut TestContext,
        callback_manager: &mut CallbackManager,
    ) -> anyhow::Result<()> {
        context
            .log("== Running B2B Status and Balance Suite ==")
            .await;

        let project: ProjectDetails = context.require("project")?;
        let business: BusinessSummary = context.require("business")?;
        let operator: BusinessOperator = context.require("operator")?;
        let base_url: String = context.require("base_url")?;

        let token = get_access_token(context, &base_url, &project)
            .await
            .context("Failed to obtain access token.")?;

        let recipient =
            create_business(context, "B2B Status Recipient", "7777711", 0.0, 0.0).await?;
        let recipient_operator = BusinessOperator::find_by_business(
            &context.app_context.db,
            "admin".to_string(),
            recipient.id,
        )
        .await
        .context("Failed to look up recipient operator")?
        .context("Recipient admin operator not found")?;

        let initial_sender_state = get_business_state(context, business.id).await?;
        let initial_recipient_state = get_business_state(context, recipient.id).await?;

        let submitted = submit_b2b_payment(
            context,
            callback_manager,
            &token.access_token,
            &base_url,
            &business,
            &operator,
            &recipient.short_code,
            "150.00",
            "completed",
        )
        .await?;
        let (callback_body, callback_transaction_id) =
            finish_b2b_callback(submitted.callback).await?;
        assert_eq!(callback_body.result.result_code, "0");
        let transaction_id = callback_body.result.transaction_id.clone();
        assert_eq!(callback_transaction_id, transaction_id);
        let job =
            wait_for_transaction_job(context, &transaction_id, Duration::from_secs(5)).await?;
        assert_eq!(job.status, TransactionStatus::Completed);
        context
            .log(&format!(
                ">> Completed B2B transaction: TransactionID={}, OriginatorConversationID={}",
                transaction_id, submitted.sync_response.originator_conversation_id
            ))
            .await;

        query_status(
            context,
            callback_manager,
            &token.access_token,
            &base_url,
            &business,
            &operator,
            StatusQuery {
                slug: "by-transaction-id",
                name: "Completed transaction by TransactionID",
                transaction_id: transaction_id.clone(),
                original_conversation_id: None,
                expected_result_code: "0",
                expected_status: Some("Completed"),
                expected_receipt: Some(transaction_id.as_str()),
                expected_amount: Some(150.00),
            },
        )
        .await?;

        query_status(
            context,
            callback_manager,
            &token.access_token,
            &base_url,
            &business,
            &operator,
            StatusQuery {
                slug: "by-originator-id",
                name: "Completed transaction by OriginalConversationID",
                transaction_id: "NONEXISTENT_B2B_RECEIPT".to_string(),
                original_conversation_id: Some(
                    submitted.sync_response.originator_conversation_id.clone(),
                ),
                expected_result_code: "0",
                expected_status: Some("Completed"),
                expected_receipt: Some(transaction_id.as_str()),
                expected_amount: Some(150.00),
            },
        )
        .await?;

        let expected_fee = get_fee(
            &context.app_context.db,
            &TransactionType::B2bPayment,
            15_000,
        )
        .await
        .context("Failed to calculate B2B fee")?;
        let final_sender_state = get_business_state(context, business.id).await?;
        let final_recipient_state = get_business_state(context, recipient.id).await?;
        assert_balance_delta(
            "Sender working account",
            initial_sender_state.mmf_account.balance,
            final_sender_state.mmf_account.balance,
            -15_000,
        );
        assert_balance_delta(
            "Sender charges amount",
            initial_sender_state.charges_amount,
            final_sender_state.charges_amount,
            -expected_fee,
        );
        assert_balance_delta(
            "Recipient utility account",
            initial_recipient_state.utility_account.balance,
            final_recipient_state.utility_account.balance,
            15_000,
        );

        context
            .log("-- Submitting Balance Query for sender and recipient businesses --")
            .await;
        let sender_balances = query_balance(
            context,
            callback_manager,
            &token.access_token,
            &base_url,
            &business,
            &operator,
            "sender",
        )
        .await?;
        assert_balance_matches(
            &sender_balances,
            "Working Account",
            final_sender_state.mmf_account.balance,
        );
        assert_balance_matches(
            &sender_balances,
            "Utility Account",
            final_sender_state.utility_account.balance,
        );
        assert_balance_matches(
            &sender_balances,
            "Charges Paid Account",
            final_sender_state.charges_amount,
        );

        let recipient_balances = query_balance(
            context,
            callback_manager,
            &token.access_token,
            &base_url,
            &recipient,
            &recipient_operator,
            "recipient",
        )
        .await?;
        assert_balance_matches(
            &recipient_balances,
            "Working Account",
            final_recipient_state.mmf_account.balance,
        );
        assert_balance_matches(
            &recipient_balances,
            "Utility Account",
            final_recipient_state.utility_account.balance,
        );
        assert_balance_matches(
            &recipient_balances,
            "Charges Paid Account",
            final_recipient_state.charges_amount,
        );

        Project::update(
            &context.app_context.db,
            project.id,
            UpdateProject {
                txn_delay: Some(Some(3)),
                ..Default::default()
            },
        )
        .await
        .context("Failed to update project delay")?;

        let pending = submit_b2b_payment(
            context,
            callback_manager,
            &token.access_token,
            &base_url,
            &business,
            &operator,
            &recipient.short_code,
            "75.00",
            "pending",
        )
        .await?;
        query_status(
            context,
            callback_manager,
            &token.access_token,
            &base_url,
            &business,
            &operator,
            StatusQuery {
                slug: "pending",
                name: "Pending transaction by OriginalConversationID",
                transaction_id: "NONEXISTENT_PENDING_RECEIPT".to_string(),
                original_conversation_id: Some(
                    pending.sync_response.originator_conversation_id.clone(),
                ),
                expected_result_code: "0",
                expected_status: Some("Pending"),
                expected_receipt: None,
                expected_amount: Some(75.00),
            },
        )
        .await?;

        Project::update(
            &context.app_context.db,
            project.id,
            UpdateProject {
                txn_delay: Some(Some(0)),
                ..Default::default()
            },
        )
        .await
        .context("Failed to reset project txn delay")?;

        context
            .log("-- Completing delayed B2B payment and waiting for job completion --")
            .await;
        let (pending_callback, _) = finish_b2b_callback(pending.callback).await?;
        assert_eq!(pending_callback.result.result_code, "0");
        wait_for_transaction_job(
            context,
            &pending_callback.result.transaction_id,
            Duration::from_secs(8),
        )
        .await?;

        let failed = submit_b2b_payment(
            context,
            callback_manager,
            &token.access_token,
            &base_url,
            &business,
            &operator,
            &recipient.short_code,
            "100000000.00",
            "failed",
        )
        .await?;
        let (failed_callback, failed_transaction_id) = finish_b2b_callback(failed.callback).await?;
        assert_eq!(failed_callback.result.result_code, "1");
        let failed_job =
            wait_for_transaction_job(context, &failed_transaction_id, Duration::from_secs(5))
                .await?;
        assert_eq!(failed_job.status, TransactionStatus::Failed);
        query_status(
            context,
            callback_manager,
            &token.access_token,
            &base_url,
            &business,
            &operator,
            StatusQuery {
                slug: "failed",
                name: "Failed transaction by TransactionID",
                transaction_id: failed_transaction_id.clone(),
                original_conversation_id: None,
                expected_result_code: "0",
                expected_status: Some("Failed"),
                expected_receipt: Some(failed_transaction_id.as_str()),
                expected_amount: None,
            },
        )
        .await?;

        query_status(
            context,
            callback_manager,
            &token.access_token,
            &base_url,
            &business,
            &operator,
            StatusQuery {
                slug: "not-found",
                name: "Unknown transaction returns not found",
                transaction_id: "NONEXISTENT_B2B_RECEIPT".to_string(),
                original_conversation_id: None,
                expected_result_code: "404.004.01",
                expected_status: None,
                expected_receipt: None,
                expected_amount: None,
            },
        )
        .await?;

        context
            .log(">> Verified B2B Transaction Status and Balance Query cases")
            .await;
        context
            .log("== B2B Status and Balance Suite Completed Successfully ==")
            .await;
        Ok(())
    }
}

struct SubmittedB2B {
    sync_response: B2BRequestResponse,
    callback: CallbackEntry<B2BCallbackResponse>,
}

async fn submit_b2b_payment(
    context: &mut TestContext,
    callback_manager: &mut CallbackManager,
    token: &str,
    base_url: &str,
    business: &BusinessSummary,
    operator: &BusinessOperator,
    recipient_short_code: &str,
    amount: &str,
    slug: &str,
) -> anyhow::Result<SubmittedB2B> {
    context
        .log(&format!(
            "-- Submitting B2B {} payment of {} KES from {} to {} --",
            slug, amount, business.short_code, recipient_short_code
        ))
        .await;
    let callback = callback_manager
        .register_callback::<B2BCallbackResponse>(format!("/b2b_status_balance_callback_{slug}"))
        .context("Failed to register B2B callback")?;
    let security_credential = generate_security_credential(context, operator).await?;
    let request = B2BRequest {
        initiator: operator.username.clone(),
        security_credential,
        command_id: B2BCommandID::BusinessPayBill,
        sender_identifier_type: B2BIdentifierType::OrganisationShortCode,
        receiver_identifier_type: B2BIdentifierType::OrganisationShortCode,
        amount: amount.to_string(),
        party_a: business.short_code.clone(),
        party_b: recipient_short_code.to_string(),
        account_reference: Some(format!("STATUS-{slug}")),
        requester: Some("254700001000".to_string()),
        remarks: "B2B status and balance self-test".to_string(),
        queue_time_out_url: callback_manager
            .get_callback_url(&format!("/b2b_status_balance_timeout_{slug}")),
        result_url: callback.url().to_string(),
        occassion: Some("B2B status test".to_string()),
    };

    let response = context
        .api_client
        .post_json_raw(
            &format!("{}/mpesa/b2b/v1/paymentrequest", base_url),
            &request,
            Some(bearer_headers(token)?),
        )
        .await
        .context("Failed to send B2B request")?;
    let status = response.status();
    if status != StatusCode::OK {
        let body = response.text().await.unwrap_or_default();
        return Err(anyhow!("B2B request failed with status {status}: {body}"));
    }
    let sync_response: B2BRequestResponse = response
        .json()
        .await
        .context("Failed to parse B2B sync response")?;
    Ok(SubmittedB2B {
        sync_response,
        callback,
    })
}

async fn finish_b2b_callback(
    callback: CallbackEntry<B2BCallbackResponse>,
) -> anyhow::Result<(B2BCallbackResponse, String)> {
    let callback_req = callback.await.context("Did not receive B2B callback")?;
    let transaction_id = callback_req.body.result.transaction_id.clone();
    let body = callback_req.body.clone();
    callback_req
        .respond(
            StatusCode::OK,
            &json!({"ResultCode": 0, "ResultDesc": "Accepted"}),
            None,
        )
        .await
        .context("Failed to respond to B2B callback")?;
    Ok((body, transaction_id))
}

struct StatusQuery<'a> {
    slug: &'a str,
    name: &'a str,
    transaction_id: String,
    original_conversation_id: Option<String>,
    expected_result_code: &'a str,
    expected_status: Option<&'a str>,
    expected_receipt: Option<&'a str>,
    expected_amount: Option<f64>,
}

async fn query_status(
    context: &mut TestContext,
    callback_manager: &mut CallbackManager,
    token: &str,
    base_url: &str,
    business: &BusinessSummary,
    operator: &BusinessOperator,
    query: StatusQuery<'_>,
) -> anyhow::Result<()> {
    context
        .log(&format!("-- Running Test Case: {} --", query.name))
        .await;
    let callback = callback_manager
        .register_callback::<TxnStatusCallbackPayload>(format!(
            "/b2b_status_query_callback_{}",
            query.slug
        ))
        .context("Failed to register Transaction Status callback")?;
    let security_credential = generate_security_credential(context, operator).await?;
    let request = TxnStatusRequest {
        initiator: operator.username.clone(),
        security_credential,
        command_id: TxnStatusCommandID::TransactionStatusQuery,
        transaction_id: query.transaction_id,
        original_conversation_id: query.original_conversation_id,
        party_a: business.short_code.clone(),
        identifier_type: TxnStatusIdentifierType::OrganisationShortCode,
        remarks: "B2B Transaction Status query test".to_string(),
        queue_time_out_url: callback_manager
            .get_callback_url(&format!("/b2b_status_query_timeout_{}", query.slug)),
        result_url: callback.url().to_string(),
        occassion: "B2B status query".to_string(),
    };

    let response = context
        .api_client
        .post_json_raw(
            &format!("{}/mpesa/transactionstatus/v1/query", base_url),
            &request,
            Some(bearer_headers(token)?),
        )
        .await
        .context("Failed to send Transaction Status request")?;
    let status = response.status();
    if status != StatusCode::OK {
        let body = response.text().await.unwrap_or_default();
        return Err(anyhow!(
            "Transaction Status request failed with status {status}: {body}"
        ));
    }
    let _sync_response: TxnStatusRequestResponse = response
        .json()
        .await
        .context("Failed to parse Transaction Status sync response")?;

    let callback_req = callback
        .await
        .context("Did not receive Transaction Status callback")?;
    let body = callback_req.body.clone();
    callback_req
        .respond(
            StatusCode::OK,
            &json!({"ResultCode": 0, "ResultDesc": "Accepted"}),
            None,
        )
        .await
        .context("Failed to respond to Transaction Status callback")?;

    assert_eq!(body.result.result_code, query.expected_result_code);
    if let Some(expected_status) = query.expected_status {
        let parameters = body
            .result
            .result_parameters
            .as_ref()
            .context("Transaction Status callback missing ResultParameters")?;
        let status_value = parameters
            .result_parameter
            .iter()
            .find(|entry| entry.key == "TransactionStatus")
            .context("TransactionStatus result parameter not found")?
            .value
            .as_str()
            .context("TransactionStatus value is not a string")?;
        assert_eq!(status_value, expected_status);

        if let Some(expected_receipt) = query.expected_receipt {
            let receipt = parameters
                .result_parameter
                .iter()
                .find(|entry| entry.key == "ReceiptNo")
                .context("ReceiptNo result parameter not found")?
                .value
                .as_str()
                .context("ReceiptNo value is not a string")?;
            assert_eq!(receipt, expected_receipt);
        }
        if let Some(expected_amount) = query.expected_amount {
            let amount = parameters
                .result_parameter
                .iter()
                .find(|entry| entry.key == "Amount")
                .context("Amount result parameter not found")?
                .value
                .as_f64()
                .context("Amount value is not a number")?;
            assert!((amount - expected_amount).abs() < 0.001);
        }
    }

    context
        .log(&format!(
            ">> Verified Transaction Status case '{}': ResultCode={}",
            query.name, body.result.result_code
        ))
        .await;
    Ok(())
}

async fn query_balance(
    context: &mut TestContext,
    callback_manager: &mut CallbackManager,
    token: &str,
    base_url: &str,
    business: &BusinessSummary,
    operator: &BusinessOperator,
    slug: &str,
) -> anyhow::Result<HashMap<String, f64>> {
    context
        .log(&format!(
            "-- Running Balance Query for {} ({}) --",
            business.short_code, slug
        ))
        .await;
    let callback = callback_manager
        .register_callback::<BalanceQueryCallbackResponse>(format!("/b2b_balance_callback_{slug}"))
        .context("Failed to register Balance Query callback")?;
    let security_credential = generate_security_credential(context, operator).await?;
    let request = BalanceQueryRequest {
        initiator: operator.username.clone(),
        security_credential,
        command_id: BalanceCommandID::AccountBalance,
        party_a: business.short_code.clone(),
        identifier_type: BalanceIdentifierType::OrganisationShortCode,
        remarks: "B2B Balance Query test".to_string(),
        queue_time_out_url: callback_manager
            .get_callback_url(&format!("/b2b_balance_timeout_{slug}")),
        result_url: callback.url().to_string(),
    };

    let response = context
        .api_client
        .post_json_raw(
            &format!("{}/mpesa/accountbalance/v1/query", base_url),
            &request,
            Some(bearer_headers(token)?),
        )
        .await
        .context("Failed to send Balance Query request")?;
    let status = response.status();
    if status != StatusCode::OK {
        let body = response.text().await.unwrap_or_default();
        return Err(anyhow!(
            "Balance Query request failed with status {status}: {body}"
        ));
    }
    let _sync_response: BalanceQueryRequestResponse = response
        .json()
        .await
        .context("Failed to parse Balance Query sync response")?;

    let callback_req = callback
        .await
        .context("Did not receive Balance Query callback")?;
    let body = callback_req.body.clone();
    callback_req
        .respond(
            StatusCode::OK,
            &json!({"ResultCode": 0, "ResultDesc": "Accepted"}),
            None,
        )
        .await
        .context("Failed to respond to Balance Query callback")?;
    assert_eq!(body.result.result_code, "0");

    let parameters = body
        .result
        .result_parameters
        .as_ref()
        .context("Balance Query callback missing ResultParameters")?;
    let balance_string = parameters
        .result_parameter
        .iter()
        .find(|entry| entry.key == "AccountBalance")
        .context("AccountBalance result parameter not found")?
        .value
        .as_str()
        .context("AccountBalance value is not a string")?;

    let mut balances = HashMap::new();
    for account in balance_string.split('&') {
        let parts: Vec<&str> = account.split('|').collect();
        if parts.len() >= 3 {
            let available = parts[2]
                .parse::<f64>()
                .with_context(|| format!("Invalid available balance in '{account}'"))?;
            balances.insert(parts[0].to_string(), available);
        }
    }
    context
        .log(&format!(
            ">> Balance Query for {} returned {} account balances",
            business.short_code,
            balances.len()
        ))
        .await;
    Ok(balances)
}

fn assert_balance_matches(balances: &HashMap<String, f64>, account: &str, expected_cents: i64) {
    let actual = balances
        .get(account)
        .copied()
        .unwrap_or_else(|| panic!("Balance Query callback missing '{account}'"));
    let actual_cents = (actual * 100.0).round() as i64;
    assert_eq!(
        actual_cents, expected_cents,
        "{account} available balance mismatch"
    );
}
