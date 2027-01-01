use crate::{
    AppContext,
    accounts::user_profiles::User,
    api_keys::ApiKey,
    projects::{self},
    request_lifecycle::paths,
    server::{
        access_token::AccessToken,
        api::{
            auth::INVALID_ACCESS_TOKEN,
            b2b::task::B2B,
            b2b_express_checkout::task::B2bExpressCheckout,
            b2c::task::B2C,
            balance_query::task::BalanceQuery,
            c2b::{register::registerurl, simulate::simulate},
            dynamic_qr::generate_qr_code,
            reversal::task::Reversal,
            stkpush::{query::query as stkpush_query, task::Stkpush},
            tax_remittance::task::TaxRemittance,
            transaction_status::task::TransactionStatusQuery,
        },
        async_handler::handle_async_request,
    },
    utils::identifiers::Identifiers,
};
use api::auth::oauth;
use axum::{
    Router,
    body::to_bytes,
    extract::State,
    http::HeaderValue,
    middleware,
    routing::{get, post},
};
use indoc::formatdoc;
use tokio::{net::TcpListener, sync::oneshot};

pub mod access_token;
pub mod api;
pub mod async_handler;
pub mod log;

#[derive(Debug, Clone)]
pub enum MpesaError {
    // ==== Auth / OAuth ====
    InvalidCredentials,          // 401.001.01
    InvalidAccessToken,          // 401.001.02
    MissingAccessToken,          // 401.001.03
    InvalidAuthenticationPassed, // 400.008.01
    InvalidGrantType,            // 400.008.02

    // ==== Common Input Validation ====
    InvalidPhoneNumber,       // 400.002.02
    InvalidAmount,            // 400.002.05
    InvalidShortcode,         // 400.002.07
    InvalidCommandId,         // 400.002.10
    InvalidCallbackUrl,       // 400.002.12
    InvalidIdentifierType,    // 400.002.13
    MissingRequiredParameter, // 400.002.14

    // ==== STK Push Specific ====
    AlreadyProcessingRequest, // 409.002.01
    RejectedByUser,           // 500.002.03
    UserInputTimeout,         // 500.002.04
    STKPushFailed,            // 500.002.05

    // ==== Transaction Status ====
    TransactionNotFound,     // 404.004.01
    TransactionNotCompleted, // 409.004.02

    // ==== Reversal ====
    ReversalNotAllowed,    // 403.005.01
    ReversalWindowExpired, // 400.005.03

    // ==== Internal / Generic ====
    InternalError,        // 500.001.01
    RateLimitExceeded,    // 429.001.01
    InvalidRequestFormat, // 400.001.01
    Unknown(StatusCode),  // fallback

    // ==== C2B ======
    UrlsAlreadyRegistered,
    C2BServerFailure,      // 500.003.1001
    C2BInvalidAccessToken, // 400.003.01
}

impl MpesaError {
    pub fn to_response(&self) -> (StatusCode, &'static str, &'static str) {
        use MpesaError::*;
        match self {
            // --- OAuth Errors ---
            InvalidCredentials => (
                StatusCode::UNAUTHORIZED,
                "401.001.01",
                "Invalid credentials",
            ),
            InvalidAccessToken => (
                StatusCode::UNAUTHORIZED,
                "401.001.02",
                "Invalid Access Token",
            ),
            MissingAccessToken => (
                StatusCode::UNAUTHORIZED,
                "401.001.03",
                "Access token missing",
            ),

            // --- Input Errors ---
            InvalidPhoneNumber => (
                StatusCode::BAD_REQUEST,
                "400.002.02",
                "Invalid Phone Number",
            ),
            InvalidAmount => (StatusCode::BAD_REQUEST, "400.002.05", "Invalid Amount"),
            InvalidShortcode => (StatusCode::BAD_REQUEST, "400.002.07", "Invalid Shortcode"),
            InvalidCommandId => (StatusCode::BAD_REQUEST, "400.002.10", "Invalid Command ID"),
            InvalidCallbackUrl => (
                StatusCode::BAD_REQUEST,
                "400.002.12",
                "Invalid Callback URL",
            ),
            InvalidIdentifierType => (
                StatusCode::BAD_REQUEST,
                "400.002.13",
                "Invalid IdentifierType",
            ),
            MissingRequiredParameter => (
                StatusCode::BAD_REQUEST,
                "400.002.14",
                "Missing required parameter",
            ),

            // --- STK Push ---
            AlreadyProcessingRequest => (
                StatusCode::CONFLICT,
                "409.002.01",
                "Duplicate STK request in progress",
            ),
            RejectedByUser => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "500.002.03",
                "Request cancelled by user",
            ),
            UserInputTimeout => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "500.002.04",
                "User input timed out",
            ),
            STKPushFailed => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "500.002.05",
                "STK Push failed",
            ),

            // --- Transaction ---
            TransactionNotFound => (StatusCode::NOT_FOUND, "404.004.01", "Transaction not found"),
            TransactionNotCompleted => (
                StatusCode::CONFLICT,
                "409.004.02",
                "Transaction not completed yet",
            ),

            // --- Reversal ---
            ReversalNotAllowed => (
                StatusCode::FORBIDDEN,
                "403.005.01",
                "Reversal not permitted",
            ),
            ReversalWindowExpired => (
                StatusCode::BAD_REQUEST,
                "400.005.03",
                "Reversal window expired",
            ),

            // --- Internal ---
            InternalError => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "500.001.01",
                "Internal server error",
            ),
            RateLimitExceeded => (
                StatusCode::TOO_MANY_REQUESTS,
                "429.001.01",
                "Too many requests",
            ),
            InvalidRequestFormat => (StatusCode::BAD_REQUEST, "400.001.01", "Malformed request"),
            InvalidGrantType => (
                StatusCode::BAD_REQUEST,
                "400.008.02",
                "Invalid grant type passed",
            ),
            InvalidAuthenticationPassed => (
                StatusCode::BAD_REQUEST,
                "400.008.02",
                "Invalid Authentication passed",
            ),
            UrlsAlreadyRegistered => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "500.003.1001",
                "Urls are already registered.",
            ),
            C2BInvalidAccessToken => (
                StatusCode::BAD_REQUEST,
                "400.003.01",
                "Invalid Access Token",
            ),
            C2BServerFailure => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "500.003.01",
                "Internal server error",
            ),

            Unknown(status) => (*status, "400.000.00", "Unknown error"),
        }
    }
}

#[derive(Clone)]
pub struct ApiState {
    pub context: AppContext,
    pub project_id: u32,
}

pub fn create_router(context: AppContext, project_id: u32, log: bool) -> Router {
    let state = ApiState {
        context,
        project_id,
    };

    let mut router = Router::new()
        .route(paths::HOME, get(home))
        .route(paths::OAUTH, get(oauth))
        .route(paths::STK_PUSH, post(handle_async_request::<Stkpush>))
        .route(paths::STK_PUSH_QUERY, post(stkpush_query))
        .route(paths::C2B_REGISTER_URL, post(registerurl))
        .route(paths::C2B_SIMULATION, post(simulate))
        .route(paths::B2B_PAYMENT, post(handle_async_request::<B2B>))
        .route(
            paths::B2B_EXPRESS_CHECKOUT,
            post(handle_async_request::<B2bExpressCheckout>),
        )
        .route(
            paths::B2B_TAX_REMITTANCE,
            post(handle_async_request::<TaxRemittance>),
        )
        .route(paths::B2C_PAYMENT, post(handle_async_request::<B2C>))
        .route(
            paths::BALANCE_QUERY,
            post(handle_async_request::<BalanceQuery>),
        )
        .route(
            paths::TRANSACTION_STATUS,
            post(handle_async_request::<TransactionStatusQuery>),
        )
        .route(paths::DYNAMIC_QR, post(generate_qr_code))
        .route(paths::REVERSAL, post(handle_async_request::<Reversal>))
        .route(paths::DEBUG_CONFIG, get(get_api_keys))
        .route(paths::DEBUG_USERS, get(get_users))
        .with_state(state.clone());

    if log {
        router = router.layer(axum::middleware::from_fn_with_state(
            state.clone(),
            log::logging_middleware,
        ));
    }
    router = router.layer(middleware::from_fn_with_state(
        state.clone(),
        inject_request_ids,
    ));

    router
}

pub async fn home(State(state): State<ApiState>) -> Result<String, ApiError> {
    let project = projects::ui::get_project(&state.context, state.project_id)
        .await
        .map_err(|err| {
            ApiError::new(
                MpesaError::InternalError,
                format!("Failed to get project: {}", err),
            )
        })?;

    let settings = state.context.settings.get().await;
    let (public_key, private_key) = if let Some(keys) = &settings.encryption_keys {
        (keys.public_key.as_str(), keys.private_key.as_str())
    } else {
        ("[NULL]", "[NULL]")
    };

    let doc = formatdoc! {r#"
______              ______ _                                             _ 
| ___ \             | ___ \ |                                           | |
| |_/ /__  ___  __ _| |_/ / | __ _ _   _  __ _ _ __ ___  _   _ _ __   __| |
|  __/ _ \/ __|/ _` |  __/| |/ _` | | | |/ _` | '__/ _ \| | | | '_ \ / _` |
| | |  __/\__ \ (_| | |   | | (_| | |_| | (_| | | | (_) | |_| | | | | (_| |
\_|  \___||___/\__,_\_|   |_|\__,_|\__, |\__, |_|  \___/ \__,_|_| |_|\__,_|
                                    __/ | __/ |                            
                                   |___/ |___/                             
                🦎 Welcome to Pesa Playground sandbox

Try:
---------------------------------------
    POST /mpesa/stkpush/v1/processrequest
    POST /oauth/v1/generate
    POST /mpesa/c2b/v2/registerurl
    POST /mpesa/b2c/v3/paymentrequest
    POST /mpesa/accountbalance/v1/query
    POST /oauth/v1/generate
    GET  /debug/config
    GET  /debug/users

Project {name} ({id}):
---------------------------------------
ConsumerKey:    {consumer_key}
ConsumerSecret: {consumer_secret}
Passkey:        {passkey} 

Sandbox Public key:
---------------------------------------

{public_key}

Sandbox Private Key 😎:
---------------------------------------

{private_key}

*🚨 These are sandbox-generated keys, which are intentionally exposed for debugging
purposes. However, in production environments, it's essential to treat them with
the same level of confidentiality as passwords, as they can pose a significant
security risk if compromised.

"#,
    name = project.name,
    id = project.id,
    consumer_key = project.consumer_key,
    consumer_secret = project.consumer_secret,
    passkey = project.passkey,
    public_key = public_key ,
    private_key = private_key ,
    };

    Ok(doc)
}

pub async fn inject_request_ids(
    State(state): State<ApiState>,
    mut req: axum::http::Request<axum::body::Body>,
    next: axum::middleware::Next,
) -> Response {
    let mut identifiers = Identifiers::new();
    let body_bytes = to_bytes(std::mem::take(req.body_mut()), usize::MAX)
        .await
        .unwrap_or_default();

    let path = req.uri().path();

    if let Some(auth_header) = req
        .headers()
        .get("authorization")
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer "))
        && let Ok(Some(access_token)) =
            AccessToken::read_by_token(&state.context.db, auth_header).await
    {
        let project_id = access_token.project_id;
        let Ok(Some(api_key)) = ApiKey::read_by_project_id(&state.context.db, project_id).await
        else {
            return ApiError::new(MpesaError::InvalidAccessToken, INVALID_ACCESS_TOKEN)
                .into_response();
        };

        let body_str = String::from_utf8(body_bytes.to_vec()).ok();
        let request_type = crate::request_lifecycle::RequestType::from_path(path);

        if request_type.is_trackable() {
            if let Err(e) = state
                .context
                .request_lifecycle_manager
                .create_api_request(
                    &identifiers,
                    api_key.id,
                    Some(access_token.project_id),
                    request_type,
                    body_str,
                )
                .await
            {
                tracing::error!("Failed to create api request lifecycle: {}", e);
            }

            if let Err(e) = state
                .context
                .request_lifecycle_manager
                .add_external_ids(&identifiers, None)
                .await
            {
                tracing::error!("Failed to link external IDs: {}", e);
            }
            identifiers.is_tracked = true;
        }
    }

    req.extensions_mut().insert(identifiers);
    *req.body_mut() = axum::body::Body::from(body_bytes);

    next.run(req).await
}

pub async fn get_api_keys(
    State(state): State<ApiState>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let project = projects::ui::get_project(&state.context, state.project_id)
        .await
        .map_err(|err| {
            ApiError::new(
                MpesaError::InternalError,
                format!("Failed to get project: {}", err),
            )
        })?;

    let settings = state.context.settings.get().await;

    // yes, we are returning even the private keys in the settings
    // private keys and passwords are not really private. They are kept clear text for easy debugging
    Ok(Json(json!(
        {
            "project": project,
            "settings": settings
        }
    )))
}

pub async fn get_users(State(state): State<ApiState>) -> Result<Json<Vec<User>>, ApiError> {
    let users = User::get_users(&state.context.db).await.map_err(|err| {
        ApiError::new(
            MpesaError::InternalError,
            format!("Failed to fetch user list: {}", err),
        )
    })?;

    Ok(Json(users))
}

pub async fn start_project_server(
    project_id: u32,
    listener: TcpListener,
    context: AppContext,
    shutdown_rx: oneshot::Receiver<()>,
    host: String,
    port: u16,
) -> anyhow::Result<()> {
    context
        .events
        .emit(&crate::events::AppEvent::SandboxStatusChanged(
            crate::sandboxes::SandboxStatusPayload {
                project_id,
                port,
                host,
                status: "on".to_string(),
                error: None,
            },
        ))?;

    let router = create_router(context.clone(), project_id, true);

    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown_signal(shutdown_rx))
        .await?;

    Ok(())
}

pub async fn shutdown_signal(shutdown_rx: oneshot::Receiver<()>) {
    shutdown_rx.await.ok();
}

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};

use serde_json::json;
use std::fmt;

#[derive(Debug, Clone)]
pub struct ApiError {
    pub mpesa_error: MpesaError,
    pub internal_description: String,
}

impl ApiError {
    pub fn new(mpesa_error: MpesaError, internal_description: impl Into<String>) -> Self {
        Self {
            mpesa_error,
            internal_description: internal_description.into(),
        }
    }
}
impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (status, code, msg) = self.mpesa_error.to_response();
        let body = json!({
            "status": status.to_string(),
            "errorCode": code,
            "errorMessage": msg,
        })
        .to_string();
        write!(f, "{}", body)
    }
}
impl std::error::Error for ApiError {}

// Implement IntoResponse to return only the public message
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code, msg) = self.mpesa_error.to_response();
        let body = json!({
            "errorCode": code,
            "errorMessage": msg,
        });

        let mut response = (status, Json(body)).into_response();
        response.headers_mut().insert(
            "X-Internal-Desc",
            HeaderValue::from_str(&self.internal_description)
                .unwrap_or(HeaderValue::from_str("").unwrap()),
        );
        response.extensions_mut().insert(self);

        response
    }
}

// Extension trait to add internal descriptions to Results
pub trait ResultExt<T> {
    fn with_internal_desc(
        self,
        mpesa_msg: MpesaError,
        internal_desc: impl Into<String>,
    ) -> Result<T, ApiError>;
}

impl<T, E> ResultExt<T> for Result<T, E>
where
    E: std::error::Error,
{
    fn with_internal_desc(
        self,
        mpesa_msg: MpesaError,
        internal_desc: impl Into<String>,
    ) -> Result<T, ApiError> {
        self.map_err(|_| ApiError::new(mpesa_msg, internal_desc))
    }
}
