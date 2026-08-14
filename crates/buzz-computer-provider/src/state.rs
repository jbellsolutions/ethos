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

/// Every failure path here returns `Err(String)` rather than panicking. A
/// panic aborts with an unspecified exit code and nothing on stdout, which
/// breaks the contract's own rule (`docs/computer-provider.md` §Wire shape):
/// a produced response — even an error one — always exits 0, and exit 1 is
/// reserved for the one case with no response to produce at all (stdin
/// unreadable, checked in `main.rs` before either of these is called). A
/// caller's own state backend can be down or corrupt at any time; that is
/// exactly what `error_class: internal` communicates, not a crash.
fn state_path() -> Result<PathBuf, String> {
    std::env::var(STATE_PATH_ENV)
        .map(PathBuf::from)
        .map_err(|_| {
            format!(
                "{STATE_PATH_ENV} must be set — the mock provider has no other system of record"
            )
        })
}

pub fn load() -> Result<MockState, String> {
    let path = state_path()?;
    match std::fs::read_to_string(&path) {
        Ok(contents) => serde_json::from_str(&contents)
            .map_err(|e| format!("state file {path:?} is not valid mock state: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(MockState::default()),
        Err(e) => Err(format!("could not read state file {path:?}: {e}")),
    }
}

pub fn save(state: &MockState) -> Result<(), String> {
    let path = state_path()?;
    let contents = serde_json::to_string_pretty(state)
        .expect("mock state is plain data and always serializes");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(&path, contents).map_err(|e| format!("could not write state file {path:?}: {e}"))
}
