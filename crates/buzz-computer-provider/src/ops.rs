//! The mock provider's operation handlers.
//!
//! Every handler takes the loaded [`MockState`] and a request, mutates state
//! in place for mutating ops, and returns the JSON string to print. Ownership
//! and idempotency are checked here, once, rather than per-handler, so every
//! op gets the same guarantees the spec requires instead of each op
//! reimplementing them slightly differently.

use crate::state::{ComputerRecord, IdempotencyRecord, MockState};
use crate::wire::{
    error_response, validate_no_plaintext_secrets, ComputerResponse, ComputerStatus, ErrorClass,
    ExecResponse, InfoResponse, Request, Response, ScreenshotResponse, TransferResponse,
    UsageResponse, ALL_CAPABILITIES,
};

const PROVIDER_NAME: &str = "mock";

/// Overridable for fixture tests that need to exercise the capability gate
/// against a provider that doesn't support everything — a real early-stage
/// Orgo adapter is exactly this shape. Comma-separated; unset means "every
/// op the mock implements."
const CAPABILITIES_ENV: &str = "BUZZ_COMPUTER_MOCK_CAPABILITIES";

/// Overridable for fixture tests that need byte-stable timestamps. Unset
/// means real time, which is correct for anything other than a golden-file
/// comparison.
const CLOCK_ENV: &str = "BUZZ_COMPUTER_MOCK_CLOCK";

fn now() -> String {
    std::env::var(CLOCK_ENV).unwrap_or_else(|_| chrono::Utc::now().to_rfc3339())
}

fn capabilities() -> Vec<String> {
    match std::env::var(CAPABILITIES_ENV) {
        Ok(v) => v.split(',').map(|s| s.trim().to_string()).collect(),
        Err(_) => ALL_CAPABILITIES.iter().map(|s| s.to_string()).collect(),
    }
}

fn err(class: ErrorClass, msg: impl Into<String>) -> String {
    to_json(&error_response(class, msg))
}

fn to_json(response: &Response) -> String {
    serde_json::to_string(response).expect("response types are plain data")
}

fn computer_response(record: &ComputerRecord) -> Response {
    Response::Computer(ComputerResponse {
        ok: true,
        computer_id: record.computer_id.clone(),
        agent_identity: record.agent_identity.clone(),
        status: record.status,
        provider: PROVIDER_NAME.to_string(),
        created_at: record.created_at.clone(),
        updated_at: record.updated_at.clone(),
        connect_url: matches!(record.status, ComputerStatus::Running)
            .then(|| format!("https://mock.invalid/takeover/{}", record.computer_id)),
    })
}

fn find_owned<'a>(
    state: &'a MockState,
    computer_id: &str,
    agent_identity: &str,
) -> Result<&'a ComputerRecord, String> {
    match state.computers.get(computer_id) {
        None => Err(err(
            ErrorClass::NotFound,
            format!("no such computer: {computer_id}"),
        )),
        Some(record) if record.agent_identity != agent_identity => Err(err(
            ErrorClass::Unauthorized,
            format!("{agent_identity} does not own {computer_id}"),
        )),
        Some(record) => Ok(record),
    }
}

/// Replays a cached idempotent result if the `(scope, idempotency_key)` pair
/// was already used with an identical request body, or flags a conflict if
/// the body differs — including if it names a different `op`, since the key
/// is meant to identify one attempt at one operation, not one attempt at
/// whichever operation the caller happens to retry with. `None` means "no
/// cached result — proceed and cache whatever this call produces."
fn idempotency_replay(
    state: &MockState,
    scope: &str,
    idempotency_key: Option<&str>,
    request_json: &str,
) -> Option<Result<String, String>> {
    let key = idempotency_key?;
    let ik = MockState::idempotency_key(scope, key);
    let record = state.idempotency.get(&ik)?;
    if record.request_json != request_json {
        return Some(Err(err(
            ErrorClass::Conflict,
            format!("idempotency_key `{key}` was already used on `{scope}` with a different request body"),
        )));
    }
    Some(Ok(record.response_json.clone()))
}

fn remember_idempotent(
    state: &mut MockState,
    scope: &str,
    idempotency_key: Option<&str>,
    request_json: &str,
    response_json: &str,
) {
    let Some(key) = idempotency_key else { return };
    let ik = MockState::idempotency_key(scope, key);
    state.idempotency.insert(
        ik,
        IdempotencyRecord {
            request_json: request_json.to_string(),
            response_json: response_json.to_string(),
        },
    );
}

pub fn handle(state: &mut MockState, request: &Request, request_json: &str) -> String {
    if let Some(cap) = request.capability() {
        if !capabilities().iter().any(|c| c == cap) {
            return err(
                ErrorClass::InvalidRequest,
                format!("operation `{cap}` is not in this provider's capabilities()"),
            );
        }
    }

    match request {
        Request::Info => to_json(&Response::Info(InfoResponse {
            ok: true,
            protocol_version: crate::wire::PROTOCOL_VERSION,
            name: PROVIDER_NAME.to_string(),
            capabilities: capabilities(),
            config_schema: serde_json::json!({
                "type": "object",
                "required": ["template"],
                "properties": {
                    "template": {"type": "string", "default": "mock-default-desktop"}
                }
            }),
        })),

        Request::Provision(req) => {
            if let Err(msg) = validate_no_plaintext_secrets(&req.provider_config) {
                return err(ErrorClass::InvalidRequest, msg);
            }
            // provision has no computer_id yet to key idempotency on the
            // usual triple; scope the replay check to the agent + key
            // instead so a retried provision is still a no-op.
            let scope = format!("provision:{}", req.agent_identity);
            if let Some(result) =
                idempotency_replay(state, &scope, req.idempotency_key.as_deref(), request_json)
            {
                return match result {
                    Ok(cached) => cached,
                    Err(conflict) => conflict,
                };
            }
            let computer_id = state.fresh_computer_id();
            let ts = now();
            let record = ComputerRecord {
                computer_id: computer_id.clone(),
                agent_identity: req.agent_identity.clone(),
                status: ComputerStatus::Running,
                created_at: ts.clone(),
                updated_at: ts,
                files: Default::default(),
            };
            let response_json = to_json(&computer_response(&record));
            state.computers.insert(computer_id, record);
            remember_idempotent(
                state,
                &scope,
                req.idempotency_key.as_deref(),
                request_json,
                &response_json,
            );
            response_json
        }

        Request::Assign(req) => {
            if let Some(result) = idempotency_replay(
                state,
                &req.computer_id,
                req.idempotency_key.as_deref(),
                request_json,
            ) {
                return match result {
                    Ok(cached) => cached,
                    Err(conflict) => conflict,
                };
            }
            let ts = now();
            let response_json = match state.computers.get_mut(&req.computer_id) {
                None => err(
                    ErrorClass::NotFound,
                    format!("no such computer: {}", req.computer_id),
                ),
                Some(record) if record.agent_identity != req.agent_identity => err(
                    ErrorClass::Conflict,
                    format!(
                        "{} is already assigned to a different agent identity",
                        req.computer_id
                    ),
                ),
                Some(record) => {
                    record.updated_at = ts;
                    to_json(&computer_response(record))
                }
            };
            remember_idempotent(
                state,
                &req.computer_id,
                req.idempotency_key.as_deref(),
                request_json,
                &response_json,
            );
            response_json
        }

        Request::Start(reference) => lifecycle_transition(
            state,
            reference,
            request_json,
            "start",
            ComputerStatus::Running,
        ),
        Request::Stop(reference) => lifecycle_transition(
            state,
            reference,
            request_json,
            "stop",
            ComputerStatus::Stopped,
        ),
        Request::Restart(reference) => lifecycle_transition(
            state,
            reference,
            request_json,
            "restart",
            ComputerStatus::Running,
        ),
        Request::Destroy(reference) => lifecycle_transition(
            state,
            reference,
            request_json,
            "destroy",
            ComputerStatus::Destroyed,
        ),

        Request::Status(reference) => {
            match find_owned(state, &reference.computer_id, &reference.agent_identity) {
                Ok(record) => to_json(&computer_response(record)),
                Err(e) => e,
            }
        }

        Request::Screenshot(reference) => {
            match find_owned(state, &reference.computer_id, &reference.agent_identity) {
                Err(e) => e,
                Ok(record) if record.status != ComputerStatus::Running => err(
                    ErrorClass::InvalidRequest,
                    format!("{} is not running", record.computer_id),
                ),
                Ok(record) => to_json(&Response::Screenshot(ScreenshotResponse {
                    ok: true,
                    computer_id: record.computer_id.clone(),
                    captured_at: now(),
                    mime_type: "image/png".to_string(),
                    // A deterministic 1x1 PNG stand-in — the mock has no
                    // real framebuffer. Real bytes are an Orgo-adapter
                    // concern; this exercises the shape callers depend on.
                    image_base64: MOCK_PNG_BASE64.to_string(),
                })),
            }
        }

        Request::Connect(reference) => {
            match find_owned(state, &reference.computer_id, &reference.agent_identity) {
                Err(e) => e,
                Ok(record) if record.status != ComputerStatus::Running => err(
                    ErrorClass::InvalidRequest,
                    format!("{} is not running", record.computer_id),
                ),
                Ok(record) => to_json(&computer_response(record)),
            }
        }

        Request::Exec(req) => {
            if let Some(result) = idempotency_replay(
                state,
                &req.computer_id,
                req.idempotency_key.as_deref(),
                request_json,
            ) {
                return match result {
                    Ok(cached) => cached,
                    Err(conflict) => conflict,
                };
            }
            let response_json = match find_owned(state, &req.computer_id, &req.agent_identity) {
                Err(e) => e,
                Ok(record) if record.status != ComputerStatus::Running => err(
                    ErrorClass::InvalidRequest,
                    format!("{} is not running", record.computer_id),
                ),
                Ok(record) => to_json(&Response::Exec(ExecResponse {
                    ok: true,
                    computer_id: record.computer_id.clone(),
                    exit_code: 0,
                    stdout: format!("mock: ran `{} {}`\n", req.command, req.args.join(" ")),
                    stderr: String::new(),
                    // Deterministic — the mock does not actually execute
                    // anything, so a measured wall-clock duration would only
                    // add flakiness a real provider's duration doesn't need.
                    duration_ms: 0,
                })),
            };
            remember_idempotent(
                state,
                &req.computer_id,
                req.idempotency_key.as_deref(),
                request_json,
                &response_json,
            );
            response_json
        }

        Request::Upload(req) => {
            if let Some(result) = idempotency_replay(
                state,
                &req.computer_id,
                req.idempotency_key.as_deref(),
                request_json,
            ) {
                return match result {
                    Ok(cached) => cached,
                    Err(conflict) => conflict,
                };
            }
            let Some(content) = req.content_base64.clone() else {
                return err(ErrorClass::InvalidRequest, "upload requires content_base64");
            };
            let response_json = match state.computers.get_mut(&req.computer_id) {
                None => err(
                    ErrorClass::NotFound,
                    format!("no such computer: {}", req.computer_id),
                ),
                Some(record) if record.agent_identity != req.agent_identity => err(
                    ErrorClass::Unauthorized,
                    format!("{} does not own {}", req.agent_identity, req.computer_id),
                ),
                Some(record) => {
                    let bytes = content.len() as u64;
                    record.files.insert(req.path.clone(), content);
                    record.updated_at = now();
                    to_json(&Response::Transfer(TransferResponse {
                        ok: true,
                        computer_id: record.computer_id.clone(),
                        path: req.path.clone(),
                        bytes,
                        content_base64: None,
                    }))
                }
            };
            remember_idempotent(
                state,
                &req.computer_id,
                req.idempotency_key.as_deref(),
                request_json,
                &response_json,
            );
            response_json
        }

        Request::Download(req) => match find_owned(state, &req.computer_id, &req.agent_identity) {
            Err(e) => e,
            Ok(record) => match record.files.get(&req.path) {
                None => err(
                    ErrorClass::NotFound,
                    format!("no such file on {}: {}", req.computer_id, req.path),
                ),
                Some(content) => to_json(&Response::Transfer(TransferResponse {
                    ok: true,
                    computer_id: record.computer_id.clone(),
                    path: req.path.clone(),
                    bytes: content.len() as u64,
                    content_base64: Some(content.clone()),
                })),
            },
        },

        Request::Clone(req) => {
            if let Some(result) = idempotency_replay(
                state,
                &req.computer_id,
                req.idempotency_key.as_deref(),
                request_json,
            ) {
                return match result {
                    Ok(cached) => cached,
                    Err(conflict) => conflict,
                };
            }
            let source = match find_owned(state, &req.computer_id, &req.agent_identity) {
                Err(e) => Err(e),
                Ok(record) => Ok((record.status, record.files.clone())),
            };
            let response_json = match source {
                Err(e) => e,
                Ok((status, files)) => {
                    let ts = now();
                    let new_id = state.fresh_computer_id();
                    let cloned = ComputerRecord {
                        computer_id: new_id.clone(),
                        agent_identity: req.target_identity.clone(),
                        status,
                        created_at: ts.clone(),
                        updated_at: ts,
                        files,
                    };
                    let out = to_json(&computer_response(&cloned));
                    state.computers.insert(new_id, cloned);
                    out
                }
            };
            remember_idempotent(
                state,
                &req.computer_id,
                req.idempotency_key.as_deref(),
                request_json,
                &response_json,
            );
            response_json
        }

        Request::Usage(req) => match find_owned(state, &req.computer_id, &req.agent_identity) {
            Err(e) => e,
            Ok(record) => to_json(&Response::Usage(UsageResponse {
                ok: true,
                computer_id: record.computer_id.clone(),
                interval_start: req
                    .since
                    .clone()
                    .unwrap_or_else(|| record.created_at.clone()),
                interval_end: now(),
                // Deterministic placeholders — a real provider reports
                // actual meter readings; the mock only needs to prove the
                // shape callers can build a cost dashboard against.
                cpu_seconds: 0.0,
                memory_gb_hours: 0.0,
                disk_gb: 0.0,
                cost_usd_cents: 0,
            })),
        },
    }
}

fn lifecycle_transition(
    state: &mut MockState,
    reference: &crate::wire::ComputerRef,
    request_json: &str,
    op: &str,
    target: ComputerStatus,
) -> String {
    if let Some(result) = idempotency_replay(
        state,
        &reference.computer_id,
        reference.idempotency_key.as_deref(),
        request_json,
    ) {
        return match result {
            Ok(cached) => cached,
            Err(conflict) => conflict,
        };
    }
    let response_json = match state.computers.get_mut(&reference.computer_id) {
        None => err(
            ErrorClass::NotFound,
            format!("no such computer: {}", reference.computer_id),
        ),
        Some(record) if record.agent_identity != reference.agent_identity => err(
            ErrorClass::Unauthorized,
            format!(
                "{} does not own {}",
                reference.agent_identity, reference.computer_id
            ),
        ),
        Some(record) if record.status == ComputerStatus::Destroyed => err(
            ErrorClass::InvalidRequest,
            format!(
                "{} is destroyed and cannot `{op}` further",
                record.computer_id
            ),
        ),
        Some(record) => {
            // Convergence: already at the target status is a no-op that
            // still refreshes updated_at, not a repeated side effect.
            record.status = target;
            record.updated_at = now();
            to_json(&computer_response(record))
        }
    };
    remember_idempotent(
        state,
        &reference.computer_id,
        reference.idempotency_key.as_deref(),
        request_json,
        &response_json,
    );
    response_json
}

/// A valid, minimal 1x1 transparent PNG, base64-encoded.
const MOCK_PNG_BASE64: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
