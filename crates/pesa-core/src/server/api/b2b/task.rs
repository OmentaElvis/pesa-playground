use std::time::Duration;

use anyhow::Context;

use crate::{
    accounts::{
        mmf_accounts::MmfAccount, paybill_accounts::PaybillAccount, till_accounts::TillAccount,
        utility_accounts::UtilityAccount,
    },
    business::Business,
    events::DomainEventDispatcher,
    projects::Project,
    server::{
        ApiError, MpesaError,
        api::{
            auth::INVALID_CREDENTIALS,
            b2b::{
                B2BCallbackResponse, B2BRequest, B2BRequestResponse, B2BResultCodes, CommandID,
                IdentifierType,
            },
            initiator,
        },
        async_handler::PpgAsyncRequest,
    },
    transaction_jobs::task::TransferConfig,
    transactions::{TransactionEngineError, TransactionNote, TransactionType},
    utils::identifiers::Identifiers,
};

pub struct B2B {
    pub ids: Identifiers,
    pub result_url: String,
    pub queue_time_out_url: String,
    pub sender_business: Business,
    pub sender_mmf: MmfAccount,
    pub recipient_business: Business,
    pub recipient_utility: UtilityAccount,
    pub amount: i64,
    pub project: Project,
    pub command_id: CommandID,
    pub account_reference: Option<String>,
    pub requester: Option<String>,
    pub occassion: Option<String>,
}

impl PpgAsyncRequest for B2B {
    type RequestData = B2BRequest;
    type SyncResponseData = B2BRequestResponse;
    type CallbackPayload = B2BCallbackResponse;
    type Error = B2BResultCodes;

    fn api_name() -> &'static str {
        "b2b"
    }

    fn request_type() -> crate::request_lifecycle::RequestType {
        crate::request_lifecycle::RequestType::B2bPayment
    }

    fn callback_type() -> crate::callbacks::CallbackType {
        crate::callbacks::CallbackType::B2bResult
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
        let amount = parse_amount(&req.amount)?;

        let sender_business =
            initiator::find_business_by_short_code(state, &req.party_a, "Shortcode not found")
                .await?;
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

        initiator::validate_initiator(
            state,
            sender_business.id,
            &req.initiator,
            &req.security_credential,
        )
        .await?;

        if req.sender_identifier_type != IdentifierType::OrganisationShortCode
            || req.receiver_identifier_type != IdentifierType::OrganisationShortCode
        {
            return Err(ApiError::new(
                MpesaError::InvalidIdentifierType,
                "Only identifier type 4 is supported",
            ));
        }

        let (recipient_business, recipient_utility) =
            resolve_recipient(state, &req.command_id, &req.party_b).await?;

        if sender_business.id == recipient_business.id {
            return Err(ApiError::new(
                MpesaError::InvalidShortcode,
                "PartyA and PartyB must be different businesses",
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

        Ok((
            B2BRequestResponse {
                originator_conversation_id: ids.originator_conversation_id.clone(),
                conversation_id: ids.conversation_id.clone(),
                response_code: B2BResultCodes::Success.code().to_string(),
                response_description: "Accept the service request successfully.".to_string(),
            },
            Self {
                ids: ids.clone(),
                result_url: req.result_url,
                queue_time_out_url: req.queue_time_out_url,
                sender_business,
                sender_mmf,
                recipient_business,
                recipient_utility,
                amount,
                project,
                command_id: req.command_id,
                account_reference: req.account_reference,
                requester: req.requester,
                occassion: req.occassion,
            },
        ))
    }

    async fn execute(
        &mut self,
        state: &crate::server::ApiState,
    ) -> Result<Self::CallbackPayload, Self::Error> {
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
                txn_type: TransactionType::B2bPayment,
                notes: Some(TransactionNote::B2bPayment {
                    command_id: self.command_id.clone(),
                    sender_short_code: self.sender_business.short_code.clone(),
                    receiver_short_code: self.recipient_business.short_code.clone(),
                    account_reference: self.account_reference.clone(),
                    requester: self.requester.clone(),
                    occassion: self.occassion.clone(),
                }),
            })
            .await
            .context("Failed to initiate transaction")?;

        let (transaction, events) = match transfer_result {
            Ok(result) => result,
            Err(TransactionEngineError::InsufficientFunds) => {
                return Ok(self.create_response(
                    &B2BResultCodes::InsufficientBalance,
                    &self.ids.transaction_id,
                    0,
                ));
            }
            Err(TransactionEngineError::AccountDisabled(_)) => {
                return Ok(self.create_response(
                    &B2BResultCodes::DebitPartyInvalidState,
                    &self.ids.transaction_id,
                    0,
                ));
            }
            Err(error) => {
                return Err(B2BResultCodes::Internal(anyhow::anyhow!("{}", error)));
            }
        };

        assert_eq!(transaction.id, self.ids.transaction_id);

        // TODO(b2b-charges): B2B tariff guidance states that charges are payable
        // by the initiating organization. The sandbox records the fee against
        // the initiating business charges_amount to match B2C accounting.
        // Confirm against live M-Pesa whether the fee is deducted immediately
        // from the working account or settled through the charges account.
        self.sender_business =
            Business::increment_charges_amount(db, self.sender_business.id, -transaction.fee)
                .await
                .context("Failed to increment business charges")?;

        if let Some(mmf_account) = MmfAccount::find_by_id(db, self.sender_mmf.account_id)
            .await
            .context("Failed to fetch sender mmf account")?
        {
            self.sender_mmf = mmf_account;
        }

        DomainEventDispatcher::dispatch_events(&state.context, events)
            .context("Failed to emit events")?;

        Ok(self.create_response(&B2BResultCodes::Success, &transaction.id, transaction.fee))
    }

    fn get_callback_url(&self) -> Option<&str> {
        Some(&self.result_url)
    }

    fn get_originator_id(&self) -> &str {
        &self.ids.originator_conversation_id
    }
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

async fn resolve_recipient(
    state: &crate::server::ApiState,
    command_id: &CommandID,
    party_b: &str,
) -> Result<(Business, UtilityAccount), ApiError> {
    let business_id = match command_id {
        CommandID::BusinessPayBill => {
            let paybill_number: u32 = party_b.parse().map_err(|_| {
                ApiError::new(MpesaError::InvalidShortcode, "Invalid PartyB shortcode")
            })?;
            PaybillAccount::get_by_paybill_number(&state.context.db, paybill_number)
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
                        "PartyB paybill number not found",
                    )
                })?
                .business_id
        }
        CommandID::BusinessBuyGoods => {
            let till_number: u32 = party_b.parse().map_err(|_| {
                ApiError::new(MpesaError::InvalidShortcode, "Invalid PartyB shortcode")
            })?;
            TillAccount::get_by_till_number(&state.context.db, till_number)
                .await
                .map_err(|error| {
                    ApiError::new(
                        MpesaError::InternalError,
                        format!("An internal error occurred: {}", error),
                    )
                })?
                .ok_or_else(|| {
                    ApiError::new(MpesaError::InvalidShortcode, "PartyB till number not found")
                })?
                .business_id
        }
        CommandID::BusinessPayToBulk => {
            Business::get_by_short_code(&state.context.db, party_b)
                .await
                .map_err(|error| {
                    ApiError::new(
                        MpesaError::InternalError,
                        format!("An internal error occurred: {}", error),
                    )
                })?
                .ok_or_else(|| {
                    ApiError::new(MpesaError::InvalidShortcode, "PartyB shortcode not found")
                })?
                .id
        }
    };

    let business = Business::get_by_id(&state.context.db, business_id)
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
                "Failed to load recipient business",
            )
        })?;

    let utility_account = UtilityAccount::find_by_business_id(&state.context.db, business.id)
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
                "Failed to load recipient utility account",
            )
        })?;

    Ok((business, utility_account))
}
