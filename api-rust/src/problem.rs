//! RFC 9457 ProblemDetails responses for the two request-side rejections: HTTP 400 (per-field
//! validation) and HTTP 413 (raw body over `maxRequestBodyBytes`).

use std::collections::BTreeMap;

use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Serialize;

pub type FieldErrors = BTreeMap<String, Vec<String>>;

#[derive(Serialize)]
struct ProblemDetails {
    #[serde(rename = "type")]
    kind: &'static str,
    title: String,
    status: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    errors: Option<FieldErrors>,
}

/// HTTP 400. `errors` maps each field to an *array* of messages, as the contract requires on
/// every engine even though only one violation per field is possible here.
pub fn validation(errors: FieldErrors) -> Response {
    respond(
        StatusCode::BAD_REQUEST,
        ProblemDetails {
            kind: "https://tools.ietf.org/html/rfc9110#section-15.5.1",
            title: "One or more validation errors occurred.".into(),
            status: 400,
            errors: Some(errors),
        },
    )
}

/// HTTP 413, with no `errors`: the rejection is not attributable to a single field.
pub fn payload_too_large(max_bytes: usize) -> Response {
    respond(
        StatusCode::PAYLOAD_TOO_LARGE,
        ProblemDetails {
            kind: "https://tools.ietf.org/html/rfc9110#section-15.5.11",
            title: format!("Request body too large. The maximum is {max_bytes} bytes."),
            status: 413,
            errors: None,
        },
    )
}

fn respond(status: StatusCode, body: ProblemDetails) -> Response {
    let json = serde_json::to_vec(&body).expect("ProblemDetails always serializes");
    (
        status,
        [(header::CONTENT_TYPE, "application/problem+json")],
        json,
    )
        .into_response()
}
