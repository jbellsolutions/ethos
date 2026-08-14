//! Provider-neutral computer lifecycle primitives for Ethos.
//!
//! The relay owns identity and durable workspace metadata. A computer provider
//! owns the replaceable execution body: its desktop, browser profile, files,
//! and running processes. This crate deliberately keeps those concerns
//! separate so an Orgo computer, a Kubernetes desktop, or a local VM can
//! satisfy the same contract.

mod mcp;
mod mock;
mod orgo;
mod wire_adapter;

pub use mcp::run as run_mcp;
pub use mock::MockComputerProvider;
pub use orgo::OrgoProvider;
pub use wire_adapter::handle as handle_wire_request;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::fmt;
use thiserror::Error;

/// A provider capability advertised to the workspace and agent policy layer.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComputerCapabilities {
    pub persistent_state: bool,
    pub browser: bool,
    pub shell: bool,
    pub screenshot: bool,
    pub human_connection: bool,
}

/// Provider-reported lifecycle state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ComputerStatus {
    Creating,
    Starting,
    Running,
    Stopping,
    Stopped,
    Restarting,
    Deleting,
    Error,
    Unknown(String),
}

impl ComputerStatus {
    pub(crate) fn from_provider(value: &str) -> Self {
        match value {
            "creating" => Self::Creating,
            "starting" => Self::Starting,
            "running" => Self::Running,
            "stopping" => Self::Stopping,
            "stopped" => Self::Stopped,
            "restarting" => Self::Restarting,
            "deleting" => Self::Deleting,
            "error" => Self::Error,
            other => Self::Unknown(other.to_owned()),
        }
    }
}

/// Durable, non-secret computer metadata safe to attach to workspace state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Computer {
    pub id: String,
    pub name: String,
    pub provider: String,
    pub workspace_id: String,
    pub status: ComputerStatus,
    pub os: String,
    pub ram_gb: u32,
    pub cpu: u32,
    pub dashboard_url: Option<String>,
    pub instance_id: Option<String>,
}

/// Provider capabilities and identity for a durable workspace binding.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComputerBinding {
    pub agent_pubkey: String,
    pub computer: Computer,
}

/// Requested computer shape. Provider credentials are intentionally absent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProvisionRequest {
    pub workspace_id: String,
    pub agent_pubkey: String,
    pub name: String,
    pub os: String,
    pub ram_gb: u32,
    pub cpu: u32,
    pub auto_stop_minutes: Option<u32>,
}

/// A human/browser connection returned for one moment in time.
///
/// Providers may rotate the connection token on restart. Callers must not
/// serialize this type into workspace events or persist it as computer state.
#[derive(Clone, PartialEq, Eq)]
pub struct ComputerConnection {
    pub url: String,
    pub ephemeral_token: Option<String>,
}

impl fmt::Debug for ComputerConnection {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ComputerConnection")
            .field("url", &self.url)
            .field(
                "ephemeral_token",
                &self.ephemeral_token.as_ref().map(|_| "<redacted>"),
            )
            .finish()
    }
}

/// A screenshot evidence reference. Providers may return a signed URL or a
/// data URI; neither is durable workspace state by itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Screenshot {
    pub image_url: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandResult {
    pub output: String,
}

#[derive(Debug, Error)]
pub enum ProviderError {
    #[error("invalid provider configuration: {0}")]
    InvalidConfiguration(String),
    #[error("invalid computer id")]
    InvalidComputerId,
    #[error("provider request failed during {operation}: {source}")]
    Transport {
        operation: &'static str,
        #[source]
        source: reqwest::Error,
    },
    #[error("provider returned HTTP {status} during {operation}")]
    HttpStatus {
        operation: &'static str,
        status: reqwest::StatusCode,
    },
    #[error("provider response could not be decoded during {operation}: {source}")]
    Decode {
        operation: &'static str,
        #[source]
        source: reqwest::Error,
    },
    #[error("provider response was missing {field} during {operation}")]
    MissingField {
        operation: &'static str,
        field: &'static str,
    },
    #[error("provider state is unavailable")]
    StatePoisoned,
    #[error("computer is not available: {0}")]
    Unavailable(String),
}

pub type ProviderResult<T> = Result<T, ProviderError>;

/// Stable contract used by the workspace integration and deterministic tests.
#[async_trait]
pub trait ComputerProvider: Send + Sync {
    fn provider_id(&self) -> &'static str;

    fn capabilities(&self) -> ComputerCapabilities;

    async fn provision(&self, request: ProvisionRequest) -> ProviderResult<Computer>;

    async fn get(&self, computer_id: &str) -> ProviderResult<Computer>;

    async fn start(&self, computer_id: &str) -> ProviderResult<Computer>;

    async fn stop(&self, computer_id: &str) -> ProviderResult<Computer>;

    async fn restart(&self, computer_id: &str) -> ProviderResult<Computer>;

    async fn screenshot(&self, computer_id: &str) -> ProviderResult<Screenshot>;

    async fn exec(&self, computer_id: &str, command: &str) -> ProviderResult<CommandResult>;

    async fn connect(&self, computer_id: &str) -> ProviderResult<ComputerConnection>;

    async fn destroy(&self, computer_id: &str) -> ProviderResult<()>;
}
