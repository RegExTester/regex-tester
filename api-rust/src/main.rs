//! api-rust — the RegEx Tester v1 contract over Rust's `regex` crate.
//!
//! Entry point: telemetry initialization (bounded, on the startup path), CORS, routes, and the
//! listener. Every HTTP concern that encodes a contract rule lives in `middleware/` or `routes/`.

mod middleware;
mod models;
mod options;
mod problem;
mod routes;
mod services;

use std::sync::Arc;
use std::time::Duration;

use axum::middleware::from_fn_with_state;
use tracing::info;

use crate::middleware::cors::{CorsPolicy, cors};
use crate::routes::AppState;
use crate::services::telemetry::Telemetry;

/// Contract §5. Enforced before the body is parsed, so an oversized body is 413 and never 400.
pub const MAX_REQUEST_BODY_BYTES: usize = 8192;
pub const PATTERN_MAX_LENGTH: usize = 512;
pub const TEXT_MAX_LENGTH: usize = 1024;
pub const REPLACE_MAX_LENGTH: usize = 1024;
/// Contract §4: on expiry the response is HTTP 200 with an `error` body, never 408.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

const DEFAULT_PORT: u16 = 5400;

#[tokio::main]
async fn main() {
    // stdout, not stderr: App Service reads stderr as errors.
    tracing_subscriber::fmt()
        .with_target(false)
        .with_writer(std::io::stdout)
        .init();

    // reqwest is built without a bundled crypto provider; `ring` keeps the build free of the
    // CMake/NASM toolchain aws-lc needs, which matters for the static musl release build. It is
    // deprecated only for lacking post-quantum key exchange, which this telemetry client never needs.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();

    // Blocking and bounded, on the startup path: the first request after a restart must be
    // recorded. Never fails — a broken sink can only disable telemetry, never startup.
    let telemetry = Telemetry::init(
        &env_or("COSMOS_ENDPOINT", ""),
        &env_or("COSMOS_DATABASE", "regex-tester-db"),
        &env_or("COSMOS_CONTAINER", "telemetry"),
    )
    .await;

    let cors_policy = Arc::new(CorsPolicy::from_env());
    let app = routes::router(AppState {
        telemetry: Arc::new(telemetry),
    })
    .layer(from_fn_with_state(cors_policy, cors));

    let port = env_or("PORT", "").parse().unwrap_or(DEFAULT_PORT);
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port))
        .await
        .unwrap_or_else(|e| panic!("cannot listen on port {port}: {e}"));
    info!("api-rust listening on http://localhost:{port}");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .expect("server error");
}

fn env_or(name: &str, fallback: &str) -> String {
    std::env::var(name)
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| fallback.to_owned())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut signal) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            signal.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
}
