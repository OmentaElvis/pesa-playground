use std::time::Duration;

use anyhow::{Context, anyhow};
use axum::http::StatusCode;
use serde_json::json;

use crate::{
    accounts::till_accounts::{CreateTillAccount, TillAccount},
    api_logs::{ApiLogFilter, ui::list_api_logs},
    projects::ProjectDetails,
    self_test::{
        callback::{CallbackCall, CallbackManager},
        context::TestContext,
        runner::TestStep,
        tests::{
            assert_balance_delta, bearer_headers, create_business, create_operator,
            get_access_token, get_business_state, new_transaction_watcher,
        },
    },
    server::api::{
        b2b_express_checkout::{
            B2bExpressCheckoutCallback, B2bExpressCheckoutRequest, B2bExpressCheckoutResponse,
            ui::{B2bExpressPromptResponse, PendingB2bExpressPrompt},
        },
        c2b::ResponseType,
    },
    transaction_costs::get_fee,
    transactions::{TransactionNote, TransactionType},
};

pub struct B2bExpressCheckoutTest;

impl TestStep for B2bExpressCheckoutTest {
    async fn run(
        &self,
        context: &mut TestContext,
        callback_manager: &mut CallbackManager,
    ) -> anyhow::Result<()> {
        context
            .log("== Running B2B Express Checkout Suite ==")
            .await;

        let project: ProjectDetails = context.require("project")?;
        let base_url: String = context.require("base_url")?;
        let token = get_access_token(context, &base_url, &project)
            .await
            .context("Failed to obtain access token.")?;

        let merchant =
            create_business(context, "B2B Express Merchant", "7777801", 500.0, 0.0).await?;
        let vendor = create_business(context, "B2B Express Vendor", "7777802", 0.0, 0.0).await?;
        let till = TillAccount::create(
            &context.app_context.db,
            CreateTillAccount {
                business_id: merchant.id,
                till_number: 7777803,
                response_type: Some(ResponseType::Completed),
                validation_url: None,
                confirmation_url: None,
                location_description: Some("B2B Express test till".to_string()),
            },
        )
        .await
        .context("Failed to create B2B Express merchant till")?;
        create_operator(context, merchant.id, "express_operator", "express_pin")
            .await
            .context("Failed to create B2B Express merchant operator")?;

        context
            .log("-- Running Test Case: Successful Express Checkout --")
            .await;
        let callback = callback_manager
            .register_callback::<B2bExpressCheckoutCallback>("/b2b_express_callback_success")
            .context("Failed to register B2B Express callback")?;
        let prompt_event = context
            .event_manager
            .listen_for::<PendingB2bExpressPrompt>("b2b_express_prompt", Duration::from_secs(5));
        let transaction_event = new_transaction_watcher(context, Duration::from_secs(5));
        let initial_merchant = get_business_state(context, merchant.id).await?;
        let initial_vendor = get_business_state(context, vendor.id).await?;
        let expected_fee = get_fee(
            &context.app_context.db,
            &TransactionType::B2bExpressCheckout,
            12_500,
        )
        .await?;

        let request_body = B2bExpressCheckoutRequest {
            primary_short_code: till.till_number.to_string(),
            receiver_short_code: vendor.short_code.clone(),
            amount: "125.00".to_string(),
            payment_ref: "INV-EXPRESS-001".to_string(),
            callback_url: callback.url().to_string(),
            partner_name: "Vendor Supplies".to_string(),
            request_ref_id: "express-success-1".to_string(),
        };
        let response = post_request(context, &base_url, &token.access_token, &request_body).await?;
        if response.status().as_u16() != 200 {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            return Err(anyhow!("B2B Express request failed ({status}): {body}"));
        }
        let sync_response: B2bExpressCheckoutResponse = response.json().await?;
        assert_eq!(sync_response.code, "0");
        assert_eq!(sync_response.status, "USSD Initiated Successfully");

        let prompt = prompt_event
            .await
            .context("Did not receive b2b_express_prompt event")?;
        assert_eq!(prompt.request_ref_id, "express-success-1");
        assert_eq!(prompt.merchant_till_number, till.till_number.to_string());
        assert_eq!(prompt.merchant_business_name, merchant.name);
        assert_eq!(prompt.vendor_name, "Vendor Supplies");
        assert_eq!(prompt.vendor_paybill_number, vendor.short_code);
        assert_eq!(prompt.payment_reference, "INV-EXPRESS-001");
        assert_eq!(prompt.amount, 125.0);

        let resolved = crate::server::api::b2b_express_checkout::ui::resolve_b2b_express_prompt(
            &context.app_context,
            prompt.request_ref_id.clone(),
            B2bExpressPromptResponse::Accepted {
                operator_id: "express_operator".to_string(),
                pin: "express_pin".to_string(),
            },
        )
        .await?;
        assert!(resolved);

        let callback_req: CallbackCall<B2bExpressCheckoutCallback> = callback
            .await
            .context("Did not receive B2B Express success callback")?;
        assert_eq!(callback_req.body.result_code, "0");
        assert_eq!(
            callback_req.body.result_desc,
            "The service request is processed successfully."
        );
        assert_eq!(callback_req.body.amount, "125.00");
        assert_eq!(callback_req.body.request_id, "express-success-1");
        assert_eq!(callback_req.body.result_type.as_deref(), Some("0"));
        assert!(callback_req.body.conversation_id.is_some());
        assert!(callback_req.body.transaction_id.is_some());
        assert_eq!(callback_req.body.status.as_deref(), Some("SUCCESS"));
        assert!(callback_req.body.payment_reference.is_none());
        callback_req
            .respond(StatusCode::OK, &json!({"status": "accepted"}), None)
            .await?;

        let event = transaction_event
            .await
            .context("Did not receive B2B Express transaction event")?;
        assert_eq!(event.transaction_type, TransactionType::B2bExpressCheckout);
        assert!(matches!(
            event.notes,
            Some(TransactionNote::B2bExpressCheckout { .. })
        ));

        let final_merchant = get_business_state(context, merchant.id).await?;
        let final_vendor = get_business_state(context, vendor.id).await?;
        assert_balance_delta(
            "Merchant working account",
            initial_merchant.mmf_account.balance,
            final_merchant.mmf_account.balance,
            -12_500,
        );
        assert_balance_delta(
            "Merchant charges amount",
            initial_merchant.charges_amount,
            final_merchant.charges_amount,
            -expected_fee,
        );
        assert_balance_delta(
            "Vendor utility account",
            initial_vendor.utility_account.balance,
            final_vendor.utility_account.balance,
            12_500,
        );

        let logs = list_api_logs(
            &context.app_context,
            ApiLogFilter {
                path: Some("/v1/ussdpush/get-msisdn".to_string()),
                ..Default::default()
            },
        )
        .await?;
        assert!(
            logs.iter()
                .any(|log| log.path == "/v1/ussdpush/get-msisdn" && log.status_code == 200),
            "Expected B2B Express API request to be logged"
        );
        context
            .log(">> Verified successful Express Checkout callback and ledger deltas")
            .await;

        context
            .log("-- Running Test Case: Cancelled and Failure Outcomes --")
            .await;
        let resolution_cases = [
            (
                "express-cancel",
                B2bExpressPromptResponse::Cancelled,
                "4001",
                "User cancelled transaction",
            ),
            (
                "express-missing-number",
                B2bExpressPromptResponse::MissingNominatedNumber,
                "4104",
                "Missing Nominated Number",
            ),
            (
                "express-kyc-fail",
                B2bExpressPromptResponse::MerchantKycFail,
                "4102",
                "Merchant KYC Fail",
            ),
            (
                "express-network-error",
                B2bExpressPromptResponse::NetworkError,
                "4201",
                "USSD Network Error",
            ),
            (
                "express-ussd-exception",
                B2bExpressPromptResponse::UssdException,
                "4203",
                "USSD Exception Error",
            ),
            (
                "express-timeout",
                B2bExpressPromptResponse::Timeout,
                "4203",
                "USSD Exception Error",
            ),
            (
                "express-invalid-operator",
                B2bExpressPromptResponse::Accepted {
                    operator_id: "express_operator".to_string(),
                    pin: "wrong_pin".to_string(),
                },
                "2001",
                "The initiator information is invalid.",
            ),
        ];

        for (index, (request_ref_id, resolution, expected_code, expected_desc)) in
            resolution_cases.into_iter().enumerate()
        {
            let callback_path = format!("/b2b_express_callback_{index}");
            let callback = callback_manager
                .register_callback::<B2bExpressCheckoutCallback>(&callback_path)
                .context("Failed to register B2B Express failure callback")?;
            let prompt_event = context.event_manager.listen_for::<PendingB2bExpressPrompt>(
                "b2b_express_prompt",
                Duration::from_secs(5),
            );
            let request_body = B2bExpressCheckoutRequest {
                primary_short_code: till.till_number.to_string(),
                receiver_short_code: vendor.short_code.clone(),
                amount: "10.00".to_string(),
                payment_ref: format!("REF-{index}"),
                callback_url: callback.url().to_string(),
                partner_name: "Vendor Supplies".to_string(),
                request_ref_id: request_ref_id.to_string(),
            };
            let response =
                post_request(context, &base_url, &token.access_token, &request_body).await?;
            assert_eq!(response.status().as_u16(), 200);
            let prompt = prompt_event
                .await
                .context("Did not receive B2B Express failure prompt event")?;
            let resolved =
                crate::server::api::b2b_express_checkout::ui::resolve_b2b_express_prompt(
                    &context.app_context,
                    prompt.request_ref_id.clone(),
                    resolution,
                )
                .await?;
            assert!(resolved);

            let callback_req: CallbackCall<B2bExpressCheckoutCallback> = callback
                .await
                .context("Did not receive B2B Express failure callback")?;
            assert_eq!(callback_req.body.result_code, expected_code);
            assert_eq!(callback_req.body.result_desc, expected_desc);
            assert_eq!(callback_req.body.request_id, request_ref_id);
            assert_eq!(callback_req.body.amount, "10.00");
            assert_eq!(
                callback_req.body.payment_reference.as_deref(),
                Some(format!("REF-{index}").as_str())
            );
            assert!(callback_req.body.transaction_id.is_none());
            if expected_code == "4001" {
                assert_eq!(callback_req.body.status, None);
                assert_eq!(callback_req.body.result_type, None);
            } else {
                assert_eq!(callback_req.body.status.as_deref(), Some("FAILED"));
                assert_eq!(callback_req.body.result_type, None);
            }
            callback_req
                .respond(StatusCode::OK, &json!({"status": "accepted"}), None)
                .await?;
        }
        let after_failures = get_business_state(context, merchant.id).await?;
        let after_failures_vendor = get_business_state(context, vendor.id).await?;
        assert_eq!(
            after_failures.mmf_account.balance,
            final_merchant.mmf_account.balance
        );
        assert_eq!(after_failures.charges_amount, final_merchant.charges_amount);
        assert_eq!(
            after_failures_vendor.utility_account.balance,
            final_vendor.utility_account.balance
        );
        context
            .log(">> Verified cancelled and documented error outcomes leave balances unchanged")
            .await;

        context
            .log("-- Running Test Case: Insufficient Funds --")
            .await;
        let callback = callback_manager
            .register_callback::<B2bExpressCheckoutCallback>("/b2b_express_callback_insufficient")
            .context("Failed to register insufficient funds callback")?;
        let prompt_event = context
            .event_manager
            .listen_for::<PendingB2bExpressPrompt>("b2b_express_prompt", Duration::from_secs(5));
        let request_body = B2bExpressCheckoutRequest {
            primary_short_code: till.till_number.to_string(),
            receiver_short_code: vendor.short_code.clone(),
            amount: "1000000.00".to_string(),
            payment_ref: "REF-INSUFFICIENT".to_string(),
            callback_url: callback.url().to_string(),
            partner_name: "Vendor Supplies".to_string(),
            request_ref_id: "express-insufficient".to_string(),
        };
        let response = post_request(context, &base_url, &token.access_token, &request_body).await?;
        assert_eq!(response.status().as_u16(), 200);
        let prompt = prompt_event
            .await
            .context("Did not receive insufficient funds prompt event")?;
        let resolved = crate::server::api::b2b_express_checkout::ui::resolve_b2b_express_prompt(
            &context.app_context,
            prompt.request_ref_id.clone(),
            B2bExpressPromptResponse::Accepted {
                operator_id: "express_operator".to_string(),
                pin: "express_pin".to_string(),
            },
        )
        .await?;
        assert!(resolved);
        let callback_req: CallbackCall<B2bExpressCheckoutCallback> = callback
            .await
            .context("Did not receive insufficient funds callback")?;
        assert_eq!(callback_req.body.result_code, "1");
        assert_eq!(
            callback_req.body.result_desc,
            "The balance is insufficient for the transaction."
        );
        callback_req
            .respond(StatusCode::OK, &json!({"status": "accepted"}), None)
            .await?;
        context.log(">> Verified insufficient funds callback").await;

        context
            .log("-- Running Test Case: Request Validation Errors --")
            .await;
        let base_request = |primary: String, receiver: String, amount: &str| {
            json!({
                "primaryShortCode": primary,
                "receiverShortCode": receiver,
                "amount": amount,
                "paymentRef": "REF-VALIDATION",
                "callbackUrl": callback_manager.get_callback_url("/b2b_express_unused"),
                "partnerName": "Vendor Supplies",
                "RequestRefID": "express-validation"
            })
        };

        let invalid_till = post_raw(
            context,
            &base_url,
            &token.access_token,
            &base_request("999999".to_string(), vendor.short_code.clone(), "10.00"),
        )
        .await?;
        assert_eq!(invalid_till.status().as_u16(), 400);

        let invalid_paybill = post_raw(
            context,
            &base_url,
            &token.access_token,
            &base_request(till.till_number.to_string(), "999999".to_string(), "10.00"),
        )
        .await?;
        assert_eq!(invalid_paybill.status().as_u16(), 400);

        let same_business = post_raw(
            context,
            &base_url,
            &token.access_token,
            &base_request(
                till.till_number.to_string(),
                merchant.short_code.clone(),
                "10.00",
            ),
        )
        .await?;
        assert_eq!(same_business.status().as_u16(), 400);

        let invalid_amount = post_raw(
            context,
            &base_url,
            &token.access_token,
            &base_request(till.till_number.to_string(), vendor.short_code.clone(), "0"),
        )
        .await?;
        assert_eq!(invalid_amount.status().as_u16(), 400);

        let mut missing_field = base_request(
            till.till_number.to_string(),
            vendor.short_code.clone(),
            "10.00",
        );
        missing_field["partnerName"] = json!("");
        let missing_field_response =
            post_raw(context, &base_url, &token.access_token, &missing_field).await?;
        assert_eq!(missing_field_response.status().as_u16(), 400);

        let unauthorized = context
            .api_client
            .post_json_raw(
                &format!("{}/v1/ussdpush/get-msisdn", base_url),
                &base_request(
                    till.till_number.to_string(),
                    vendor.short_code.clone(),
                    "10.00",
                ),
                None,
            )
            .await?;
        assert_eq!(unauthorized.status().as_u16(), 401);
        context
            .log(">> Verified B2B Express validation and authentication errors")
            .await;

        context
            .log("== B2B Express Checkout Suite Completed Successfully ==")
            .await;
        Ok(())
    }
}

async fn post_request(
    context: &mut TestContext,
    base_url: &str,
    token: &str,
    request: &B2bExpressCheckoutRequest,
) -> anyhow::Result<reqwest::Response> {
    context
        .api_client
        .post_json_raw(
            &format!("{}/v1/ussdpush/get-msisdn", base_url),
            request,
            Some(bearer_headers(token)?),
        )
        .await
        .context("Failed to send B2B Express Checkout request")
}

async fn post_raw(
    context: &mut TestContext,
    base_url: &str,
    token: &str,
    request: &serde_json::Value,
) -> anyhow::Result<reqwest::Response> {
    context
        .api_client
        .post_json_raw(
            &format!("{}/v1/ussdpush/get-msisdn", base_url),
            request,
            Some(bearer_headers(token)?),
        )
        .await
        .context("Failed to send raw B2B Express Checkout request")
}
