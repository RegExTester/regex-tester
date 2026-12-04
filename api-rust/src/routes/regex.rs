//! `POST /api/regex`.

use std::time::Instant;

use axum::Json;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Response};
use serde_json::Value;

use crate::models::RegexResult;
use crate::problem::{self, FieldErrors};
use crate::routes::AppState;
use crate::services::regex_processor::{self, utf16_len};
use crate::services::telemetry::Telemetry;
use crate::{PATTERN_MAX_LENGTH, REPLACE_MAX_LENGTH, TEXT_MAX_LENGTH};

/// The request body. Every property is optional; a missing one is `null` (`0` for `options`).
#[derive(Debug, Default)]
struct Input {
    pattern: Option<String>,
    text: Option<String>,
    replace: Option<String>,
    options: i32,
}

pub async fn regex(State(state): State<AppState>, headers: HeaderMap, body: Bytes) -> Response {
    let input = match parse(&body) {
        Ok(input) => input,
        Err(errors) => return problem::validation(errors),
    };
    let errors = validate(&input);
    if !errors.is_empty() {
        return problem::validation(errors);
    }

    let header = |name| {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_owned()
    };
    let (host, user_agent) = (header(header::HOST), header(header::USER_AGENT));

    // Matching is CPU-bound, so it runs on the blocking pool rather than stalling the async
    // workers. The 5 s request timeout wraps this whole handler (middleware::request_timeout).
    let start = Instant::now();
    let (pattern, text, replace) = (
        input.pattern.clone(),
        input.text.clone(),
        input.replace.clone(),
    );
    let options = input.options as u32;
    let result = tokio::task::spawn_blocking(move || {
        regex_processor::process(
            pattern.as_deref(),
            text.as_deref(),
            replace.as_deref(),
            options,
        )
    })
    .await
    .unwrap_or_else(|e| RegexResult::error(e.to_string()));
    let duration_ms = start.elapsed().as_millis() as u64;

    // Fire-and-forget: send() spawns the write and swallows every error.
    state.telemetry.send(Telemetry::build_document(
        host,
        user_agent,
        input.pattern,
        input.text,
        input.replace,
        i64::from(input.options),
        duration_ms,
        result.matches.len(),
        result.error.clone(),
    ));

    Json(result).into_response()
}

/// Parses the JSON body by hand rather than through a typed extractor, so a wrongly typed field
/// is reported in the contract's `errors: { field: string[] }` shape rather than as plain text.
fn parse(body: &[u8]) -> Result<Input, FieldErrors> {
    let unreadable = || {
        FieldErrors::from([(
            "body".into(),
            vec!["The request body could not be read as JSON.".into()],
        )])
    };
    let Ok(Value::Object(fields)) = serde_json::from_slice::<Value>(body) else {
        return Err(unreadable());
    };

    let mut errors = FieldErrors::new();
    let mut string_field = |name: &str| match fields.get(name) {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(_) => {
            errors.insert(
                name.into(),
                vec![format!("The field {name} must be a string or null.")],
            );
            None
        }
    };
    let pattern = string_field("pattern");
    let text = string_field("text");
    let replace = string_field("replace");

    // Any bit pattern that fits in an int32 is accepted; unknown bits are ignored later, never
    // rejected (contract §4).
    let options = match fields.get("options") {
        None | Some(Value::Null) => 0,
        Some(value) => match value.as_i64().and_then(|n| i32::try_from(n).ok()) {
            Some(n) => n,
            None => {
                errors.insert(
                    "options".into(),
                    vec!["The field options must be a 32-bit integer.".into()],
                );
                0
            }
        },
    };

    if errors.is_empty() {
        Ok(Input {
            pattern,
            text,
            replace,
            options,
        })
    } else {
        Err(errors)
    }
}

/// Lengths are counted in UTF-16 code units, like `String.length` on .NET, Node.js, Java and in
/// the browser that enforces the same limits.
fn validate(input: &Input) -> FieldErrors {
    let mut errors = FieldErrors::new();
    for (field, value, max) in [
        ("pattern", &input.pattern, PATTERN_MAX_LENGTH),
        ("text", &input.text, TEXT_MAX_LENGTH),
        ("replace", &input.replace, REPLACE_MAX_LENGTH),
    ] {
        if value.as_deref().is_some_and(|v| utf16_len(v) > max) {
            errors.insert(
                field.into(),
                vec![format!(
                    "The field {field} must be a string with a maximum length of {max}."
                )],
            );
        }
    }
    errors
}
