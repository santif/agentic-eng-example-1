//! Development-only scriptable payment provider simulator (`contracts/external/payment-provider.openapi.yaml`).
//! @implements UC-002, BIL-R002, BIL-R003, BIL-R004, ADR-0007

use std::collections::{BTreeMap, VecDeque};
use std::net::SocketAddr;
use std::sync::{Arc, RwLock};

use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::Response;
use axum::routing::{get, post, put};
use clock::{Clock, DynClock};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind")]
enum InstructionRequest {
    #[serde(rename = "authorize")]
    Authorize {
        order_number: String,
        payment_method: String,
        amount_cents: i64,
        valid_until: String,
    },
    #[serde(rename = "capture")]
    Capture {
        order_number: String,
        amount_cents: i64,
    },
    #[serde(rename = "void")]
    Void { order_number: String },
    #[serde(rename = "pay-out")]
    PayOut {
        order_number: String,
        refund_reference: String,
        amount_cents: i64,
    },
}

impl InstructionRequest {
    fn validate(&self) -> Result<(), &'static str> {
        match self {
            Self::Authorize {
                order_number,
                payment_method,
                amount_cents,
                valid_until,
            } => {
                if order_number.trim().is_empty()
                    || payment_method.trim().is_empty()
                    || *amount_cents < 1
                    || clock::parse_rfc3339_utc(valid_until).is_none()
                {
                    return Err("invalid authorize instruction");
                }
            }
            Self::Capture {
                order_number,
                amount_cents,
            } => {
                if order_number.trim().is_empty() || *amount_cents < 1 {
                    return Err("invalid capture instruction");
                }
            }
            Self::Void { order_number } => {
                if order_number.trim().is_empty() {
                    return Err("invalid void instruction");
                }
            }
            Self::PayOut {
                order_number,
                refund_reference,
                amount_cents,
            } => {
                if order_number.trim().is_empty()
                    || refund_reference.trim().is_empty()
                    || *amount_cents < 1
                {
                    return Err("invalid pay-out instruction");
                }
            }
        }
        Ok(())
    }

    fn payment_method(&self) -> Option<&str> {
        match self {
            Self::Authorize { payment_method, .. } => Some(payment_method),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct InstructionReply {
    identifier: String,
    status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    decline_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "kebab-case")]
enum ScriptStep {
    Accepted,
    Declined {
        decline_reason: String,
    },
    Pending {
        #[serde(default)]
        settle_status: Option<String>,
        #[serde(default)]
        decline_reason: Option<String>,
        #[serde(default)]
        after_inquiries: Option<u32>,
    },
    DropPut {
        #[serde(default = "default_503")]
        http_status: u16,
    },
    LateArrival {
        #[serde(default = "default_503")]
        http_status: u16,
        #[serde(default = "default_accepted")]
        final_status: String,
        #[serde(default)]
        decline_reason: Option<String>,
    },
    PermanentError {
        #[serde(default = "default_422")]
        http_status: u16,
        #[serde(default = "default_perm_err")]
        error: String,
    },
    Conflict {
        #[serde(default = "default_conflict_err")]
        error: String,
        #[serde(default)]
        existing_status: Option<String>,
        #[serde(default)]
        decline_reason: Option<String>,
    },
}

fn default_503() -> u16 {
    503
}
fn default_422() -> u16 {
    422
}
fn default_accepted() -> String {
    "accepted".to_owned()
}
fn default_perm_err() -> String {
    "permanent provider error".to_owned()
}
fn default_conflict_err() -> String {
    "instruction-conflict".to_owned()
}

#[derive(Debug, Clone, Serialize)]
struct StoredInstruction {
    identifier: String,
    request: InstructionRequest,
    status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    decline_reason: Option<String>,
    put_count: u32,
    inquire_count: u32,
    #[serde(skip)]
    pending_settle_status: Option<String>,
    #[serde(skip)]
    pending_decline_reason: Option<String>,
    #[serde(skip)]
    pending_after_inquiries: Option<u32>,
}

#[derive(Default)]
struct SimInner {
    instructions: BTreeMap<String, StoredInstruction>,
    method_scripts: BTreeMap<String, VecDeque<ScriptStep>>,
    instruction_scripts: BTreeMap<String, VecDeque<ScriptStep>>,
}

struct SimState {
    clock: DynClock,
    api_key: Option<String>,
    inner: RwLock<SimInner>,
}

impl SimState {
    fn check_auth(&self, headers: &HeaderMap) -> Result<(), Response> {
        let Some(expected) = &self.api_key else {
            return Ok(());
        };
        if expected.trim().is_empty() {
            return Ok(());
        }
        let provided = headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.strip_prefix("Bearer "));
        if provided == Some(expected.as_str()) {
            Ok(())
        } else {
            Err(httpkit::json_value(
                StatusCode::UNAUTHORIZED,
                &json!({ "error": "unauthorized" }),
            ))
        }
    }
}

#[derive(Debug, Deserialize)]
struct ScriptRequest {
    outcomes: Vec<ScriptStep>,
}

#[derive(Debug, Deserialize)]
struct SettleRequest {
    status: String,
    decline_reason: Option<String>,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if let Some(code) = httpkit::maybe_run_healthcheck(8080).await {
        std::process::exit(code);
    }

    shop_runtime::init_tracing("payment-provider-sim");
    let bind_addr: SocketAddr = envcfg::string_or("BIND_ADDR", "0.0.0.0:8080").parse()?;
    let api_key =
        envcfg::optional_secret("PAYMENT_PROVIDER_API_KEY").map(|s| s.expose().to_owned());
    let clock = shop_runtime::build_clock(None).await?;

    let state = Arc::new(SimState {
        clock,
        api_key,
        inner: RwLock::new(SimInner::default()),
    });

    let app = Router::new()
        .route(
            "/instructions/{identifier}",
            put(put_instruction).get(get_instruction),
        )
        .route("/scripts/methods/{method}", put(script_method))
        .route(
            "/scripts/instructions/{identifier}",
            put(script_instruction),
        )
        .route(
            "/scripts/instructions/{identifier}/settle",
            post(settle_instruction),
        )
        .route("/instructed", get(list_instructed))
        .route("/reset", post(reset_sim))
        .with_state(state);

    let app = httpkit::with_health_routes(app, httpkit::always_ready());
    httpkit::serve_with_shutdown(bind_addr, app, None).await?;
    Ok(())
}

async fn put_instruction(
    State(state): State<Arc<SimState>>,
    Path(identifier): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(resp) = state.check_auth(&headers) {
        return resp;
    }
    let req: InstructionRequest = match serde_json::from_slice(&body) {
        Ok(r) => r,
        Err(_) => {
            return httpkit::json_value(
                StatusCode::BAD_REQUEST,
                &json!({ "error": "unreadable instruction body" }),
            );
        }
    };
    if let Err(msg) = req.validate() {
        return httpkit::json_value(StatusCode::UNPROCESSABLE_ENTITY, &json!({ "error": msg }));
    }

    let now = state.clock.now();
    let mut inner = state.inner.write().expect("sim lock poisoned");

    // Existing instruction: exact idempotence or 409 conflict
    if let Some(existing) = inner.instructions.get_mut(&identifier) {
        if existing.request != req {
            return httpkit::json_value(
                StatusCode::CONFLICT,
                &json!({ "error": "instruction-conflict" }),
            );
        }
        existing.put_count += 1;
        let status_code = if existing.status == "pending" {
            StatusCode::ACCEPTED
        } else {
            StatusCode::OK
        };
        let reply = InstructionReply {
            identifier,
            status: existing.status.clone(),
            decline_reason: existing.decline_reason.clone(),
        };
        return httpkit::json_value(status_code, &serde_json::to_value(reply).unwrap());
    }

    // Pull scripted step (instruction script takes precedence over method script)
    let step = pop_script(&mut inner.instruction_scripts, &identifier).or_else(|| {
        req.payment_method()
            .and_then(|m| pop_script(&mut inner.method_scripts, m))
    });

    // Enforce authorize valid_until expiry unless a DropPut/Conflict/PermanentError is explicitly scripted
    if let InstructionRequest::Authorize { valid_until, .. } = &req
        && let Some(vu) = clock::parse_rfc3339_utc(valid_until)
        && now >= vu
        && !matches!(
            step,
            Some(
                ScriptStep::DropPut { .. }
                    | ScriptStep::PermanentError { .. }
                    | ScriptStep::Conflict { .. }
            )
        )
    {
        let stored = StoredInstruction {
            identifier: identifier.clone(),
            request: req,
            status: "declined".to_owned(),
            decline_reason: Some("instruction expired".to_owned()),
            put_count: 1,
            inquire_count: 0,
            pending_settle_status: None,
            pending_decline_reason: None,
            pending_after_inquiries: None,
        };
        inner.instructions.insert(identifier.clone(), stored);
        let reply = InstructionReply {
            identifier,
            status: "declined".to_owned(),
            decline_reason: Some("instruction expired".to_owned()),
        };
        return httpkit::json_value(StatusCode::OK, &serde_json::to_value(reply).unwrap());
    }

    let step = step.unwrap_or(ScriptStep::Accepted);
    match step {
        ScriptStep::DropPut { http_status } => {
            let code = StatusCode::from_u16(http_status).unwrap_or(StatusCode::SERVICE_UNAVAILABLE);
            httpkit::json_value(
                code,
                &json!({ "error": "provider temporarily unavailable" }),
            )
        }
        ScriptStep::PermanentError { http_status, error } => {
            let code =
                StatusCode::from_u16(http_status).unwrap_or(StatusCode::UNPROCESSABLE_ENTITY);
            httpkit::json_value(code, &json!({ "error": error }))
        }
        ScriptStep::Conflict {
            error,
            existing_status,
            decline_reason,
        } => {
            if let Some(status) = existing_status {
                inner.instructions.insert(
                    identifier.clone(),
                    StoredInstruction {
                        identifier,
                        request: req,
                        status,
                        decline_reason,
                        put_count: 1,
                        inquire_count: 0,
                        pending_settle_status: None,
                        pending_decline_reason: None,
                        pending_after_inquiries: None,
                    },
                );
            }
            httpkit::json_value(StatusCode::CONFLICT, &json!({ "error": error }))
        }
        ScriptStep::LateArrival {
            http_status,
            final_status,
            decline_reason,
        } => {
            inner.instructions.insert(
                identifier.clone(),
                StoredInstruction {
                    identifier,
                    request: req,
                    status: final_status,
                    decline_reason,
                    put_count: 1,
                    inquire_count: 0,
                    pending_settle_status: None,
                    pending_decline_reason: None,
                    pending_after_inquiries: None,
                },
            );
            let code = StatusCode::from_u16(http_status).unwrap_or(StatusCode::SERVICE_UNAVAILABLE);
            httpkit::json_value(
                code,
                &json!({ "error": "provider reply lost after receipt" }),
            )
        }
        ScriptStep::Accepted => {
            inner.instructions.insert(
                identifier.clone(),
                StoredInstruction {
                    identifier: identifier.clone(),
                    request: req,
                    status: "accepted".to_owned(),
                    decline_reason: None,
                    put_count: 1,
                    inquire_count: 0,
                    pending_settle_status: None,
                    pending_decline_reason: None,
                    pending_after_inquiries: None,
                },
            );
            let reply = InstructionReply {
                identifier,
                status: "accepted".to_owned(),
                decline_reason: None,
            };
            httpkit::json_value(StatusCode::OK, &serde_json::to_value(reply).unwrap())
        }
        ScriptStep::Declined { decline_reason } => {
            inner.instructions.insert(
                identifier.clone(),
                StoredInstruction {
                    identifier: identifier.clone(),
                    request: req,
                    status: "declined".to_owned(),
                    decline_reason: Some(decline_reason.clone()),
                    put_count: 1,
                    inquire_count: 0,
                    pending_settle_status: None,
                    pending_decline_reason: None,
                    pending_after_inquiries: None,
                },
            );
            let reply = InstructionReply {
                identifier,
                status: "declined".to_owned(),
                decline_reason: Some(decline_reason),
            };
            httpkit::json_value(StatusCode::OK, &serde_json::to_value(reply).unwrap())
        }
        ScriptStep::Pending {
            settle_status,
            decline_reason,
            after_inquiries,
        } => {
            inner.instructions.insert(
                identifier.clone(),
                StoredInstruction {
                    identifier: identifier.clone(),
                    request: req,
                    status: "pending".to_owned(),
                    decline_reason: None,
                    put_count: 1,
                    inquire_count: 0,
                    pending_settle_status: settle_status,
                    pending_decline_reason: decline_reason,
                    pending_after_inquiries: after_inquiries,
                },
            );
            let reply = InstructionReply {
                identifier,
                status: "pending".to_owned(),
                decline_reason: None,
            };
            httpkit::json_value(StatusCode::ACCEPTED, &serde_json::to_value(reply).unwrap())
        }
    }
}

async fn get_instruction(
    State(state): State<Arc<SimState>>,
    Path(identifier): Path<String>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = state.check_auth(&headers) {
        return resp;
    }
    let mut inner = state.inner.write().expect("sim lock poisoned");
    let Some(entry) = inner.instructions.get_mut(&identifier) else {
        return httpkit::json_value(
            StatusCode::NOT_FOUND,
            &json!({ "error": "instruction-unknown" }),
        );
    };
    entry.inquire_count += 1;
    if entry.status == "pending"
        && let Some(threshold) = entry.pending_after_inquiries
        && entry.inquire_count >= threshold
        && let Some(target) = entry.pending_settle_status.clone()
    {
        entry.status = target;
        entry.decline_reason = entry.pending_decline_reason.clone();
    }
    let reply = InstructionReply {
        identifier,
        status: entry.status.clone(),
        decline_reason: entry.decline_reason.clone(),
    };
    httpkit::json_value(StatusCode::OK, &serde_json::to_value(reply).unwrap())
}

async fn script_method(
    State(state): State<Arc<SimState>>,
    Path(method): Path<String>,
    body: Bytes,
) -> Response {
    let req: ScriptRequest = match serde_json::from_slice(&body) {
        Ok(r) => r,
        Err(e) => {
            return httpkit::json_value(
                StatusCode::BAD_REQUEST,
                &json!({ "error": e.to_string() }),
            );
        }
    };
    let mut inner = state.inner.write().expect("sim lock poisoned");
    inner
        .method_scripts
        .insert(method, req.outcomes.into_iter().collect());
    httpkit::json_value(StatusCode::OK, &json!({ "ok": true }))
}

async fn script_instruction(
    State(state): State<Arc<SimState>>,
    Path(identifier): Path<String>,
    body: Bytes,
) -> Response {
    let req: ScriptRequest = match serde_json::from_slice(&body) {
        Ok(r) => r,
        Err(e) => {
            return httpkit::json_value(
                StatusCode::BAD_REQUEST,
                &json!({ "error": e.to_string() }),
            );
        }
    };
    let mut inner = state.inner.write().expect("sim lock poisoned");
    inner
        .instruction_scripts
        .insert(identifier, req.outcomes.into_iter().collect());
    httpkit::json_value(StatusCode::OK, &json!({ "ok": true }))
}

async fn settle_instruction(
    State(state): State<Arc<SimState>>,
    Path(identifier): Path<String>,
    body: Bytes,
) -> Response {
    let req: SettleRequest = match serde_json::from_slice(&body) {
        Ok(r) => r,
        Err(e) => {
            return httpkit::json_value(
                StatusCode::BAD_REQUEST,
                &json!({ "error": e.to_string() }),
            );
        }
    };
    let mut inner = state.inner.write().expect("sim lock poisoned");
    let Some(entry) = inner.instructions.get_mut(&identifier) else {
        return httpkit::json_value(
            StatusCode::NOT_FOUND,
            &json!({ "error": "instruction-unknown" }),
        );
    };
    entry.status = req.status;
    entry.decline_reason = req.decline_reason;
    httpkit::json_value(StatusCode::OK, &json!({ "ok": true }))
}

async fn list_instructed(State(state): State<Arc<SimState>>) -> Response {
    let inner = state.inner.read().expect("sim lock poisoned");
    let list: Vec<Value> = inner
        .instructions
        .values()
        .map(|v| serde_json::to_value(v).unwrap())
        .collect();
    httpkit::json_value(StatusCode::OK, &json!({ "instructions": list }))
}

async fn reset_sim(State(state): State<Arc<SimState>>) -> Response {
    let mut inner = state.inner.write().expect("sim lock poisoned");
    inner.instructions.clear();
    inner.method_scripts.clear();
    inner.instruction_scripts.clear();
    httpkit::json_value(StatusCode::OK, &json!({ "reset": true }))
}

fn pop_script(map: &mut BTreeMap<String, VecDeque<ScriptStep>>, key: &str) -> Option<ScriptStep> {
    let queue = map.get_mut(key)?;
    if queue.len() > 1 {
        queue.pop_front()
    } else {
        queue.front().cloned()
    }
}
