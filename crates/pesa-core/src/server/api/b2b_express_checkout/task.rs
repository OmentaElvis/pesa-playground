use std::time::Duration;

use chrono::Utc;

use crate::{
    accounts::{
        mmf_accounts::MmfAccount, paybill_accounts::PaybillAccount, till_accounts::TillAccount,
        utility_accounts::UtilityAccount,
    },
    business::Business,
    business_operators::BusinessOperator,
    events::DomainEventDispatcher,
    projects::Project,
    server::{
        ApiError, ApiState, MpesaError,
        api::{
            auth::INVALID_CREDENTIALS,
            b2b_express_checkout::{
                B2bExpressCheckoutCallback, B2bExpressCheckoutRequest, B2bExpressCheckoutResponse,
                B2bExpressResultCode,
            },
        },
        async_handler::PpgAsyncRequest,
    },
    transaction_jobs::task::TransferConfig,
    transactions::{TransactionEngineError, TransactionNote, TransactionType},
    utils::identifiers::Identifiers,
};

use super::ui::{B2bExpressPromptResponse, PendingB2bExpressPrompt};

pub struct B2bExpressCheckout {
    pub ids: Identifiers,
    pub callback_url: String,
    pub sender_business: Business,
    pub sender_mmf: MmfAccount,
    pub sender_till: TillAccount,
    pub recipient_business: Business,
    pub recipient_utility: UtilityAccount,
    pub amount: i64,
    pub amount_text: String,
    pub payment_ref: String,
    pub partner_name: String,
    pub request_ref_id: String,
    pub project: Project,
}

impl PpgAsyncRequest for B2bExpressCheckout {
    type RequestData = B2bExpressCheckoutRequest;
    type SyncResponseData = B2bExpressCheckoutResponse;
    type CallbackPayload = B2bExpressCheckoutCallback;
    type Error = B2bExpressResultCode;

    fn api_name() -> &'static str {
        "b2b_express_checkout"
    }

    fn request_type() -> crate::request_lifecycle::RequestType {
        crate::request_lifecycle::RequestType::B2bExpressCheckout
    }

    fn callback_type() -> crate::callbacks::CallbackType {
        crate::callbacks::CallbackType::B2bExpressCheckout
    }

    async fn init(
        state: &ApiState,
        req: Self::RequestData,
        ids: &Identifiers,
        _api_key: crate::api_keys::ApiKey,
    ) -> Result<(Self::SyncResponseData, Self), crate::server::ApiError> {
        validate_required(&req)?;
        let amount = parse_amount(&req.amount)?;

        let primary_till_number: u32 = req.primary_short_code.parse().map_err(|_| {
            ApiError::new(MpesaError::InvalidShortcode, "Invalid primary till number")
        })?;
        let sender_till = TillAccount::get_by_till_number(&state.context.db, primary_till_number)
            .await
            .map_err(|error| {
                ApiError::new(
                    MpesaError::InternalError,
                    format!("An internal error occurred: {}", error),
                )
            })?
            .ok_or_else(|| {
                ApiError::new(MpesaError::InvalidShortcode, "Invalid primary till number")
            })?;

        let sender_business = Business::get_by_id(&state.context.db, sender_till.business_id)
            .await
            .map_err(|error| {
                ApiError::new(
                    MpesaError::InternalError,
                    format!("An internal error occurred: {}", error),
                )
            })?
            .ok_or_else(|| {
                ApiError::new(MpesaError::InvalidShortcode, "Sender business not found")
            })?;
        let sender_mmf = MmfAccount::find_by_business_id(&state.context.db, sender_business.id)
            .await
            .map_err(|error| {
                ApiError::new(
                    MpesaError::InternalError,
                    format!("An internal error occurred: {}", error),
                )
            })?
            .ok_or_else(|| {
                ApiError::new(MpesaError::InternalError, "Failed to load mmf account")
            })?;

        let receiver_paybill_number: u32 = req.receiver_short_code.parse().map_err(|_| {
            ApiError::new(
                MpesaError::InvalidShortcode,
                "Invalid receiver paybill number",
            )
        })?;
        let receiver_paybill =
            PaybillAccount::get_by_paybill_number(&state.context.db, receiver_paybill_number)
                .await
                .map_err(|error| {
                    ApiError::new(
                        MpesaError::InternalError,
                        format!("An internal error occurred: {}", error),
                    )
                })?
                .ok_or_else(|| {
                    ApiError::new(
                        MpesaError::InvalidShortcode,
                        "Invalid receiver paybill number",
                    )
                })?;

        let recipient_business =
            Business::get_by_id(&state.context.db, receiver_paybill.business_id)
                .await
                .map_err(|error| {
                    ApiError::new(
                        MpesaError::InternalError,
                        format!("An internal error occurred: {}", error),
                    )
                })?
                .ok_or_else(|| {
                    ApiError::new(MpesaError::InvalidShortcode, "Receiver business not found")
                })?;
        let recipient_utility =
            UtilityAccount::find_by_business_id(&state.context.db, recipient_business.id)
                .await
                .map_err(|error| {
                    ApiError::new(
                        MpesaError::InternalError,
                        format!("An internal error occurred: {}", error),
                    )
                })?
                .ok_or_else(|| {
                    ApiError::new(
                        MpesaError::InternalError,
                        "Failed to load receiver utility account",
                    )
                })?;

        if sender_business.id == recipient_business.id {
            return Err(ApiError::new(
                MpesaError::InvalidShortcode,
                "primaryShortCode and receiverShortCode must be different businesses",
            ));
        }

        let project = match Project::get_by_id(&state.context.db, state.project_id).await {
            Ok(Some(project)) => project,
            Ok(None) => {
                return Err(ApiError::new(
                    MpesaError::InvalidCredentials,
                    INVALID_CREDENTIALS,
                ));
            }
            Err(err) => {
                return Err(ApiError::new(MpesaError::InternalError, err.to_string()));
            }
        };

        if ids.is_tracked {
            if let Err(error) = state
                .context
                .request_lifecycle_manager
                .add_external_id(&ids.request_id, "request_ref_id", &req.request_ref_id)
                .await
            {
                tracing::error!(
                    "Failed to store B2B Express request reference id: {}",
                    error
                );
            }
        }

        Ok((
            B2bExpressCheckoutResponse {
                code: "0".to_string(),
                status: "USSD Initiated Successfully".to_string(),
            },
            Self {
                ids: ids.clone(),
                callback_url: req.callback_url,
                sender_business,
                sender_mmf,
                sender_till,
                recipient_business,
                recipient_utility,
                amount,
                amount_text: req.amount,
                payment_ref: req.payment_ref,
                partner_name: req.partner_name,
                request_ref_id: req.request_ref_id,
                project,
            },
        ))
    }

    async fn execute(
        &mut self,
        state: &crate::server::ApiState,
    ) -> Result<Self::CallbackPayload, Self::Error> {
        let prompt = PendingB2bExpressPrompt {
            request_ref_id: self.request_ref_id.clone(),
            project_id: self.project.id,
            merchant_business_id: self.sender_business.id,
            merchant_business_name: self.sender_business.name.clone(),
            merchant_till_number: self.sender_till.till_number.to_string(),
            vendor_name: self.partner_name.clone(),
            vendor_paybill_number: self.recipient_business.short_code.clone(),
            amount: self.amount as f64 / 100.0,
            payment_reference: self.payment_ref.clone(),
            requested_at: Utc::now(),
        };

        let global_settings = state.context.settings.get().await;
        let prompt_settings = self.project.effective_b2b_express_prompt(&global_settings);
        let rx = match state
            .context
            .b2b_express_prompts
            .try_register(prompt.clone(), prompt_settings.clone())
        {
            Ok(rx) => rx,
            Err(error) => return Err(B2bExpressResultCode::Internal(error)),
        };

        if state
            .context
            .events
            .emit(&crate::events::AppEvent::B2bExpressPromptRequested(prompt))
            .is_err()
        {
            state
                .context
                .b2b_express_prompts
                .remove(&self.request_ref_id);
            return Err(B2bExpressResultCode::Internal(anyhow::anyhow!(
                "Failed to emit B2B Express Checkout prompt event"
            )));
        }

        let broker_timeout = Duration::from_secs(prompt_settings.timeout_secs as u64);
        let result_code = match tokio::time::timeout(broker_timeout, rx).await {
            Ok(Ok(response)) => match response {
                B2bExpressPromptResponse::Accepted { operator_id, pin } => {
                    let operator = BusinessOperator::find_by_business(
                        &state.context.db,
                        operator_id,
                        self.sender_business.id,
                    )
                    .await
                    .map_err(|error| {
                        B2bExpressResultCode::Internal(anyhow::anyhow!(
                            "Failed to load business operator: {}",
                            error
                        ))
                    })?;

                    match operator {
                        Some(operator) if operator.password == pin => {
                            self.perform_transfer(state).await?
                        }
                        _ => B2bExpressResultCode::InvalidOperatorCredentials,
                    }
                }
                B2bExpressPromptResponse::Cancelled => B2bExpressResultCode::Cancelled,
                // TODO(live-daraja): Confirm the B2B Express Checkout timeout
                // result code. The sandbox uses the documented USSD exception
                // result code as a fallback.
                B2bExpressPromptResponse::Timeout | B2bExpressPromptResponse::UssdException => {
                    B2bExpressResultCode::UssdException
                }
                B2bExpressPromptResponse::MissingNominatedNumber => {
                    B2bExpressResultCode::MissingNominatedNumber
                }
                B2bExpressPromptResponse::MerchantKycFail => B2bExpressResultCode::MerchantKycFail,
                B2bExpressPromptResponse::NetworkError => B2bExpressResultCode::NetworkError,
            },
            Ok(Err(_)) => B2bExpressResultCode::Internal(anyhow::anyhow!(
                "B2B Express Checkout prompt channel closed"
            )),
            Err(_) => {
                let _ = state
                    .context
                    .b2b_express_prompts
                    .resolve(&self.request_ref_id, B2bExpressPromptResponse::Timeout);
                B2bExpressResultCode::UssdException
            }
        };
        state
            .context
            .b2b_express_prompts
            .remove(&self.request_ref_id);

        let transaction_id = if matches!(result_code, B2bExpressResultCode::Success) {
            Some(self.ids.transaction_id.clone())
        } else {
            None
        };

        Ok(self.create_response(&result_code, transaction_id.as_deref()))
    }

    fn get_callback_url(&self) -> Option<&str> {
        Some(&self.callback_url)
    }

    fn get_originator_id(&self) -> &str {
        &self.request_ref_id
    }

    fn get_transaction_id(payload: &Self::CallbackPayload) -> Option<String> {
        payload.transaction_id.clone()
    }
}

impl B2bExpressCheckout {
    async fn perform_transfer(
        &mut self,
        state: &ApiState,
    ) -> Result<B2bExpressResultCode, B2bExpressResultCode> {
        let db = &state.context.db;
        let global_settings = state.context.settings.get().await;
        let txn_delay = self.project.effective_txn_delay(&global_settings);
        let transfer_result = state
            .context
            .transfer(TransferConfig {
                identifiers: self.ids.clone(),
                delay: Duration::from_secs(txn_delay as u64),
                source: Some(self.sender_mmf.account_id),
                destination: self.recipient_utility.account_id,
                amount: self.amount,
                txn_type: TransactionType::B2bExpressCheckout,
                notes: Some(TransactionNote::B2bExpressCheckout {
                    partner_name: self.partner_name.clone(),
                    payment_reference: self.payment_ref.clone(),
                    sender_short_code: self.sender_business.short_code.clone(),
                    receiver_short_code: self.recipient_business.short_code.clone(),
                    request_ref_id: self.request_ref_id.clone(),
                }),
            })
            .await
            .map_err(|error| B2bExpressResultCode::Internal(error.into()))?;

        let (transaction, events) = match transfer_result {
            Ok(result) => result,
            Err(TransactionEngineError::InsufficientFunds) => {
                return Ok(B2bExpressResultCode::InsufficientBalance);
            }
            Err(TransactionEngineError::AccountDisabled(_)) => {
                return Ok(B2bExpressResultCode::MerchantKycFail);
            }
            Err(error) => {
                return Err(B2bExpressResultCode::Internal(anyhow::anyhow!("{}", error)));
            }
        };

        assert_eq!(transaction.id, self.ids.transaction_id);

        // TODO(b2b-express-charges): Confirm live B2B Express Checkout charge
        // accounting. The sandbox follows the B2B initiating-party convention
        // and records the fee against the paying business charges_amount.
        self.sender_business =
            Business::increment_charges_amount(db, self.sender_business.id, -transaction.fee)
                .await
                .map_err(|error| B2bExpressResultCode::Internal(error.into()))?;

        DomainEventDispatcher::dispatch_events(&state.context, events)
            .map_err(|error| B2bExpressResultCode::Internal(error))?;

        Ok(B2bExpressResultCode::Success)
    }
}

fn validate_required(req: &B2bExpressCheckoutRequest) -> Result<(), ApiError> {
    for (field, value) in [
        ("primaryShortCode", req.primary_short_code.as_str()),
        ("receiverShortCode", req.receiver_short_code.as_str()),
        ("amount", req.amount.as_str()),
        ("paymentRef", req.payment_ref.as_str()),
        ("callbackUrl", req.callback_url.as_str()),
        ("partnerName", req.partner_name.as_str()),
        ("RequestRefID", req.request_ref_id.as_str()),
    ] {
        if value.trim().is_empty() {
            return Err(ApiError::new(
                MpesaError::MissingRequiredParameter,
                format!("{} is required", field),
            ));
        }
    }
    Ok(())
}

fn parse_amount(amount: &str) -> Result<i64, ApiError> {
    let parsed: f64 = amount
        .parse()
        .map_err(|_| ApiError::new(MpesaError::InvalidAmount, "Invalid Amount"))?;
    if !parsed.is_finite() || parsed <= 0.0 {
        return Err(ApiError::new(
            MpesaError::InvalidAmount,
            "Amount must be greater than 0.",
        ));
    }
    Ok((parsed * 100.0).round() as i64)
}
