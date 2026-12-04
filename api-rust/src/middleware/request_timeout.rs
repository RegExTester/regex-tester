//! The 5-second HTTP request timeout. Contract §4: on expiry the response is HTTP 200 with an
//! `error` body — never 408.
//!
//! The matching itself runs on a blocking thread that cannot be cancelled; dropping the handler
//! only abandons it. That is safe because the regex crate guarantees linear-time matching over
//! inputs that are at most 1024 characters, so an abandoned match always finishes on its own.

use axum::Json;
use axum::extract::Request;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::REQUEST_TIMEOUT;
use crate::models::RegexResult;

pub const TIMEOUT_MESSAGE: &str = "The request timed out (exceeded 5 seconds).";

pub async fn request_timeout(request: Request, next: Next) -> Response {
    match tokio::time::timeout(REQUEST_TIMEOUT, next.run(request)).await {
        Ok(response) => response,
        Err(_) => Json(RegexResult::error(TIMEOUT_MESSAGE)).into_response(),
    }
}
