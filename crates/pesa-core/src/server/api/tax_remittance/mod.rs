use serde::{Deserialize, Serialize};

use crate::server::{
    api::{
        b2b::{B2BCallbackResponse, B2BResultCodes},
        tax_remittance::task::TaxRemittance,
    },
    async_handler::IntoCallbackPayload,
};

pub mod task;

pub use crate::server::api::b2b::B2BRequestResponse as TaxRemittanceRequestResponse;

#[derive(Debug, Deserialize, Serialize, Clone, PartialEq, Eq)]
pub enum CommandID {
    PayTaxToKRA,
}

#[derive(Debug, Deserialize, Serialize, Clone, PartialEq, Eq)]
pub enum IdentifierType {
    #[serde(rename = "4")]
    OrganisationShortCode,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct TaxRemittanceRequest {
    #[serde(rename = "Initiator")]
    pub initiator: String,
    #[serde(rename = "SecurityCredential")]
    pub security_credential: String,
    #[serde(rename = "CommandID")]
    pub command_id: CommandID,
    #[serde(rename = "SenderIdentifierType")]
    pub sender_identifier_type: IdentifierType,
    #[serde(rename = "RecieverIdentifierType")]
    pub receiver_identifier_type: IdentifierType,
    #[serde(rename = "Amount")]
    pub amount: String,
    #[serde(rename = "PartyA")]
    pub party_a: String,
    #[serde(rename = "PartyB")]
    pub party_b: String,
    #[serde(rename = "AccountReference")]
    pub account_reference: String,
    #[serde(rename = "Remarks")]
    pub remarks: String,
    #[serde(rename = "QueueTimeOutURL")]
    pub queue_time_out_url: String,
    #[serde(rename = "ResultURL")]
    pub result_url: String,
}

impl IntoCallbackPayload<TaxRemittance, B2BCallbackResponse> for B2BResultCodes {
    fn get_payload(&self, ctx: &TaxRemittance) -> B2BCallbackResponse {
        ctx.create_response(self, &ctx.ids.transaction_id, 0)
    }
}

impl TaxRemittance {
    pub(crate) fn create_response(
        &self,
        code: &B2BResultCodes,
        transaction_id: &str,
        fee: i64,
    ) -> B2BCallbackResponse {
        use crate::server::api::b2b::{B2BPaymentCallbackDetails, build_b2b_callback_response};

        build_b2b_callback_response(
            code,
            transaction_id,
            B2BPaymentCallbackDetails {
                ids: &self.ids,
                sender_mmf_balance: self.sender_mmf.balance,
                amount: self.amount,
                fee,
                recipient_short_code: &self.recipient_business.short_code,
                recipient_name: &self.recipient_business.name,
                account_reference: Some(&self.account_reference),
                queue_time_out_url: &self.queue_time_out_url,
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_request() -> serde_json::Value {
        json!({
            "Initiator": "operator",
            "SecurityCredential": "credential",
            "CommandID": "PayTaxToKRA",
            "SenderIdentifierType": "4",
            "RecieverIdentifierType": "4",
            "Amount": "125.00",
            "PartyA": "600000",
            "PartyB": "572572",
            "AccountReference": "PRN1234XN",
            "Remarks": "Tax remittance",
            "QueueTimeOutURL": "http://127.0.0.1/queue",
            "ResultURL": "http://127.0.0.1/result"
        })
    }

    #[test]
    fn request_uses_exact_documented_wire_names() {
        let request: TaxRemittanceRequest = serde_json::from_value(sample_request()).unwrap();
        let serialized = serde_json::to_value(&request).unwrap();

        assert_eq!(serialized["CommandID"], "PayTaxToKRA");
        assert_eq!(serialized["SenderIdentifierType"], "4");
        assert_eq!(serialized["RecieverIdentifierType"], "4");
        assert_eq!(serialized["PartyB"], "572572");
        assert!(serialized.get("Requester").is_none());
        assert!(serialized.get("Occassion").is_none());
        assert!(serialized.get("Occasion").is_none());
    }

    #[test]
    fn request_rejects_corrected_receiver_identifier_alias() {
        let mut value = sample_request();
        let object = value.as_object_mut().unwrap();
        object.remove("RecieverIdentifierType");
        object.insert("ReceiverIdentifierType".to_string(), json!("4"));

        let error = serde_json::from_value::<TaxRemittanceRequest>(value).unwrap_err();
        assert!(error.to_string().contains("RecieverIdentifierType"));
    }

    #[test]
    fn request_rejects_spaced_command_key() {
        let mut value = sample_request();
        let object = value.as_object_mut().unwrap();
        object.remove("CommandID");
        object.insert("Command ID".to_string(), json!("PayTaxToKRA"));

        let error = serde_json::from_value::<TaxRemittanceRequest>(value).unwrap_err();
        assert!(error.to_string().contains("CommandID"));
    }

    #[test]
    fn request_rejects_non_tax_command() {
        let mut value = sample_request();
        value["CommandID"] = json!("BusinessPayBill");

        let error = serde_json::from_value::<TaxRemittanceRequest>(value).unwrap_err();
        assert!(error.to_string().contains("BusinessPayBill"));
    }
}
