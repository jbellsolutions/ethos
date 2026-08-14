use crate::{
    CommandResult, Computer, ComputerCapabilities, ComputerConnection, ComputerProvider,
    ComputerStatus, ProviderError, ProviderResult, ProvisionRequest, Screenshot,
};
use async_trait::async_trait;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
pub struct MockComputerProvider {
    state: Arc<Mutex<MockState>>,
}

#[derive(Default)]
struct MockState {
    next_id: u64,
    computers: BTreeMap<String, Computer>,
    commands: BTreeMap<String, Vec<String>>,
}

impl MockComputerProvider {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> ProviderResult<std::sync::MutexGuard<'_, MockState>> {
        self.state.lock().map_err(|_| ProviderError::StatePoisoned)
    }

    fn require_id(id: &str) -> ProviderResult<()> {
        if id.is_empty() || id.contains('/') {
            return Err(ProviderError::InvalidComputerId);
        }
        Ok(())
    }
}

#[async_trait]
impl ComputerProvider for MockComputerProvider {
    fn provider_id(&self) -> &'static str {
        "mock"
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
        let mut state = self.lock()?;
        state.next_id += 1;
        let id = format!("mock-computer-{:04}", state.next_id);
        let computer = Computer {
            id: id.clone(),
            name: request.name,
            provider: self.provider_id().to_owned(),
            workspace_id: request.workspace_id,
            status: ComputerStatus::Running,
            os: request.os,
            ram_gb: request.ram_gb,
            cpu: request.cpu,
            dashboard_url: Some(format!("https://mock.invalid/computers/{id}")),
            instance_id: Some(format!("mock-instance-{:04}", state.next_id)),
        };
        state.computers.insert(id, computer.clone());
        Ok(computer)
    }

    async fn get(&self, computer_id: &str) -> ProviderResult<Computer> {
        Self::require_id(computer_id)?;
        self.lock()?
            .computers
            .get(computer_id)
            .cloned()
            .ok_or_else(|| ProviderError::Unavailable(computer_id.to_owned()))
    }

    async fn start(&self, computer_id: &str) -> ProviderResult<Computer> {
        self.set_status(computer_id, ComputerStatus::Running)
    }

    async fn stop(&self, computer_id: &str) -> ProviderResult<Computer> {
        self.set_status(computer_id, ComputerStatus::Stopped)
    }

    async fn restart(&self, computer_id: &str) -> ProviderResult<Computer> {
        self.set_status(computer_id, ComputerStatus::Running)
    }

    async fn screenshot(&self, computer_id: &str) -> ProviderResult<Screenshot> {
        let computer = self.get(computer_id).await?;
        if computer.status != ComputerStatus::Running {
            return Err(ProviderError::Unavailable(computer_id.to_owned()));
        }
        Ok(Screenshot {
            image_url: format!("data:image/png;base64,mock-{computer_id}"),
        })
    }

    async fn exec(&self, computer_id: &str, command: &str) -> ProviderResult<CommandResult> {
        let computer = self.get(computer_id).await?;
        if computer.status != ComputerStatus::Running {
            return Err(ProviderError::Unavailable(computer_id.to_owned()));
        }
        let mut state = self.lock()?;
        state
            .commands
            .entry(computer_id.to_owned())
            .or_default()
            .push(command.to_owned());
        Ok(CommandResult {
            output: format!("mock:{command}"),
        })
    }

    async fn connect(&self, computer_id: &str) -> ProviderResult<ComputerConnection> {
        let computer = self.get(computer_id).await?;
        if computer.status != ComputerStatus::Running {
            return Err(ProviderError::Unavailable(computer_id.to_owned()));
        }
        Ok(ComputerConnection {
            url: format!("https://mock.invalid/connect/{computer_id}"),
            ephemeral_token: Some("mock-ephemeral-token".to_owned()),
        })
    }

    async fn destroy(&self, computer_id: &str) -> ProviderResult<()> {
        Self::require_id(computer_id)?;
        let mut state = self.lock()?;
        state
            .computers
            .remove(computer_id)
            .map(|_| ())
            .ok_or_else(|| ProviderError::Unavailable(computer_id.to_owned()))
    }
}

impl MockComputerProvider {
    fn set_status(&self, computer_id: &str, status: ComputerStatus) -> ProviderResult<Computer> {
        Self::require_id(computer_id)?;
        let mut state = self.lock()?;
        let computer = state
            .computers
            .get_mut(computer_id)
            .ok_or_else(|| ProviderError::Unavailable(computer_id.to_owned()))?;
        computer.status = status;
        Ok(computer.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> ProvisionRequest {
        ProvisionRequest {
            workspace_id: "workspace-1".into(),
            agent_pubkey: "agent-pubkey".into(),
            name: "test-computer".into(),
            os: "linux".into(),
            ram_gb: 4,
            cpu: 2,
            auto_stop_minutes: Some(30),
        }
    }

    #[tokio::test]
    async fn lifecycle_is_idempotent_and_stateful() {
        let provider = MockComputerProvider::new();
        let computer = provider.provision(request()).await.unwrap();
        assert_eq!(computer.status, ComputerStatus::Running);
        assert_eq!(
            provider.start(&computer.id).await.unwrap().status,
            ComputerStatus::Running
        );

        let stopped = provider.stop(&computer.id).await.unwrap();
        assert_eq!(stopped.status, ComputerStatus::Stopped);
        assert!(provider.screenshot(&computer.id).await.is_err());

        let restarted = provider.restart(&computer.id).await.unwrap();
        assert_eq!(restarted.status, ComputerStatus::Running);
        assert!(provider
            .connect(&computer.id)
            .await
            .unwrap()
            .ephemeral_token
            .is_some());
        assert_eq!(
            provider
                .exec(&computer.id, "echo hello")
                .await
                .unwrap()
                .output,
            "mock:echo hello"
        );
    }

    #[tokio::test]
    async fn destroy_removes_the_computer() {
        let provider = MockComputerProvider::new();
        let computer = provider.provision(request()).await.unwrap();
        provider.destroy(&computer.id).await.unwrap();
        assert!(provider.get(&computer.id).await.is_err());
    }
}
