use std::time::Duration;

use anyhow::{Context, anyhow};

use crate::{
    business::{Business, BusinessSummary, KRA_SHORT_CODE, UpdateBusiness},
    business_operators::BusinessOperator,
    projects::{CreateProject, Project, ProjectDetails, SimulationMode},
    self_test::{
        callback::{CallbackCall, CallbackManager},
        context::TestContext,
        runner::TestStep,
        tests::{
            assert_balance_delta, bearer_headers, generate_security_credential, get_access_token,
            get_business_state, new_transaction_watcher,
        },
    },
    server::api::{
        b2b::B2BCallbackResponse,
        tax_remittance::{
            CommandID, IdentifierType, TaxRemittanceRequest, TaxRemittanceRequestResponse,
        },
    },
    transaction_costs::get_fee,
    transactions::{TransactionNote, TransactionType},
};

pub struct TaxRemittanceTest;

impl TestStep for TaxRemittanceTest {
    async fn run(
        &self,
        context: &mut TestContext,
        callback_manager: &mut CallbackManager,
    ) -> anyhow::Result<()> {
        context.log("== Running Tax Remittance Suite ==").await;

        let project: ProjectDetails = context.require("project")?;
        let business: BusinessSummary = context.require("business")?;
        let operator: BusinessOperator = context.require("operator")?;
        let base_url: String = context.require("base_url")?;

        let token = get_access_token(context, &base_url, &project)
            .await
            .context("Failed to obtain access token.")?;

        let kra_business = Business::get_by_short_code(&context.app_context.db, KRA_SHORT_CODE)
            .await?
            .context("Expected generated KRA business to exist")?;
        let kra_id_before = kra_business.id;
        let ensured = Business::ensure_kra_business(&context.app_context.db).await?;
        assert_eq!(ensured.id, kra_id_before);
        context
            .log(&format!(
                ">> Verified generated KRA business for shortcode {} (id={})",
                KRA_SHORT_CODE, kra_business.id
            ))
            .await;

        context
            .log("-- Running Test Case: Successful Tax Remittance --")
            .await;
        let initial_sender_state = get_business_state(context, business.id).await?;
        let initial_kra_state = get_business_state(context, kra_business.id).await?;
        let expected_fee = get_fee(
            &context.app_context.db,
            &TransactionType::TaxRemittance,
            12_500,
        )
        .await
        .context("Failed to calculate tax remittance fee")?;

        let callback = callback_manager
            .register_callback::<B2BCallbackResponse>("/tax_remittance_callback_success")
            .context("Failed to register tax remittance callback")?;
        let new_transaction_event = new_transaction_watcher(context, Duration::from_secs(5));
        let security_credential = generate_security_credential(context, &operator).await?;
        let request = TaxRemittanceRequest {
            initiator: operator.username.clone(),
            security_credential,
            command_id: CommandID::PayTaxToKRA,
            sender_identifier_type: IdentifierType::OrganisationShortCode,
            receiver_identifier_type: IdentifierType::OrganisationShortCode,
            amount: "125.00".to_string(),
            party_a: business.short_code.clone(),
            party_b: KRA_SHORT_CODE.to_string(),
            account_reference: "PRN1234XN".to_string(),
            remarks: "Tax remittance self-test".to_string(),
            queue_time_out_url: callback_manager.get_callback_url("/tax_remittance_timeout"),
            result_url: callback.url().to_string(),
        };

        let response = context
            .api_client
            .post_json_raw(
                &format!("{}/mpesa/b2b/v1/remittax", base_url),
                &request,
                Some(bearer_headers(&token.access_token)?),
            )
            .await
            .context("Failed to send tax remittance request")?;
        let status = response.status();
        if status.as_u16() != 200 {
            let body = response.text().await.unwrap_or_default();
            return Err(anyhow!("Tax remittance request failed ({status}): {body}"));
        }
        let sync_response: TaxRemittanceRequestResponse = response
            .json()
            .await
            .context("Failed to parse tax remittance sync response")?;
        assert_eq!(sync_response.response_code, "0");

        let callback_req: CallbackCall<B2BCallbackResponse> = callback
            .await
            .context("Did not receive tax remittance callback")?;
        let callback_body = callback_req.body.clone();
        assert_eq!(callback_body.result.result_code, "0");
        assert_eq!(
            callback_body.result.originator_conversation_id,
            sync_response.originator_conversation_id
        );
        assert_eq!(
            callback_body.result.conversation_id,
            sync_response.conversation_id
        );
        let result_params = callback_body
            .result
            .result_parameters
            .as_ref()
            .context("Tax remittance success callback missing ResultParameters")?;
        assert!(
            result_params
                .result_parameter
                .iter()
                .any(|entry| { entry.key == "Amount" && entry.value.as_str() == Some("125.00") })
        );
        assert!(result_params.result_parameter.iter().any(|entry| {
            entry.key == "ReceiverPartyPublicName"
                && entry.value.as_str() == Some("572572 - Kenya Revenue Authority")
        }));
        assert!(
            callback_body
                .result
                .reference_data
                .reference_item
                .iter()
                .any(|entry| { entry.key == "BillReferenceNumber" && entry.value == "PRN1234XN" })
        );

        let event = new_transaction_event
            .await
            .context("Did not receive tax remittance new_transaction event")?;
        assert_eq!(event.transaction_type, TransactionType::TaxRemittance);
        assert!(matches!(
            event.notes,
            Some(TransactionNote::TaxRemittance { .. })
        ));

        let final_sender_state = get_business_state(context, business.id).await?;
        let final_kra_state = get_business_state(context, kra_business.id).await?;
        assert_balance_delta(
            "Sender working account",
            initial_sender_state.mmf_account.balance,
            final_sender_state.mmf_account.balance,
            -12_500,
        );
        assert_balance_delta(
            "Sender charges amount",
            initial_sender_state.charges_amount,
            final_sender_state.charges_amount,
            -expected_fee,
        );
        assert_balance_delta(
            "KRA utility account",
            initial_kra_state.utility_account.balance,
            final_kra_state.utility_account.balance,
            12_500,
        );
        callback_req
            .respond(
                axum::http::StatusCode::OK,
                &serde_json::json!({"ResultCode": 0, "ResultDesc": "Accepted"}),
                None,
            )
            .await
            .context("Failed to respond to tax remittance callback")?;
        context
            .log(">> Verified successful tax remittance and ledger deltas")
            .await;

        context
            .log("-- Running Test Case: Insufficient Funds --")
            .await;
        let callback = callback_manager
            .register_callback::<B2BCallbackResponse>("/tax_remittance_callback_failed")
            .context("Failed to register tax remittance failure callback")?;
        let security_credential = generate_security_credential(context, &operator).await?;
        let request = TaxRemittanceRequest {
            initiator: operator.username.clone(),
            security_credential,
            command_id: CommandID::PayTaxToKRA,
            sender_identifier_type: IdentifierType::OrganisationShortCode,
            receiver_identifier_type: IdentifierType::OrganisationShortCode,
            amount: "100000000.00".to_string(),
            party_a: business.short_code.clone(),
            party_b: KRA_SHORT_CODE.to_string(),
            account_reference: "PRN-FAIL".to_string(),
            remarks: "Tax remittance failure self-test".to_string(),
            queue_time_out_url: callback_manager.get_callback_url("/tax_remittance_timeout"),
            result_url: callback.url().to_string(),
        };
        let response = context
            .api_client
            .post_json_raw(
                &format!("{}/mpesa/b2b/v1/remittax", base_url),
                &request,
                Some(bearer_headers(&token.access_token)?),
            )
            .await
            .context("Failed to send insufficient funds tax remittance")?;
        assert_eq!(response.status().as_u16(), 200);
        let callback_req = callback
            .await
            .context("Did not receive insufficient funds tax callback")?;
        assert_eq!(callback_req.body.result.result_code, "1");
        let after_failure_sender = get_business_state(context, business.id).await?;
        let after_failure_kra = get_business_state(context, kra_business.id).await?;
        assert_eq!(
            after_failure_sender.mmf_account.balance,
            final_sender_state.mmf_account.balance
        );
        assert_eq!(
            after_failure_sender.charges_amount,
            final_sender_state.charges_amount
        );
        assert_eq!(
            after_failure_kra.utility_account.balance,
            final_kra_state.utility_account.balance
        );
        callback_req
            .respond(
                axum::http::StatusCode::OK,
                &serde_json::json!({"ResultCode": 0, "ResultDesc": "Accepted"}),
                None,
            )
            .await?;
        context
            .log(">> Verified insufficient funds callback leaves balances unchanged")
            .await;

        context.log("-- Running Test Case: Invalid PartyB --").await;
        let security_credential = generate_security_credential(context, &operator).await?;
        let request = TaxRemittanceRequest {
            initiator: operator.username.clone(),
            security_credential,
            command_id: CommandID::PayTaxToKRA,
            sender_identifier_type: IdentifierType::OrganisationShortCode,
            receiver_identifier_type: IdentifierType::OrganisationShortCode,
            amount: "50.00".to_string(),
            party_a: business.short_code.clone(),
            party_b: "572571".to_string(),
            account_reference: "PRN-INVALID".to_string(),
            remarks: "Invalid PartyB".to_string(),
            queue_time_out_url: callback_manager.get_callback_url("/tax_remittance_timeout"),
            result_url: callback_manager.get_callback_url("/tax_remittance_unused"),
        };
        let response = context
            .api_client
            .post_json_raw(
                &format!("{}/mpesa/b2b/v1/remittax", base_url),
                &request,
                Some(bearer_headers(&token.access_token)?),
            )
            .await?;
        assert_eq!(response.status().as_u16(), 400);
        context.log(">> Correctly rejected non-KRA PartyB").await;

        context.log("-- Running Test Case: Invalid Sender --").await;
        let mut invalid_sender = request.clone();
        invalid_sender.party_a = "000001".to_string();
        invalid_sender.party_b = KRA_SHORT_CODE.to_string();
        invalid_sender.remarks = "Invalid sender".to_string();
        let response = context
            .api_client
            .post_json_raw(
                &format!("{}/mpesa/b2b/v1/remittax", base_url),
                &invalid_sender,
                Some(bearer_headers(&token.access_token)?),
            )
            .await?;
        assert_eq!(response.status().as_u16(), 400);

        let mut invalid_operator = operator.clone();
        invalid_operator.password = "wrong_password".to_string();
        let mut invalid_credentials = request.clone();
        invalid_credentials.party_b = KRA_SHORT_CODE.to_string();
        invalid_credentials.initiator = invalid_operator.username.clone();
        invalid_credentials.security_credential =
            generate_security_credential(context, &invalid_operator).await?;
        invalid_credentials.remarks = "Invalid credentials".to_string();
        let response = context
            .api_client
            .post_json_raw(
                &format!("{}/mpesa/b2b/v1/remittax", base_url),
                &invalid_credentials,
                Some(bearer_headers(&token.access_token)?),
            )
            .await?;
        assert_eq!(response.status().as_u16(), 401);

        let mut invalid_amount = request.clone();
        invalid_amount.party_b = KRA_SHORT_CODE.to_string();
        invalid_amount.amount = "0".to_string();
        invalid_amount.remarks = "Invalid amount".to_string();
        let response = context
            .api_client
            .post_json_raw(
                &format!("{}/mpesa/b2b/v1/remittax", base_url),
                &invalid_amount,
                Some(bearer_headers(&token.access_token)?),
            )
            .await?;
        assert_eq!(response.status().as_u16(), 400);
        context
            .log(">> Verified invalid sender, credentials, and amount failures")
            .await;

        context
            .log("-- Running Test Case: KRA Business Update/Delete and Project Guards --")
            .await;
        let update_error = crate::business::ui::update_business(
            &context.app_context,
            kra_business.id,
            UpdateBusiness {
                name: Some("Edited KRA".to_string()),
                short_code: None,
            },
        )
        .await
        .expect_err("KRA business update should be rejected");
        assert!(update_error.to_string().contains(KRA_SHORT_CODE));
        let delete_error =
            crate::business::ui::delete_business(&context.app_context, kra_business.id)
                .await
                .expect_err("KRA business deletion should be rejected");
        assert!(delete_error.to_string().contains(KRA_SHORT_CODE));
        let project_error = Project::create(
            &context.app_context.db,
            CreateProject {
                business_id: kra_business.id,
                name: "KRA Project".to_string(),
                simulation_mode: SimulationMode::Realistic,
                stk_delay: 0,
                txn_delay: Some(0),
                stk_prompt: None,
                b2b_express_prompt: None,
                prefix: None,
            },
        )
        .await
        .expect_err("Project creation for KRA business should be rejected");
        assert!(project_error.to_string().contains(KRA_SHORT_CODE));
        context
            .log(">> Verified KRA update/delete and project creation restrictions")
            .await;

        context
            .log("== Tax Remittance Suite Completed Successfully ==")
            .await;
        Ok(())
    }
}
