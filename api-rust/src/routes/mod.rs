pub mod home;
pub mod regex;

use std::sync::Arc;

use axum::Router;
use axum::middleware::from_fn;
use axum::routing::{get, post};

use crate::middleware::max_body_size::max_body_size;
use crate::middleware::request_timeout::request_timeout;
use crate::services::telemetry::Telemetry;

#[derive(Clone)]
pub struct AppState {
    pub telemetry: Arc<Telemetry>,
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/", get(home::redirect_to_frontend))
        .route("/api/capabilities", get(home::capabilities))
        .route("/openapi/v1.json", get(home::openapi))
        .route("/scalar/v1", get(home::scalar))
        .route(
            "/api/regex",
            // The last layer added is the outermost: the 413 check runs before anything else reads
            // the body, then the 5 s timeout wraps parsing, validation and matching.
            post(regex::regex)
                .layer(from_fn(request_timeout))
                .layer(from_fn(max_body_size)),
        )
        .with_state(state)
}
