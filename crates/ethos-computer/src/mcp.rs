use crate::{ComputerProvider, OrgoProvider, ProviderError};
use rmcp::{
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::{CallToolResult, Content, ServerCapabilities, ServerInfo},
    tool, tool_handler, tool_router,
    transport::stdio,
    ErrorData, ServerHandler, ServiceExt,
};
use schemars::JsonSchema;
use serde::Deserialize;
use std::sync::Arc;

#[derive(Clone)]
pub struct ComputerMcp {
    provider: Arc<OrgoProvider>,
    computer_id: String,
    allow_exec: bool,
    tool_router: ToolRouter<ComputerMcp>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommandParams {
    /// A command approved by the surrounding agent policy.
    pub command: String,
}

impl ComputerMcp {
    pub fn from_env() -> Result<Self, ProviderError> {
        let computer_id = std::env::var("ORGO_COMPUTER_ID").map_err(|_| {
            ProviderError::InvalidConfiguration("ORGO_COMPUTER_ID is not set".to_owned())
        })?;
        if computer_id.trim().is_empty() || computer_id.contains('/') {
            return Err(ProviderError::InvalidComputerId);
        }
        Ok(Self {
            provider: Arc::new(OrgoProvider::from_env()?),
            computer_id,
            allow_exec: std::env::var("ETHOS_COMPUTER_ALLOW_EXEC")
                .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
                .unwrap_or(false),
            tool_router: Self::tool_router(),
        })
    }

    fn text<T: serde::Serialize>(value: &T) -> Result<CallToolResult, ErrorData> {
        let body = serde_json::to_string_pretty(value).map_err(|error| {
            ErrorData::internal_error(format!("could not encode computer result: {error}"), None)
        })?;
        Ok(CallToolResult::success(vec![Content::text(body)]))
    }

    fn provider_error(error: ProviderError) -> ErrorData {
        ErrorData::internal_error(error.to_string(), None)
    }
}

#[tool_router]
impl ComputerMcp {
    #[tool(
        name = "computer_status",
        description = "Read the assigned computer's provider status and durable metadata. Connection tokens are never returned."
    )]
    async fn computer_status(&self) -> Result<CallToolResult, ErrorData> {
        let computer = self
            .provider
            .get(&self.computer_id)
            .await
            .map_err(Self::provider_error)?;
        Self::text(&computer)
    }

    #[tool(
        name = "computer_start",
        description = "Start the assigned persistent computer and return its status read-back."
    )]
    async fn computer_start(&self) -> Result<CallToolResult, ErrorData> {
        let computer = self
            .provider
            .start(&self.computer_id)
            .await
            .map_err(Self::provider_error)?;
        Self::text(&computer)
    }

    #[tool(
        name = "computer_stop",
        description = "Stop the assigned persistent computer while preserving its state."
    )]
    async fn computer_stop(&self) -> Result<CallToolResult, ErrorData> {
        let computer = self
            .provider
            .stop(&self.computer_id)
            .await
            .map_err(Self::provider_error)?;
        Self::text(&computer)
    }

    #[tool(
        name = "computer_restart",
        description = "Restart the assigned persistent computer and return its status read-back."
    )]
    async fn computer_restart(&self) -> Result<CallToolResult, ErrorData> {
        let computer = self
            .provider
            .restart(&self.computer_id)
            .await
            .map_err(Self::provider_error)?;
        Self::text(&computer)
    }

    #[tool(
        name = "computer_screenshot",
        description = "Capture the assigned computer's current desktop and return its evidence URL."
    )]
    async fn computer_screenshot(&self) -> Result<CallToolResult, ErrorData> {
        let screenshot = self
            .provider
            .screenshot(&self.computer_id)
            .await
            .map_err(Self::provider_error)?;
        Self::text(&screenshot)
    }

    #[tool(
        name = "computer_exec",
        description = "Run a shell command on the assigned computer. Disabled unless ETHOS_COMPUTER_ALLOW_EXEC is explicitly enabled by the operator."
    )]
    async fn computer_exec(
        &self,
        Parameters(params): Parameters<CommandParams>,
    ) -> Result<CallToolResult, ErrorData> {
        if !self.allow_exec {
            return Err(ErrorData::invalid_params(
                "computer_exec is disabled; set ETHOS_COMPUTER_ALLOW_EXEC only when the agent policy permits shell access".to_owned(),
                None,
            ));
        }
        if params.command.trim().is_empty() {
            return Err(ErrorData::invalid_params(
                "command must not be empty".to_owned(),
                None,
            ));
        }
        let result = self
            .provider
            .exec(&self.computer_id, &params.command)
            .await
            .map_err(Self::provider_error)?;
        Self::text(&result)
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for ComputerMcp {
    fn get_info(&self) -> ServerInfo {
        ServerInfo::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(rmcp::model::Implementation::new(
                "ethos-computer-mcp",
                env!("CARGO_PKG_VERSION"),
            ))
            .with_instructions("This MCP server exposes only the configured assigned computer. It never returns provider API keys or human connection tokens. Shell execution is deny-by-default.")
    }
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let server = ComputerMcp::from_env()?;
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async move {
            let service = server.serve(stdio()).await?;
            service.waiting().await?;
            Ok::<(), Box<dyn std::error::Error>>(())
        })
}
