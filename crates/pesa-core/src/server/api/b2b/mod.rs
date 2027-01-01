use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{
    server::{api::b2b::task::B2B, async_handler::IntoCallbackPayload},
    utils::identifiers::Identifiers,
};

pub mod task;

#[derive(Debug, Deserialize, Serialize, Clone, PartialEq, Eq, JsonSchema)]
pub enum CommandID {
    BusinessPayBill,
    BusinessBuyGoods,
    BusinessPayToBulk,
}

#[derive(Debug, Deserialize, Serialize, Clone, PartialEq, Eq)]
pub enum IdentifierType {
    #[serde(rename = "4")]
    OrganisationShortCode,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct B2BRequest {
    #[serde(rename = "Initiator")]
    pub initiator: String,
    #[serde(rename = "SecurityCredential")]
    pub security_credential: String,
    #[serde(rename = "CommandID")]
    pub command_id: CommandID,
    #[serde(rename = "SenderIdentifierType")]
    pub sender_identifier_type: IdentifierType,
    /// The documented wire name is misspelled as "RecieverIdentifierType".
    /// Do not add a corrected alias to the request model.
    // TODO(live-daraja): Confirm the exact wire key after live validation; see
    // safaricom/mpesa-php-sdk issue #35.
    #[serde(rename = "RecieverIdentifierType")]
    pub receiver_identifier_type: IdentifierType,
    #[serde(rename = "Amount")]
    pub amount: String,
    #[serde(rename = "PartyA")]
    pub party_a: String,
    #[serde(rename = "PartyB")]
    pub party_b: String,
    // TODO(live-daraja): AccountReference appears in all documented request
    // samples but is missing from the B2C Account Top Up parameter table.
    // Keep it optional until the live requirement is confirmed.
    #[serde(rename = "AccountReference", default)]
    pub account_reference: Option<String>,
    #[serde(rename = "Requester", default)]
    pub requester: Option<String>,
    #[serde(rename = "Remarks")]
    pub remarks: String,
    #[serde(rename = "QueueTimeOutURL")]
    pub queue_time_out_url: String,
    #[serde(rename = "ResultURL")]
    pub result_url: String,
    // TODO(live-daraja): The payment request docs list "Occassion" for some
    // commands, while official Safaricom SDKs omit it or use "Occasion" on
    // other APIs. Verify the exact B2B wire key and whether it is accepted.
    // Do not add an alias.
    #[serde(rename = "Occassion", default)]
    pub occassion: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct B2BRequestResponse {
    #[serde(rename = "OriginatorConversationID")]
    pub originator_conversation_id: String,
    #[serde(rename = "ConversationID")]
    pub conversation_id: String,
    #[serde(rename = "ResponseCode")]
    pub response_code: String,
    #[serde(rename = "ResponseDescription")]
    pub response_description: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ResultParameters {
    #[serde(rename = "ResultParameter")]
    pub result_parameter: Vec<KeyValueEntry>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct KeyValueEntry {
    #[serde(rename = "Key")]
    pub key: String,
    #[serde(rename = "Value")]
    pub value: serde_json::Value,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ReferenceData {
    // TODO(live-daraja): B2B documentation shows both object and array forms
    // for ReferenceItem. The sandbox emits the array form used by the
    // successful payment callback examples.
    #[serde(rename = "ReferenceItem")]
    pub reference_item: Vec<KeyValueEntry>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct CallbackResult {
    // TODO(live-daraja): Confirm the JSON type for ResultType and ResultCode
    // in live callbacks. The sandbox uses a number for ResultType and a string
    // for ResultCode, consistent with the other async APIs.
    #[serde(rename = "ResultType")]
    result_type: u16,
    #[serde(rename = "ResultCode")]
    pub result_code: String,
    #[serde(rename = "ResultDesc")]
    pub result_desc: String,
    #[serde(rename = "OriginatorConversationID")]
    pub originator_conversation_id: String,
    #[serde(rename = "ConversationID")]
    pub conversation_id: String,
    #[serde(rename = "TransactionID")]
    pub transaction_id: String,
    #[serde(rename = "ResultParameters")]
    pub result_parameters: Option<ResultParameters>,
    #[serde(rename = "ReferenceData")]
    pub reference_data: ReferenceData,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct B2BCallbackResponse {
    #[serde(rename = "Result")]
    pub result: CallbackResult,
}

#[derive(Debug, thiserror::Error)]
pub enum B2BResultCodes {
    #[error("The service request is processed successfully.")]
    Success,
    #[error("The balance is insufficient for the transaction.")]
    InsufficientBalance,
    #[error("The DebitParty is in an invalid state.")]
    DebitPartyInvalidState,
    #[error("The initiator is not allowed to initiate this request.")]
    InitiatorNotAllowed,
    #[error("The initiator information is invalid.")]
    InvalidInitiatorInfo,
    #[error("Declined due to account rule.")]
    AccountRuleDeclined,
    #[error("The request is not permitted according to product assignment.")]
    ProductAssignmentNotPermitted,
    #[error("The security credential is locked.")]
    SecurityCredentialLocked,
    #[error("Internal error: {0}")]
    Internal(#[from] anyhow::Error),
}

impl B2BResultCodes {
    pub(crate) fn code(&self) -> &str {
        match self {
            B2BResultCodes::Success => "0",
            B2BResultCodes::InsufficientBalance => "1",
            B2BResultCodes::DebitPartyInvalidState => "11",
            B2BResultCodes::InitiatorNotAllowed => "21",
            B2BResultCodes::InvalidInitiatorInfo => "2001",
            B2BResultCodes::AccountRuleDeclined => "2006",
            B2BResultCodes::ProductAssignmentNotPermitted => "2028",
            B2BResultCodes::SecurityCredentialLocked => "8006",
            B2BResultCodes::Internal(_) => "500",
        }
    }
}

impl IntoCallbackPayload<B2B, B2BCallbackResponse> for B2BResultCodes {
    fn get_payload(&self, ctx: &B2B) -> B2BCallbackResponse {
        ctx.create_response(self, &ctx.ids.transaction_id, 0)
    }
}

pub(crate) struct B2BPaymentCallbackDetails<'a> {
    pub ids: &'a Identifiers,
    pub sender_mmf_balance: i64,
    pub amount: i64,
    pub fee: i64,
    pub recipient_short_code: &'a str,
    pub recipient_name: &'a str,
    pub account_reference: Option<&'a str>,
    pub queue_time_out_url: &'a str,
}

pub(crate) fn build_b2b_callback_response(
    code: &B2BResultCodes,
    transaction_id: &str,
    details: B2BPaymentCallbackDetails<'_>,
) -> B2BCallbackResponse {
    let result_parameters = if matches!(code, B2BResultCodes::Success) {
        let completed_time = chrono::Local::now().format("%Y%m%d%H%M%S").to_string();
        let available_balance = details.sender_mmf_balance as f64 / 100.0;
        let balance_string = format!(
            "{{Amount={{CurrencyCode=KES, MinimumAmount={}, BasicAmount={:.2}}}}}",
            details.sender_mmf_balance, available_balance
        );

        Some(ResultParameters {
            result_parameter: vec![
                KeyValueEntry {
                    key: "DebitAccountBalance".to_string(),
                    value: balance_string.clone().into(),
                },
                KeyValueEntry {
                    key: "Amount".to_string(),
                    value: format!("{:.2}", details.amount as f64 / 100.0).into(),
                },
                KeyValueEntry {
                    key: "DebitPartyAffectedAccountBalance".to_string(),
                    value: format!(
                        "Working Account|KES|{:.2}|{:.2}|0.00|0.00",
                        available_balance, available_balance
                    )
                    .into(),
                },
                KeyValueEntry {
                    key: "TransCompletedTime".to_string(),
                    value: completed_time.into(),
                },
                KeyValueEntry {
                    key: "DebitPartyCharges".to_string(),
                    value: format!("{:.2}", details.fee as f64 / 100.0).into(),
                },
                KeyValueEntry {
                    key: "ReceiverPartyPublicName".to_string(),
                    value: format!(
                        "{} - {}",
                        details.recipient_short_code, details.recipient_name
                    )
                    .into(),
                },
                KeyValueEntry {
                    key: "Currency".to_string(),
                    value: "KES".into(),
                },
                KeyValueEntry {
                    key: "InitiatorAccountCurrentBalance".to_string(),
                    value: balance_string.into(),
                },
            ],
        })
    } else {
        None
    };

    B2BCallbackResponse {
        result: CallbackResult {
            result_type: 0,
            result_code: code.code().to_string(),
            result_desc: code.to_string(),
            originator_conversation_id: details.ids.originator_conversation_id.clone(),
            conversation_id: details.ids.conversation_id.clone(),
            transaction_id: transaction_id.to_string(),
            result_parameters,
            reference_data: ReferenceData {
                reference_item: vec![
                    KeyValueEntry {
                        key: "BillReferenceNumber".to_string(),
                        value: details
                            .account_reference
                            .unwrap_or_default()
                            .to_string()
                            .into(),
                    },
                    KeyValueEntry {
                        key: "QueueTimeoutURL".to_string(),
                        value: details.queue_time_out_url.to_string().into(),
                    },
                ],
            },
        },
    }
}

impl B2B {
    pub(crate) fn create_response(
        &self,
        code: &B2BResultCodes,
        transaction_id: &str,
        fee: i64,
    ) -> B2BCallbackResponse {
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
                account_reference: self.account_reference.as_deref(),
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
            "CommandID": "BusinessPayBill",
            "SenderIdentifierType": "4",
            "RecieverIdentifierType": "4",
            "Amount": "100.00",
            "PartyA": "600000",
            "PartyB": "600001",
            "AccountReference": "INV-001",
            "Requester": "254700000000",
            "Remarks": "B2B payment",
            "QueueTimeOutURL": "http://127.0.0.1/queue",
            "ResultURL": "http://127.0.0.1/result",
            "Occassion": "Invoice payment"
        })
    }

    #[test]
    fn request_uses_exact_documented_wire_names() {
        let request: B2BRequest = serde_json::from_value(sample_request()).unwrap();
        let serialized = serde_json::to_value(&request).unwrap();

        assert_eq!(serialized["CommandID"], "BusinessPayBill");
        assert_eq!(serialized["SenderIdentifierType"], "4");
        assert_eq!(serialized["RecieverIdentifierType"], "4");
        assert!(serialized.get("ReceiverIdentifierType").is_none());
        assert_eq!(serialized["Occassion"], "Invoice payment");
        assert!(serialized.get("Occasion").is_none());
    }

    #[test]
    fn request_rejects_corrected_receiver_identifier_alias() {
        let mut value = sample_request();
        let object = value.as_object_mut().unwrap();
        object.remove("RecieverIdentifierType");
        object.insert("ReceiverIdentifierType".to_string(), json!("4"));

        let error = serde_json::from_value::<B2BRequest>(value).unwrap_err();

        assert!(error.to_string().contains("RecieverIdentifierType"));
    }

    #[test]
    fn request_does_not_alias_occasion_to_occassion() {
        let mut value = sample_request();
        let object = value.as_object_mut().unwrap();
        object.remove("Occassion");
        object.insert("Occasion".to_string(), json!("Invoice payment"));

        let request: B2BRequest = serde_json::from_value(value).unwrap();

        assert_eq!(request.occassion, None);
    }

    #[test]
    fn command_ids_use_exact_documented_values() {
        for (command_id, expected) in [
            (CommandID::BusinessPayBill, "BusinessPayBill"),
            (CommandID::BusinessBuyGoods, "BusinessBuyGoods"),
            (CommandID::BusinessPayToBulk, "BusinessPayToBulk"),
        ] {
            assert_eq!(serde_json::to_value(command_id).unwrap(), expected);
        }

        let error = serde_json::from_value::<CommandID>(json!("BusinessPayToBullk")).unwrap_err();
        assert!(error.to_string().contains("BusinessPayToBullk"));
    }
}
