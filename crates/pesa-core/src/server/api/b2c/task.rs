use std::time::Duration;

use anyhow::Context;
use chrono::Local;

use crate::{
    accounts::{mmf_accounts::MmfAccount, user_profiles::User, utility_accounts::UtilityAccount},
    business::Business,
    events::DomainEventDispatcher,
    projects::Project,
    server::{
        ApiError, MpesaError,
        api::{
            auth::INVALID_CREDENTIALS,
            b2c::{
                B2CCallbackResponse, B2CRequest, B2CRequestResponse, B2CResultCodes,
                CallbackResult, CommandID, KeyValueEntry, ReferenceData, ResultParameters,
            },
            initiator,
        },
        async_handler::PpgAsyncRequest,
    },
    transaction_jobs::task::TransferConfig,
    transactions::{TransactionNote, TransactionType},
    utils::identifiers::Identifiers,
};

pub struct B2C {
    pub ids: Identifiers,
    pub result_url: String,
    pub business: Business,
    pub utility_account: UtilityAccount,
    pub mmf_account: MmfAccount,
    pub amount: i64,
    pub user: User,
    pub project: Project,
    pub command_id: CommandID,
}

impl PpgAsyncRequest for B2C {
    type RequestData = B2CRequest;
    type SyncResponseData = B2CRequestResponse;
    type CallbackPayload = B2CCallbackResponse;
    type Error = B2CResultCodes;

    fn api_name() -> &'static str {
        "b2c"
    }

    fn request_type() -> crate::request_lifecycle::RequestType {
        crate::request_lifecycle::RequestType::B2cPayment
    }

    fn callback_type() -> crate::callbacks::CallbackType {
        crate::callbacks::CallbackType::B2cResult
    }

    async fn init(
        state: &crate::server::ApiState,
        req: Self::RequestData,
        ids: &Identifiers,
        _api_key: crate::api_keys::ApiKey,
    ) -> Result<(Self::SyncResponseData, Self), crate::server::ApiError>
    where
        Self: Sized,
    {
        // FIXME - not entirely sure if b2c amount expects a string or just a normal number. So we have to do some parsing here.
        let amount: f64 = req.amount.parse().map_err(|error| {
            ApiError::new(
                crate::server::MpesaError::InternalError,
                format!(
                    "Failed to parse amount: {}, value passed: {}",
                    error, req.amount
                ),
            )
        })?;
        let business =
            initiator::find_business_by_short_code(state, &req.party_a, "Shortcode not found")
                .await?;

        let utility_account = UtilityAccount::find_by_business_id(&state.context.db, business.id)
            .await
            .map_err(|error| {
                ApiError::new(
                    crate::server::MpesaError::InternalError,
                    format!("An internal error occured: {}", error),
                )
            })?
            .ok_or(ApiError::new(
                crate::server::MpesaError::InternalError,
                "Failed to load utility account",
            ))?;

        let mmf_account = MmfAccount::find_by_business_id(&state.context.db, business.id)
            .await
            .map_err(|error| {
                ApiError::new(
                    crate::server::MpesaError::InternalError,
                    format!("An internal error occured: {}", error),
                )
            })?
            .ok_or(ApiError::new(
                crate::server::MpesaError::InternalError,
                "Failed to load mmf account",
            ))?;

        initiator::validate_initiator(
            state,
            business.id,
            &req.initiator_name,
            &req.security_credential,
        )
        .await?;

        let user = match User::get_user_by_phone(&state.context.db, &req.party_b)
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

        if ids.is_tracked {
            if let Err(error) = state
                .context
                .request_lifecycle_manager
                .add_external_id(
                    &ids.request_id,
                    "originator_conversation_id",
                    &req.originator_conversation_id,
                )
                .await
            {
                tracing::error!("Failed to store B2C originator conversation id: {}", error);
            }
        }

        Ok((
            B2CRequestResponse {
                conversation_id: ids.conversation_id.to_string(),
                originator_conversation_id: req.originator_conversation_id.clone(),
                response_code: B2CResultCodes::Success.code().to_string(),
                response_description: B2CResultCodes::Success.to_string(),
            },
            Self {
                ids: Identifiers {
                    originator_conversation_id: req.originator_conversation_id.to_string(),
                    ..ids.clone()
                },
                result_url: req.result_url,
                amount: (amount * 100.0) as i64,
                business,
                utility_account,
                mmf_account,
                user,
                project,
                command_id: req.command_id,
            },
        ))
    }

    async fn execute(
        &mut self,
        state: &crate::server::ApiState,
    ) -> Result<Self::CallbackPayload, Self::Error> {
        let db = &state.context.db;

        // check if we have enough funds
        if (self.utility_account.balance - self.amount) < 0 {
            return Ok(self.create_response(
                B2CResultCodes::InsufficientBalance,
                &self.ids.transaction_id,
            ));
        }

        let global_settings = state.context.settings.get().await;
        let txn_delay = self.project.effective_txn_delay(&global_settings);
        let (transaction, events) = state
            .context
            .transfer(TransferConfig {
                identifiers: self.ids.clone(),
                delay: Duration::from_secs(txn_delay as u64),
                source: Some(self.utility_account.account_id),
                destination: self.user.account_id,
                amount: self.amount,
                txn_type: TransactionType::Disbursment,
                notes: Some(TransactionNote::Disbursment {
                    kind: self.command_id.clone(),
                }),
            })
            .await
            .context("Failed to initiate transaction")?
            .context("Failed to transfer funds")?;

        assert_eq!(transaction.id, self.ids.transaction_id);

        self.business = Business::increment_charges_amount(db, self.business.id, -transaction.fee)
            .await
            .context("Failed to increment business charges")?;

        if let Some(utility_account) =
            UtilityAccount::find_by_id(db, self.utility_account.account_id)
                .await
                .context("Failed to fetch business utility account")?
        {
            self.utility_account = utility_account;
        }

        DomainEventDispatcher::dispatch_events(&state.context, events)
            .context("Failed to emit events ")?;

        Ok(self.create_response(B2CResultCodes::Success, &self.ids.transaction_id))
    }

    fn get_callback_url(&self) -> Option<&str> {
        Some(&self.result_url)
    }

    fn get_originator_id(&self) -> &str {
        &self.ids.originator_conversation_id
    }
}

impl B2C {
    fn create_response(&self, code: B2CResultCodes, transaction_id: &str) -> B2CCallbackResponse {
        let params = if matches!(code, B2CResultCodes::Success) {
            let now = Local::now();
            let completed_date_time = now.format("%d.%m.%Y %H:%M:%S").to_string();

            Some(ResultParameters {
                result_parameter: vec![
                    KeyValueEntry {
                        key: "TransactionAmount".to_string(),
                        value: (self.amount as f64 / 100.0).into(),
                    },
                    KeyValueEntry {
                        key: "TransactionAmount".to_string(),
                        value: transaction_id.into(),
                    },
                    KeyValueEntry {
                        key: "ReceiverPartyPublicName".to_string(),
                        value: format!("{} - {}", self.user.phone, self.user.name).into(),
                    },
                    KeyValueEntry {
                        key: "TransactionCompletedDateTime".to_string(),
                        value: completed_date_time.into(),
                    },
                    KeyValueEntry {
                        key: "B2CUtilityAccountAvailableFunds".to_string(),
                        value: (self.utility_account.balance as f64 / 100.0).into(),
                    },
                    KeyValueEntry {
                        key: "B2CWorkingAccountAvailableFunds".to_string(),
                        value: (self.mmf_account.balance as f64 / 100.0).into(),
                    },
                    KeyValueEntry {
                        key: "B2CRecipientIsRegisteredCustomer".to_string(),
                        value: "Y".into(),
                    },
                    KeyValueEntry {
                        key: "B2CRecipientIsRegisteredCustomer".to_string(),
                        value: (self.business.charges_amount as f64 / 100.0).into(),
                    },
                ],
            })
        } else {
            None
        };

        B2CCallbackResponse {
            result: CallbackResult {
                result_type: 0,
                result_code: code.code().to_string(),
                result_desc: code.to_string(),
                originator_conversation_id: self.ids.originator_conversation_id.to_string(),
                conversation_id: self.ids.conversation_id.to_string(),
                transaction_id: transaction_id.to_string(),
                result_parameters: params,
                reference_data: ReferenceData {
                    reference_item: KeyValueEntry {
                        key: "QueueTimeoutURL".to_string(),
                        // TODO - Just a placeholder. I cant figure out where this endpoint is documented
                        value: "http://0.0.0.0:8000/mpesa/b2cresults/v1/submit".into(),
                    },
                },
            },
        }
    }
}
