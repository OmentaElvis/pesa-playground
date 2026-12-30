//! A generic, type-safe framework for handling asynchronous M-Pesa API requests.
use std::fmt::Debug;

use axum::{Extension, Json, extract::State, http::HeaderMap};
use serde::{Serialize, de::DeserializeOwned};
use tokio::task;
use tracing;

use super::{ApiError, ApiState};
use crate::{
    api_keys::ApiKey,
    callbacks::{CallbackType, CreateCallbackParams, orchestrator::CallbackOrchestrator},
    request_lifecycle::RequestType,
    server::api::auth,
    utils::identifiers::Identifiers,
};

pub trait IntoCallbackPayload<C, T> {
    fn get_payload(&self, ctx: &C) -> T;
}

/// A generic trait for defining a two-step, stateful asynchronous API operation.
pub trait PpgAsyncRequest: Sized + Send + 'static {
    /// The struct for the incoming request from the client.
    type RequestData: DeserializeOwned;
    /// The struct for the immediate response sent back to the client.
    type SyncResponseData: Serialize;
    /// The struct for the final callback payload.
    type CallbackPayload: Serialize + Send + Sync;
    type Error: Send + Debug + IntoCallbackPayload<Self, Self::CallbackPayload>;

    /// Validates the request
    /// This runs in the synchronous context of the initial request.
    fn init(
        state: &ApiState,
        req: Self::RequestData,
        identifiers: &Identifiers,
        api_key: ApiKey,
    ) -> impl std::future::Future<Output = Result<(Self::SyncResponseData, Self), ApiError>> + Send
    where
        Self: Sized;

    /// Executes the core business logic.
    /// This runs in a background task.
    fn execute(
        &mut self,
        state: &ApiState,
    ) -> impl std::future::Future<Output = Result<Self::CallbackPayload, Self::Error>> + Send;

    /// Gets the callback URL from the state stored in `self`.
    fn get_callback_url(&self) -> Option<&str> {
        None
    }

    /// Gets the externally provided originator ID from the state stored in `self`.
    fn get_originator_id(&self) -> &str;

    /// Extracts the optional M-Pesa transaction ID from the final callback payload.
    fn get_transaction_id(_payload: &Self::CallbackPayload) -> Option<String> {
        None
    }

    /// Gets the static name of the API for logging purposes.
    fn api_name() -> &'static str;

    /// Gets the request lifecycle type for this API.
    fn request_type() -> RequestType;

    /// Gets the callback log type for this API.
    fn callback_type() -> CallbackType;
}

/// A generic Axum handler that processes any request implementing the `MpesaRequest` trait.
pub async fn handle_async_request<T>(
    State(state): State<ApiState>,
    headers: HeaderMap,
    Extension(ids): Extension<Identifiers>,
    Json(req_data): Json<T::RequestData>,
) -> Result<Json<T::SyncResponseData>, ApiError>
where
    T: PpgAsyncRequest + Send + Sync + 'static,
{
    let api_key = auth::validate_bearer_token(&headers, &state).await?;

    let (sync_response, job) = T::init(&state, req_data, &ids, api_key).await?;
    spawn_async_job::<T>(state, ids, job);

    Ok(Json(sync_response))
}

/// Spawns a background Tokio task to run the `execute` step on the job object.
fn spawn_async_job<T: PpgAsyncRequest>(state: ApiState, identifiers: Identifiers, mut job: T) {
    let activity = state.context.activity.begin();
    task::spawn(async move {
        let _activity = activity;
        tracing::trace!(
            "Starting async job for {} on project {}. Conversation Id: {}",
            T::api_name(),
            state.project_id,
            identifiers.conversation_id
        );

        // Execute the core business logic using the state held by the job object.
        let result = job.execute(&state).await;

        // Determine the final payload (success or error).
        let final_payload = match result {
            Ok(success_payload) => success_payload,
            Err(e) => {
                // API-level failures are translated into callback payloads and
                // are a normal domain outcome rather than an internal error.
                tracing::debug!(
                    "Asynchronous execution failed for {} ({}): {:?}",
                    T::api_name(),
                    identifiers.conversation_id,
                    e,
                );
                e.get_payload(&job)
            }
        };

        if let Some(url) = job.get_callback_url() {
            let params = CreateCallbackParams {
                project_id: state.project_id,
                callback_type: T::callback_type(),
                url: url.to_string(),
                conversation_id: identifiers.conversation_id,
                originator_id: job.get_originator_id().to_string(),
                payload: serde_json::to_value(&final_payload).unwrap_or_default(),
                transaction_id: T::get_transaction_id(&final_payload),
                request_id: identifiers
                    .is_tracked
                    .then(|| identifiers.request_id.clone()),
            };

            // Delegate the entire callback lifecycle to the orchestrator.
            CallbackOrchestrator::handle_callback(&state.context.db, params, final_payload).await;
        }

        tracing::trace!(
            "Finished async job for {} on project {}.",
            T::api_name(),
            state.project_id
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        request_lifecycle::paths,
        server::api::{
            b2b::task::B2B, b2b_express_checkout::task::B2bExpressCheckout, b2c::task::B2C,
            balance_query::task::BalanceQuery, reversal::task::Reversal, stkpush::task::Stkpush,
            tax_remittance::task::TaxRemittance, transaction_status::task::TransactionStatusQuery,
        },
    };

    fn assert_async_api_metadata<T: PpgAsyncRequest>(
        path: &str,
        expected_callback_type: CallbackType,
    ) {
        assert_eq!(T::request_type(), RequestType::from_path(path));
        assert_ne!(T::request_type(), RequestType::Other);
        assert_eq!(T::callback_type(), expected_callback_type);
        assert_eq!(
            T::callback_type().to_string().parse::<CallbackType>(),
            Ok(expected_callback_type)
        );
    }

    #[test]
    fn async_api_metadata_matches_routes_and_callback_types() {
        assert_async_api_metadata::<Stkpush>(paths::STK_PUSH, CallbackType::StkPush);
        assert_async_api_metadata::<B2B>(paths::B2B_PAYMENT, CallbackType::B2bResult);
        assert_async_api_metadata::<B2bExpressCheckout>(
            paths::B2B_EXPRESS_CHECKOUT,
            CallbackType::B2bExpressCheckout,
        );
        assert_async_api_metadata::<TaxRemittance>(
            paths::B2B_TAX_REMITTANCE,
            CallbackType::TaxRemittance,
        );
        assert_async_api_metadata::<B2C>(paths::B2C_PAYMENT, CallbackType::B2cResult);
        assert_async_api_metadata::<BalanceQuery>(paths::BALANCE_QUERY, CallbackType::BalanceQuery);
        assert_async_api_metadata::<TransactionStatusQuery>(
            paths::TRANSACTION_STATUS,
            CallbackType::TransactionStatus,
        );
        assert_async_api_metadata::<Reversal>(paths::REVERSAL, CallbackType::Reversal);
    }
}
