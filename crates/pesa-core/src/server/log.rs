use axum::{
    Extension,
    body::Body,
    extract::{MatchedPath, Request, State},
    http::{HeaderMap, StatusCode},
    middleware::Next,
    response::Response,
};
use http_body_util::BodyExt;
use serde_json::json;
use std::collections::HashMap;
use tokio::time::Instant;

use crate::{
    api_logs::ApiLog, request_lifecycle::paths, server::ApiState, utils::identifiers::Identifiers,
};

use super::ApiError;

// Middleware function that captures all request/response data
pub async fn logging_middleware(
    State(state): State<ApiState>,
    Extension(ids): Extension<Identifiers>,
    matched_path: Option<MatchedPath>,
    request: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    let start_time = Instant::now();

    // Extract request information
    let method = request.method().clone();
    let uri = request.uri().clone();
    let headers = request.headers().clone();
    let path = matched_path
        .as_ref()
        .map(|mp| mp.as_str())
        .unwrap_or(uri.path())
        .to_string();

    // Extract headers as HashMap
    let headers_map = extract_headers(&headers);
    let (request, request_body) = extract_request_body(request).await;

    if ids.is_tracked {
        if let Err(err) = state
            .context
            .request_lifecycle_manager
            .start_request(&ids.request_id)
            .await
        {
            tracing::error!("Failed to mark API request as started: {}", err);
        }
    }

    let response = next.run(request).await;
    if !path.starts_with("/mpesa") && path != paths::B2B_EXPRESS_CHECKOUT {
        return Ok(response);
    }

    let error_desc = response
        .extensions()
        .get::<ApiError>()
        .map(|api_error| api_error.internal_description.clone());

    let response_headers = response.headers().clone();
    let response_headers_map = extract_headers(&response_headers);
    let duration = start_time.elapsed();

    // Extract response information
    let status_code = response.status();
    let (response, response_body) = extract_response_body(response).await;

    if ids.is_tracked {
        let request_error = error_desc
            .clone()
            .or_else(|| (!status_code.is_success()).then(|| format!("HTTP {status_code}")));
        if let Err(err) = state
            .context
            .request_lifecycle_manager
            .complete_request(&ids.request_id, response_body.clone(), request_error)
            .await
        {
            tracing::error!("Failed to mark API request as completed: {}", err);
        }
    }

    let mut builder = ApiLog::builder()
        .project_id(state.project_id)
        .path(path)
        .status_code(status_code.as_u16())
        .method(method.as_str())
        .duration(duration.as_millis() as u32)
        .created_at(chrono::Utc::now())
        .request_body(
            json!({
                "headers": headers_map,
                "body": request_body,
            })
            .to_string(),
        )
        .response_body(
            json!({
                "headers": response_headers_map,
                "body": response_body
            })
            .to_string(),
        );

    if let Some(error) = error_desc {
        builder = builder.error_desc(error);
    }

    let log = builder.save(&state.context.db, &ids).await.map_err(|err| {
        eprintln!("{}", err);

        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    let _ = state
        .context
        .events
        .emit(&crate::events::AppEvent::ApiLogCreated(log));

    Ok(response)
}

// Helper function to extract headers as HashMap
fn extract_headers(headers: &HeaderMap) -> HashMap<String, String> {
    let mut headers_map = HashMap::new();

    for (key, value) in headers.iter() {
        if let Ok(value_str) = value.to_str() {
            headers_map.insert(key.to_string(), value_str.to_string());
        }
    }

    headers_map
}

// Helper function to extract request body
async fn extract_request_body(request: Request) -> (Request, Option<String>) {
    let (parts, body) = request.into_parts();

    // Collect the body
    let body_bytes = match body.collect().await {
        Ok(collected) => collected.to_bytes(),
        Err(_) => return (Request::from_parts(parts, Body::empty()), None),
    };

    // Convert to string if possible
    let body_string = if body_bytes.is_empty() {
        None
    } else {
        match String::from_utf8(body_bytes.to_vec()) {
            Ok(s) => Some(s),
            Err(_) => Some(format!("<binary data: {} bytes>", body_bytes.len())),
        }
    };

    let new_request = Request::from_parts(parts, Body::from(body_bytes));

    (new_request, body_string)
}

// Helper function to extract response body
async fn extract_response_body(response: Response) -> (Response, Option<String>) {
    let (parts, body) = response.into_parts();

    // Collect the body
    let body_bytes = match body.collect().await {
        Ok(collected) => collected.to_bytes(),
        Err(_) => return (Response::from_parts(parts, Body::empty()), None),
    };

    // Convert to string if possible
    let body_string = if body_bytes.is_empty() {
        None
    } else {
        match String::from_utf8(body_bytes.to_vec()) {
            Ok(s) => Some(s),
            Err(_) => Some(format!("<binary data: {} bytes>", body_bytes.len())),
        }
    };

    let new_response = Response::from_parts(parts, Body::from(body_bytes));

    (new_response, body_string)
}
