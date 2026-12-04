//! Wire types. `serde` emits `None` as `null` by default, which is exactly what the contract
//! requires (no null-omission), so no field carries `skip_serializing_if`.

use serde::Serialize;

use crate::options::CapabilityOption;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CaptureResult {
    pub index: usize,
    pub length: usize,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct GroupResult {
    pub name: String,
    pub index: usize,
    pub length: usize,
    pub value: String,
    pub captures: Option<Vec<CaptureResult>>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MatchResult {
    pub name: String,
    pub index: usize,
    pub length: usize,
    pub value: String,
    pub groups: Vec<GroupResult>,
    pub captures: Option<Vec<CaptureResult>>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct RegexResult {
    pub error: Option<String>,
    pub replace: Option<String>,
    pub matches: Vec<MatchResult>,
}

impl RegexResult {
    pub fn empty() -> Self {
        Self {
            error: None,
            replace: None,
            matches: Vec::new(),
        }
    }

    pub fn error(message: impl Into<String>) -> Self {
        Self {
            error: Some(message.into()),
            replace: None,
            matches: Vec::new(),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Runtime {
    pub os: String,
    pub framework: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Limits {
    pub pattern_max_length: usize,
    pub text_max_length: usize,
    pub replace_max_length: usize,
    pub max_request_body_bytes: usize,
    pub regex_timeout_ms: u64,
    pub request_timeout_ms: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Features {
    pub replace: bool,
    pub named_groups: bool,
    pub captures: &'static str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub engine_key: &'static str,
    pub engine_name: &'static str,
    pub contract_version: &'static str,
    pub runtime: Runtime,
    pub default_options: u32,
    pub limits: Limits,
    pub features: Features,
    pub options: &'static [CapabilityOption],
}
