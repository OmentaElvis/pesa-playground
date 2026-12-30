use schemars::JsonSchema;
use std::time::Duration;

use anyhow::Context;
use base64::{Engine, engine::general_purpose};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::accounts::{
    paybill_accounts::PaybillAccount, till_accounts::TillAccount, user_profiles::User,
    utility_accounts::UtilityAccount,
};
use crate::server::api::stkpush::ui::{PendingStkPrompt, UserResponse};
use crate::server::{
    ApiError, ApiState, MpesaError,
    api::{
        auth::INVALID_CREDENTIALS,
        stkpush::{
            CallbackItem, StkCallback, StkCallbackBody, StkCallbackBodyWrapper, StkPushRequest,
            StkPushResponse, StkPushResultCode, TransactionType as StkTransactionType,
            generate_checkout_request_id, generate_merchant_request_id,
            storage::{CreateStkPushRequest, StkPushRequestRecord},
        },
    },
    async_handler::{IntoCallbackPayload, PpgAsyncRequest},
};
use crate::transaction_jobs::task::TransferConfig;
use crate::utils::identifiers::Identifiers;
use crate::{
    api_keys::ApiKey,
    business::Business,
    events::DomainEventDispatcher,
    projects::Project,
    transactions::{TransactionEngineError, TransactionNote, TransactionType},
};

pub struct Stkpush {
    pub business: Business,
    pub user: User,
    pub project: Project,
    pub utility_account: UtilityAccount,
    pub amount: i64,
    pub notes: TransactionNote,
    pub callback_url: String,
    pub merchant_id: String,
    pub checkout_id: String,
    pub transaction_type: TransactionType,
    pub identifiers: Identifiers,
}

#[derive(Deserialize, Serialize, Debug, Clone, JsonSchema)]
pub struct StkpushEvent {
    pub checkout_id: String,
    pub project: Project,
    pub user: User,
    pub business_name: String,
    pub amount: f64,
}

impl IntoCallbackPayload<Stkpush, StkCallbackBodyWrapper> for StkPushResultCode {
    fn get_payload(&self, ctx: &Stkpush) -> StkCallbackBodyWrapper {
        let message = self.to_string();
        let code = self.code();

        StkCallbackBodyWrapper {
            body: StkCallbackBody {
                callback: StkCallback {
                    merchant_request_id: ctx.merchant_id.clone(),
                    checkout_request_id: ctx.checkout_id.clone(),
                    result_code: code,
                    result_desc: message,
                    metadata: None,
                },
            },
        }
    }
}

impl PpgAsyncRequest for Stkpush {
    type RequestData = StkPushRequest;
    type SyncResponseData = StkPushResponse;
    type CallbackPayload = StkCallbackBodyWrapper;
    type Error = StkPushResultCode;

    fn api_name() -> &'static str {
        "stkpush"
    }

    fn request_type() -> crate::request_lifecycle::RequestType {
        crate::request_lifecycle::RequestType::StkPush
    }

    fn callback_type() -> crate::callbacks::CallbackType {
        crate::callbacks::CallbackType::StkPush
    }

    async fn init(
        state: &ApiState,
        req: Self::RequestData,
        ids: &Identifiers,
        api_key: ApiKey,
    ) -> Result<(Self::SyncResponseData, Self), ApiError> {
        let passkey = api_key.passkey;
        let timestamp = req.timestamp;

        let (business_id, notes) = match req.transaction_type {
            StkTransactionType::CustomerBuyGoodsOnline => {
                let till = match TillAccount::get_by_till_number(
                    &state.context.db,
                    req.party_b.parse().unwrap_or_default(),
                )
                .await
                {
                    Ok(Some(till)) => till,
                    Ok(None) => {
                        return Err(ApiError::new(
                            MpesaError::InvalidShortcode,
                            "Invalid Till Number",
                        ));
                    }
                    Err(err) => {
                        return Err(ApiError::new(MpesaError::InternalError, err.to_string()));
                    }
                };
                (
                    till.business_id,
                    TransactionNote::TillPayment {
                        till_number: till.till_number,
                    },
                )
            }
            StkTransactionType::CustomerPayBillOnline => {
                let paybill = match PaybillAccount::get_by_paybill_number(
                    &state.context.db,
                    req.party_b.parse().unwrap_or_default(),
                )
                .await
                {
                    Ok(Some(paybill)) => paybill,
                    Ok(None) => {
                        return Err(ApiError::new(
                            MpesaError::InvalidShortcode,
                            "Invalid Paybill Number",
                        ));
                    }
                    Err(err) => {
                        return Err(ApiError::new(MpesaError::InternalError, err.to_string()));
                    }
                };

                (
                    paybill.business_id,
                    TransactionNote::PaybillPayment {
                        paybill_number: paybill.paybill_number,
                        bill_ref_number: req.account_reference,
                    },
                )
            }
        };

        let business = match Business::get_by_id(&state.context.db, business_id).await {
            Ok(Some(business)) => business,
            Ok(None) => {
                return Err(ApiError::new(
                    MpesaError::InvalidShortcode,
                    "Invalid business shortcode.",
                ));
            }
            Err(err) => {
                return Err(ApiError::new(MpesaError::InternalError, err.to_string()));
            }
        };

        let utility_account =
            match UtilityAccount::find_by_business_id(&state.context.db, business_id).await {
                Ok(Some(account)) => account,
                Ok(None) => {
                    return Err(ApiError::new(
                        crate::server::MpesaError::InternalError,
                        format!("Failed to read acount for business {}", business_id),
                    ));
                }
                Err(err) => {
                    return Err(ApiError::new(
                        crate::server::MpesaError::InternalError,
                        err.to_string(),
                    ));
                }
            };

        let short_code = business.short_code.clone();

        let password =
            general_purpose::STANDARD.encode(format!("{}{}{}", short_code, passkey, timestamp));

        if !password.eq(&req.password) {
            return Err(ApiError::new(
                MpesaError::InvalidCredentials,
                "Invalid password",
            ));
        }

        let amount = req.amount.parse::<f64>().map_err(|err| {
            ApiError::new(
                crate::server::MpesaError::InternalError,
                format!(
                    "Failed to parse amount as number: {}, you provided: {} ",
                    err, req.amount
                ),
            )
        })?;

        let user = match User::get_user_by_phone(&state.context.db, &req.phone_number)
            .await
            .map_err(|err| {
                ApiError::new(
                    crate::server::MpesaError::InternalError,
                    format!("An error occured while trying to get user: {}", err),
                )
            })? {
            Some(user) => user,
            None => {
                return Err(ApiError::new(
                    MpesaError::InvalidPhoneNumber,
                    "Invalid phone number",
                ));
            }
        };

        let project = match Project::get_by_id(&state.context.db, state.project_id).await {
            Ok(Some(project)) => project,
            Ok(None) => {
                return Err(ApiError::new(
                    crate::server::MpesaError::InvalidCredentials,
                    INVALID_CREDENTIALS,
                ));
            }
            Err(err) => {
                return Err(ApiError::new(
                    crate::server::MpesaError::InternalError,
                    err.to_string(),
                ));
            }
        };

        let amount = (amount * 100.0).round() as i64;
        let merchant_id = generate_merchant_request_id();
        let checkout_id = generate_checkout_request_id();

        StkPushRequestRecord::create(
            &state.context.db,
            CreateStkPushRequest {
                checkout_request_id: &checkout_id,
                merchant_request_id: &merchant_id,
                business_id: business.id,
                project_id: state.project_id,
                user_id: user.account_id,
                amount,
            },
        )
        .await
        .map_err(|error| {
            ApiError::new(
                MpesaError::InternalError,
                format!("Failed to store STK push request: {}", error),
            )
        })?;

        if ids.is_tracked {
            let manager = &state.context.request_lifecycle_manager;
            if let Err(error) = manager
                .add_external_id(&ids.request_id, "checkout_request_id", &checkout_id)
                .await
            {
                tracing::error!("Failed to store STK checkout request id: {}", error);
            }
            if let Err(error) = manager
                .add_external_id(&ids.request_id, "merchant_request_id", &merchant_id)
                .await
            {
                tracing::error!("Failed to store STK merchant request id: {}", error);
            }
        }

        Ok((
            StkPushResponse {
                merchant_request_id: merchant_id.clone(),
                checkout_request_id: checkout_id.clone(),
                response_code: 0,
                response_description: String::from(
                    "The service request has been accepted successfully.",
                ),
                customer_message: String::from("Success"),
            },
            Self {
                business,
                user,
                utility_account,
                amount,
                notes,
                callback_url: req.call_back_u_r_l,
                merchant_id,
                checkout_id,
                project,
                identifiers: ids.clone(),
                transaction_type: match req.transaction_type {
                    StkTransactionType::CustomerPayBillOnline => TransactionType::Paybill,
                    StkTransactionType::CustomerBuyGoodsOnline => TransactionType::BuyGoods,
                },
            },
        ))
    }

    async fn execute(&mut self, state: &ApiState) -> Result<Self::CallbackPayload, Self::Error> {
        let checkout_id = &self.checkout_id;
        let user = &self.user;
        let project = &self.project;

        match project.simulation_mode {
            crate::projects::SimulationMode::AlwaysSuccess => {
                return self
                    .complete(
                        state,
                        StkPushResultCode::Success,
                        Some(self.identifiers.transaction_id.clone()),
                    )
                    .await;
            }
            crate::projects::SimulationMode::AlwaysFail => {
                let status = StkPushResultCode::random_failure();
                return self.complete(state, status, None).await;
            }
            crate::projects::SimulationMode::Random => {
                let status = StkPushResultCode::random();
                let receipt = (status.code() == 0).then(|| self.identifiers.transaction_id.clone());
                return self.complete(state, status, receipt).await;
            }
            // next section is realistic
            crate::projects::SimulationMode::Realistic => {}
        }

        if user.disabled {
            return self
                .complete(state, StkPushResultCode::DSTimeout, None)
                .await;
        }

        let prompt = PendingStkPrompt {
            checkout_id: self.checkout_id.clone(),
            project_id: project.id,
            user_phone: user.phone.clone(),
            business_name: self.business.name.clone(),
            amount: self.amount as f64 / 100.0,
            requested_at: Utc::now(),
        };

        let global_settings = state.context.settings.get().await;
        let prompt_settings = self.project.effective_stk_prompt(&global_settings);
        let rx = match state
            .context
            .stk_prompts
            .try_register(prompt, prompt_settings.clone())
        {
            Ok(rx) => rx,
            Err(_) => {
                // another task is handling the user, stop moving too fast
                return self
                    .complete(state, StkPushResultCode::UnableToObtainSubscriberLock, None)
                    .await;
            }
        };

        let event = StkpushEvent {
            checkout_id: checkout_id.to_string(),
            project: project.clone(),
            user: user.clone(),
            business_name: self.business.name.clone(),
            amount: self.amount as f64 / 100.0,
        };

        if state
            .context
            .events
            .emit(&crate::events::AppEvent::StkPushRequested(event))
            .is_err()
        {
            state.context.stk_prompts.remove(checkout_id);
            return self
                .complete(state, StkPushResultCode::ErrorSendingPushRequest, None)
                .await;
        }

        let broker_timeout = Duration::from_secs(prompt_settings.timeout_secs as u64);
        let status = match tokio::time::timeout(broker_timeout, rx).await {
            Ok(Ok(value)) => match value {
                UserResponse::Accepted { pin } => {
                    if pin.eq(&user.pin) {
                        match state
                            .context
                            .transfer(TransferConfig {
                                identifiers: self.identifiers.clone(),
                                delay: Duration::ZERO,
                                source: Some(user.account_id),
                                destination: self.utility_account.account_id,
                                amount: self.amount,
                                txn_type: self.transaction_type.clone(),
                                notes: Some(self.notes.clone()),
                            })
                            .await
                            .context("Failed to schedule transaction")?
                        {
                            Ok((transaction, events)) => {
                                DomainEventDispatcher::dispatch_events(&state.context, events)?;

                                // should be the same id
                                assert_eq!(transaction.id, self.identifiers.transaction_id);

                                return self
                                    .complete(
                                        state,
                                        StkPushResultCode::Success,
                                        Some(self.identifiers.transaction_id.clone()),
                                    )
                                    .await;
                            }
                            Err(err) => match err {
                                TransactionEngineError::InsufficientFunds => {
                                    StkPushResultCode::InsufficientBalance
                                }
                                TransactionEngineError::Database(err) => {
                                    tracing::error!(target: "stkpush", "Transaction engine db error: {err}");
                                    StkPushResultCode::SystemError
                                }
                                TransactionEngineError::AccountNotFound(_) => {
                                    StkPushResultCode::DSTimeout
                                }
                                _ => StkPushResultCode::SystemError,
                            },
                        }
                    } else {
                        StkPushResultCode::InitiatorInformationInvalid
                    }
                }
                UserResponse::Offline => StkPushResultCode::DSTimeout,
                UserResponse::Timeout => StkPushResultCode::NoResponseFromUser,
                UserResponse::Cancelled => StkPushResultCode::RequestCancelledByUser,
                UserResponse::Failed(_) => StkPushResultCode::ErrorSendingPushRequest1037,
            },
            Ok(Err(_)) => StkPushResultCode::SystemError,
            Err(_) => {
                let _ = state
                    .context
                    .stk_prompts
                    .resolve(checkout_id, UserResponse::Timeout);
                StkPushResultCode::NoResponseFromUser
            }
        };
        state.context.stk_prompts.remove(checkout_id);

        let receipt = (status.code() == 0).then(|| self.identifiers.transaction_id.clone());
        self.complete(state, status, receipt).await
    }

    fn get_originator_id(&self) -> &str {
        &self.checkout_id
    }
    fn get_callback_url(&self) -> Option<&str> {
        Some(&self.callback_url)
    }
}

impl Stkpush {
    async fn complete(
        &self,
        state: &ApiState,
        result_code: StkPushResultCode,
        receipt: Option<String>,
    ) -> Result<StkCallbackBodyWrapper, StkPushResultCode> {
        if let Err(error) = StkPushRequestRecord::update_result(
            &state.context.db,
            &self.checkout_id,
            result_code.code(),
            &result_code.to_string(),
            receipt.as_deref(),
        )
        .await
        {
            tracing::error!(
                "Failed to update STK push query state for {}: {}",
                self.checkout_id,
                error
            );
        }

        Ok(self.create_body(result_code, receipt.as_deref()))
    }

    pub fn create_body(
        &self,
        result_code: StkPushResultCode,
        receipt: Option<&str>,
    ) -> StkCallbackBodyWrapper {
        let metadata = receipt.map(|receipt| super::CallbackMetadata {
            item: vec![
                CallbackItem {
                    name: "Amount".to_string(),
                    value: json!(self.amount as f64 / 100.0),
                },
                CallbackItem {
                    name: "MpesaReceiptNumber".to_string(),
                    value: receipt.into(),
                },
                CallbackItem {
                    name: "TransactionDate".to_string(),
                    value: Utc::now().format("%Y%m%d%H%M%S").to_string().into(),
                },
                CallbackItem {
                    name: "PhoneNumber".to_string(),
                    value: self.user.phone.to_string().into(),
                },
            ],
        });

        StkCallbackBodyWrapper {
            body: StkCallbackBody {
                callback: StkCallback {
                    merchant_request_id: self.merchant_id.clone(),
                    checkout_request_id: self.checkout_id.clone(),
                    result_code: result_code.code(),
                    result_desc: result_code.to_string(),
                    metadata,
                },
            },
        }
    }
}
