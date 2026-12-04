//! `GET /`, `GET /api/capabilities`, and the OpenAPI document + explorer.

use axum::Json;
use axum::http::{StatusCode, header};
use axum::response::{Html, IntoResponse, Response};

use crate::middleware::cors::FRONTEND_ORIGIN;
use crate::services::capabilities::CAPABILITIES;

/// The canonical contract (docs/open-api/regex-tester-api.v1.yaml), converted to JSON by build.rs.
const OPENAPI_JSON: &str = include_str!(concat!(env!("OUT_DIR"), "/openapi.json"));

const SCALAR_HTML: &str = r#"<!doctype html>
<html>
  <head>
    <title>RegEx Tester API (Rust)</title>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
  </head>
  <body>
    <script id="api-reference" data-url="/openapi/v1.json"></script>
    <script src="https://cdn.jsdelivr.net/npm/@scalar/api-reference"></script>
  </body>
</html>
"#;

pub async fn redirect_to_frontend() -> Response {
    (
        StatusCode::FOUND,
        [(header::LOCATION, format!("{FRONTEND_ORIGIN}/"))],
    )
        .into_response()
}

pub async fn capabilities() -> Response {
    (
        [(header::CACHE_CONTROL, "public, max-age=86400")],
        Json(&*CAPABILITIES),
    )
        .into_response()
}

pub async fn openapi() -> Response {
    ([(header::CONTENT_TYPE, "application/json")], OPENAPI_JSON).into_response()
}

pub async fn scalar() -> Html<&'static str> {
    Html(SCALAR_HTML)
}
