//! Persisted state for the mock provider.
//!
//! A real provider (Orgo, Kubernetes) has an external system of record — the
//! cluster, the Orgo control plane — that survives between the one-process-
//! per-operation invocations the wire contract makes. The mock provider has
//! no such external system, so this module plays that role: a JSON file on
//! disk is "the real backend," read at the start of every invocation and
//! written back at the end, so `provision` then `start` then `stop` behave
//! like they would against a real stateful backend instead of three
//! independent, amnesiac processes.
//!
//! The state file path comes from `BUZZ_COMPUTER_MOCK_STATE` so fixture
//! tests can point each case at its own path — mirrors
//! `buzz-backend-kubernetes`'s tests using `KUBECONFIG` per invocation to
//! keep cases isolated from each other and from whatever the developer's
//! machine has lying around.

use crate::wire::ComputerStatus;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

pub const STATE_PATH_ENV: &str = "BUZZ_COMPUTER_MOCK_STATE";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComputerRecord {
    pub computer_id: String,
    pub agent_identity: String,
    pub status: ComputerStatus,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub files: BTreeMap<String, String>,
}

/// One remembered result for a `(computer_id, idempotency_key)` pair (spec
/// §Idempotency): the request body that produced it, so a replay with a
/// *different* body — including a different `op` — is detectable as a
/// conflict rather than silently returning a stale result or silently
/// running a second, unrelated operation under the same key. The response
/// body is stored to replay verbatim.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IdempotencyRecord {
    pub request_json: String,
    pub response_json: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct MockState {
    pub computers: BTreeMap<String, ComputerRecord>,
    #[serde(default)]
    pub idempotency: BTreeMap<String, IdempotencyRecord>,
    #[serde(default)]
    pub next_id: u64,
}

impl MockState {
    pub fn idempotency_key(scope: &str, key: &str) -> String {
        format!("{scope}\0{key}")
    }

    pub fn fresh_computer_id(&mut self) -> String {
        self.next_id += 1;
        format!("cmp_mock_{:06x}", self.next_id)
    }
}

fn state_path() -> PathBuf {
    std::env::var(STATE_PATH_ENV)
        .unwrap_or_else(|_| {
            panic!("{STATE_PATH_ENV} must be set — the mock provider has no other system of record")
        })
        .into()
}

pub fn load() -> MockState {
    let path = state_path();
    match std::fs::read_to_string(&path) {
        Ok(contents) => serde_json::from_str(&contents)
            .unwrap_or_else(|e| panic!("state file {path:?} is not valid mock state: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => MockState::default(),
        Err(e) => panic!("could not read state file {path:?}: {e}"),
    }
}

pub fn save(state: &MockState) {
    let path = state_path();
    let contents = serde_json::to_string_pretty(state)
        .expect("mock state is plain data and always serializes");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(&path, contents)
        .unwrap_or_else(|e| panic!("could not write state file {path:?}: {e}"));
}
