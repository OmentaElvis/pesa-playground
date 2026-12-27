use axum::{Json, extract::State, http::HeaderMap};
use base64::{Engine, engine::general_purpose};
use serde::{Deserialize, Serialize};

use crate::{
    business::Business,
    server::{
        ApiError, ApiState, MpesaError,
        api::{auth, stkpush::storage::StkPushRequestRecord},
    },
};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct StkPushQueryRequest {
    #[serde(rename = "BusinessShortCode")]
    pub business_short_code: String,
    #[serde(rename = "Password")]
    pub password: String,
    #[serde(rename = "Timestamp")]
    pub timestamp: String,
    #[serde(rename = "CheckoutRequestID")]
    pub checkout_request_id: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct StkPushQueryResponse {
    #[serde(rename = "ResponseCode")]
    pub response_code: String,
    #[serde(rename = "ResponseDescription")]
    pub response_description: String,
    #[serde(rename = "MerchantRequestID")]
    pub merchant_request_id: String,
    #[serde(rename = "CheckoutRequestID")]
    pub checkout_request_id: String,
    #[serde(rename = "ResultCode")]
    pub result_code: String,
    #[serde(rename = "ResultDesc")]
    pub result_desc: String,
}

pub async fn query(
    headers: HeaderMap,
    State(state): State<ApiState>,
    Json(req): Json<StkPushQueryRequest>,
) -> Result<Json<StkPushQueryResponse>, ApiError> {
    let api_key = auth::validate_bearer_token(&headers, &state).await?;

    let business = Business::get_by_short_code(&state.context.db, &req.business_short_code)
        .await
        .map_err(|error| {
            ApiError::new(
                MpesaError::InternalError,
                format!("An internal error occurred: {}", error),
            )
        })?
        .ok_or_else(|| ApiError::new(MpesaError::InvalidShortcode, "Shortcode not found"))?;

    let expected_password = general_purpose::STANDARD.encode(format!(
        "{}{}{}",
        business.short_code, api_key.passkey, req.timestamp
    ));
    if expected_password != req.password {
        return Err(ApiError::new(
            MpesaError::InvalidCredentials,
            "Invalid password",
        ));
    }

    let record = StkPushRequestRecord::find_by_checkout_request_id(
        &state.context.db,
        &req.checkout_request_id,
    )
    .await
    .map_err(|error| {
        ApiError::new(
            MpesaError::InternalError,
            format!("An internal error occurred: {}", error),
        )
    })?
    .ok_or_else(|| ApiError::new(MpesaError::TransactionNotFound, "Transaction not found"))?;

    if record.business_id != business.id || record.project_id != state.project_id {
        return Err(ApiError::new(
            MpesaError::TransactionNotFound,
            "Transaction not found",
        ));
    }

    let (result_code, result_desc) = match (&record.result_code, &record.result_desc) {
        (Some(code), Some(desc)) => (code.to_string(), desc.clone()),
        _ => (
            "4999".to_string(),
            "The transaction is still under processing".to_string(),
        ),
    };

    Ok(Json(StkPushQueryResponse {
        response_code: "0".to_string(),
        response_description: "The service request has been accepted successfully".to_string(),
        merchant_request_id: record.merchant_request_id,
        checkout_request_id: record.checkout_request_id,
        result_code,
        result_desc,
    }))
}
