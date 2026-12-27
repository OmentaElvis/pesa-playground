use std::time::Duration;

use anyhow::{Context, anyhow};
use axum::http::StatusCode;
use base64::{Engine, engine::general_purpose};
use chrono::Utc;
use serde_json::json;

use crate::{
    accounts::user_profiles::User,
    business::BusinessSummary,
    projects::ProjectDetails,
    self_test::{
        callback::{CallbackCall, CallbackManager},
        context::TestContext,
        runner::TestStep,
        tests::{bearer_headers, get_access_token, new_transaction_watcher},
    },
    server::api::stkpush::{
        StkCallbackBodyWrapper, StkPushRequest, StkPushResponse, StkPushResultCode,
        query::{StkPushQueryRequest, StkPushQueryResponse},
        task::StkpushEvent,
        ui::{UserResponse, resolve_stk_prompt},
    },
};

pub struct StkPushQueryTest;

impl TestStep for StkPushQueryTest {
    async fn run(
        &self,
        context: &mut TestContext,
        callback_manager: &mut CallbackManager,
    ) -> anyhow::Result<()> {
        context.log("== Running STK Push Query Suite ==").await;

        let project: ProjectDetails = context.require("project")?;
        let business: BusinessSummary = context.require("business")?;
        let user: User = context.require("rich_user")?;
        let base_url: String = context.require("base_url")?;

        let token = get_access_token(context, &base_url, &project)
            .await
            .context("Failed to obtain access token.")?;

        context
            .log("-- Running Test Case: Pending then Completed Query --")
            .await;
        let callback = callback_manager
            .register_callback::<StkCallbackBodyWrapper>("/stk_query_callback_success")
            .context("Failed to register STK query callback")?;
        let stk_event = context
            .event_manager
            .listen_for::<StkpushEvent>("stk_push", Duration::from_secs(5));
        let transaction_event = new_transaction_watcher(context, Duration::from_secs(5));
        let response = submit_stk_push(
            context,
            &token.access_token,
            &base_url,
            &project,
            &business,
            &user,
            callback.url(),
        )
        .await?;

        let pending_query = query_stk_push(
            context,
            &token.access_token,
            &base_url,
            &business,
            &project,
            &response.checkout_request_id,
        )
        .await?;
        assert_eq!(pending_query.response_code, "0");
        assert_eq!(pending_query.result_code, "4999");
        assert_eq!(
            pending_query.merchant_request_id,
            response.merchant_request_id
        );
        assert_eq!(
            pending_query.checkout_request_id,
            response.checkout_request_id
        );

        let stk_event = stk_event
            .await
            .context("Did not receive stk_push event for query test")?;
        assert_eq!(stk_event.checkout_id, response.checkout_request_id);
        resolve_stk_prompt(
            &context.app_context,
            response.checkout_request_id.clone(),
            UserResponse::Accepted {
                pin: user.pin.clone(),
            },
        )
        .await?;
        let callback_req: CallbackCall<StkCallbackBodyWrapper> = callback
            .await
            .context("Did not receive STK callback for query test")?;
        assert_eq!(callback_req.body.body.callback.result_code, 0);
        callback_req
            .respond(
                StatusCode::OK,
                &json!({"ResultCode": 0, "ResultDesc": "Accepted"}),
                None,
            )
            .await?;
        transaction_event
            .await
            .context("Did not receive STK transaction event")?;

        let completed_query = query_stk_push(
            context,
            &token.access_token,
            &base_url,
            &business,
            &project,
            &response.checkout_request_id,
        )
        .await?;
        assert_eq!(completed_query.response_code, "0");
        assert_eq!(completed_query.result_code, "0");
        assert_eq!(
            completed_query.result_desc,
            StkPushResultCode::Success.to_string()
        );
        assert_eq!(
            completed_query.merchant_request_id,
            response.merchant_request_id
        );

        context
            .log("-- Running Test Case: Cancelled Query --")
            .await;
        let callback = callback_manager
            .register_callback::<StkCallbackBodyWrapper>("/stk_query_callback_cancelled")
            .context("Failed to register cancelled STK query callback")?;
        let stk_event = context
            .event_manager
            .listen_for::<StkpushEvent>("stk_push", Duration::from_secs(5));
        let cancelled = submit_stk_push(
            context,
            &token.access_token,
            &base_url,
            &project,
            &business,
            &user,
            callback.url(),
        )
        .await?;
        let event = stk_event
            .await
            .context("Did not receive cancelled stk_push event")?;
        assert_eq!(event.checkout_id, cancelled.checkout_request_id);
        resolve_stk_prompt(
            &context.app_context,
            cancelled.checkout_request_id.clone(),
            UserResponse::Cancelled,
        )
        .await?;
        let callback_req: CallbackCall<StkCallbackBodyWrapper> = callback
            .await
            .context("Did not receive cancelled STK callback")?;
        assert_eq!(
            callback_req.body.body.callback.result_code,
            StkPushResultCode::RequestCancelledByUser.code()
        );
        callback_req
            .respond(
                StatusCode::OK,
                &json!({"ResultCode": 0, "ResultDesc": "Accepted"}),
                None,
            )
            .await?;
        let cancelled_query = query_stk_push(
            context,
            &token.access_token,
            &base_url,
            &business,
            &project,
            &cancelled.checkout_request_id,
        )
        .await?;
        assert_eq!(
            cancelled_query.result_code,
            StkPushResultCode::RequestCancelledByUser.code().to_string()
        );
        assert_eq!(
            cancelled_query.result_desc,
            StkPushResultCode::RequestCancelledByUser.to_string()
        );
        context
            .log(">> Verified pending, completed, and cancelled STK queries")
            .await;

        context
            .log("-- Running Test Case: Query Validation Errors --")
            .await;
        let timestamp = Utc::now().format("%Y%m%d%H%M%S").to_string();
        let wrong_password = general_purpose::STANDARD.encode(format!(
            "{}{}{}",
            business.short_code, "wrong-passkey", timestamp
        ));
        let request = StkPushQueryRequest {
            business_short_code: business.short_code.clone(),
            password: wrong_password,
            timestamp: timestamp.clone(),
            checkout_request_id: completed_query.checkout_request_id.clone(),
        };
        let response = context
            .api_client
            .post_json_raw(
                &format!("{}/mpesa/stkpushquery/v1/query", base_url),
                &request,
                Some(bearer_headers(&token.access_token)?),
            )
            .await?;
        assert_eq!(response.status().as_u16(), 401);

        let password = general_purpose::STANDARD.encode(format!(
            "{}{}{}",
            business.short_code, project.passkey, timestamp
        ));
        let unknown = StkPushQueryRequest {
            business_short_code: business.short_code.clone(),
            password,
            timestamp,
            checkout_request_id: "ws_CO_UNKNOWN".to_string(),
        };
        let response = context
            .api_client
            .post_json_raw(
                &format!("{}/mpesa/stkpushquery/v1/query", base_url),
                &unknown,
                Some(bearer_headers(&token.access_token)?),
            )
            .await?;
        assert_eq!(response.status().as_u16(), 404);

        context
            .log("== STK Push Query Suite Completed Successfully ==")
            .await;
        Ok(())
    }
}

async fn submit_stk_push(
    context: &mut TestContext,
    token: &str,
    base_url: &str,
    project: &ProjectDetails,
    business: &BusinessSummary,
    user: &User,
    callback_url: &str,
) -> anyhow::Result<StkPushResponse> {
    let timestamp = Utc::now().format("%Y%m%d%H%M%S").to_string();
    let password = general_purpose::STANDARD.encode(format!(
        "{}{}{}",
        business.short_code, project.passkey, timestamp
    ));
    let request = StkPushRequest {
        business_short_code: business.short_code.clone(),
        password,
        timestamp,
        transaction_type: crate::server::api::stkpush::TransactionType::CustomerPayBillOnline,
        amount: "1".to_string(),
        party_a: user.phone.clone(),
        party_b: business.short_code.clone(),
        phone_number: user.phone.clone(),
        call_back_u_r_l: callback_url.to_string(),
        account_reference: "QRY".to_string(),
        transaction_desc: "query".to_string(),
    };
    let response = context
        .api_client
        .post_json_raw(
            &format!("{}/mpesa/stkpush/v1/processrequest", base_url),
            &request,
            Some(bearer_headers(token)?),
        )
        .await
        .context("Failed to send STK push for query test")?;
    if response.status().as_u16() != 200 {
        let body = response.text().await.unwrap_or_default();
        return Err(anyhow!("STK push failed: {body}"));
    }
    response
        .json()
        .await
        .context("Failed to parse STK push response")
}

async fn query_stk_push(
    context: &mut TestContext,
    token: &str,
    base_url: &str,
    business: &BusinessSummary,
    project: &ProjectDetails,
    checkout_request_id: &str,
) -> anyhow::Result<StkPushQueryResponse> {
    let timestamp = Utc::now().format("%Y%m%d%H%M%S").to_string();
    let password = general_purpose::STANDARD.encode(format!(
        "{}{}{}",
        business.short_code, project.passkey, timestamp
    ));
    let request = StkPushQueryRequest {
        business_short_code: business.short_code.clone(),
        password,
        timestamp,
        checkout_request_id: checkout_request_id.to_string(),
    };
    let response = context
        .api_client
        .post_json_raw(
            &format!("{}/mpesa/stkpushquery/v1/query", base_url),
            &request,
            Some(bearer_headers(token)?),
        )
        .await
        .context("Failed to send STK push query")?;
    if response.status().as_u16() != 200 {
        let body = response.text().await.unwrap_or_default();
        return Err(anyhow!("STK query failed: {body}"));
    }
    response
        .json()
        .await
        .context("Failed to parse STK query response")
}
