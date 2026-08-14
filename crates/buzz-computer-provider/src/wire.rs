//! The stdin/stdout JSON contract (spec `docs/computer-provider.md`).
//!
//! One process per operation: one JSON object in, one JSON object out. These
//! types are the shared, provider-agnostic shape of that contract — a
//! provider binary (the mock in this crate, later `buzz-backend-orgo`)
//! deserializes `Request` and serializes `Response`; the fixtures in
//! `tests/fixtures/provider-wire/` are the arbiter every provider is checked
//! against (see ADR 0001 for why this mirrors `buzz-backend-kubernetes`'s
//! wire idiom instead of extending it).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The wire-contract version this crate speaks.
pub const PROTOCOL_VERSION: u32 = 1;

/// Request envelope. `op` discriminates; unknown ops are an in-band
/// `invalid_request` error, not a parse failure a caller can't attribute.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum Request {
    Info,
    Provision(ProvisionRequest),
    Assign(AssignRequest),
    Start(ComputerRef),
    Stop(ComputerRef),
    Restart(ComputerRef),
    Status(ComputerRef),
    Screenshot(ComputerRef),
    Connect(ComputerRef),
    Exec(ExecRequest),
    Upload(TransferRequest),
    Download(TransferRequest),
    Clone(CloneRequest),
    Destroy(ComputerRef),
    Usage(UsageRequest),
}

impl Request {
    /// The capability name this request exercises, for the `capabilities()`
    /// gate (spec §Capability negotiation). `info` has no capability of its
    /// own — it is how a caller learns the rest.
    pub fn capability(&self) -> Option<&'static str> {
        match self {
            Request::Info => None,
            Request::Provision(_) => Some("provision"),
            Request::Assign(_) => Some("assign"),
            Request::Start(_) => Some("start"),
            Request::Stop(_) => Some("stop"),
            Request::Restart(_) => Some("restart"),
            Request::Status(_) => Some("status"),
            Request::Screenshot(_) => Some("screenshot"),
            Request::Connect(_) => Some("connect"),
            Request::Exec(_) => Some("exec"),
            Request::Upload(_) => Some("upload"),
            Request::Download(_) => Some("download"),
            Request::Clone(_) => Some("clone"),
            Request::Destroy(_) => Some("destroy"),
            Request::Usage(_) => Some("usage"),
        }
    }
}

/// A reference to an existing computer, common to every op that isn't
/// `info` or `provision`. `idempotency_key` is absent from read-only ops
/// (`status`, `screenshot`, `connect`, `download`, `usage`) at the type
/// level would be nice, but the wire tag makes that a lot of near-duplicate
/// structs for no behavioral difference — a provider simply ignores the key
/// on read-only ops if a caller sends one.
#[derive(Debug, Clone, Deserialize)]
pub struct ComputerRef {
    pub computer_id: String,
    pub agent_identity: String,
    #[serde(default)]
    pub idempotency_key: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ResourceSpec {
    #[serde(default)]
    pub cpu: Option<String>,
    #[serde(default)]
    pub memory: Option<String>,
    #[serde(default)]
    pub disk_gb: Option<u32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProvisionRequest {
    pub agent_identity: String,
    pub template: String,
    #[serde(default)]
    pub resources: ResourceSpec,
    #[serde(default)]
    pub idempotency_key: Option<String>,
    /// Provider-specific config. MUST NOT contain plaintext credentials —
    /// see spec §Secret-reference rule; enforced by
    /// `validate_no_plaintext_secrets`, not left to convention.
    #[serde(default)]
    pub provider_config: serde_json::Value,
}

/// Bind an agent identity to a computer that already exists outside this
/// contract's `provision` path (e.g. a human pre-created it in the
/// provider's console). Distinct from `provision` because it never creates
/// provider-side resources — only ever workspace-side ownership.
#[derive(Debug, Clone, Deserialize)]
pub struct AssignRequest {
    pub agent_identity: String,
    pub computer_id: String,
    #[serde(default)]
    pub idempotency_key: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ExecRequest {
    pub computer_id: String,
    pub agent_identity: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub timeout_seconds: Option<u32>,
    #[serde(default)]
    pub idempotency_key: Option<String>,
}

/// Covers both `upload` (content_base64 required on the request) and
/// `download` (content_base64 absent on the request, present on the
/// response) — one struct because the two ops differ only in which side
/// carries the bytes, not in addressing.
#[derive(Debug, Clone, Deserialize)]
pub struct TransferRequest {
    pub computer_id: String,
    pub agent_identity: String,
    pub path: String,
    #[serde(default)]
    pub content_base64: Option<String>,
    #[serde(default)]
    pub idempotency_key: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CloneRequest {
    pub computer_id: String,
    pub agent_identity: String,
    pub target_identity: String,
    #[serde(default)]
    pub idempotency_key: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UsageRequest {
    pub computer_id: String,
    pub agent_identity: String,
    #[serde(default)]
    pub since: Option<String>,
}

// ---------------------------------------------------------------------
// Responses
// ---------------------------------------------------------------------

/// Response envelope. Serialized flat — every variant's struct carries its
/// own `ok` field — because a caller reads `ok`/`error`/`error_class` off
/// the top level without knowing which op it sent for (mirrors
/// `buzz-backend-kubernetes::wire::Response`).
#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum Response {
    Info(InfoResponse),
    Computer(ComputerResponse),
    Screenshot(ScreenshotResponse),
    Exec(ExecResponse),
    Transfer(TransferResponse),
    Usage(UsageResponse),
    Error(ErrorResponse),
}

#[derive(Debug, Serialize)]
pub struct InfoResponse {
    pub ok: bool,
    pub protocol_version: u32,
    pub name: String,
    pub capabilities: Vec<String>,
    pub config_schema: serde_json::Value,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ComputerStatus {
    Provisioning,
    Running,
    Stopped,
    Restarting,
    Destroyed,
    Error,
}

#[derive(Debug, Serialize)]
pub struct ComputerResponse {
    pub ok: bool,
    pub computer_id: String,
    pub agent_identity: String,
    pub status: ComputerStatus,
    pub provider: String,
    pub created_at: String,
    pub updated_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connect_url: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ScreenshotResponse {
    pub ok: bool,
    pub computer_id: String,
    pub captured_at: String,
    pub mime_type: String,
    pub image_base64: String,
}

#[derive(Debug, Serialize)]
pub struct ExecResponse {
    pub ok: bool,
    pub computer_id: String,
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub duration_ms: u64,
}

#[derive(Debug, Serialize)]
pub struct TransferResponse {
    pub ok: bool,
    pub computer_id: String,
    pub path: String,
    pub bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_base64: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct UsageResponse {
    pub ok: bool,
    pub computer_id: String,
    pub interval_start: String,
    pub interval_end: String,
    pub cpu_seconds: f64,
    pub memory_gb_hours: f64,
    pub disk_gb: f64,
    pub cost_usd_cents: u64,
}

/// Retryable classes are exactly the ones a caller may retry the identical
/// request (same `idempotency_key`) with backoff. Terminal classes require
/// caller-side correction (spec §Error taxonomy).
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ErrorClass {
    NotFound,
    Unauthorized,
    InvalidRequest,
    Conflict,
    QuotaExceeded,
    Unavailable,
    Timeout,
    Internal,
}

impl ErrorClass {
    pub fn retryable(self) -> bool {
        matches!(
            self,
            ErrorClass::Unavailable | ErrorClass::Timeout | ErrorClass::Internal
        )
    }
}

#[derive(Debug, Serialize)]
pub struct ErrorResponse {
    pub ok: bool,
    pub error: String,
    pub error_class: ErrorClass,
}

/// Builds the error variant of [`Response`] directly, since every call site
/// wants the enum-wrapped form and never the bare `ErrorResponse`.
pub fn error_response(error_class: ErrorClass, error: impl Into<String>) -> Response {
    Response::Error(ErrorResponse {
        ok: false,
        error: error.into(),
        error_class,
    })
}

/// Keys that carry credentials MUST reference a secret store rather than
/// embed a value (spec §Secret-reference rule). Substring, not suffix: a
/// suffix-only check (`_key`, `_token`, ...) misses exactly the field names
/// the spec's own example encourages, like `orgo_api_key_ref` — the `_ref`
/// suffix is what marks a field as *allowed* to hold a live reference, but
/// nothing stops the value inside it from being plaintext anyway, and a
/// suffix match on `_key` never even looks at that field. Matching the
/// marker word anywhere in the key catches `orgo_api_key_ref`,
/// `api_key`, `ORGO_TOKEN`, etc., at the cost of also flagging incidental
/// names like `keyboard_layout` — over-flagging a config field is a caller
/// annoyance; under-flagging a credential is a leak, so this errs toward
/// the former.
const SECRET_KEY_MARKERS: &[&str] = &["key", "token", "secret", "password", "credential"];
const SECRET_REF_PREFIX: &str = "secretref://";

/// Rejects any object field (recursively) whose key looks like a credential
/// but whose value isn't a `secretref://` reference. Returns the offending
/// key path for a caller-actionable error message.
pub fn validate_no_plaintext_secrets(value: &serde_json::Value) -> Result<(), String> {
    fn walk(value: &serde_json::Value, path: &mut Vec<String>, out: &mut Option<String>) {
        if out.is_some() {
            return;
        }
        match value {
            serde_json::Value::Object(map) => {
                for (key, v) in map {
                    let lower = key.to_ascii_lowercase();
                    let looks_secret = SECRET_KEY_MARKERS
                        .iter()
                        .any(|marker| lower.contains(marker));
                    if looks_secret {
                        let is_ref = v.as_str().is_some_and(|s| s.starts_with(SECRET_REF_PREFIX));
                        if !is_ref {
                            path.push(key.clone());
                            *out = Some(path.join("."));
                            path.pop();
                            return;
                        }
                    }
                    path.push(key.clone());
                    walk(v, path, out);
                    path.pop();
                    if out.is_some() {
                        return;
                    }
                }
            }
            serde_json::Value::Array(items) => {
                for (i, v) in items.iter().enumerate() {
                    path.push(i.to_string());
                    walk(v, path, out);
                    path.pop();
                    if out.is_some() {
                        return;
                    }
                }
            }
            _ => {}
        }
    }

    let mut path = Vec::new();
    let mut out = None;
    walk(value, &mut path, &mut out);
    match out {
        Some(field) => Err(format!(
            "provider_config.{field} looks like a credential but is not a `{SECRET_REF_PREFIX}` reference"
        )),
        None => Ok(()),
    }
}

/// Full-capability list a provider MAY declare. `info.capabilities` for a
/// given provider is a subset; the mock declares all of them.
pub const ALL_CAPABILITIES: &[&str] = &[
    "provision",
    "assign",
    "start",
    "stop",
    "restart",
    "status",
    "screenshot",
    "connect",
    "exec",
    "upload",
    "download",
    "clone",
    "destroy",
    "usage",
];

pub type ProviderConfigSchema = BTreeMap<String, serde_json::Value>;
