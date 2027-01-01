use crate::{
    accounts::{mmf_accounts::MmfAccount, utility_accounts::UtilityAccount},
    business::Business,
    projects::Project,
    server::{
        ApiError,
        api::{
            auth::INVALID_CREDENTIALS,
            balance_query::{
                BalanceQueryCallbackResponse, BalanceQueryRequest, BalanceQueryRequestResponse,
                BalanceQueryResultCodes,
            },
            initiator,
        },
        async_handler::PpgAsyncRequest,
    },
    utils::identifiers::Identifiers,
};

pub struct BalanceQuery {
    pub conversation_id: String,
    pub originator_conversation_id: String,
    pub result_url: String,
    pub business: Business,
    pub utility_account: UtilityAccount,
    pub mmf_account: MmfAccount,
    pub project: Project,
}

impl PpgAsyncRequest for BalanceQuery {
    type RequestData = BalanceQueryRequest;
    type SyncResponseData = BalanceQueryRequestResponse;
    type CallbackPayload = BalanceQueryCallbackResponse;
    type Error = BalanceQueryResultCodes;

    fn api_name() -> &'static str {
        "balance_query"
    }

    fn request_type() -> crate::request_lifecycle::RequestType {
        crate::request_lifecycle::RequestType::BalanceQuery
    }

    fn callback_type() -> crate::callbacks::CallbackType {
        crate::callbacks::CallbackType::BalanceQuery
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

        initiator::validate_initiator(state, business.id, &req.initiator, &req.security_credential)
            .await?;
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
        let result = BalanceQueryResultCodes::Success;

        Ok((
            BalanceQueryRequestResponse {
                conversation_id: ids.conversation_id.clone(),
                originator_conversation_id: ids.originator_conversation_id.clone(),
                response_code: result.code().to_string(),
                response_description: result.to_string(),
            },
            Self {
                conversation_id: ids.conversation_id.clone(),
                originator_conversation_id: ids.originator_conversation_id.clone(),
                result_url: req.result_url,
                business,
                utility_account,
                mmf_account,
                project,
            },
        ))
    }

    async fn execute(
        &mut self,
        _state: &crate::server::ApiState,
    ) -> Result<Self::CallbackPayload, Self::Error> {
        Ok(self.generate_response(&BalanceQueryResultCodes::Success)) // will be converted into correct payload
    }

    fn get_callback_url(&self) -> Option<&str> {
        Some(&self.result_url)
    }

    fn get_originator_id(&self) -> &str {
        &self.originator_conversation_id
    }
}
