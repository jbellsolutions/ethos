//! Versioned computer-provider contract for Ethos agent computers.
//!
//! See `docs/computer-provider.md` for the spec and `docs/adr/0001-computer-provider-contract.md`
//! for why this is a separate contract from `docs/remote-agents.md`. This
//! crate is both the shared wire types (`wire`, used by any conforming
//! provider binary) and the mock reference provider (`state`, `ops`, wired
//! up by the `buzz-computer-mock` binary in `src/main.rs`).

pub mod ops;
pub mod state;
pub mod wire;

/// Runs one request/response cycle against the mock provider's persisted
/// state, exactly what `main.rs` does — pulled out so tests (and any future
/// in-process harness) don't have to spawn a process to exercise the logic.
pub fn respond_json(request_json: &str) -> String {
    let request: wire::Request = match serde_json::from_str(request_json) {
        Ok(r) => r,
        Err(e) => {
            return serde_json::to_string(&wire::error_response(
                wire::ErrorClass::InvalidRequest,
                format!("could not parse request: {e}"),
            ))
            .expect("error responses are plain data")
        }
    };
    let mut state = state::load();
    let response_json = ops::handle(&mut state, &request, request_json);
    state::save(&state);
    response_json
}
