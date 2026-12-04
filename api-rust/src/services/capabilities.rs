//! Builds the capability document for `GET /api/capabilities`.

use std::sync::LazyLock;

use crate::models::{Capabilities, Features, Limits, Runtime};
use crate::options::{DEFAULT_OPTIONS, REGISTRY};
use crate::services::regex_processor::REGEX_TIMEOUT;
use crate::{
    MAX_REQUEST_BODY_BYTES, PATTERN_MAX_LENGTH, REPLACE_MAX_LENGTH, REQUEST_TIMEOUT,
    TEXT_MAX_LENGTH,
};

/// The single source of truth for this engine's identifier, reported by `GET /api/capabilities`
/// and reused unchanged by the telemetry service so the two can never drift apart.
pub const ENGINE_KEY: &str = "RUST";

pub const ENGINE_NAME: &str = "Rust";

/// Static for the lifetime of the process, which is why the response is cacheable for 24 hours.
pub static CAPABILITIES: LazyLock<Capabilities> = LazyLock::new(|| {
    let os = os_info::get();
    Capabilities {
        engine_key: ENGINE_KEY,
        engine_name: ENGINE_NAME,
        contract_version: "1.0",
        runtime: Runtime {
            os: format!(
                "{} {} {}",
                os.os_type(),
                os.version(),
                std::env::consts::ARCH
            ),
            framework: format!(
                "Rust {} (regex {})",
                env!("RUSTC_VERSION"),
                env!("REGEX_CRATE_VERSION")
            ),
        },
        default_options: DEFAULT_OPTIONS,
        limits: Limits {
            pattern_max_length: PATTERN_MAX_LENGTH,
            text_max_length: TEXT_MAX_LENGTH,
            replace_max_length: REPLACE_MAX_LENGTH,
            max_request_body_bytes: MAX_REQUEST_BODY_BYTES,
            regex_timeout_ms: REGEX_TIMEOUT.as_millis() as u64,
            request_timeout_ms: REQUEST_TIMEOUT.as_millis() as u64,
        },
        // "single": `regex::Captures` only exposes the last capture of a repeated group.
        // Only api-dotnet, via Group.Captures, reports "multi".
        features: Features {
            replace: true,
            named_groups: true,
            captures: "single",
        },
        options: REGISTRY,
    }
});
