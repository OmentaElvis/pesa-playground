use std::time::Duration;

use anyhow::{Context, anyhow};
use axum::http::StatusCode;
use serde_json::json;

use crate::{
    accounts::{
        paybill_accounts::{CreatePaybillAccount, PaybillAccount},
        till_accounts::{CreateTillAccount, TillAccount},
        user_profiles,
    },
    business::BusinessSummary,
    projects::ProjectDetails,
    self_test::{
        callback::{CallbackCall, CallbackManager},
        context::TestContext,
        runner::TestStep,
        tests::{
            account_balance, bearer_headers, get_access_token, get_business_state,
            new_transaction_watcher,
        },
    },
    server::api::c2b::{
        ResponseType, ValidationRequest, ValidationResponse,
        simulate::{SimulateRequest, SimulateResponse, SimulationCommandID},
    },
    transaction_costs::get_fee,
    transactions::TransactionType,
};

pub struct C2bSimulationTest;

impl TestStep for C2bSimulationTest {
    async fn run(
        &self,
        context: &mut TestContext,
        callback_manager: &mut CallbackManager,
    ) -> anyhow::Result<()> {
        context.log("== Running C2B Simulation Suite ==").await;

        let project: ProjectDetails = context.require("project")?;
        let business: BusinessSummary = context.require("business")?;
        let base_url: String = context.require("base_url")?;

        let token = get_access_token(context, &base_url, &project)
            .await
            .context("Failed to obtain access token.")?;

        let user = user_profiles::ui::create_user(
            &context.app_context,
            "C2B Simulation User".to_string(),
            "254700222333".to_string(),
            50_000.0,
            "1234".to_string(),
        )
        .await
        .context("Failed to create C2B simulation user")?;
        let msisdn: u64 = user
            .phone
            .parse()
            .context("Expected numeric phone for simulation")?;

        context
            .log("-- Running Test Case: Paybill Simulation --")
            .await;
        let paybill_validation_url =
            callback_manager.get_callback_url("/c2b_sim_paybill_validation");
        let paybill_confirmation_url =
            callback_manager.get_callback_url("/c2b_sim_paybill_confirmation");
        let paybill = PaybillAccount::create(
            &context.app_context.db,
            CreatePaybillAccount {
                business_id: business.id,
                paybill_number: 123300,
                response_type: Some(ResponseType::Completed),
                validation_url: Some(paybill_validation_url),
                confirmation_url: Some(paybill_confirmation_url),
            },
        )
        .await?;
        let validation_cb = callback_manager
            .register_callback::<ValidationRequest>("/c2b_sim_paybill_validation")?;
        let confirmation_cb = callback_manager
            .register_callback::<ValidationRequest>("/c2b_sim_paybill_confirmation")?;
        let transaction_event = new_transaction_watcher(context, Duration::from_secs(5));
        let before_user_balance = account_balance(context, user.account_id).await?;
        let before_business = get_business_state(context, business.id).await?;

        let response = post_simulation(
            context,
            &token.access_token,
            &base_url,
            &SimulateRequest {
                short_code: paybill.paybill_number,
                command_id: SimulationCommandID::CustomerPayBillOnline,
                amount: 12.5,
                msisdn,
                bill_ref_number: Some("SIMREF".to_string()),
            },
        )
        .await?;
        assert_eq!(response.response_code, "0");
        assert!(!response.originator_conversation_id.is_empty());

        let validation_req: CallbackCall<ValidationRequest> = validation_cb
            .await
            .context("Did not receive simulation validation callback")?;
        assert_eq!(
            validation_req.body.transaction_type,
            crate::server::api::c2b::C2bTransactionType::PayBill
        );
        assert_eq!(validation_req.body.transaction_amount, "12.50");
        assert_eq!(validation_req.body.bill_ref_number, "SIMREF");
        assert_eq!(validation_req.body.business_shortcode, business.short_code);
        validation_req
            .respond(
                StatusCode::OK,
                &ValidationResponse {
                    result_code: crate::server::api::c2b::ResultCode::Ok,
                    result_desc: "Accepted".to_string(),
                    third_party_trans_id: Some("SIM-THIRD".to_string()),
                },
                None,
            )
            .await?;

        let confirmation_req: CallbackCall<ValidationRequest> = confirmation_cb
            .await
            .context("Did not receive simulation confirmation callback")?;
        assert_eq!(
            confirmation_req.body.third_party_transaction_id,
            "SIM-THIRD"
        );
        assert_eq!(confirmation_req.body.transaction_amount, "12.50");
        confirmation_req
            .respond(StatusCode::OK, &json!({"status": "OK"}), None)
            .await?;

        let event = transaction_event
            .await
            .context("Did not receive simulated paybill transaction event")?;
        assert_eq!(event.transaction_type, TransactionType::Paybill);
        assert_eq!(event.transaction_amount, 1250);
        let fee = get_fee(&context.app_context.db, &TransactionType::Paybill, 1250).await?;
        assert_eq!(
            account_balance(context, user.account_id).await?,
            before_user_balance - 1250 - fee
        );
        let after_business = get_business_state(context, business.id).await?;
        assert_eq!(
            after_business.utility_account.balance,
            before_business.utility_account.balance + 1250
        );

        context
            .log("-- Running Test Case: Till Simulation --")
            .await;
        let till_validation_url = callback_manager.get_callback_url("/c2b_sim_till_validation");
        let till_confirmation_url = callback_manager.get_callback_url("/c2b_sim_till_confirmation");
        let till = TillAccount::create(
            &context.app_context.db,
            CreateTillAccount {
                business_id: business.id,
                till_number: 123301,
                response_type: Some(ResponseType::Completed),
                validation_url: Some(till_validation_url),
                confirmation_url: Some(till_confirmation_url),
                location_description: Some("Simulation till".to_string()),
            },
        )
        .await?;
        let validation_cb =
            callback_manager.register_callback::<ValidationRequest>("/c2b_sim_till_validation")?;
        let confirmation_cb = callback_manager
            .register_callback::<ValidationRequest>("/c2b_sim_till_confirmation")?;
        let transaction_event = new_transaction_watcher(context, Duration::from_secs(5));
        let response = post_simulation(
            context,
            &token.access_token,
            &base_url,
            &SimulateRequest {
                short_code: till.till_number,
                command_id: SimulationCommandID::CustomerBuyGoodsOnline,
                amount: 5.0,
                msisdn,
                bill_ref_number: None,
            },
        )
        .await?;
        assert_eq!(response.response_code, "0");
        let validation_req: CallbackCall<ValidationRequest> = validation_cb
            .await
            .context("Did not receive till validation callback")?;
        assert_eq!(
            validation_req.body.transaction_type,
            crate::server::api::c2b::C2bTransactionType::Till
        );
        assert_eq!(validation_req.body.transaction_amount, "5.00");
        assert!(validation_req.body.bill_ref_number.is_empty());
        validation_req
            .respond(
                StatusCode::OK,
                &ValidationResponse {
                    result_code: crate::server::api::c2b::ResultCode::Ok,
                    result_desc: "Accepted".to_string(),
                    third_party_trans_id: Some("SIM-TILL".to_string()),
                },
                None,
            )
            .await?;
        let confirmation_req: CallbackCall<ValidationRequest> = confirmation_cb
            .await
            .context("Did not receive till confirmation callback")?;
        assert_eq!(confirmation_req.body.third_party_transaction_id, "SIM-TILL");
        confirmation_req
            .respond(StatusCode::OK, &json!({"status": "OK"}), None)
            .await?;
        let event = transaction_event
            .await
            .context("Did not receive simulated till transaction event")?;
        assert_eq!(event.transaction_type, TransactionType::BuyGoods);
        assert_eq!(event.transaction_amount, 500);
        context
            .log(">> Verified paybill and till simulation callbacks and ledger updates")
            .await;

        context
            .log("-- Running Test Case: Simulation Validation Errors --")
            .await;
        let invalid_paybill = post_simulation_raw(
            context,
            &token.access_token,
            &base_url,
            &json!({
                "ShortCode": 999999,
                "CommandID": "CustomerPayBillOnline",
                "Amount": 10,
                "Msisdn": msisdn,
                "BillRefNumber": "SIMREF"
            }),
        )
        .await?;
        assert_eq!(invalid_paybill.status().as_u16(), 400);
        let missing_ref = post_simulation_raw(
            context,
            &token.access_token,
            &base_url,
            &json!({
                "ShortCode": paybill.paybill_number,
                "CommandID": "CustomerPayBillOnline",
                "Amount": 10,
                "Msisdn": msisdn
            }),
        )
        .await?;
        assert_eq!(missing_ref.status().as_u16(), 400);
        let invalid_till = post_simulation_raw(
            context,
            &token.access_token,
            &base_url,
            &json!({
                "ShortCode": 999999,
                "CommandID": "CustomerBuyGoodsOnline",
                "Amount": 10,
                "Msisdn": msisdn
            }),
        )
        .await?;
        assert_eq!(invalid_till.status().as_u16(), 400);
        let invalid_phone = post_simulation_raw(
            context,
            &token.access_token,
            &base_url,
            &json!({
                "ShortCode": paybill.paybill_number,
                "CommandID": "CustomerPayBillOnline",
                "Amount": 10,
                "Msisdn": 254700000000_u64,
                "BillRefNumber": "SIMREF"
            }),
        )
        .await?;
        assert_eq!(invalid_phone.status().as_u16(), 400);
        let invalid_amount = post_simulation_raw(
            context,
            &token.access_token,
            &base_url,
            &json!({
                "ShortCode": paybill.paybill_number,
                "CommandID": "CustomerPayBillOnline",
                "Amount": 0,
                "Msisdn": msisdn,
                "BillRefNumber": "SIMREF"
            }),
        )
        .await?;
        assert_eq!(invalid_amount.status().as_u16(), 400);
        context
            .log(">> Verified simulation request validation errors")
            .await;

        context
            .log("== C2B Simulation Suite Completed Successfully ==")
            .await;
        Ok(())
    }
}

async fn post_simulation(
    context: &mut TestContext,
    token: &str,
    base_url: &str,
    request: &SimulateRequest,
) -> anyhow::Result<SimulateResponse> {
    let response = context
        .api_client
        .post_json_raw(
            &format!("{}/mpesa/c2b/v2/simulate", base_url),
            request,
            Some(bearer_headers(token)?),
        )
        .await
        .context("Failed to send C2B simulation request")?;
    if response.status().as_u16() != 200 {
        let body = response.text().await.unwrap_or_default();
        return Err(anyhow!("C2B simulation failed: {body}"));
    }
    response
        .json()
        .await
        .context("Failed to parse C2B simulation response")
}

async fn post_simulation_raw(
    context: &mut TestContext,
    token: &str,
    base_url: &str,
    request: &serde_json::Value,
) -> anyhow::Result<reqwest::Response> {
    context
        .api_client
        .post_json_raw(
            &format!("{}/mpesa/c2b/v2/simulate", base_url),
            request,
            Some(bearer_headers(token)?),
        )
        .await
        .context("Failed to send raw C2B simulation request")
}
