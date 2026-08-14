//! Golden wire fixtures and conformance behavior (spec `docs/computer-provider.md`).
//!
//! Drives the **built binary** over a real pipe, same rationale as
//! `buzz-backend-kubernetes/tests/wire_fixtures.rs`: the contract a caller
//! depends on is `stdin -> one JSON object on stdout -> exit code`, and an
//! in-process call would skip the failure modes that actually matter (the
//! process writing nothing, writing two objects, or signaling the outcome
//! through the exit code instead of the body).
//!
//! Every test gets its own state file and, where determinism matters, its
//! own fixed clock, so cases never interfere with each other and never
//! depend on wall-clock time.

use serde_json::Value;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/provider-wire")
}

struct Harness {
    state_path: PathBuf,
}

impl Harness {
    /// A fresh, isolated state file per test — the mock's only system of
    /// record, so isolation here is what keeps cases independent (mirrors
    /// the k8s tests using a nonexistent `KUBECONFIG` per case, except this
    /// backend is real enough that we want *persistence within* a test and
    /// isolation *between* tests).
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "buzz-computer-mock-fixtures-{name}-{}",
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
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_buzz-computer-mock"));
        cmd.env("BUZZ_COMPUTER_MOCK_STATE", &self.state_path)
            .env("BUZZ_COMPUTER_MOCK_CLOCK", "2026-01-01T00:00:00+00:00")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        for (k, v) in extra_env {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn().expect("could not run the provider binary");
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

/// Runs the binary without going through [`Harness`], so a test can leave
/// `BUZZ_COMPUTER_MOCK_STATE` unset or point it at a deliberately broken
/// file — the two cases `Harness` always avoids by construction, but which
/// the spec requires the binary to survive as a normal error response
/// rather than a panic (docs/computer-provider.md §Wire shape: exit 1 is
/// reserved for "no response could be produced at all").
fn run_binary_raw(request: &Value, configure: impl FnOnce(&mut Command)) -> (Value, i32) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_buzz-computer-mock"));
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped());
    configure(&mut cmd);
    let mut child = cmd.spawn().expect("could not run the provider binary");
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

fn read_fixture(name: &str) -> Value {
    let path = fixtures().join(name);
    let contents = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("could not read fixture {path:?}: {e}"));
    serde_json::from_str(&contents).unwrap()
}

const AGENT: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const OTHER_AGENT: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

#[test]
fn info_matches_its_fixture() {
    let harness = Harness::new("info");
    let request = read_fixture("info.request.json");
    let (response, code) = harness.run(&request);
    assert_eq!(code, 0);
    let expected = read_fixture("info.response.json");
    assert_eq!(response, expected, "info response drifted from its fixture");
}

#[test]
fn provision_matches_its_fixture() {
    let harness = Harness::new("provision");
    let request = read_fixture("provision.request.json");
    let (response, code) = harness.run(&request);
    assert_eq!(code, 0);
    let expected = read_fixture("provision.response.json");
    assert_eq!(
        response, expected,
        "provision response drifted from its fixture"
    );
}

#[test]
fn provision_rejects_plaintext_secrets() {
    let harness = Harness::new("secret-rejection");
    let request = read_fixture("provision-plaintext-secret.request.json");
    let (response, code) = harness.run(&request);
    assert_eq!(code, 0, "a rejected request is still a produced response");
    let expected = read_fixture("provision-plaintext-secret.response.json");
    assert_eq!(response, expected);
}

#[test]
fn provision_accepts_a_secret_reference() {
    let harness = Harness::new("secret-ref");
    let request = read_fixture("provision-secret-ref.request.json");
    let (response, code) = harness.run(&request);
    assert_eq!(code, 0);
    let expected = read_fixture("provision-secret-ref.response.json");
    assert_eq!(
        response, expected,
        "a secretref:// value must be accepted and produce the same shape as any other provision"
    );
}

/// Regression for a review finding on PR #8: a suffix-only check on the key
/// name (`_key`/`_token`/...) never even inspects a field like
/// `orgo_api_key_ref` — the very name the spec's own example uses for "this
/// field carries a reference" — because it ends in `_ref`, not `_key`. The
/// rule has to catch a marker word *anywhere* in the key, not just at the
/// end, or a plaintext credential can hide behind a `_ref`-suffixed name.
#[test]
fn provision_rejects_a_plaintext_value_under_a_ref_suffixed_key() {
    let harness = Harness::new("secret-ref-suffix-bypass");
    let request = read_fixture("provision-plaintext-secret-ref-key.request.json");
    let (response, code) = harness.run(&request);
    assert_eq!(code, 0);
    let expected = read_fixture("provision-plaintext-secret-ref-key.response.json");
    assert_eq!(
        response, expected,
        "a plaintext value under a *_ref-suffixed key must still be rejected"
    );
}

/// Any op other than `info` actually needs the state backend, so this is
/// what the two panic regressions below probe with — `info` bypasses
/// `state::load`/`state::save` entirely (see `info_works_with_no_state_backend_configured`)
/// and would pass even while the state backend is broken, proving nothing
/// about the panic these tests exist to catch.
fn stateful_probe_request() -> Value {
    serde_json::json!({
        "op": "status",
        "computer_id": "cmp_probe",
        "agent_identity": AGENT
    })
}

/// Regression for a review finding on PR #8: `state::load`/`state::save`
/// used to `panic!` on a missing `BUZZ_COMPUTER_MOCK_STATE` or a corrupt
/// state file, which aborts the process with an unspecified exit code and
/// nothing on stdout — violating the contract's own rule that exit 1 is
/// reserved for "stdin was unreadable," not "the state backend is down."
#[test]
fn missing_state_env_produces_a_response_not_a_panic() {
    let (response, code) = run_binary_raw(&stateful_probe_request(), |cmd| {
        cmd.env_remove("BUZZ_COMPUTER_MOCK_STATE");
    });
    assert_eq!(
        code, 0,
        "a state backend fault is a response, not a process abort"
    );
    assert_eq!(response["ok"], false);
    assert_eq!(response["error_class"], "internal");
}

#[test]
fn corrupt_state_file_produces_a_response_not_a_panic() {
    let dir = std::env::temp_dir().join(format!(
        "buzz-computer-mock-fixtures-corrupt-state-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let state_path = dir.join("state.json");
    std::fs::write(&state_path, b"this is not json").unwrap();

    let (response, code) = run_binary_raw(&stateful_probe_request(), |cmd| {
        cmd.env("BUZZ_COMPUTER_MOCK_STATE", &state_path);
    });
    assert_eq!(
        code, 0,
        "a corrupt state file is a response, not a process abort"
    );
    assert_eq!(response["ok"], false);
    assert_eq!(response["error_class"], "internal");
}

/// Regression for a review finding on PR #8: the fix above (route state
/// failures through a response instead of a panic) initially loaded state
/// for *every* op including `info`, which turned "no state backend
/// configured yet" into an `internal` error for discovery too. `info` must
/// stay pure — spec §Discovery says it is "always available," and a caller
/// has to be able to ask "what can you do?" before it has provisioned any
/// state backend at all (mirrors the existing remote-agent provider's own
/// `info`, which needs no cluster connection).
#[test]
fn info_works_with_no_state_backend_configured() {
    let (response, code) = run_binary_raw(&serde_json::json!({ "op": "info" }), |cmd| {
        cmd.env_remove("BUZZ_COMPUTER_MOCK_STATE");
    });
    assert_eq!(code, 0);
    assert_eq!(
        response["ok"], true,
        "info must not depend on a configured state backend: {response}"
    );
    assert_eq!(response["protocol_version"], 1);
    assert_eq!(response["name"], "mock");
}

/// The full lifecycle a real caller drives: provision, start (no-op — it's
/// already running), stop, restart, status, then destroy. Each step's
/// `computer_id` comes from the previous step's response rather than a
/// fixture, since the mock assigns IDs itself.
#[test]
fn full_lifecycle_converges_as_expected() {
    let harness = Harness::new("lifecycle");
    let (provisioned, code) = harness.run(&serde_json::json!({
        "op": "provision",
        "agent_identity": AGENT,
        "template": "mock-default-desktop"
    }));
    assert_eq!(code, 0);
    assert_eq!(provisioned["status"], "running");
    let computer_id = provisioned["computer_id"].as_str().unwrap().to_string();

    let (started, _) = harness.run(&serde_json::json!({
        "op": "start", "computer_id": computer_id, "agent_identity": AGENT
    }));
    assert_eq!(
        started["status"], "running",
        "starting an already-running computer is a no-op, not an error"
    );

    let (stopped, _) = harness.run(&serde_json::json!({
        "op": "stop", "computer_id": computer_id, "agent_identity": AGENT
    }));
    assert_eq!(stopped["status"], "stopped");

    let (restarted, _) = harness.run(&serde_json::json!({
        "op": "restart", "computer_id": computer_id, "agent_identity": AGENT
    }));
    assert_eq!(restarted["status"], "running");

    let (status, _) = harness.run(&serde_json::json!({
        "op": "status", "computer_id": computer_id, "agent_identity": AGENT
    }));
    assert_eq!(status["status"], "running");
    assert!(
        status["connect_url"]
            .as_str()
            .unwrap()
            .contains(&computer_id),
        "a running computer must expose a human-takeover connect_url"
    );

    let (destroyed, _) = harness.run(&serde_json::json!({
        "op": "destroy", "computer_id": computer_id, "agent_identity": AGENT
    }));
    assert_eq!(destroyed["status"], "destroyed");

    let (after_destroy, _) = harness.run(&serde_json::json!({
        "op": "start", "computer_id": computer_id, "agent_identity": AGENT
    }));
    assert_eq!(
        after_destroy["error_class"], "invalid_request",
        "a destroyed computer must not transition further: {after_destroy}"
    );
}

#[test]
fn a_non_owner_is_rejected() {
    let harness = Harness::new("ownership");
    let (provisioned, _) = harness.run(&serde_json::json!({
        "op": "provision", "agent_identity": AGENT, "template": "mock-default-desktop"
    }));
    let computer_id = provisioned["computer_id"].as_str().unwrap().to_string();

    let (response, code) = harness.run(&serde_json::json!({
        "op": "stop", "computer_id": computer_id, "agent_identity": OTHER_AGENT
    }));
    assert_eq!(code, 0);
    assert_eq!(response["ok"], false);
    assert_eq!(response["error_class"], "unauthorized");
}

#[test]
fn unknown_computer_is_not_found() {
    let harness = Harness::new("not-found");
    let (response, code) = harness.run(&serde_json::json!({
        "op": "status", "computer_id": "cmp_never_existed", "agent_identity": AGENT
    }));
    assert_eq!(code, 0);
    assert_eq!(response["error_class"], "not_found");
}

/// Idempotency: replaying the same key with the same body is a no-op that
/// returns the original result; replaying it with a different body is a
/// conflict (spec §Idempotency).
#[test]
fn idempotency_key_replay_and_conflict() {
    let harness = Harness::new("idempotency");
    let (provisioned, _) = harness.run(&serde_json::json!({
        "op": "provision", "agent_identity": AGENT, "template": "mock-default-desktop"
    }));
    let computer_id = provisioned["computer_id"].as_str().unwrap().to_string();

    let request = serde_json::json!({
        "op": "stop", "computer_id": computer_id, "agent_identity": AGENT, "idempotency_key": "k1"
    });
    let (first, _) = harness.run(&request);
    assert_eq!(first["status"], "stopped");
    let (replayed, _) = harness.run(&request);
    assert_eq!(
        replayed, first,
        "identical replay must return the identical cached result"
    );

    // Same key, different body (start instead of stop) against the same
    // computer_id — must be a conflict, not a silent second effect.
    let conflicting = serde_json::json!({
        "op": "start", "computer_id": computer_id, "agent_identity": AGENT, "idempotency_key": "k1"
    });
    let (conflict, _) = harness.run(&conflicting);
    assert_eq!(conflict["error_class"], "conflict");
}

/// A provider that hasn't declared a capability must reject it — this is
/// what lets an early Orgo adapter ship without every op and still be
/// conforming for the ones it has. `BUZZ_COMPUTER_MOCK_CAPABILITIES` is a
/// test-only override; the mock normally declares everything.
#[test]
fn undeclared_capability_is_rejected() {
    let harness = Harness::new("capabilities");
    let (response, code) = harness.run_with_env(
        &serde_json::json!({
            "op": "provision", "agent_identity": AGENT, "template": "mock-default-desktop"
        }),
        &[("BUZZ_COMPUTER_MOCK_CAPABILITIES", "status,start,stop")],
    );
    assert_eq!(code, 0);
    assert_eq!(response["error_class"], "invalid_request");
}

#[test]
fn exec_requires_a_running_computer() {
    let harness = Harness::new("exec-not-running");
    let (provisioned, _) = harness.run(&serde_json::json!({
        "op": "provision", "agent_identity": AGENT, "template": "mock-default-desktop"
    }));
    let computer_id = provisioned["computer_id"].as_str().unwrap().to_string();
    harness.run(&serde_json::json!({
        "op": "stop", "computer_id": computer_id, "agent_identity": AGENT
    }));

    let (response, _) = harness.run(&serde_json::json!({
        "op": "exec", "computer_id": computer_id, "agent_identity": AGENT, "command": "true"
    }));
    assert_eq!(response["error_class"], "invalid_request");
}

#[test]
fn upload_then_download_round_trips() {
    let harness = Harness::new("transfer");
    let (provisioned, _) = harness.run(&serde_json::json!({
        "op": "provision", "agent_identity": AGENT, "template": "mock-default-desktop"
    }));
    let computer_id = provisioned["computer_id"].as_str().unwrap().to_string();

    let content = base64_encode(b"hello from a fixture");
    let (uploaded, _) = harness.run(&serde_json::json!({
        "op": "upload", "computer_id": computer_id, "agent_identity": AGENT,
        "path": "/home/agent/hello.txt", "content_base64": content
    }));
    assert_eq!(uploaded["ok"], true);

    let (downloaded, _) = harness.run(&serde_json::json!({
        "op": "download", "computer_id": computer_id, "agent_identity": AGENT,
        "path": "/home/agent/hello.txt"
    }));
    assert_eq!(downloaded["content_base64"], content);
}

#[test]
fn clone_copies_state_to_a_new_owner() {
    let harness = Harness::new("clone");
    let (provisioned, _) = harness.run(&serde_json::json!({
        "op": "provision", "agent_identity": AGENT, "template": "mock-default-desktop"
    }));
    let computer_id = provisioned["computer_id"].as_str().unwrap().to_string();
    let content = base64_encode(b"cloned file contents");
    harness.run(&serde_json::json!({
        "op": "upload", "computer_id": computer_id, "agent_identity": AGENT,
        "path": "/f", "content_base64": content
    }));

    let (cloned, _) = harness.run(&serde_json::json!({
        "op": "clone", "computer_id": computer_id, "agent_identity": AGENT,
        "target_identity": OTHER_AGENT
    }));
    assert_eq!(cloned["ok"], true);
    assert_eq!(cloned["agent_identity"], OTHER_AGENT);
    let clone_id = cloned["computer_id"].as_str().unwrap().to_string();
    assert_ne!(clone_id, computer_id);

    let (downloaded, _) = harness.run(&serde_json::json!({
        "op": "download", "computer_id": clone_id, "agent_identity": OTHER_AGENT, "path": "/f"
    }));
    assert_eq!(
        downloaded["content_base64"], content,
        "clone must copy file state"
    );
}

/// Every fixture file on disk must be exercised by a byte-comparison test
/// above, so a fixture added and never wired in doesn't read as coverage it
/// isn't (same guard `buzz-backend-kubernetes/tests/wire_fixtures.rs` uses).
#[test]
fn every_response_fixture_is_covered() {
    let covered = [
        "info",
        "provision",
        "provision-plaintext-secret",
        "provision-plaintext-secret-ref-key",
        "provision-secret-ref",
    ];
    let mut on_disk: Vec<String> = std::fs::read_dir(fixtures())
        .expect("could not read the fixture directory")
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter_map(|name| Some(name.strip_suffix(".response.json")?.to_string()))
        .collect();
    on_disk.sort();
    let mut listed: Vec<String> = covered.iter().map(|c| c.to_string()).collect();
    listed.sort();
    assert_eq!(
        on_disk, listed,
        "response fixtures and covered cases disagree"
    );
}

fn base64_encode(bytes: &[u8]) -> String {
    // Small, dependency-free base64 so this test file doesn't need to pull
    // in a base64 crate just to build one fixture payload.
    const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0];
        let b1 = *chunk.get(1).unwrap_or(&0);
        let b2 = *chunk.get(2).unwrap_or(&0);
        out.push(CHARS[(b0 >> 2) as usize] as char);
        out.push(CHARS[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        out.push(if chunk.len() > 1 {
            CHARS[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            CHARS[(b2 & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}
