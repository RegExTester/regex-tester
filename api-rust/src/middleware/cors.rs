//! CORS. Contract §4.3: never `Access-Control-Allow-Origin: *`, in any environment — the specific
//! requesting origin is reflected, and a disallowed origin receives no CORS header at all.
//!
//! Runs as the outermost layer so preflights for every path, and error responses (400, 413), carry
//! the headers too.

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

pub const FRONTEND_ORIGIN: &str = "https://regextester.github.io";

pub struct CorsPolicy {
    origins: Vec<String>,
    allow_localhost: bool,
}

impl CorsPolicy {
    /// `ALLOW_CORS` is a comma-separated allow-list added to the hosted frontend. Localhost origins
    /// are reflected unless `ENVIRONMENT=production`, which — as on api-python and api-java — must
    /// be set as an App Service app setting, because the default is `development`.
    pub fn from_env() -> Self {
        let extra = std::env::var("ALLOW_CORS").unwrap_or_default();
        let environment = std::env::var("ENVIRONMENT").unwrap_or_else(|_| "development".into());
        Self::new(
            &extra,
            !environment.trim().eq_ignore_ascii_case("production"),
        )
    }

    fn new(extra: &str, allow_localhost: bool) -> Self {
        let mut origins = vec![FRONTEND_ORIGIN.to_owned()];
        origins.extend(
            extra
                .split(',')
                .map(str::trim)
                .filter(|o| !o.is_empty())
                .map(str::to_owned),
        );
        Self {
            origins,
            allow_localhost,
        }
    }

    fn permits(&self, origin: &str) -> bool {
        self.origins.iter().any(|o| o == origin) || (self.allow_localhost && is_localhost(origin))
    }
}

/// `http(s)://localhost[:port]`, nothing else.
fn is_localhost(origin: &str) -> bool {
    let Some(rest) = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))
    else {
        return false;
    };
    match rest.strip_prefix("localhost") {
        Some("") => true,
        Some(port) => port
            .strip_prefix(':')
            .is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())),
        None => false,
    }
}

pub async fn cors(State(policy): State<Arc<CorsPolicy>>, request: Request, next: Next) -> Response {
    let origin = request
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .filter(|o| policy.permits(o))
        .and_then(|o| HeaderValue::from_str(o).ok());

    let mut response = if request.method() == Method::OPTIONS {
        StatusCode::OK.into_response()
    } else {
        next.run(request).await
    };

    if let Some(origin) = origin {
        let headers = response.headers_mut();
        headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
        headers.insert(header::VARY, HeaderValue::from_static("Origin"));
        headers.insert(
            header::ACCESS_CONTROL_ALLOW_METHODS,
            HeaderValue::from_static("GET, POST, OPTIONS"),
        );
        headers.insert(
            header::ACCESS_CONTROL_ALLOW_HEADERS,
            HeaderValue::from_static("Content-Type"),
        );
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn localhost_is_reflected_only_in_development() {
        let dev = CorsPolicy::new(" https://a.example , ", true);
        assert!(dev.permits(FRONTEND_ORIGIN));
        assert!(dev.permits("https://a.example"));
        assert!(dev.permits("http://localhost:4000"));
        assert!(dev.permits("https://localhost"));
        assert!(!dev.permits("http://localhost.evil.example"));
        assert!(!dev.permits("http://localhost:"));
        assert!(!dev.permits("https://evil.example.com"));
        assert!(!CorsPolicy::new("", false).permits("http://localhost:4000"));
    }
}
