use axum::{Extension, Json, extract::State, http::HeaderMap};
use serde::{Deserialize, Serialize};

use crate::{
    accounts::{paybill_accounts::PaybillAccount, till_accounts::TillAccount},
    server::{ApiError, ApiState, MpesaError, api::auth},
    transactions::ui::{LipaArgs, LipaPaymentType, lipa_with_identifiers},
    utils::identifiers::Identifiers,
};

#[derive(Debug, Deserialize, Serialize, Clone, PartialEq, Eq)]
pub enum SimulationCommandID {
    CustomerPayBillOnline,
    CustomerBuyGoodsOnline,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct SimulateRequest {
    #[serde(rename = "ShortCode")]
    pub short_code: u32,
    #[serde(rename = "CommandID")]
    pub command_id: SimulationCommandID,
    #[serde(rename = "Amount")]
    pub amount: f64,
    #[serde(rename = "Msisdn")]
    pub msisdn: u64,
    #[serde(rename = "BillRefNumber", default)]
    pub bill_ref_number: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SimulateResponse {
    #[serde(rename = "OriginatorCoversationID")]
    pub originator_conversation_id: String,
    #[serde(rename = "ResponseCode")]
    pub response_code: String,
    #[serde(rename = "ResponseDescription")]
    pub response_description: String,
}

pub async fn simulate(
    headers: HeaderMap,
    State(state): State<ApiState>,
    Extension(ids): Extension<Identifiers>,
    Json(req): Json<SimulateRequest>,
) -> Result<Json<SimulateResponse>, ApiError> {
    let _api_key = auth::validate_bearer_token(&headers, &state).await?;

    if !req.amount.is_finite() || req.amount <= 0.0 {
        return Err(ApiError::new(
            MpesaError::InvalidAmount,
            "Amount must be greater than 0.",
        ));
    }
    let amount = (req.amount * 100.0).round() as i64;

    let payment_type = match req.command_id {
        SimulationCommandID::CustomerPayBillOnline => {
            if req
                .bill_ref_number
                .as_deref()
                .map(str::trim)
                .unwrap_or_default()
                .is_empty()
            {
                return Err(ApiError::new(
                    MpesaError::MissingRequiredParameter,
                    "BillRefNumber is required for paybill payments.",
                ));
            }
            PaybillAccount::get_by_paybill_number(&state.context.db, req.short_code)
                .await
                .map_err(|error| {
                    ApiError::new(
                        MpesaError::InternalError,
                        format!("An internal error occurred: {}", error),
                    )
                })?
                .ok_or_else(|| {
                    ApiError::new(MpesaError::InvalidShortcode, "Invalid Paybill Number")
                })?;
            LipaPaymentType::Paybill
        }
        SimulationCommandID::CustomerBuyGoodsOnline => {
            TillAccount::get_by_till_number(&state.context.db, req.short_code)
                .await
                .map_err(|error| {
                    ApiError::new(
                        MpesaError::InternalError,
                        format!("An internal error occurred: {}", error),
                    )
                })?
                .ok_or_else(|| {
                    ApiError::new(MpesaError::InvalidShortcode, "Invalid Till Number")
                })?;
            LipaPaymentType::Till
        }
    };

    lipa_with_identifiers(
        &state.context,
        LipaArgs {
            user_phone: req.msisdn.to_string(),
            amount,
            payment_type,
            business_number: req.short_code,
            account_number: req.bill_ref_number,
        },
        ids.clone(),
    )
    .await
    .map_err(|error| ApiError::new(MpesaError::InvalidRequestFormat, error.to_string()))?;

    Ok(Json(SimulateResponse {
        originator_conversation_id: ids.originator_conversation_id,
        response_code: "0".to_string(),
        response_description: "Accept the service request successfully.".to_string(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn simulate_request_uses_exact_documented_wire_names() {
        let request: SimulateRequest = serde_json::from_value(json!({
            "ShortCode": 123456,
            "CommandID": "CustomerPayBillOnline",
            "Amount": 10.5,
            "Msisdn": 254708374149_u64,
            "BillRefNumber": "TESTREF"
        }))
        .unwrap();
        let serialized = serde_json::to_value(&request).unwrap();

        assert_eq!(serialized["ShortCode"], 123456);
        assert_eq!(serialized["CommandID"], "CustomerPayBillOnline");
        assert_eq!(serialized["Amount"], 10.5);
        assert_eq!(serialized["Msisdn"], 254708374149_u64);
        assert_eq!(serialized["BillRefNumber"], "TESTREF");
        assert!(serialized.get("BillRefNumber").is_some());
    }

    #[test]
    fn simulate_response_preserves_documented_originator_key() {
        let response = SimulateResponse {
            originator_conversation_id: "originator-1".to_string(),
            response_code: "0".to_string(),
            response_description: "Accept the service request successfully.".to_string(),
        };
        let serialized = serde_json::to_value(response).unwrap();

        assert_eq!(serialized["OriginatorCoversationID"], "originator-1");
        assert!(serialized.get("OriginatorConversationID").is_none());
    }

    #[test]
    fn command_ids_use_exact_documented_values() {
        assert_eq!(
            serde_json::to_value(SimulationCommandID::CustomerPayBillOnline).unwrap(),
            "CustomerPayBillOnline"
        );
        assert_eq!(
            serde_json::to_value(SimulationCommandID::CustomerBuyGoodsOnline).unwrap(),
            "CustomerBuyGoodsOnline"
        );
        assert!(serde_json::from_value::<SimulationCommandID>(json!("PayBill")).is_err());
    }
}
