use std::time::Duration;

use anyhow::{Context, anyhow};

use crate::{
    accounts::till_accounts::{CreateTillAccount, TillAccount},
    business::BusinessSummary,
    business_operators::BusinessOperator,
    projects::ProjectDetails,
    self_test::{
        callback::{CallbackCall, CallbackManager},
        context::TestContext,
        runner::TestStep,
        tests::{
            assert_balance_delta, bearer_headers, create_business, generate_security_credential,
            get_access_token, get_business_state, new_transaction_watcher,
        },
    },
    server::api::{
        b2b::{B2BCallbackResponse, B2BRequest, B2BRequestResponse, CommandID, IdentifierType},
        c2b::ResponseType,
    },
    transactions::TransactionType,
};

pub struct B2BTest;

struct B2BTestCase<'a> {
    slug: &'a str,
    name: &'a str,
    command_id: CommandID,
    party_a: String,
    party_b: String,
    amount: String,
    account_reference: String,
    expected_api_status: u16,
    checks_callback: bool,
    should_succeed: bool,
    recipient_business_id: Option<u32>,
}

impl TestStep for B2BTest {
    async fn run(
        &self,
        context: &mut TestContext,
        callback_manager: &mut CallbackManager,
    ) -> anyhow::Result<()> {
        context.log("== Running B2B Suite ==").await;

        let project: ProjectDetails = context.require("project")?;
        let business: BusinessSummary = context.require("business")?;
        let operator: BusinessOperator = context.require("operator")?;
        let base_url: String = context.require("base_url")?;

        let token = get_access_token(context, &base_url, &project)
            .await
            .context("Failed to obtain access token.")?;

        let recipient_paybill =
            create_business(context, "B2B Paybill Recipient", "7777701", 0.0, 0.0).await?;
        let recipient_till_business =
            create_business(context, "B2B Till Recipient", "7777702", 0.0, 0.0).await?;
        let till = TillAccount::create(
            &context.app_context.db,
            CreateTillAccount {
                business_id: recipient_till_business.id,
                till_number: 7777703,
                response_type: Some(ResponseType::Completed),
                validation_url: None,
                confirmation_url: None,
                location_description: Some("B2B test till".to_string()),
            },
        )
        .await
        .context("Failed to create B2B recipient till")?;
        let recipient_bulk =
            create_business(context, "B2B Bulk Recipient", "7777704", 0.0, 0.0).await?;

        let cases = vec![
            B2BTestCase {
                slug: "paybill",
                name: "Happy Path - BusinessPayBill",
                command_id: CommandID::BusinessPayBill,
                party_a: business.short_code.clone(),
                party_b: recipient_paybill.short_code.clone(),
                amount: "250.00".to_string(),
                account_reference: "INV-001".to_string(),
                expected_api_status: 200,
                checks_callback: true,
                should_succeed: true,
                recipient_business_id: Some(recipient_paybill.id),
            },
            B2BTestCase {
                slug: "buygoods",
                name: "Happy Path - BusinessBuyGoods",
                command_id: CommandID::BusinessBuyGoods,
                party_a: business.short_code.clone(),
                party_b: till.till_number.to_string(),
                amount: "180.00".to_string(),
                account_reference: "TILL-INV".to_string(),
                expected_api_status: 200,
                checks_callback: true,
                should_succeed: true,
                recipient_business_id: Some(recipient_till_business.id),
            },
            B2BTestCase {
                slug: "topup",
                name: "Happy Path - BusinessPayToBulk",
                command_id: CommandID::BusinessPayToBulk,
                party_a: business.short_code.clone(),
                party_b: recipient_bulk.short_code.clone(),
                amount: "320.00".to_string(),
                account_reference: "TOPUP-001".to_string(),
                expected_api_status: 200,
                checks_callback: true,
                should_succeed: true,
                recipient_business_id: Some(recipient_bulk.id),
            },
            B2BTestCase {
                slug: "insufficient",
                name: "Error: Insufficient Funds",
                command_id: CommandID::BusinessPayBill,
                party_a: business.short_code.clone(),
                party_b: recipient_paybill.short_code.clone(),
                amount: "100000000.00".to_string(),
                account_reference: "INV-FAIL".to_string(),
                expected_api_status: 200,
                checks_callback: true,
                should_succeed: false,
                recipient_business_id: Some(recipient_paybill.id),
            },
            B2BTestCase {
                slug: "invalid-sender",
                name: "Error: Invalid Sender Shortcode",
                command_id: CommandID::BusinessPayBill,
                party_a: "000001".to_string(),
                party_b: recipient_paybill.short_code.clone(),
                amount: "100.00".to_string(),
                account_reference: "INV-SENDER".to_string(),
                expected_api_status: 400,
                checks_callback: false,
                should_succeed: false,
                recipient_business_id: None,
            },
            B2BTestCase {
                slug: "invalid-recipient",
                name: "Error: Invalid Recipient Paybill",
                command_id: CommandID::BusinessPayBill,
                party_a: business.short_code.clone(),
                party_b: "000009".to_string(),
                amount: "100.00".to_string(),
                account_reference: "INV-RECIPIENT".to_string(),
                expected_api_status: 400,
                checks_callback: false,
                should_succeed: false,
                recipient_business_id: None,
            },
            B2BTestCase {
                slug: "invalid-amount",
                name: "Error: Invalid Amount",
                command_id: CommandID::BusinessPayBill,
                party_a: business.short_code.clone(),
                party_b: recipient_paybill.short_code.clone(),
                amount: "0".to_string(),
                account_reference: "INV-AMOUNT".to_string(),
                expected_api_status: 400,
                checks_callback: false,
                should_succeed: false,
                recipient_business_id: None,
            },
        ];

        for case in &cases {
            execute_b2b_test_case(
                context,
                callback_manager,
                &token.access_token,
                &base_url,
                &business,
                &operator,
                case,
            )
            .await
            .with_context(|| format!("B2B test case '{}' failed", case.name))?;
        }

        let mut invalid_operator = operator.clone();
        invalid_operator.password = "wrong_password".to_string();
        let invalid_credentials = B2BTestCase {
            slug: "invalid-credentials",
            name: "Error: Invalid Initiator Credentials",
            command_id: CommandID::BusinessPayBill,
            party_a: business.short_code.clone(),
            party_b: recipient_paybill.short_code.clone(),
            amount: "100.00".to_string(),
            account_reference: "INV-CREDS".to_string(),
            expected_api_status: 401,
            checks_callback: false,
            should_succeed: false,
            recipient_business_id: None,
        };
        execute_b2b_test_case(
            context,
            callback_manager,
            &token.access_token,
            &base_url,
            &business,
            &invalid_operator,
            &invalid_credentials,
        )
        .await
        .with_context(|| format!("B2B test case '{}' failed", invalid_credentials.name))?;

        context.log("== B2B Suite Completed Successfully ==").await;
        Ok(())
    }
}

async fn execute_b2b_test_case(
    context: &mut TestContext,
    callback_manager: &mut CallbackManager,
    token: &str,
    base_url: &str,
    business: &BusinessSummary,
    operator: &BusinessOperator,
    case: &B2BTestCase<'_>,
) -> anyhow::Result<()> {
    context
        .log(&format!("-- Running Test Case: {} --", case.name))
        .await;

    let callback = if case.checks_callback {
        Some(
            callback_manager
                .register_callback::<B2BCallbackResponse>(format!("/b2b_callback_{}", case.slug))
                .context("Failed to register B2B callback")?,
        )
    } else {
        None
    };

    let new_transaction_event = if case.should_succeed {
        Some(new_transaction_watcher(context, Duration::from_secs(5)))
    } else {
        None
    };

    let security_credential = generate_security_credential(context, operator).await?;
    let initial_sender_state = get_business_state(context, business.id).await?;
    let initial_recipient_state = match case.recipient_business_id {
        Some(id) => Some(get_business_state(context, id).await?),
        None => None,
    };

    let result_url = callback
        .as_ref()
        .map(|entry| entry.url().to_string())
        .unwrap_or_else(|| callback_manager.get_callback_url("/b2b_unused_result"));
    let request = B2BRequest {
        initiator: operator.username.clone(),
        security_credential,
        command_id: case.command_id.clone(),
        sender_identifier_type: IdentifierType::OrganisationShortCode,
        receiver_identifier_type: IdentifierType::OrganisationShortCode,
        amount: case.amount.clone(),
        party_a: case.party_a.clone(),
        party_b: case.party_b.clone(),
        account_reference: Some(case.account_reference.clone()),
        requester: Some("254700001000".to_string()),
        remarks: "B2B self-test".to_string(),
        queue_time_out_url: callback_manager
            .get_callback_url(&format!("/b2b_timeout_{}", case.slug)),
        result_url,
        occassion: Some("B2B self-test".to_string()),
    };

    let headers = bearer_headers(token)?;
    let url = format!("{}/mpesa/b2b/v1/paymentrequest", base_url);
    let response = context
        .api_client
        .post_json_raw(&url, &request, Some(headers))
        .await
        .context("Failed to send B2B request")?;
    let status = response.status().as_u16();
    if status != case.expected_api_status {
        let internal = response
            .headers()
            .get("X-Internal-Desc")
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
            .unwrap_or_else(|| "None".to_string());
        let body = response.text().await.unwrap_or_default();
        return Err(anyhow!(
            "[{}] Expected API status {} but got {}. Body: {} internal: {}",
            case.name,
            case.expected_api_status,
            status,
            body,
            internal
        ));
    }

    if !case.checks_callback {
        return Ok(());
    }

    let sync_response: B2BRequestResponse = response
        .json()
        .await
        .context("Failed to parse B2B sync response")?;
    assert_eq!(sync_response.response_code, "0");
    assert!(!sync_response.originator_conversation_id.is_empty());
    assert!(!sync_response.conversation_id.is_empty());

    let callback_req: CallbackCall<B2BCallbackResponse> = callback
        .context("Expected callback registration")?
        .await
        .context(format!("[{}] Did not receive B2B callback", case.name))?;
    let callback_body = &callback_req.body;
    assert_eq!(
        callback_body.result.originator_conversation_id,
        sync_response.originator_conversation_id
    );
    assert_eq!(
        callback_body.result.conversation_id,
        sync_response.conversation_id
    );

    if case.should_succeed {
        assert_eq!(callback_body.result.result_code, "0");
        let event = new_transaction_event
            .context("Expected transaction event watcher")?
            .await
            .context("Did not receive B2B new_transaction event")?;
        assert_eq!(event.transaction_type, TransactionType::B2bPayment);
        assert!(matches!(
            event.notes.as_ref(),
            Some(crate::transactions::TransactionNote::B2bPayment { .. })
        ));

        let result_params = callback_body
            .result
            .result_parameters
            .as_ref()
            .context("B2B success callback missing ResultParameters")?;
        let amount_key = result_params
            .result_parameter
            .iter()
            .find(|entry| entry.key == "Amount")
            .context("B2B callback missing Amount result parameter")?;
        let expected_amount = format!("{:.2}", event.transaction_amount as f64 / 100.0);
        assert_eq!(amount_key.value.as_str(), Some(expected_amount.as_str()));
        assert!(
            result_params
                .result_parameter
                .iter()
                .any(|entry| entry.key == "ReceiverPartyPublicName")
        );
        assert!(
            result_params
                .result_parameter
                .iter()
                .any(|entry| entry.key == "DebitPartyCharges")
        );
        assert!(
            callback_body
                .result
                .reference_data
                .reference_item
                .iter()
                .any(|entry| entry.key == "BillReferenceNumber"
                    && entry.value == case.account_reference)
        );

        let final_sender_state = get_business_state(context, business.id).await?;
        let final_recipient_state =
            get_business_state(context, case.recipient_business_id.unwrap()).await?;

        assert_balance_delta(
            "Sender working account",
            initial_sender_state.mmf_account.balance,
            final_sender_state.mmf_account.balance,
            -event.transaction_amount,
        );
        assert_balance_delta(
            "Sender charges amount",
            initial_sender_state.charges_amount,
            final_sender_state.charges_amount,
            -event.fee,
        );
        assert_balance_delta(
            "Recipient utility account",
            initial_recipient_state.unwrap().utility_account.balance,
            final_recipient_state.utility_account.balance,
            event.transaction_amount,
        );
    } else {
        assert_eq!(callback_body.result.result_code, "1");
        let final_sender_state = get_business_state(context, business.id).await?;
        let final_recipient_state =
            get_business_state(context, case.recipient_business_id.unwrap()).await?;
        assert_eq!(
            final_sender_state.mmf_account.balance,
            initial_sender_state.mmf_account.balance
        );
        assert_eq!(
            final_sender_state.charges_amount,
            initial_sender_state.charges_amount
        );
        assert_eq!(
            final_recipient_state.utility_account.balance,
            initial_recipient_state.unwrap().utility_account.balance
        );
    }

    callback_req
        .respond(
            axum::http::StatusCode::OK,
            &serde_json::json!({"ResultCode": 0, "ResultDesc": "Accepted"}),
            None,
        )
        .await
        .context("Failed to respond to B2B callback")?;

    context
        .log(&format!("-- Test Case {} Passed --", case.name))
        .await;
    Ok(())
}
