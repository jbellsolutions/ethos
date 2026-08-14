//! Wire-protocol adapter: bridges `buzz-computer-provider`'s stdin/stdout JSON
//! contract to the Orgo REST API. One process per operation — reads one
//! `Request` from stdin, dispatches to Orgo, writes one `Response` to stdout.
//!
//! Ownership is tracked in a local JSON state file (Orgo has no agent-identity
//! concept), matching the mock provider's pattern so the same conformance
//! fixtures can exercise both implementations.

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use buzz_computer_provider::wire::{
    error_response, validate_no_plaintext_secrets, ComputerResponse, ComputerStatus, ErrorClass,
    ExecResponse, InfoResponse, Request, Response, ScreenshotResponse, PROTOCOL_VERSION,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use url::Url;

const PROVIDER_NAME: &str = "orgo";

// ---------------------------------------------------------------------------
// State (ownership tracking — Orgo has no agent-identity concept)
// ---------------------------------------------------------------------------

const STATE_PATH_ENV: &str = "BUZZ_COMPUTER_ORGO_STATE";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ComputerRecord {
    computer_id: String,
    agent_identity: String,
    orgo_id: String, // Orgo's internal computer ID
    status: ComputerStatus,
    #[serde(default)]
    connect_url: Option<String>,
    created_at: String,
    updated_at: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct OrgoState {
    computers: BTreeMap<String, ComputerRecord>,
    #[serde(default)]
    idempotency: BTreeMap<String, IdempotencyRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct IdempotencyRecord {
    request_json: String,
    response_json: String,
}

fn state_path() -> Result<PathBuf, String> {
    std::env::var(STATE_PATH_ENV)
        .map(PathBuf::from)
        .map_err(|_| format!("{STATE_PATH_ENV} must be set"))
}

fn load_state() -> Result<OrgoState, String> {
    let path = state_path()?;
    match std::fs::read_to_string(&path) {
        Ok(contents) => serde_json::from_str(&contents)
            .map_err(|e| format!("state file {path:?} is not valid: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(OrgoState::default()),
        Err(e) => Err(format!("could not read state file {path:?}: {e}")),
    }
}

fn save_state(state: &OrgoState) -> Result<(), String> {
    let path = state_path()?;
    let contents = serde_json::to_string_pretty(state)
        .expect("orgo state is plain data and always serializes");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(&path, contents).map_err(|e| format!("could not write state file {path:?}: {e}"))
}

// ---------------------------------------------------------------------------
// Orgo HTTP client
// ---------------------------------------------------------------------------

struct OrgoClient {
    api_base_url: String,
    api_key: String,
    client: reqwest::Client,
}

impl OrgoClient {
    async fn http_error(response: reqwest::Response, operation: &str) -> String {
        let status = response.status();
        let code = response
            .json::<serde_json::Value>()
            .await
            .ok()
            .and_then(|body| {
                body.get("code")
                    .or_else(|| body.get("error_code"))
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned)
            });
        match code {
            Some(code) => format!("{operation}: HTTP {status} ({code})"),
            None => format!("{operation}: HTTP {status}"),
        }
    }

    fn from_env() -> Result<Self, String> {
        let api_key =
            std::env::var("ORGO_API_KEY").map_err(|_| "ORGO_API_KEY is not set".to_string())?;
        if api_key.trim().is_empty() {
            return Err("ORGO_API_KEY is empty".to_string());
        }
        let api_base_url = std::env::var("ORGO_API_BASE_URL")
            .unwrap_or_else(|_| "https://www.orgo.ai/api".to_string())
            .trim_end_matches('/')
            .to_owned();
        if !api_base_url.starts_with("https://") {
            return Err("Orgo API base URL must use HTTPS".to_string());
        }
        Ok(Self {
            api_base_url,
            api_key,
            client: reqwest::Client::new(),
        })
    }

    fn path(&self, suffix: &str) -> String {
        format!("{}{suffix}", self.api_base_url)
    }

    async fn get_computer(&self, orgo_id: &str) -> Result<OrgoComputer, String> {
        let url = self.path(&format!("/computers/{orgo_id}"));
        let resp = self
            .client
            .get(&url)
            .bearer_auth(&self.api_key)
            .send()
            .await
            .map_err(|e| format!("GET {url}: {e}"))?;
        if !resp.status().is_success() {
            return Err(Self::http_error(resp, &format!("GET {url}")).await);
        }
        resp.json::<OrgoComputer>()
            .await
            .map_err(|e| format!("GET {url}: decode error: {e}"))
    }

    async fn create_computer(&self, payload: &CreateComputer) -> Result<OrgoComputer, String> {
        let url = self.path("/computers");
        let resp = self
            .client
            .post(&url)
            .bearer_auth(&self.api_key)
            .json(payload)
            .send()
            .await
            .map_err(|e| format!("POST {url}: {e}"))?;
        if !resp.status().is_success() {
            return Err(Self::http_error(resp, &format!("POST {url}")).await);
        }
        resp.json::<OrgoComputer>()
            .await
            .map_err(|e| format!("POST {url}: decode error: {e}"))
    }

    async fn lifecycle_action(&self, orgo_id: &str, action: &str) -> Result<(), String> {
        let url = self.path(&format!("/computers/{orgo_id}/{action}"));
        let resp = self
            .client
            .post(&url)
            .bearer_auth(&self.api_key)
            .send()
            .await
            .map_err(|e| format!("POST {url}: {e}"))?;
        if !resp.status().is_success() {
            return Err(Self::http_error(resp, &format!("POST {url}")).await);
        }
        Ok(())
    }

    async fn screenshot(&self, orgo_id: &str) -> Result<(String, String), String> {
        let url = self.path(&format!("/computers/{orgo_id}/screenshot"));
        let resp = self
            .client
            .get(&url)
            .bearer_auth(&self.api_key)
            .send()
            .await
            .map_err(|e| format!("GET {url}: {e}"))?;
        if !resp.status().is_success() {
            return Err(Self::http_error(resp, &format!("GET {url}")).await);
        }
        #[derive(Deserialize)]
        struct Sr {
            image: String,
        }
        let sr: Sr = resp
            .json()
            .await
            .map_err(|e| format!("GET {url}: decode error: {e}"))?;
        let base_url = Url::parse(&self.api_base_url)
            .map_err(|e| format!("invalid Orgo API base URL: {e}"))?;
        let image_url = Url::parse(&sr.image)
            .or_else(|_| base_url.join(&sr.image))
            .map_err(|e| format!("invalid screenshot URL: {e}"))?;
        if image_url.scheme() != "https" {
            return Err("Orgo screenshot URL must use HTTPS".to_string());
        }
        let image_resp = self
            .client
            .get(image_url.as_str())
            .send()
            .await
            .map_err(|e| format!("GET {image_url}: {e}"))?;
        if !image_resp.status().is_success() {
            return Err(Self::http_error(image_resp, &format!("GET {image_url}")).await);
        }
        let mime_type = image_resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(';').next())
            .filter(|value| value.starts_with("image/"))
            .unwrap_or("image/png")
            .to_string();
        let bytes = image_resp
            .bytes()
            .await
            .map_err(|e| format!("GET {image_url}: read error: {e}"))?;
        Ok((mime_type, BASE64.encode(bytes)))
    }

    async fn exec(&self, orgo_id: &str, command: &str) -> Result<(String, i32), String> {
        let url = self.path(&format!("/computers/{orgo_id}/bash"));
        #[derive(Serialize)]
        struct Br<'a> {
            command: &'a str,
        }
        let resp = self
            .client
            .post(&url)
            .bearer_auth(&self.api_key)
            .json(&Br { command })
            .send()
            .await
            .map_err(|e| format!("POST {url}: {e}"))?;
        if !resp.status().is_success() {
            return Err(Self::http_error(resp, &format!("POST {url}")).await);
        }
        #[derive(Deserialize)]
        struct BrOut {
            output: String,
            #[serde(default)]
            exit_code: i32,
        }
        let out: BrOut = resp
            .json()
            .await
            .map_err(|e| format!("POST {url}: decode error: {e}"))?;
        Ok((out.output, out.exit_code))
    }

    async fn destroy(&self, orgo_id: &str) -> Result<(), String> {
        let url = self.path(&format!("/computers/{orgo_id}"));
        let resp = self
            .client
            .delete(&url)
            .bearer_auth(&self.api_key)
            .send()
            .await
            .map_err(|e| format!("DELETE {url}: {e}"))?;
        if resp.status() == reqwest::StatusCode::NOT_FOUND || resp.status().is_success() {
            Ok(())
        } else {
            Err(Self::http_error(resp, &format!("DELETE {url}")).await)
        }
    }
}

#[derive(Debug, Deserialize)]
struct OrgoComputer {
    id: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    connection_url: Option<String>,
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

fn orgo_status_to_wire(s: &str) -> ComputerStatus {
    match s {
        "creating" | "provisioning" => ComputerStatus::Provisioning,
        "running" => ComputerStatus::Running,
        "stopped" | "stopping" => ComputerStatus::Stopped,
        "restarting" => ComputerStatus::Restarting,
        "deleting" | "destroyed" => ComputerStatus::Destroyed,
        "error" => ComputerStatus::Error,
        _ => ComputerStatus::Error,
    }
}

// ---------------------------------------------------------------------------
// Capabilities
// ---------------------------------------------------------------------------

const CAPABILITIES_ENV: &str = "BUZZ_COMPUTER_ORGO_CAPABILITIES";

fn capabilities() -> Vec<String> {
    match std::env::var(CAPABILITIES_ENV) {
        Ok(v) => v.split(',').map(|s| s.trim().to_string()).collect(),
        Err(_) => vec![
            "provision".into(),
            "start".into(),
            "stop".into(),
            "restart".into(),
            "status".into(),
            "screenshot".into(),
            "connect".into(),
            "exec".into(),
            "destroy".into(),
        ],
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn to_json(response: &Response) -> String {
    serde_json::to_string(response).expect("response types are plain data")
}

fn err(class: ErrorClass, msg: impl Into<String>) -> String {
    to_json(&error_response(class, msg))
}

fn orgo_error_class(message: &str) -> ErrorClass {
    if message.contains("UPGRADE_REQUIRED") || message.contains("plan limit") {
        ErrorClass::QuotaExceeded
    } else if message.contains("HTTP 401") || message.contains("HTTP 403") {
        ErrorClass::Unauthorized
    } else if message.contains("HTTP 404") {
        ErrorClass::NotFound
    } else if message.contains("HTTP 409") {
        ErrorClass::Conflict
    } else if message.contains("HTTP 400") || message.contains("HTTP 422") {
        ErrorClass::InvalidRequest
    } else {
        ErrorClass::Internal
    }
}

fn orgo_err(message: String) -> String {
    err(orgo_error_class(&message), message)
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
        connect_url: record.connect_url.clone(),
    })
}

fn orgo_workspace_id() -> Result<String, String> {
    std::env::var("ORGO_WORKSPACE_ID")
        .map_err(|_| {
            "ORGO_WORKSPACE_ID is not set; provision requires an Orgo workspace UUID".to_string()
        })
        .and_then(|value| {
            if value.trim().is_empty() {
                Err("ORGO_WORKSPACE_ID is empty".to_string())
            } else {
                Ok(value)
            }
        })
}

fn find_owned<'a>(
    state: &'a OrgoState,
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

fn idempotency_replay(
    state: &OrgoState,
    scope: &str,
    idempotency_key: Option<&str>,
    request_json: &str,
) -> Option<Result<String, String>> {
    let key = idempotency_key?;
    let ik = format!("{scope}\0{key}");
    let record = state.idempotency.get(&ik)?;
    if record.request_json != request_json {
        return Some(Err(err(
            ErrorClass::Conflict,
            format!(
                "idempotency_key `{key}` was already used on `{scope}` with a different request body"
            ),
        )));
    }
    Some(Ok(record.response_json.clone()))
}

fn remember_idempotent(
    state: &mut OrgoState,
    scope: &str,
    idempotency_key: Option<&str>,
    request_json: &str,
    response_json: &str,
) {
    let Some(key) = idempotency_key else { return };
    let ik = format!("{scope}\0{key}");
    state.idempotency.insert(
        ik,
        IdempotencyRecord {
            request_json: request_json.to_string(),
            response_json: response_json.to_string(),
        },
    );
}

/// Helper: require a client or return an internal error.
fn require_client(client: &Option<OrgoClient>) -> Result<&OrgoClient, String> {
    client
        .as_ref()
        .ok_or_else(|| err(ErrorClass::Internal, "ORGO_API_KEY is not set"))
}

// ---------------------------------------------------------------------------
// Main dispatch
// ---------------------------------------------------------------------------

pub async fn handle(request_json: &str) -> String {
    let request: Request = match serde_json::from_str(request_json) {
        Ok(r) => r,
        Err(e) => {
            return err(
                ErrorClass::InvalidRequest,
                format!("could not parse request: {e}"),
            )
        }
    };

    // Capability gate
    if let Some(cap) = request.capability() {
        if !capabilities().iter().any(|c| c == cap) {
            return err(
                ErrorClass::InvalidRequest,
                format!("operation `{cap}` is not in this provider's capabilities()"),
            );
        }
    }

    // Info is pure discovery — no state, no HTTP
    if matches!(request, Request::Info) {
        return to_json(&Response::Info(InfoResponse {
            ok: true,
            protocol_version: PROTOCOL_VERSION,
            name: PROVIDER_NAME.to_string(),
            capabilities: capabilities(),
            config_schema: serde_json::json!({
                "type": "object",
                "required": ["template"],
                "properties": {
                    "template": {"type": "string", "default": "ubuntu-desktop"},
                    "os": {"type": "string", "default": "linux"},
                    "ram": {"type": "integer", "default": 4},
                    "cpu": {"type": "integer", "default": 2},
                    "auto_stop_minutes": {"type": "integer"}
                }
            }),
        }));
    }

    // Secret validation for provision — must happen before any HTTP call
    if let Request::Provision(ref req) = request {
        if let Err(msg) = validate_no_plaintext_secrets(&req.provider_config) {
            return err(ErrorClass::InvalidRequest, msg);
        }
    }

    // Load state for ownership/not-found checks that don't need HTTP
    let mut state = match load_state() {
        Ok(s) => s,
        Err(e) => return err(ErrorClass::Internal, e),
    };

    // Create the Orgo client lazily — only when an op actually needs HTTP
    let client = OrgoClient::from_env().ok();

    let response_json = dispatch(&client, &mut state, &request, request_json).await;

    if let Err(e) = save_state(&state) {
        return err(ErrorClass::Internal, e);
    }

    response_json
}

async fn dispatch(
    client: &Option<OrgoClient>,
    state: &mut OrgoState,
    request: &Request,
    request_json: &str,
) -> String {
    match request {
        Request::Info => unreachable!("handled above"),

        Request::Provision(req) => {
            // Secret validation already done in handle()
            let scope = format!("provision:{}", req.agent_identity);
            if let Some(result) =
                idempotency_replay(state, &scope, req.idempotency_key.as_deref(), request_json)
            {
                return match result {
                    Ok(cached) => cached,
                    Err(conflict) => conflict,
                };
            }

            let c = match require_client(client) {
                Ok(c) => c,
                Err(e) => return e,
            };

            let payload = CreateComputer {
                workspace_id: match orgo_workspace_id() {
                    Ok(workspace_id) => workspace_id,
                    Err(message) => return err(ErrorClass::InvalidRequest, message),
                },
                name: req.template.clone(),
                os: "linux".to_string(),
                ram: 4,
                cpu: 2,
                auto_stop_minutes: None,
            };

            match c.create_computer(&payload).await {
                Ok(oc) => {
                    let ts = now();
                    let computer_id = format!("orgo-{}", oc.id);
                    let record = ComputerRecord {
                        computer_id: computer_id.clone(),
                        agent_identity: req.agent_identity.clone(),
                        orgo_id: oc.id,
                        status: orgo_status_to_wire(&oc.status),
                        connect_url: oc.connection_url,
                        created_at: ts.clone(),
                        updated_at: ts,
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
                Err(e) => orgo_err(e),
            }
        }

        Request::Assign(_) => err(
            ErrorClass::InvalidRequest,
            "assign is not supported by the Orgo provider",
        ),

        Request::Start(reference) => {
            lifecycle_transition(
                client,
                state,
                reference,
                request_json,
                "start",
                ComputerStatus::Running,
            )
            .await
        }
        Request::Stop(reference) => {
            lifecycle_transition(
                client,
                state,
                reference,
                request_json,
                "stop",
                ComputerStatus::Stopped,
            )
            .await
        }
        Request::Restart(reference) => {
            lifecycle_transition(
                client,
                state,
                reference,
                request_json,
                "restart",
                ComputerStatus::Running,
            )
            .await
        }
        Request::Destroy(reference) => {
            lifecycle_transition(
                client,
                state,
                reference,
                request_json,
                "destroy",
                ComputerStatus::Destroyed,
            )
            .await
        }

        Request::Status(reference) => {
            match find_owned(state, &reference.computer_id, &reference.agent_identity) {
                Err(e) => e,
                Ok(record) => {
                    let c = match require_client(client) {
                        Ok(c) => c,
                        Err(e) => return e,
                    };
                    match c.get_computer(&record.orgo_id).await {
                        Ok(oc) => {
                            let mut updated = record.clone();
                            updated.status = orgo_status_to_wire(&oc.status);
                            updated.connect_url = oc.connection_url;
                            updated.updated_at = now();
                            state
                                .computers
                                .insert(reference.computer_id.clone(), updated.clone());
                            to_json(&computer_response(&updated))
                        }
                        Err(e) => orgo_err(e),
                    }
                }
            }
        }

        Request::Screenshot(reference) => {
            match find_owned(state, &reference.computer_id, &reference.agent_identity) {
                Err(e) => e,
                Ok(record) => {
                    let c = match require_client(client) {
                        Ok(c) => c,
                        Err(e) => return e,
                    };
                    match c.screenshot(&record.orgo_id).await {
                        Ok((mime_type, image_base64)) => {
                            to_json(&Response::Screenshot(ScreenshotResponse {
                                ok: true,
                                computer_id: record.computer_id.clone(),
                                captured_at: now(),
                                mime_type,
                                image_base64,
                            }))
                        }
                        Err(e) => orgo_err(e),
                    }
                }
            }
        }

        Request::Connect(reference) => {
            match find_owned(state, &reference.computer_id, &reference.agent_identity) {
                Err(e) => e,
                Ok(record) => {
                    let c = match require_client(client) {
                        Ok(c) => c,
                        Err(e) => return e,
                    };
                    match c.get_computer(&record.orgo_id).await {
                        Ok(oc) => {
                            let mut updated = record.clone();
                            updated.status = orgo_status_to_wire(&oc.status);
                            updated.connect_url = oc.connection_url;
                            updated.updated_at = now();
                            state
                                .computers
                                .insert(reference.computer_id.clone(), updated.clone());
                            to_json(&computer_response(&updated))
                        }
                        Err(e) => orgo_err(e),
                    }
                }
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
                Ok(record) => {
                    let c = match require_client(client) {
                        Ok(c) => c,
                        Err(e) => return e,
                    };
                    match c.exec(&record.orgo_id, &req.command).await {
                        Ok((output, exit_code)) => to_json(&Response::Exec(ExecResponse {
                            ok: true,
                            computer_id: record.computer_id.clone(),
                            exit_code,
                            stdout: output,
                            stderr: String::new(),
                            duration_ms: 0,
                        })),
                        Err(e) => orgo_err(e),
                    }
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

        Request::Upload(_) => err(
            ErrorClass::InvalidRequest,
            "upload is not supported by the Orgo provider",
        ),
        Request::Download(_) => err(
            ErrorClass::InvalidRequest,
            "download is not supported by the Orgo provider",
        ),
        Request::Clone(_) => err(
            ErrorClass::InvalidRequest,
            "clone is not supported by the Orgo provider",
        ),
        Request::Usage(_) => err(
            ErrorClass::InvalidRequest,
            "usage is not supported by the Orgo provider",
        ),
    }
}

async fn lifecycle_transition(
    client: &Option<OrgoClient>,
    state: &mut OrgoState,
    reference: &buzz_computer_provider::wire::ComputerRef,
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

    let response_json = match state.computers.get(&reference.computer_id) {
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
            let c = match require_client(client) {
                Ok(c) => c,
                Err(e) => return e,
            };
            let orgo_id = record.orgo_id.clone();
            if op == "destroy" {
                match c.destroy(&orgo_id).await {
                    Ok(()) => {
                        let mut updated = record.clone();
                        updated.status = target;
                        updated.connect_url =
                            updated.connect_url.or_else(|| record.connect_url.clone());
                        updated.updated_at = now();
                        state
                            .computers
                            .insert(reference.computer_id.clone(), updated.clone());
                        to_json(&computer_response(&updated))
                    }
                    Err(e) => orgo_err(e),
                }
            } else {
                match c.lifecycle_action(&orgo_id, op).await {
                    Ok(()) => match c.get_computer(&orgo_id).await {
                        Ok(oc) => {
                            let mut updated = record.clone();
                            updated.status = orgo_status_to_wire(&oc.status);
                            updated.connect_url = oc.connection_url;
                            updated.updated_at = now();
                            state
                                .computers
                                .insert(reference.computer_id.clone(), updated.clone());
                            to_json(&computer_response(&updated))
                        }
                        Err(e) => orgo_err(e),
                    },
                    Err(e) => orgo_err(e),
                }
            }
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

#[cfg(test)]
mod wire_error_tests {
    use super::orgo_error_class;
    use buzz_computer_provider::wire::ErrorClass;

    #[test]
    fn upgrade_required_is_terminal_quota_failure() {
        assert_eq!(
            orgo_error_class("POST /computers: HTTP 403 (UPGRADE_REQUIRED)"),
            ErrorClass::QuotaExceeded
        );
    }

    #[test]
    fn ordinary_forbidden_is_unauthorized() {
        assert_eq!(
            orgo_error_class("GET /computers/id: HTTP 403"),
            ErrorClass::Unauthorized
        );
    }

    #[test]
    fn provider_statuses_map_to_wire_classes() {
        assert_eq!(
            orgo_error_class("GET /computers/id: HTTP 404"),
            ErrorClass::NotFound
        );
        assert_eq!(
            orgo_error_class("POST /computers: HTTP 409"),
            ErrorClass::Conflict
        );
        assert_eq!(
            orgo_error_class("POST /computers: HTTP 422"),
            ErrorClass::InvalidRequest
        );
    }
}
