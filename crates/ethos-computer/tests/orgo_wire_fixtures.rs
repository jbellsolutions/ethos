//! Wire conformance tests for the Orgo computer provider.
//!
//! Drives the **built binary** over a real pipe, same pattern as
//! `buzz-computer-provider/tests/wire_fixtures.rs`. Tests that require
//! real Orgo API credentials (lifecycle, screenshot, exec) are skipped
//! when `ORGO_API_KEY` is not set. Tests that exercise the wire protocol
//! shape (info, error handling, capability gating, secret validation)
//! run unconditionally.

use serde_json::Value;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn orgo_binary() -> PathBuf {
    // The binary is built by cargo test, available via CARGO_BIN_EXE
    PathBuf::from(env!("CARGO_BIN_EXE_buzz-computer-orgo"))
}

struct Harness {
    state_path: PathBuf,
}

impl Harness {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "buzz-computer-orgo-fixtures-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("could not create isolated state dir");
        Harness {
            state_path: dir.join("state.json"),
        }
    }

    fn run(&self, request: &Value) -> (Value, i32) {
        self.run_with_env(request, &[])
    }

    fn run_with_env(&self, request: &Value, extra_env: &[(&str, &str)]) -> (Value, i32) {
        let mut cmd = Command::new(orgo_binary());
        cmd.env("BUZZ_COMPUTER_ORGO_STATE", &self.state_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        for (k, v) in extra_env {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn().expect("could not run the orgo provider binary");
        child
            .stdin
            .take()
            .expect("no stdin")
            .write_all(request.to_string().as_bytes())
            .expect("could not write the request");
        let out = child.wait_with_output().expect("provider did not exit");
        let stdout = String::from_utf8(out.stdout).expect("stdout was not UTF-8");
        assert_eq!(
            stdout.matches('\n').count(),
            1,
            "expected exactly one line, got {stdout:?}"
        );
        let value: Value =
            serde_json::from_str(&stdout).unwrap_or_else(|e| panic!("{e}: {stdout:?}"));
        (value, out.status.code().unwrap_or(-1))
    }
}

fn run_binary_raw(request: &Value, configure: impl FnOnce(&mut Command)) -> (Value, i32) {
    let mut cmd = Command::new(orgo_binary());
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped());
    configure(&mut cmd);
    let mut child = cmd.spawn().expect("could not run the orgo provider binary");
    child
        .stdin
        .take()
        .expect("no stdin")
        .write_all(request.to_string().as_bytes())
        .expect("could not write the request");
    let out = child.wait_with_output().expect("provider did not exit");
    let stdout = String::from_utf8(out.stdout).expect("stdout was not UTF-8");
    let value: Value = serde_json::from_str(&stdout).unwrap_or_else(|e| {
        panic!(
            "{e}: stdout={stdout:?} stderr={:?}",
            String::from_utf8_lossy(&out.stderr)
        )
    });
    (value, out.status.code().unwrap_or(-1))
}

fn orgo_api_key_is_set() -> bool {
    std::env::var("ORGO_API_KEY").is_ok()
}

const AGENT: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const OTHER_AGENT: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

// ---------------------------------------------------------------------------
// Wire protocol shape tests (no Orgo credentials needed)
// ---------------------------------------------------------------------------

#[test]
fn info_returns_provider_metadata() {
    let harness = Harness::new("info");
    let (response, code) = harness.run(&serde_json::json!({ "op": "info" }));
    assert_eq!(code, 0);
    assert_eq!(response["ok"], true);
    assert_eq!(response["protocol_version"], 1);
    assert_eq!(response["name"], "orgo");
    assert!(response["capabilities"].as_array().unwrap().len() > 0);
    assert!(response["config_schema"].is_object());
}

#[test]
fn info_works_with_no_state_backend() {
    let (response, code) = run_binary_raw(&serde_json::json!({ "op": "info" }), |cmd| {
        cmd.env_remove("BUZZ_COMPUTER_ORGO_STATE");
    });
    assert_eq!(code, 0);
    assert_eq!(
        response["ok"], true,
        "info must not depend on state: {response}"
    );
    assert_eq!(response["name"], "orgo");
}

#[test]
fn missing_state_env_produces_internal_error_for_stateful_ops() {
    let (response, code) = run_binary_raw(
        &serde_json::json!({
            "op": "status",
            "computer_id": "cmp_probe",
            "agent_identity": AGENT
        }),
        |cmd| {
            cmd.env_remove("BUZZ_COMPUTER_ORGO_STATE");
        },
    );
    assert_eq!(code, 0, "a state backend fault is a response, not a crash");
    assert_eq!(response["ok"], false);
    assert_eq!(response["error_class"], "internal");
}

#[test]
fn corrupt_state_file_produces_internal_error() {
    let dir = std::env::temp_dir().join(format!(
        "buzz-computer-orgo-fixtures-corrupt-state-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let state_path = dir.join("state.json");
    std::fs::write(&state_path, b"this is not json").unwrap();

    let (response, code) = run_binary_raw(
        &serde_json::json!({
            "op": "status",
            "computer_id": "cmp_probe",
            "agent_identity": AGENT
        }),
        |cmd| {
            cmd.env("BUZZ_COMPUTER_ORGO_STATE", &state_path);
        },
    );
    assert_eq!(code, 0);
    assert_eq!(response["ok"], false);
    assert_eq!(response["error_class"], "internal");
}

#[test]
fn unknown_computer_is_not_found() {
    let harness = Harness::new("not-found");
    let (response, code) = harness.run(&serde_json::json!({
        "op": "status",
        "computer_id": "cmp_never_existed",
        "agent_identity": AGENT
    }));
    assert_eq!(code, 0);
    assert_eq!(response["error_class"], "not_found");
}

#[test]
fn undeclared_capability_is_rejected() {
    let harness = Harness::new("capabilities");
    let (response, code) = harness.run_with_env(
        &serde_json::json!({
            "op": "provision",
            "agent_identity": AGENT,
            "template": "ubuntu-desktop"
        }),
        &[("BUZZ_COMPUTER_ORGO_CAPABILITIES", "status,start,stop")],
    );
    assert_eq!(code, 0);
    assert_eq!(response["error_class"], "invalid_request");
}

#[test]
fn unsupported_ops_return_invalid_request() {
    let harness = Harness::new("unsupported-ops");
    for op in &["assign", "upload", "download", "clone", "usage"] {
        let (response, code) = harness.run(&serde_json::json!({
            "op": op,
            "computer_id": "cmp_test",
            "agent_identity": AGENT
        }));
        assert_eq!(code, 0, "op={op}");
        assert_eq!(
            response["error_class"], "invalid_request",
            "op={op}: {response}"
        );
    }
}

#[test]
fn provision_rejects_plaintext_secrets() {
    let harness = Harness::new("secret-rejection");
    let (response, code) = harness.run(&serde_json::json!({
        "op": "provision",
        "agent_identity": AGENT,
        "template": "ubuntu-desktop",
        "provider_config": {
            "api_key": "sk-live-plaintext-leak"
        }
    }));
    assert_eq!(code, 0, "a rejected request is still a produced response");
    assert_eq!(response["ok"], false);
    assert_eq!(response["error_class"], "invalid_request");
}

#[test]
fn provision_rejects_plaintext_under_ref_suffixed_key() {
    let harness = Harness::new("secret-ref-suffix-bypass");
    let (response, code) = harness.run(&serde_json::json!({
        "op": "provision",
        "agent_identity": AGENT,
        "template": "ubuntu-desktop",
        "provider_config": {
            "orgo_api_key_ref": "sk-live-plaintext-leak"
        }
    }));
    assert_eq!(code, 0);
    assert_eq!(response["ok"], false);
    assert_eq!(response["error_class"], "invalid_request");
}

#[test]
fn provision_accepts_secret_reference() {
    let harness = Harness::new("secret-ref");
    let (response, code) = harness.run(&serde_json::json!({
        "op": "provision",
        "agent_identity": AGENT,
        "template": "ubuntu-desktop",
        "provider_config": {
            "orgo_api_key_ref": "secretref://vault/orgo/key"
        }
    }));
    assert_eq!(code, 0);
    // Without real Orgo credentials, this will fail at the HTTP layer,
    // but the secret validation should pass (no invalid_request error_class)
    if response["ok"] == false {
        assert_ne!(
            response["error_class"], "invalid_request",
            "secretref:// must pass validation: {response}"
        );
    }
}

#[test]
fn invalid_json_is_rejected() {
    let harness = Harness::new("invalid-json");
    let (response, code) = harness.run(&serde_json::json!({
        "op": "nonexistent_op"
    }));
    assert_eq!(code, 0);
    assert_eq!(response["ok"], false);
    assert_eq!(response["error_class"], "invalid_request");
}

// ---------------------------------------------------------------------------
// Lifecycle tests (require ORGO_API_KEY)
// ---------------------------------------------------------------------------

#[test]
fn full_lifecycle_converges() {
    if !orgo_api_key_is_set() {
        eprintln!("SKIP: ORGO_API_KEY not set — lifecycle test requires real Orgo credentials");
        return;
    }
    let harness = Harness::new("lifecycle");

    // Provision
    let (provisioned, code) = harness.run(&serde_json::json!({
        "op": "provision",
        "agent_identity": AGENT,
        "template": "ubuntu-desktop"
    }));
    assert_eq!(code, 0, "provision: {provisioned}");
    assert_eq!(provisioned["ok"], true, "provision failed: {provisioned}");
    let computer_id = provisioned["computer_id"].as_str().unwrap().to_string();

    // Start (no-op if already running)
    let (started, _) = harness.run(&serde_json::json!({
        "op": "start", "computer_id": computer_id, "agent_identity": AGENT
    }));
    assert_eq!(started["ok"], true, "start failed: {started}");

    // Stop
    let (stopped, _) = harness.run(&serde_json::json!({
        "op": "stop", "computer_id": computer_id, "agent_identity": AGENT
    }));
    assert_eq!(stopped["ok"], true, "stop failed: {stopped}");

    // Restart
    let (restarted, _) = harness.run(&serde_json::json!({
        "op": "restart", "computer_id": computer_id, "agent_identity": AGENT
    }));
    assert_eq!(restarted["ok"], true, "restart failed: {restarted}");

    // Status
    let (status, _) = harness.run(&serde_json::json!({
        "op": "status", "computer_id": computer_id, "agent_identity": AGENT
    }));
    assert_eq!(status["ok"], true, "status failed: {status}");

    // Screenshot
    let (screenshot, _) = harness.run(&serde_json::json!({
        "op": "screenshot", "computer_id": computer_id, "agent_identity": AGENT
    }));
    assert_eq!(screenshot["ok"], true, "screenshot failed: {screenshot}");
    assert!(!screenshot["image_base64"].as_str().unwrap().is_empty());

    // Exec
    let (exec, _) = harness.run(&serde_json::json!({
        "op": "exec", "computer_id": computer_id, "agent_identity": AGENT,
        "command": "echo hello"
    }));
    assert_eq!(exec["ok"], true, "exec failed: {exec}");

    // Destroy
    let (destroyed, _) = harness.run(&serde_json::json!({
        "op": "destroy", "computer_id": computer_id, "agent_identity": AGENT
    }));
    assert_eq!(destroyed["ok"], true, "destroy failed: {destroyed}");
}

#[test]
fn non_owner_is_rejected() {
    if !orgo_api_key_is_set() {
        eprintln!("SKIP: ORGO_API_KEY not set");
        return;
    }
    let harness = Harness::new("ownership");

    let (provisioned, _) = harness.run(&serde_json::json!({
        "op": "provision",
        "agent_identity": AGENT,
        "template": "ubuntu-desktop"
    }));
    assert_eq!(provisioned["ok"], true, "provision failed: {provisioned}");
    let computer_id = provisioned["computer_id"].as_str().unwrap().to_string();

    let (response, code) = harness.run(&serde_json::json!({
        "op": "stop", "computer_id": computer_id, "agent_identity": OTHER_AGENT
    }));
    assert_eq!(code, 0);
    assert_eq!(response["ok"], false);
    assert_eq!(response["error_class"], "unauthorized");

    // Cleanup
    harness.run(&serde_json::json!({
        "op": "destroy", "computer_id": computer_id, "agent_identity": AGENT
    }));
}

#[test]
fn idempotency_key_replay_and_conflict() {
    if !orgo_api_key_is_set() {
        eprintln!("SKIP: ORGO_API_KEY not set");
        return;
    }
    let harness = Harness::new("idempotency");

    let (provisioned, _) = harness.run(&serde_json::json!({
        "op": "provision",
        "agent_identity": AGENT,
        "template": "ubuntu-desktop"
    }));
    assert_eq!(provisioned["ok"], true);
    let computer_id = provisioned["computer_id"].as_str().unwrap().to_string();

    let request = serde_json::json!({
        "op": "stop", "computer_id": computer_id, "agent_identity": AGENT,
        "idempotency_key": "k1"
    });
    let (first, _) = harness.run(&request);
    assert_eq!(first["ok"], true);
    let (replayed, _) = harness.run(&request);
    assert_eq!(
        replayed, first,
        "identical replay must return cached result"
    );

    // Same key, different body = conflict
    let conflicting = serde_json::json!({
        "op": "start", "computer_id": computer_id, "agent_identity": AGENT,
        "idempotency_key": "k1"
    });
    let (conflict, _) = harness.run(&conflicting);
    assert_eq!(conflict["error_class"], "conflict");

    // Cleanup
    harness.run(&serde_json::json!({
        "op": "destroy", "computer_id": computer_id, "agent_identity": AGENT
    }));
}
