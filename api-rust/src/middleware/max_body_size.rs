//! Enforces `maxRequestBodyBytes` (8192) as HTTP 413 ProblemDetails *before* the body is parsed or
//! any field is validated, so an oversized body is always 413 and never 400 (contract §4).

use axum::body::{Body, Bytes};
use axum::extract::Request;
use axum::http::header;
use axum::middleware::Next;
use axum::response::Response;
use http_body_util::{BodyExt, LengthLimitError, Limited};

use crate::{MAX_REQUEST_BODY_BYTES, problem};

pub async fn max_body_size(request: Request, next: Next) -> Response {
    let declared = request
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<usize>().ok());
    if declared.is_some_and(|len| len > MAX_REQUEST_BODY_BYTES) {
        return problem::payload_too_large(MAX_REQUEST_BODY_BYTES);
    }

    // Content-Length can be absent (chunked) or wrong, so the read itself is bounded as well.
    let (parts, body) = request.into_parts();
    let bytes: Bytes = match Limited::new(body, MAX_REQUEST_BODY_BYTES).collect().await {
        Ok(collected) => collected.to_bytes(),
        Err(e) if e.downcast_ref::<LengthLimitError>().is_some() => {
            return problem::payload_too_large(MAX_REQUEST_BODY_BYTES);
        }
        // A client that aborts mid-body: treat the bytes as unusable, which the handler reports as
        // a 400 for an unreadable body.
        Err(_) => Bytes::new(),
    };
    next.run(Request::from_parts(parts, Body::from(bytes)))
        .await
}
