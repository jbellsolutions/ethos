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

fn to_error_json(class: wire::ErrorClass, message: impl Into<String>) -> String {
    serde_json::to_string(&wire::error_response(class, message))
        .expect("error responses are plain data")
}

/// Runs one request/response cycle against the mock provider's persisted
/// state, exactly what `main.rs` does — pulled out so tests (and any future
/// in-process harness) don't have to spawn a process to exercise the logic.
///
/// Every branch here returns a JSON string; none of them panic. A state
/// backend failure (unset path, corrupt file, disk error) is reported as
/// `error_class: internal`, not a crash — see the module doc on
/// `state::load`/`state::save` for why that distinction is part of the
/// contract, not an implementation detail.
///
/// `info` is the one exception to "load state first": it is pure discovery
/// (`docs/computer-provider.md` §Discovery — "always available"), matching
/// how the existing remote-agent provider protocol treats its own `info` as
/// needing no cluster connection. A caller has to be able to ask "what can
/// you do?" before any state backend is configured at all, so `info` never
/// touches `state::load`/`state::save` — a scratch, never-persisted
/// [`state::MockState`] stands in, and `ops::handle` never reads it for this
/// variant anyway.
pub fn respond_json(request_json: &str) -> String {
    let request: wire::Request = match serde_json::from_str(request_json) {
        Ok(r) => r,
        Err(e) => {
            return to_error_json(
                wire::ErrorClass::InvalidRequest,
                format!("could not parse request: {e}"),
            )
        }
    };

    if matches!(request, wire::Request::Info) {
        let mut scratch = state::MockState::default();
        return ops::handle(&mut scratch, &request, request_json);
    }

    let mut state = match state::load() {
        Ok(s) => s,
        Err(e) => return to_error_json(wire::ErrorClass::Internal, e),
    };
    let response_json = ops::handle(&mut state, &request, request_json);
    if let Err(e) = state::save(&state) {
        return to_error_json(wire::ErrorClass::Internal, e);
    }
    response_json
}
