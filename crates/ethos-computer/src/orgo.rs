use crate::{
    CommandResult, Computer, ComputerCapabilities, ComputerConnection, ComputerProvider,
    ComputerStatus, ProviderError, ProviderResult, ProvisionRequest, Screenshot,
};
use async_trait::async_trait;
use reqwest::{Client, RequestBuilder, StatusCode};
use serde::{de::DeserializeOwned, Deserialize, Serialize};

const DEFAULT_API_BASE_URL: &str = "https://www.orgo.ai/api";

/// Orgo's API client. The API key is retained only in memory and is never
/// included in Debug output, serialized state, or provider responses.
pub struct OrgoProvider {
    client: Client,
    api_base_url: String,
    api_key: String,
}

impl OrgoProvider {
    pub fn new(
        api_key: impl Into<String>,
        api_base_url: impl Into<String>,
    ) -> ProviderResult<Self> {
        let api_key = api_key.into();
        let api_base_url = api_base_url.into().trim_end_matches('/').to_owned();
        if api_key.trim().is_empty() {
            return Err(ProviderError::InvalidConfiguration(
                "ORGO_API_KEY is empty".to_owned(),
            ));
        }
        if !api_base_url.starts_with("https://") {
            return Err(ProviderError::InvalidConfiguration(
                "Orgo API base URL must use HTTPS".to_owned(),
            ));
        }
        Ok(Self {
            client: Client::new(),
            api_base_url,
            api_key,
        })
    }

    pub fn from_env() -> ProviderResult<Self> {
        let api_key = std::env::var("ORGO_API_KEY").map_err(|_| {
            ProviderError::InvalidConfiguration("ORGO_API_KEY is not set".to_owned())
        })?;
        let base_url =
            std::env::var("ORGO_API_BASE_URL").unwrap_or_else(|_| DEFAULT_API_BASE_URL.to_owned());
        Self::new(api_key, base_url)
    }

    fn path(&self, suffix: &str) -> String {
        format!("{}{suffix}", self.api_base_url)
    }

    fn computer_path(&self, computer_id: &str, suffix: &str) -> ProviderResult<String> {
        if computer_id.is_empty() || computer_id.contains('/') {
            return Err(ProviderError::InvalidComputerId);
        }
        Ok(self.path(&format!("/computers/{computer_id}{suffix}")))
    }

    async fn send_json<T: DeserializeOwned>(
        &self,
        request: RequestBuilder,
        operation: &'static str,
    ) -> ProviderResult<T> {
        let response = request
            .bearer_auth(&self.api_key)
            .send()
            .await
            .map_err(|source| ProviderError::Transport { operation, source })?;
        let status = response.status();
        if !status.is_success() {
            return Err(ProviderError::HttpStatus { operation, status });
        }
        response
            .json::<T>()
            .await
            .map_err(|source| ProviderError::Decode { operation, source })
    }

    async fn send_empty(
        &self,
        request: RequestBuilder,
        operation: &'static str,
    ) -> ProviderResult<()> {
        let response = request
            .bearer_auth(&self.api_key)
            .send()
            .await
            .map_err(|source| ProviderError::Transport { operation, source })?;
        let status = response.status();
        if status.is_success() {
            Ok(())
        } else {
            Err(ProviderError::HttpStatus { operation, status })
        }
    }

    async fn fetch_record(&self, computer_id: &str) -> ProviderResult<OrgoComputer> {
        let url = self.computer_path(computer_id, "")?;
        self.send_json(self.client.get(url), "get").await
    }
}

#[derive(Debug, Deserialize)]
struct OrgoComputer {
    id: String,
    name: String,
    #[serde(default)]
    workspace_id: String,
    #[serde(default)]
    os: String,
    #[serde(default)]
    ram: u32,
    #[serde(default)]
    cpu: u32,
    #[serde(default)]
    status: String,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    instance_id: Option<String>,
    #[serde(default)]
    connection_url: Option<String>,
    #[serde(default)]
    vnc_password: Option<String>,
}

impl OrgoComputer {
    fn durable(&self) -> Computer {
        Computer {
            id: self.id.clone(),
            name: self.name.clone(),
            provider: "orgo".to_owned(),
            workspace_id: self.workspace_id.clone(),
            status: ComputerStatus::from_provider(&self.status),
            os: self.os.clone(),
            ram_gb: self.ram,
            cpu: self.cpu,
            dashboard_url: self.url.clone(),
            instance_id: self.instance_id.clone(),
        }
    }
}

#[derive(Debug, Serialize)]
struct CreateComputer {
    workspace_id: String,
    name: String,
    os: String,
    ram: u32,
    cpu: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    auto_stop_minutes: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct ScreenshotResponse {
    image: String,
}

#[derive(Debug, Serialize)]
struct BashRequest<'a> {
    command: &'a str,
}

#[derive(Debug, Deserialize)]
struct BashResponse {
    output: String,
}

#[derive(Debug, Deserialize)]
struct LifecycleResponse {
    #[allow(dead_code)]
    success: bool,
}

#[async_trait]
impl ComputerProvider for OrgoProvider {
    fn provider_id(&self) -> &'static str {
        "orgo"
    }

    fn capabilities(&self) -> ComputerCapabilities {
        ComputerCapabilities {
            persistent_state: true,
            browser: true,
            shell: true,
            screenshot: true,
            human_connection: true,
        }
    }

    async fn provision(&self, request: ProvisionRequest) -> ProviderResult<Computer> {
        let payload = CreateComputer {
            workspace_id: request.workspace_id,
            name: request.name,
            os: request.os,
            ram: request.ram_gb,
            cpu: request.cpu,
            auto_stop_minutes: request.auto_stop_minutes,
        };
        let response: OrgoComputer = self
            .send_json(
                self.client.post(self.path("/computers")).json(&payload),
                "provision",
            )
            .await?;
        Ok(response.durable())
    }

    async fn get(&self, computer_id: &str) -> ProviderResult<Computer> {
        Ok(self.fetch_record(computer_id).await?.durable())
    }

    async fn start(&self, computer_id: &str) -> ProviderResult<Computer> {
        let url = self.computer_path(computer_id, "/start")?;
        let _: LifecycleResponse = self.send_json(self.client.post(url), "start").await?;
        self.get(computer_id).await
    }

    async fn stop(&self, computer_id: &str) -> ProviderResult<Computer> {
        let url = self.computer_path(computer_id, "/stop")?;
        let _: LifecycleResponse = self.send_json(self.client.post(url), "stop").await?;
        self.get(computer_id).await
    }

    async fn restart(&self, computer_id: &str) -> ProviderResult<Computer> {
        let url = self.computer_path(computer_id, "/restart")?;
        self.send_empty(self.client.post(url), "restart").await?;
        self.get(computer_id).await
    }

    async fn screenshot(&self, computer_id: &str) -> ProviderResult<Screenshot> {
        let url = self.computer_path(computer_id, "/screenshot")?;
        let response: ScreenshotResponse =
            self.send_json(self.client.get(url), "screenshot").await?;
        if response.image.trim().is_empty() {
            return Err(ProviderError::MissingField {
                operation: "screenshot",
                field: "image",
            });
        }
        Ok(Screenshot {
            image_url: response.image,
        })
    }

    async fn exec(&self, computer_id: &str, command: &str) -> ProviderResult<CommandResult> {
        if command.trim().is_empty() {
            return Err(ProviderError::InvalidConfiguration(
                "computer command is empty".to_owned(),
            ));
        }
        let url = self.computer_path(computer_id, "/bash")?;
        let response: BashResponse = self
            .send_json(self.client.post(url).json(&BashRequest { command }), "exec")
            .await?;
        Ok(CommandResult {
            output: response.output,
        })
    }

    async fn connect(&self, computer_id: &str) -> ProviderResult<ComputerConnection> {
        let record = self.fetch_record(computer_id).await?;
        let url = record.connection_url.ok_or(ProviderError::MissingField {
            operation: "connect",
            field: "connection_url",
        })?;
        Ok(ComputerConnection {
            url,
            ephemeral_token: record.vnc_password,
        })
    }

    async fn destroy(&self, computer_id: &str) -> ProviderResult<()> {
        let url = self.computer_path(computer_id, "")?;
        let response = self
            .client
            .delete(url)
            .bearer_auth(&self.api_key)
            .send()
            .await
            .map_err(|source| ProviderError::Transport {
                operation: "destroy",
                source,
            })?;
        if response.status() == StatusCode::NOT_FOUND || response.status().is_success() {
            Ok(())
        } else {
            Err(ProviderError::HttpStatus {
                operation: "destroy",
                status: response.status(),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_non_https_configuration() {
        let error = match OrgoProvider::new("secret", "http://localhost/api") {
            Ok(_) => panic!("non-HTTPS configuration was accepted"),
            Err(error) => error,
        };
        assert!(error.to_string().contains("HTTPS"));
    }

    #[test]
    fn refuses_empty_api_key() {
        let error = match OrgoProvider::new(" ", DEFAULT_API_BASE_URL) {
            Ok(_) => panic!("empty API key was accepted"),
            Err(error) => error,
        };
        assert!(error.to_string().contains("ORGO_API_KEY"));
    }

    #[test]
    fn connection_debug_redacts_token() {
        let connection = ComputerConnection {
            url: "https://example.invalid".to_owned(),
            ephemeral_token: Some("do-not-leak".to_owned()),
        };
        assert!(!format!("{connection:?}").contains("do-not-leak"));
    }
}
