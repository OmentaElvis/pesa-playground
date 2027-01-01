use serde::{Deserialize, Serialize};

use crate::server::{
    api::b2b_express_checkout::task::B2bExpressCheckout, async_handler::IntoCallbackPayload,
};

pub mod task;
pub mod ui;

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct B2bExpressCheckoutRequest {
    #[serde(rename = "primaryShortCode")]
    pub primary_short_code: String,
    #[serde(rename = "receiverShortCode")]
    pub receiver_short_code: String,
    /// The documented request sample sends `amount` as a string, while the
    /// parameter table describes it as a number.
    // TODO(live-daraja): Confirm the exact JSON type accepted by live Daraja.
    #[serde(rename = "amount")]
    pub amount: String,
    #[serde(rename = "paymentRef")]
    pub payment_ref: String,
    #[serde(rename = "callbackUrl")]
    pub callback_url: String,
    #[serde(rename = "partnerName")]
    pub partner_name: String,
    /// The request sample uses `RequestRefID`, while the parameter table uses
    /// `RequestRefId`. Keep the sample casing and do not alias the other key.
    // TODO(live-daraja): Confirm the exact request reference wire key.
    #[serde(rename = "RequestRefID")]
    pub request_ref_id: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct B2bExpressCheckoutResponse {
    // TODO(live-daraja): The page's parameter table mixes callback fields into
    // the acknowledgement definition. Keep the documented response body shape.
    #[serde(rename = "code")]
    pub code: String,
    #[serde(rename = "status")]
    pub status: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct B2bExpressCheckoutCallback {
    #[serde(rename = "resultCode")]
    pub result_code: String,
    #[serde(rename = "resultDesc")]
    pub result_desc: String,
    #[serde(rename = "amount")]
    pub amount: String,
    #[serde(rename = "requestId")]
    pub request_id: String,
    #[serde(rename = "paymentReference", skip_serializing_if = "Option::is_none")]
    pub payment_reference: Option<String>,
    // TODO(live-daraja): Confirm callback JSON types and whether the optional
    // success fields are always present or omitted on failures.
    #[serde(rename = "resultType", skip_serializing_if = "Option::is_none")]
    pub result_type: Option<String>,
    #[serde(rename = "conversationID", skip_serializing_if = "Option::is_none")]
    pub conversation_id: Option<String>,
    #[serde(rename = "transactionId", skip_serializing_if = "Option::is_none")]
    pub transaction_id: Option<String>,
    #[serde(rename = "status", skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum B2bExpressResultCode {
    #[error("The service request is processed successfully.")]
    Success,
    #[error("User cancelled transaction")]
    Cancelled,
    #[error("Missing Nominated Number")]
    MissingNominatedNumber,
    #[error("Merchant KYC Fail")]
    MerchantKycFail,
    #[error("USSD Network Error")]
    NetworkError,
    #[error("USSD Exception Error")]
    UssdException,
    // TODO(live-daraja): Confirm the insufficient balance and invalid operator
    // result codes for B2B Express Checkout. These reuse documented M-Pesa
    // result codes used by the B2B payment APIs.
    #[error("The balance is insufficient for the transaction.")]
    InsufficientBalance,
    #[error("The initiator information is invalid.")]
    InvalidOperatorCredentials,
    #[error("Internal error: {0}")]
    Internal(#[from] anyhow::Error),
}

impl B2bExpressResultCode {
    pub(crate) fn code(&self) -> &str {
        match self {
            B2bExpressResultCode::Success => "0",
            B2bExpressResultCode::Cancelled => "4001",
            B2bExpressResultCode::MissingNominatedNumber => "4104",
            B2bExpressResultCode::MerchantKycFail => "4102",
            B2bExpressResultCode::NetworkError => "4201",
            B2bExpressResultCode::UssdException => "4203",
            B2bExpressResultCode::InsufficientBalance => "1",
            B2bExpressResultCode::InvalidOperatorCredentials => "2001",
            B2bExpressResultCode::Internal(_) => "500",
        }
    }
}

impl IntoCallbackPayload<B2bExpressCheckout, B2bExpressCheckoutCallback> for B2bExpressResultCode {
    fn get_payload(&self, ctx: &B2bExpressCheckout) -> B2bExpressCheckoutCallback {
        ctx.create_response(self, Some(&ctx.ids.transaction_id))
    }
}

impl B2bExpressCheckout {
    pub(crate) fn create_response(
        &self,
        code: &B2bExpressResultCode,
        transaction_id: Option<&str>,
    ) -> B2bExpressCheckoutCallback {
        let success = matches!(code, B2bExpressResultCode::Success);
        let cancelled = matches!(code, B2bExpressResultCode::Cancelled);

        B2bExpressCheckoutCallback {
            result_code: code.code().to_string(),
            result_desc: code.to_string(),
            amount: self.amount_text.clone(),
            request_id: self.request_ref_id.clone(),
            payment_reference: (!success).then(|| self.payment_ref.clone()),
            result_type: success.then(|| "0".to_string()),
            conversation_id: success.then(|| self.ids.conversation_id.clone()),
            transaction_id: success.then(|| {
                transaction_id
                    .unwrap_or(self.ids.transaction_id.as_str())
                    .to_string()
            }),
            status: if success {
                Some("SUCCESS".to_string())
            } else if cancelled {
                None
            } else {
                Some("FAILED".to_string())
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_request() -> serde_json::Value {
        json!({
            "primaryShortCode": "7318002",
            "receiverShortCode": "174379",
            "amount": "100",
            "paymentRef": "INV-55",
            "callbackUrl": "http://127.0.0.1/result",
            "partnerName": "Vendor",
            "RequestRefID": "550e8400-e29b-41d4-a716-446655440000"
        })
    }

    #[test]
    fn request_uses_exact_documented_wire_names() {
        let request: B2bExpressCheckoutRequest = serde_json::from_value(sample_request()).unwrap();
        let serialized = serde_json::to_value(&request).unwrap();

        assert_eq!(serialized["primaryShortCode"], "7318002");
        assert_eq!(serialized["receiverShortCode"], "174379");
        assert_eq!(serialized["amount"], "100");
        assert_eq!(serialized["paymentRef"], "INV-55");
        assert_eq!(serialized["callbackUrl"], "http://127.0.0.1/result");
        assert_eq!(serialized["partnerName"], "Vendor");
        assert_eq!(
            serialized["RequestRefID"],
            "550e8400-e29b-41d4-a716-446655440000"
        );
        assert!(serialized.get("RequestRefId").is_none());
    }

    #[test]
    fn request_rejects_lowercase_request_ref_alias() {
        let mut value = sample_request();
        let object = value.as_object_mut().unwrap();
        let request_ref_id = object.remove("RequestRefID").unwrap();
        object.insert("RequestRefId".to_string(), request_ref_id);

        let error = serde_json::from_value::<B2bExpressCheckoutRequest>(value).unwrap_err();
        assert!(error.to_string().contains("RequestRefID"));
    }

    #[test]
    fn response_uses_documented_acknowledgement_fields() {
        let response = B2bExpressCheckoutResponse {
            code: "0".to_string(),
            status: "USSD Initiated Successfully".to_string(),
        };
        let serialized = serde_json::to_value(response).unwrap();

        assert_eq!(serialized["code"], "0");
        assert_eq!(serialized["status"], "USSD Initiated Successfully");
    }

    #[test]
    fn callback_fields_match_documented_shapes() {
        let callback = B2bExpressCheckoutCallback {
            result_code: "0".to_string(),
            result_desc: "The service request is processed successfully.".to_string(),
            amount: "71.0".to_string(),
            request_id: "404e1aec-19e0-4ce3-973d-bd92e94c8021".to_string(),
            payment_reference: None,
            result_type: Some("0".to_string()),
            conversation_id: Some("AG_20230426_2010434680d9f5a73766".to_string()),
            transaction_id: Some("RDQ01NFT1Q".to_string()),
            status: Some("SUCCESS".to_string()),
        };
        let serialized = serde_json::to_value(callback).unwrap();

        assert_eq!(serialized["resultCode"], "0");
        assert_eq!(
            serialized["requestId"],
            "404e1aec-19e0-4ce3-973d-bd92e94c8021"
        );
        assert_eq!(
            serialized["conversationID"],
            "AG_20230426_2010434680d9f5a73766"
        );
        assert_eq!(serialized["transactionId"], "RDQ01NFT1Q");
        assert_eq!(serialized["status"], "SUCCESS");
        assert!(serialized.get("paymentReference").is_none());
    }

    #[test]
    fn result_codes_use_documented_values() {
        for (code, expected) in [
            (B2bExpressResultCode::Success, "0"),
            (B2bExpressResultCode::Cancelled, "4001"),
            (B2bExpressResultCode::MissingNominatedNumber, "4104"),
            (B2bExpressResultCode::MerchantKycFail, "4102"),
            (B2bExpressResultCode::NetworkError, "4201"),
            (B2bExpressResultCode::UssdException, "4203"),
        ] {
            assert_eq!(code.code(), expected);
        }
    }
}
