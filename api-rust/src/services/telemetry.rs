//! Optional usage telemetry to Azure Cosmos DB for NoSQL.
//!
//! Mirrors api-nodejs: Entra ID over the Cosmos REST API, with no account key and no Azure SDK.
//! In App Service the token comes from the managed identity endpoint (`IDENTITY_ENDPOINT` /
//! `IDENTITY_HEADER`); locally it comes from the developer's `az login` session via the Azure CLI.
//!
//! Initialization is synchronous on the startup path and bounded at 10 s; writes are strictly
//! fire-and-forget. A missing, bad or unreachable endpoint only ever disables telemetry — it never
//! fails startup or a request (docs/design/api-contract.md §4, further clarification 4).

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use chrono::{SecondsFormat, Utc};
use reqwest::Method;
use serde::Serialize;
use tokio::sync::Mutex;
use tracing::{info, warn};

use crate::services::capabilities::ENGINE_KEY;

const INIT_TIMEOUT: Duration = Duration::from_secs(10);
const HTTP_TIMEOUT: Duration = Duration::from_secs(5);
const COSMOS_REST_API_VERSION: &str = "2018-12-31";
/// Refresh this long before the token actually expires, so an in-flight write never races expiry.
const TOKEN_REFRESH_SKEW_SECS: u64 = 5 * 60;

/// The standardized 12-field document, identical camelCase on every backend.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TelemetryDocument {
    pub id: String,
    pub engine_key: &'static str,
    pub timestamp: String,
    pub host: String,
    pub user_agent: String,
    pub pattern: Option<String>,
    pub text: Option<String>,
    pub replace: Option<String>,
    pub options: i64,
    pub duration_ms: u64,
    pub match_count: usize,
    pub error: Option<String>,
}

#[derive(Clone, Default)]
pub struct Telemetry {
    cosmos: Option<Arc<Cosmos>>,
}

struct Cosmos {
    http: reqwest::Client,
    /// Account endpoint with a trailing slash, e.g. `https://acct.documents.azure.com:443/`.
    endpoint: String,
    /// The OAuth resource: the account origin with no port and no path.
    resource: String,
    docs_path: String,
    token: Mutex<Option<CachedToken>>,
}

struct CachedToken {
    value: String,
    expires_at: u64,
}

impl Telemetry {
    /// Never fails. An empty endpoint disables telemetry silently; anything else that goes wrong
    /// is logged as a warning and also leaves it disabled for the lifetime of the process.
    pub async fn init(endpoint: &str, database: &str, container: &str) -> Self {
        let endpoint = endpoint.trim();
        if endpoint.is_empty() {
            info!("COSMOS_ENDPOINT is empty; telemetry is disabled.");
            return Self::default();
        }
        let Some(host) = endpoint
            .strip_prefix("https://")
            .and_then(|rest| rest.split(['/', ':']).next())
            .filter(|host| !host.is_empty())
        else {
            warn!("COSMOS_ENDPOINT is not an https URL; telemetry is disabled.");
            return Self::default();
        };

        let http = match reqwest::Client::builder().timeout(HTTP_TIMEOUT).build() {
            Ok(http) => http,
            Err(e) => {
                warn!("Cosmos DB telemetry initialization failed; telemetry is disabled: {e}");
                return Self::default();
            }
        };

        let cosmos = Arc::new(Cosmos {
            http,
            endpoint: if endpoint.ends_with('/') {
                endpoint.to_owned()
            } else {
                format!("{endpoint}/")
            },
            resource: format!("https://{host}"),
            docs_path: format!("dbs/{database}/colls/{container}/docs"),
            token: Mutex::new(None),
        });

        // Without this round trip the first token acquisition — and any 403 from a missing role
        // assignment — would be deferred to the first write and lost. Reading the container is
        // covered by the readMetadata action of Cosmos DB Built-in Data Contributor, which cannot
        // create anything: the container must already exist, partitioned on /timestamp.
        let container_path = format!("dbs/{database}/colls/{container}");
        let probe = cosmos.request(Method::GET, &container_path, None);
        match tokio::time::timeout(INIT_TIMEOUT, probe).await {
            Ok(Ok(())) => {
                info!("Cosmos DB telemetry enabled.");
                Self {
                    cosmos: Some(cosmos),
                }
            }
            Ok(Err(e)) => {
                warn!("Cosmos DB telemetry initialization failed; telemetry is disabled: {e}");
                Self::default()
            }
            Err(_) => {
                warn!(
                    "Cosmos DB telemetry initialization exceeded {} ms; starting without it.",
                    INIT_TIMEOUT.as_millis()
                );
                Self::default()
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn build_document(
        host: String,
        user_agent: String,
        pattern: Option<String>,
        text: Option<String>,
        replace: Option<String>,
        options: i64,
        duration_ms: u64,
        match_count: usize,
        error: Option<String>,
    ) -> TelemetryDocument {
        TelemetryDocument {
            id: uuid::Uuid::new_v4().to_string(),
            engine_key: ENGINE_KEY,
            timestamp: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
            host,
            user_agent,
            pattern,
            text,
            replace,
            options,
            duration_ms,
            match_count,
            error,
        }
    }

    /// Fire-and-forget: spawns the write and returns immediately. Every error is swallowed (logged
    /// at warning level), so a Cosmos outage can never delay, alter or fail a response.
    pub fn send(&self, document: TelemetryDocument) {
        let Some(cosmos) = self.cosmos.clone() else {
            return;
        };
        tokio::spawn(async move {
            let partition_key = document.timestamp.clone();
            let body = match serde_json::to_value(&document) {
                Ok(body) => body,
                Err(e) => return warn!("Telemetry write failed: {e}"),
            };
            if let Err(e) = cosmos
                .request(Method::POST, &cosmos.docs_path, Some((partition_key, body)))
                .await
            {
                warn!("Telemetry write failed: {e}");
            }
        });
    }
}

impl Cosmos {
    /// One authenticated Cosmos data-plane call.
    ///
    /// The RBAC scheme is `type=aad&ver=1.0&sig=<token>`, and the whole string is URL-encoded —
    /// Cosmos decodes the header before parsing it, so an unencoded `&` splits it and yields 401.
    async fn request(
        &self,
        method: Method,
        path: &str,
        document: Option<(String, serde_json::Value)>,
    ) -> Result<(), String> {
        let token = self.token().await?;
        let mut request = self
            .http
            .request(method.clone(), format!("{}{path}", self.endpoint))
            .header(
                "Authorization",
                percent_encode(&format!("type=aad&ver=1.0&sig={token}")),
            )
            .header(
                "x-ms-date",
                Utc::now().format("%a, %d %b %Y %H:%M:%S GMT").to_string(),
            )
            .header("x-ms-version", COSMOS_REST_API_VERSION);
        if let Some((partition_key, body)) = document {
            // Over REST the partition key must be sent explicitly, as a JSON array, and must match
            // the container's /timestamp path or every write fails with a partition key mismatch.
            let header = serde_json::to_string(&[partition_key]).map_err(|e| e.to_string())?;
            request = request
                .header("x-ms-documentdb-partitionkey", header)
                .json(&body);
        }

        let response = request
            .send()
            .await
            .map_err(|e| format!("Cosmos {method} {path} failed: {e}"))?;
        let status = response.status();
        if status.is_success() {
            return Ok(());
        }
        let detail: String = response
            .text()
            .await
            .unwrap_or_default()
            .chars()
            .take(200)
            .collect();
        Err(format!(
            "Cosmos {method} {path} returned HTTP {} {detail}",
            status.as_u16()
        ))
    }

    /// Returns a cached bearer token, refreshing shortly before expiry. The lock is held across
    /// the refresh, so a burst of writes shares one token request instead of stampeding it.
    async fn token(&self) -> Result<String, String> {
        let mut cached = self.token.lock().await;
        if let Some(token) = cached.as_ref()
            && now_secs() + TOKEN_REFRESH_SKEW_SECS < token.expires_at
        {
            return Ok(token.value.clone());
        }
        let fresh = match (
            std::env::var("IDENTITY_ENDPOINT"),
            std::env::var("IDENTITY_HEADER"),
        ) {
            (Ok(endpoint), Ok(header)) if !endpoint.is_empty() && !header.is_empty() => {
                self.managed_identity_token(&endpoint, &header).await?
            }
            _ => azure_cli_token(&self.resource).await?,
        };
        let value = fresh.value.clone();
        *cached = Some(fresh);
        Ok(value)
    }

    /// App Service injects IDENTITY_ENDPOINT/IDENTITY_HEADER; the header proves the caller is
    /// inside the container.
    async fn managed_identity_token(
        &self,
        endpoint: &str,
        header: &str,
    ) -> Result<CachedToken, String> {
        #[derive(serde::Deserialize)]
        struct Body {
            access_token: String,
            expires_on: serde_json::Value,
        }
        let url = format!(
            "{endpoint}?api-version=2019-08-01&resource={}",
            percent_encode(&self.resource)
        );
        let response = self
            .http
            .get(url)
            .header("X-IDENTITY-HEADER", header)
            .send()
            .await
            .map_err(|e| format!("managed identity endpoint failed: {e}"))?;
        if !response.status().is_success() {
            // Deliberately status-only: the body can echo request details and must never be logged.
            return Err(format!(
                "managed identity endpoint returned HTTP {}",
                response.status().as_u16()
            ));
        }
        let body: Body = response
            .json()
            .await
            .map_err(|e| format!("managed identity response: {e}"))?;
        Ok(CachedToken {
            value: body.access_token,
            expires_at: parse_epoch(&body.expires_on).unwrap_or_else(now_secs),
        })
    }
}

/// Local-development fallback: the token of the developer's `az login` session. Never reached in
/// App Service, which always provides the managed identity endpoint.
async fn azure_cli_token(resource: &str) -> Result<CachedToken, String> {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Body {
        access_token: String,
        #[serde(rename = "expires_on")]
        expires_on: Option<serde_json::Value>,
    }
    let args = [
        "account",
        "get-access-token",
        "--resource",
        resource,
        "--output",
        "json",
    ];
    // `az` is a .cmd shim on Windows, which CreateProcess cannot launch directly.
    let mut command = if cfg!(windows) {
        let mut c = tokio::process::Command::new("cmd");
        c.arg("/C").arg("az");
        c
    } else {
        tokio::process::Command::new("az")
    };
    let output = command
        .args(args)
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|e| {
            format!(
                "no managed identity endpoint is available and the Azure CLI could not run: {e}"
            )
        })?;
    if !output.status.success() {
        return Err(
            "no managed identity endpoint is available and `az account get-access-token` failed; \
                    run `az login`, or leave COSMOS_ENDPOINT empty to disable telemetry"
                .into(),
        );
    }
    let body: Body = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("Azure CLI token response: {e}"))?;
    let expires_at = body
        .expires_on
        .as_ref()
        .and_then(parse_epoch)
        // Older CLIs only report a local-time `expiresOn`; cache briefly rather than parse it.
        .unwrap_or_else(|| now_secs() + TOKEN_REFRESH_SKEW_SECS + 60);
    Ok(CachedToken {
        value: body.access_token,
        expires_at,
    })
}

/// `expires_on` is epoch seconds, as a string on the managed identity endpoint and a number on
/// the Azure CLI.
fn parse_epoch(value: &serde_json::Value) -> Option<u64> {
    match value {
        serde_json::Value::Number(n) => n.as_u64(),
        serde_json::Value::String(s) => s.parse().ok(),
        _ => None,
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// RFC 3986 percent-encoding of everything but the unreserved characters.
fn percent_encode(value: &str) -> String {
    value
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}
