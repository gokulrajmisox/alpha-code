//! Multi-session `alpha-protocol` NDJSON client wired to the shared `alpha serve` engine.
//!
//! Keeps `desktop/src-tauri` completely free of `alpha-app-core`/`alpha-base` links
//! (preserving Windows GNU LLVM symbol limits and `#![forbid(unsafe_code)]`) while
//! exposing 100% of TUI session, streaming, model, tool, context, memory, and swarm
//! capabilities over the exact same Windows Named Pipe / Unix Domain Socket transport.

use crate::daemon_client::{
    classify_daemon_error, discover_daemon_endpoints, open_pipe_stream, read_bounded_line,
    DaemonError, DiscoveredDaemonEndpoint, DEFAULT_CONNECT_TIMEOUT, DEFAULT_REQUEST_TIMEOUT,
    MAX_NDJSON_LINE_BYTES,
};
use crate::logger::log_event;
use crate::mcp_config::strip_utf8_bom;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use sysinfo::System;
use tokio::io::{AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, oneshot, Mutex};

const SESSION_QUEUE_CAPACITY: usize = 128;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DaemonSessionEvent {
    pub session_id: String,
    pub event_type: String,
    pub turn_id: Option<u64>,
    pub runtime_generation: Option<String>,
    pub payload: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SharedSessionSummary {
    pub id: String,
    pub title: String,
    pub working_dir: Option<String>,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub last_active_at: Option<String>,
    pub status: String,
    pub saved: bool,
    pub archived: bool,
    pub is_live: bool,
    pub is_attached: bool,
    pub message_count: usize,
    pub short_name: Option<String>,
    pub parent_id: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct DaemonSessionSnapshot {
    pub session_id: String,
    pub title: Option<String>,
    pub working_dir: Option<String>,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub reasoning_effort: Option<String>,
    pub service_tier: Option<String>,
    pub transport: Option<String>,
    pub compaction_mode: Option<String>,
    pub context_cap: Option<usize>,
    pub effective_budget: Option<usize>,
    pub is_processing: bool,
    pub connected: bool,
    pub memory_enabled: Option<bool>,
    pub swarm_enabled: Option<bool>,
    pub autoreview_enabled: Option<bool>,
    pub autojudge_enabled: Option<bool>,
    pub agent_models: HashMap<String, String>,
    pub todos: Option<Value>,
    pub side_panel: Option<Value>,
    pub mcp_status: Option<Value>,
    pub last_tokens: Option<Value>,
    pub queued_interrupts: Vec<Value>,
    pub swarm_members: Option<Value>,
    pub swarm_plan: Option<Value>,
    pub last_error: Option<String>,
    #[serde(default)]
    pub last_status_detail: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AttachSessionResult {
    pub session_id: String,
    pub snapshot: DaemonSessionSnapshot,
    pub history: Value,
    pub model_catalog: Option<Value>,
    pub tools: Vec<Value>,
}

/// Reply-matching classification verified against `crates/alpha-app-core/src/server/client_lifecycle.rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReplyExpectation {
    /// Wait for the first non-`ack` frame with matching `id` (or `error`).
    AnyNonAck,
    /// Accept `ack` immediately as success (used for streaming turns / fire-and-forget controls).
    AckOrDone,
    /// Wait for a specific typed frame (or `error`), ignoring intermediate `ack` and `done`.
    Typed(&'static [&'static str]),
}

struct PendingSessionReq {
    expect: ReplyExpectation,
    reply: oneshot::Sender<Result<Value, DaemonError>>,
}

struct OutboundSessionFrame {
    id: u64,
    line: String,
    expect: ReplyExpectation,
    reply: oneshot::Sender<Result<Value, DaemonError>>,
}

pub type SessionEventCallback = Arc<dyn Fn(DaemonSessionEvent) + Send + Sync + 'static>;

struct AttachedConnection {
    session_id: String,
    _endpoint: DiscoveredDaemonEndpoint,
    tx: mpsc::Sender<OutboundSessionFrame>,
    next_id: Arc<AtomicU64>,
    shutdown_tx: Option<oneshot::Sender<()>>,
    alive_flag: Arc<AtomicBool>,
}

impl AttachedConnection {
    fn is_alive(&self) -> bool {
        self.alive_flag.load(Ordering::Acquire) && !self.tx.is_closed()
    }

    async fn send(
        &self,
        mut payload: Value,
        expect: ReplyExpectation,
        timeout: Duration,
    ) -> Result<Value, DaemonError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let obj = payload.as_object_mut().ok_or_else(|| {
            DaemonError::new("protocol_error", "Daemon request payload must be a JSON object.")
        })?;
        obj.insert("id".to_string(), json!(id));
        let mut line = serde_json::to_string(&payload)
            .map_err(|e| DaemonError::new("protocol_error", format!("Encode error: {e}")))?;
        line.push('\n');

        let (reply_tx, reply_rx) = oneshot::channel();
        self.tx
            .send(OutboundSessionFrame {
                id,
                line,
                expect,
                reply: reply_tx,
            })
            .await
            .map_err(|_| {
                DaemonError::new(
                    "daemon_offline",
                    format!("Session '{}' pipe closed while queuing request.", self.session_id),
                )
            })?;

        match tokio::time::timeout(timeout, reply_rx).await {
            Ok(Ok(res)) => res,
            Ok(Err(_)) => Err(DaemonError::new(
                "daemon_offline",
                format!("Session '{}' disconnected before answering request.", self.session_id),
            )),
            Err(_) => Err(DaemonError::new(
                "timeout",
                format!(
                    "Daemon request #{id} on session '{}' timed out after {}ms.",
                    self.session_id,
                    timeout.as_millis()
                ),
            )),
        }
    }

    fn shutdown(&mut self) {
        self.alive_flag.store(false, Ordering::Release);
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
    }
}

/// Unwrap optional `turn_event` envelope so UI consumers always receive a flat event type.
pub fn unwrap_server_event(session_id: &str, raw: Value) -> DaemonSessionEvent {
    let top_type = raw
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("unknown");
    if top_type == "turn_event" {
        let turn_id = raw
            .get("identity")
            .and_then(|i| i.get("turn_id"))
            .and_then(Value::as_u64);
        let runtime_generation = raw
            .get("identity")
            .and_then(|i| i.get("runtime_generation"))
            .and_then(Value::as_str)
            .map(str::to_string);
        if let Some(inner) = raw.get("event").cloned() {
            let inner_type = inner
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_string();
            return DaemonSessionEvent {
                session_id: session_id.to_string(),
                event_type: inner_type,
                turn_id,
                runtime_generation,
                payload: inner,
            };
        }
    }
    DaemonSessionEvent {
        session_id: session_id.to_string(),
        event_type: top_type.to_string(),
        turn_id: raw
            .get("identity")
            .and_then(|i| i.get("turn_id"))
            .and_then(Value::as_u64),
        runtime_generation: raw
            .get("identity")
            .and_then(|i| i.get("runtime_generation"))
            .and_then(Value::as_str)
            .map(str::to_string),
        payload: raw,
    }
}

fn update_snapshot_from_event(snap: &mut DaemonSessionSnapshot, ev: &DaemonSessionEvent) {
    let p = &ev.payload;
    match ev.event_type.as_str() {
        "session" => {
            if let Some(sid) = p.get("session_id").and_then(Value::as_str) {
                if !sid.is_empty() {
                    snap.session_id = sid.to_string();
                }
            }
            if let Some(wd) = p.get("working_dir").and_then(Value::as_str) {
                snap.working_dir = Some(wd.to_string());
            }
            if let Some(pr) = p
                .get("provider_name")
                .or_else(|| p.get("provider"))
                .and_then(Value::as_str)
            {
                if !pr.is_empty() {
                    snap.provider = Some(pr.to_string());
                }
            }
            if let Some(m) = p
                .get("provider_model")
                .or_else(|| p.get("model"))
                .and_then(Value::as_str)
            {
                if !m.is_empty() {
                    snap.model = Some(m.to_string());
                }
            }
            if let Some(t) = p.get("title").and_then(Value::as_str) {
                snap.title = Some(t.to_string());
            }
            snap.connected = true;
        }
        "history" => {
            if let Some(m) = p
                .get("provider_model")
                .or_else(|| p.get("model"))
                .and_then(Value::as_str)
            {
                if !m.is_empty() {
                    snap.model = Some(m.to_string());
                }
            }
            if let Some(pr) = p
                .get("provider_name")
                .or_else(|| p.get("provider"))
                .and_then(Value::as_str)
            {
                if !pr.is_empty() {
                    snap.provider = Some(pr.to_string());
                }
            }
            if let Some(wd) = p.get("working_dir").and_then(Value::as_str) {
                snap.working_dir = Some(wd.to_string());
            }
            if let Some(eff) = p.get("reasoning_effort").and_then(Value::as_str) {
                snap.reasoning_effort = Some(eff.to_string());
            }
            if let Some(st) = p.get("service_tier").and_then(Value::as_str) {
                snap.service_tier = Some(st.to_string());
            }
            if let Some(tr) = p.get("transport").and_then(Value::as_str) {
                snap.transport = Some(tr.to_string());
            }
            if let Some(cm) = p.get("compaction_mode").and_then(Value::as_str) {
                snap.compaction_mode = Some(cm.to_string());
            }
            if let Some(busy) = p
                .get("is_processing")
                .or_else(|| p.get("pending_turn"))
                .and_then(Value::as_bool)
            {
                snap.is_processing = busy;
            }
            if let Some(title) = p.get("title").and_then(Value::as_str) {
                snap.title = Some(title.to_string());
            }
        }
        "available_models_updated" => {
            if let Some(pr) = p
                .get("provider_name")
                .or_else(|| p.get("provider"))
                .and_then(Value::as_str)
            {
                if !pr.is_empty() {
                    snap.provider = Some(pr.to_string());
                }
            }
            if let Some(m) = p
                .get("provider_model")
                .or_else(|| p.get("model"))
                .and_then(Value::as_str)
            {
                if !m.is_empty() {
                    snap.model = Some(m.to_string());
                }
            }
        }
        "turn_started" => {
            snap.is_processing = true;
            snap.last_error = None;
        }
        "done" | "turn_stopped" | "interrupted" => {
            snap.is_processing = false;
        }
        "error" => {
            if let Some(msg) = p.get("message").and_then(Value::as_str) {
                snap.last_error = Some(msg.to_string());
            }
        }
        "status_detail" => {
            if let Some(detail) = p
                .get("detail")
                .or_else(|| p.get("message"))
                .and_then(Value::as_str)
            {
                let trimmed = detail.trim();
                if !trimmed.is_empty() {
                    snap.last_status_detail = Some(trimmed.to_string());
                }
            }
        }
        "session_renamed" => {
            snap.title = p
                .get("title")
                .and_then(Value::as_str)
                .map(str::to_string);
        }
        "model_changed" => {
            if let Some(m) = p
                .get("model")
                .or_else(|| p.get("provider_model"))
                .and_then(Value::as_str)
            {
                if !m.is_empty() {
                    snap.model = Some(m.to_string());
                }
            }
            if let Some(pr) = p
                .get("provider_name")
                .or_else(|| p.get("provider"))
                .and_then(Value::as_str)
            {
                if !pr.is_empty() {
                    snap.provider = Some(pr.to_string());
                }
            }
            if let Some(eff) = p.get("reasoning_effort").and_then(Value::as_str) {
                snap.reasoning_effort = Some(eff.to_string());
            }
            if let Some(err) = p.get("error").and_then(Value::as_str) {
                if !err.trim().is_empty() {
                    snap.last_error = Some(err.to_string());
                }
            } else {
                snap.last_error = None;
            }
        }
        "reasoning_effort_changed" => {
            snap.reasoning_effort = p
                .get("effort")
                .and_then(Value::as_str)
                .map(str::to_string);
        }
        "service_tier_changed" => {
            snap.service_tier = p
                .get("service_tier")
                .and_then(Value::as_str)
                .map(str::to_string);
        }
        "transport_changed" => {
            snap.transport = p
                .get("transport")
                .and_then(Value::as_str)
                .map(str::to_string);
        }
        "compaction_mode_changed" => {
            snap.compaction_mode = p
                .get("mode")
                .and_then(Value::as_str)
                .map(str::to_string);
        }
        "context_cap_changed" => {
            snap.context_cap = p
                .get("max_context_tokens")
                .and_then(Value::as_u64)
                .map(|n| n as usize);
            snap.effective_budget = p
                .get("effective_budget")
                .and_then(Value::as_u64)
                .map(|n| n as usize);
        }
        "agent_models_changed" => {
            if let Some(map) = p.get("overrides").and_then(Value::as_object) {
                snap.agent_models = map
                    .iter()
                    .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                    .collect();
            }
        }
        "tokens" => {
            snap.last_tokens = Some(p.clone());
        }
        "todos" => {
            snap.todos = Some(p.clone());
        }
        "side_panel_state" => {
            snap.side_panel = Some(p.clone());
        }
        "mcp_ready" | "mcp_status" => {
            snap.mcp_status = Some(p.clone());
        }
        "soft_interrupt_queue" => {
            snap.queued_interrupts = p
                .get("items")
                .or_else(|| p.get("queue"))
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
        }
        "swarm_status" => {
            snap.swarm_members = Some(p.clone());
        }
        "swarm_plan" => {
            snap.swarm_plan = Some(p.clone());
        }
        _ => {}
    }
}

/// Merge live sessions from `servers.json` with persisted `<alpha_home>/sessions/session_*.json`.
pub fn list_shared_sessions_from(
    alpha_home: &Path,
    attached_ids: &[String],
    include_archived: bool,
    limit: usize,
) -> Vec<SharedSessionSummary> {
    let mut sys = System::new();
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);

    let mut live_ids = std::collections::HashSet::new();
    let servers_path = alpha_home.join("servers.json");
    if let Ok(raw) = fs::read_to_string(&servers_path) {
        if let Ok(val) = serde_json::from_str::<Value>(strip_utf8_bom(&raw)) {
            if let Some(map) = val.as_object() {
                for entry in map.values() {
                    let pid = entry.get("pid").and_then(Value::as_u64).unwrap_or(0) as u32;
                    let alive = pid > 0 && sys.process(sysinfo::Pid::from_u32(pid)).is_some();
                    if !alive {
                        continue;
                    }
                    if let Some(arr) = entry.get("sessions").and_then(Value::as_array) {
                        for s in arr {
                            if let Some(id) = s.as_str() {
                                live_ids.insert(id.to_string());
                            } else if let Some(id) = s.get("id").and_then(Value::as_str) {
                                live_ids.insert(id.to_string());
                            }
                        }
                    }
                }
            }
        }
    }

    let mut out = Vec::new();
    let sessions_dir = alpha_home.join("sessions");
    if let Ok(rd) = fs::read_dir(&sessions_dir) {
        for entry in rd.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if !fname.starts_with("session_") {
                continue;
            }
            let Ok(raw) = fs::read_to_string(&path) else {
                continue;
            };
            let Ok(val) = serde_json::from_str::<Value>(strip_utf8_bom(&raw)) else {
                continue;
            };
            let Some(id) = val.get("id").and_then(Value::as_str) else {
                continue;
            };
            let archived = val
                .get("archived")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if archived && !include_archived {
                continue;
            }
            let is_live = live_ids.contains(id);
            let is_attached = attached_ids.iter().any(|a| a == id);
            let message_count = val
                .get("messages")
                .and_then(Value::as_array)
                .map(|a| a.len())
                .unwrap_or(0);
            let title = val
                .get("title")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .or_else(|| {
                    val.get("short_name")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                })
                .unwrap_or_else(|| id.to_string());
            let raw_status = val
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("idle")
                .to_string();
            let status = if is_attached {
                "attached".to_string()
            } else if is_live {
                if raw_status == "idle" {
                    "live".to_string()
                } else {
                    raw_status
                }
            } else {
                raw_status
            };

            out.push(SharedSessionSummary {
                id: id.to_string(),
                title,
                working_dir: val
                    .get("working_dir")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                provider: val
                    .get("provider_key")
                    .or_else(|| val.get("provider"))
                    .and_then(Value::as_str)
                    .map(str::to_string),
                model: val.get("model").and_then(Value::as_str).map(str::to_string),
                created_at: val
                    .get("created_at")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                updated_at: val
                    .get("updated_at")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                last_active_at: val
                    .get("last_active_at")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                status,
                saved: val.get("saved").and_then(Value::as_bool).unwrap_or(false),
                archived,
                is_live,
                is_attached,
                message_count,
                short_name: val
                    .get("short_name")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                parent_id: val
                    .get("parent_id")
                    .and_then(Value::as_str)
                    .map(str::to_string),
            });
        }
    }

    out.sort_by(|a, b| {
        (b.is_attached, b.is_live, b.saved)
            .cmp(&(a.is_attached, a.is_live, a.saved))
            .then_with(|| {
                let ta = a
                    .last_active_at
                    .as_deref()
                    .or(a.updated_at.as_deref())
                    .or(a.created_at.as_deref())
                    .unwrap_or("");
                let tb = b
                    .last_active_at
                    .as_deref()
                    .or(b.updated_at.as_deref())
                    .or(b.created_at.as_deref())
                    .unwrap_or("");
                tb.cmp(ta)
            })
    });
    if limit > 0 && out.len() > limit {
        out.truncate(limit);
    }
    out
}

async fn open_live_endpoint(alpha_home: &Path) -> Result<DiscoveredDaemonEndpoint, DaemonError> {
    let mut sys = System::new();
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    let endpoints = discover_daemon_endpoints(alpha_home, &sys);
    endpoints
        .into_iter()
        .find(|e| e.alive)
        .ok_or_else(|| {
            DaemonError::new(
                "daemon_offline",
                "No live `alpha serve` daemon found in servers.json.",
            )
        })
}

async fn spawn_session_connection(
    endpoint: DiscoveredDaemonEndpoint,
    initial_session_id: String,
    event_cb: Option<SessionEventCallback>,
    snapshots: Arc<Mutex<HashMap<String, DaemonSessionSnapshot>>>,
) -> Result<AttachedConnection, DaemonError> {
    let socket_path = PathBuf::from(&endpoint.socket_path);
    let (read_half, mut write_half) =
        open_pipe_stream(&socket_path, DEFAULT_CONNECT_TIMEOUT).await?;

    let (tx, mut rx) = mpsc::channel::<OutboundSessionFrame>(SESSION_QUEUE_CAPACITY);
    let (shutdown_tx, mut shutdown_rx) = oneshot::channel::<()>();
    let pending: Arc<Mutex<HashMap<u64, PendingSessionReq>>> = Arc::new(Mutex::new(HashMap::new()));
    let alive_flag = Arc::new(AtomicBool::new(true));
    let session_id_ref = Arc::new(Mutex::new(initial_session_id.clone()));

    let pending_r = Arc::clone(&pending);
    let alive_r = Arc::clone(&alive_flag);
    let pending_w = Arc::clone(&pending);
    let alive_w = Arc::clone(&alive_flag);
    let sid_r = Arc::clone(&session_id_ref);
    let snaps_r = Arc::clone(&snapshots);
    let ep_label = endpoint.endpoint.clone();

    tokio::spawn(async move {
        let mut reader = BufReader::new(read_half);
        let mut buf = Vec::with_capacity(8192);
        let mut close_reason = "Daemon closed session connection.".to_string();

        loop {
            match read_bounded_line(&mut reader, &mut buf, MAX_NDJSON_LINE_BYTES).await {
                Ok(0) => break,
                Ok(_) => {
                    let line = String::from_utf8_lossy(&buf);
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
                        log_event(
                            "WARN",
                            &format!("Ignoring malformed NDJSON frame from daemon {ep_label}"),
                        );
                        continue;
                    };

                    // Track server-assigned session id as soon as `session` arrives.
                    let top_type = val.get("type").and_then(Value::as_str).unwrap_or("");
                    if top_type == "session" {
                        if let Some(new_sid) = val.get("session_id").and_then(Value::as_str) {
                            if !new_sid.is_empty() {
                                let mut g = sid_r.lock().await;
                                *g = new_sid.to_string();
                            }
                        }
                    }

                    // Correlate direct replies by `id` if present, OR match id-less typed
                    // reply events (`session`, `available_models_updated`, `input_shell_result`,
                    // `todos`) per `crates/alpha-protocol/src/wire/events.rs`.
                    let maybe_done = if let Some(id) = val.get("id").and_then(Value::as_u64) {
                        let mut map = pending_r.lock().await;
                        if id == 0 && top_type == "error" {
                            let oldest_key = map.keys().copied().min();
                            oldest_key.and_then(|k| map.remove(&k))
                        } else if let Some(entry) = map.get(&id) {
                            let matches_reply = if top_type == "error" {
                                true
                            } else {
                                match entry.expect {
                                    ReplyExpectation::AckOrDone => {
                                        top_type == "ack" || top_type == "done"
                                    }
                                    ReplyExpectation::AnyNonAck => top_type != "ack",
                                    ReplyExpectation::Typed(types) => types.contains(&top_type),
                                }
                            };
                            if matches_reply {
                                map.remove(&id)
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    } else {
                        let mut map = pending_r.lock().await;
                        let matched_key = map
                            .iter()
                            .filter_map(|(k, entry)| match entry.expect {
                                ReplyExpectation::Typed(types) if types.contains(&top_type) => {
                                    Some(*k)
                                }
                                _ => None,
                            })
                            .min();
                        matched_key.and_then(|k| map.remove(&k))
                    };
                    if let Some(entry) = maybe_done {
                        if top_type == "error" {
                            let msg = val
                                .get("message")
                                .and_then(Value::as_str)
                                .unwrap_or("Daemon returned error");
                            let retry = val.get("retry_after_secs").and_then(Value::as_u64);
                            let _ = entry.reply.send(Err(classify_daemon_error(msg, retry)));
                        } else {
                            let _ = entry.reply.send(Ok(val.clone()));
                        }
                        // For pure `ack` responses, do not leak them into the push event feed.
                        if top_type == "ack" {
                            continue;
                        }
                    } else if top_type == "ack" {
                        continue;
                    }

                    let cur_sid = sid_r.lock().await.clone();
                    let ev = unwrap_server_event(&cur_sid, val);
                    {
                        let mut snaps = snaps_r.lock().await;
                        let snap = snaps
                            .entry(cur_sid.clone())
                            .or_insert_with(|| DaemonSessionSnapshot {
                                session_id: cur_sid.clone(),
                                connected: true,
                                ..Default::default()
                            });
                        update_snapshot_from_event(snap, &ev);
                    }
                    if let Some(cb) = &event_cb {
                        cb(ev);
                    }
                }
                Err(e) => {
                    close_reason = format!("Daemon session pipe read error: {e}");
                    break;
                }
            }
        }

        alive_r.store(false, Ordering::Release);
        let cur_sid = sid_r.lock().await.clone();
        {
            let mut snaps = snaps_r.lock().await;
            if let Some(snap) = snaps.get_mut(&cur_sid) {
                snap.connected = false;
                snap.is_processing = false;
            }
        }
        let mut map = pending_r.lock().await;
        for (_, req) in map.drain() {
            let _ = req
                .reply
                .send(Err(DaemonError::new("daemon_offline", close_reason.clone())));
        }
        if let Some(cb) = &event_cb {
            cb(DaemonSessionEvent {
                session_id: cur_sid,
                event_type: "connection_closed".to_string(),
                turn_id: None,
                runtime_generation: None,
                payload: json!({ "reason": close_reason }),
            });
        }
    });

    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = &mut shutdown_rx => {
                    let _ = write_half.shutdown().await;
                    break;
                }
                maybe_frame = rx.recv() => {
                    let Some(frame) = maybe_frame else {
                        let _ = write_half.shutdown().await;
                        break;
                    };
                    {
                        let mut map = pending_w.lock().await;
                        map.insert(frame.id, PendingSessionReq {
                            expect: frame.expect,
                            reply: frame.reply,
                        });
                    }
                    if let Err(e) = write_half.write_all(frame.line.as_bytes()).await {
                        let mut map = pending_w.lock().await;
                        if let Some(req) = map.remove(&frame.id) {
                            let _ = req.reply.send(Err(DaemonError::new(
                                "daemon_offline",
                                format!("Daemon pipe write error: {e}"),
                            )));
                        }
                        break;
                    }
                    if let Err(e) = write_half.flush().await {
                        let mut map = pending_w.lock().await;
                        if let Some(req) = map.remove(&frame.id) {
                            let _ = req.reply.send(Err(DaemonError::new(
                                "daemon_offline",
                                format!("Daemon pipe flush error: {e}"),
                            )));
                        }
                        break;
                    }
                }
            }
        }
        alive_w.store(false, Ordering::Release);
    });

    Ok(AttachedConnection {
        session_id: initial_session_id,
        _endpoint: endpoint,
        tx,
        next_id: Arc::new(AtomicU64::new(1)),
        shutdown_tx: Some(shutdown_tx),
        alive_flag,
    })
}

pub struct DaemonSessionManager {
    sessions: Mutex<HashMap<String, AttachedConnection>>,
    snapshots: Arc<Mutex<HashMap<String, DaemonSessionSnapshot>>>,
    event_cb: Mutex<Option<SessionEventCallback>>,
}

impl Default for DaemonSessionManager {
    fn default() -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
            snapshots: Arc::new(Mutex::new(HashMap::new())),
            event_cb: Mutex::new(None),
        }
    }
}

impl DaemonSessionManager {
    pub async fn set_event_callback(&self, cb: SessionEventCallback) {
        let mut guard = self.event_cb.lock().await;
        *guard = Some(cb);
    }

    pub async fn attached_ids(&self) -> Vec<String> {
        let guard = self.sessions.lock().await;
        guard
            .iter()
            .filter(|(_, c)| c.is_alive())
            .map(|(k, _)| k.clone())
            .collect()
    }

    pub async fn get_snapshot(&self, session_id: &str) -> Option<DaemonSessionSnapshot> {
        self.snapshots.lock().await.get(session_id).cloned()
    }

    pub async fn disconnect_all(&self) {
        let mut guard = self.sessions.lock().await;
        for (_, mut conn) in guard.drain() {
            conn.shutdown();
        }
    }

    pub async fn detach_session(&self, session_id: &str) -> Result<(), DaemonError> {
        let maybe_conn = self.sessions.lock().await.remove(session_id);
        if let Some(mut conn) = maybe_conn {
            if conn.is_alive() {
                let _ = conn
                    .send(
                        json!({ "type": "prepare_disconnect" }),
                        ReplyExpectation::AckOrDone,
                        Duration::from_millis(800),
                    )
                    .await;
            }
            conn.shutdown();
        }
        Ok(())
    }

    pub async fn attach_session(
        &self,
        alpha_home: &Path,
        working_dir: Option<String>,
        target_session_id: Option<String>,
        allow_takeover: bool,
    ) -> Result<AttachSessionResult, DaemonError> {
        // Reuse an existing healthy attachment if attaching to the exact same session.
        if let Some(ref tid) = target_session_id {
            let alive = self
                .sessions
                .lock()
                .await
                .get(tid)
                .map(|c| c.is_alive())
                .unwrap_or(false);
            if alive {
                let history = self
                    .request(
                        tid,
                        json!({ "type": "get_history" }),
                        ReplyExpectation::Typed(&["history"]),
                        Duration::from_secs(5),
                    )
                    .await
                    .unwrap_or_else(|_| json!({ "messages": [] }));
                let model_catalog = self
                    .get_model_catalog(tid, true)
                    .await
                    .ok();
                let tools = self.list_tools(tid).await.unwrap_or_default();
                let snapshot = self
                    .get_snapshot(tid)
                    .await
                    .unwrap_or_else(|| DaemonSessionSnapshot {
                        session_id: tid.clone(),
                        connected: true,
                        ..Default::default()
                    });
                return Ok(AttachSessionResult {
                    session_id: tid.clone(),
                    snapshot,
                    history,
                    model_catalog,
                    tools,
                });
            }
        }

        let ep = open_live_endpoint(alpha_home).await?;
        let placeholder_id = target_session_id
            .clone()
            .unwrap_or_else(|| format!("pending-{}", uuid::Uuid::new_v4().simple()));
        let cb = self.event_cb.lock().await.clone();
        let conn =
            spawn_session_connection(ep, placeholder_id.clone(), cb, Arc::clone(&self.snapshots))
                .await?;

        let mut sub_req = json!({
            "type": "subscribe",
            "supports_user_response": true,
            "supports_server_failover": true,
            "supports_turn_identity": true,
            "continue_on_disconnect": true,
            "allow_session_takeover": allow_takeover,
            "client_name": "alpha-desktop/0.1.0"
        });
        let effective_working_dir = working_dir
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                // Real `alpha serve` requires `working_dir` when creating a fresh session via Subscribe.
                if target_session_id.as_deref().map(str::trim).unwrap_or("").is_empty() {
                    std::env::current_dir()
                        .ok()
                        .or_else(dirs::home_dir)
                        .map(|p| p.to_string_lossy().to_string())
                } else {
                    None
                }
            });
        if let Some(wd) = effective_working_dir {
            sub_req["working_dir"] = json!(wd);
        }
        if let Some(tid) = target_session_id.filter(|s| !s.trim().is_empty()) {
            sub_req["target_session_id"] = json!(tid);
        }

        let session_reply = match conn
            .send(
                sub_req,
                ReplyExpectation::Typed(&["session"]),
                Duration::from_secs(12),
            )
            .await
        {
            Ok(v) => v,
            Err(e) => {
                let mut conn = conn;
                conn.shutdown();
                return Err(e);
            }
        };

        let real_sid = session_reply
            .get("session_id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or(placeholder_id);

        let mut conn = conn;
        conn.session_id = real_sid.clone();
        {
            let mut map = self.sessions.lock().await;
            if let Some(mut old) = map.insert(real_sid.clone(), conn) {
                old.shutdown();
            }
        }

        let history = self
            .request(
                &real_sid,
                json!({ "type": "get_history" }),
                ReplyExpectation::Typed(&["history"]),
                Duration::from_secs(8),
            )
            .await
            .unwrap_or_else(|_| json!({ "messages": [] }));
        let model_catalog = self.get_model_catalog(&real_sid, true).await.ok();
        let tools = self.list_tools(&real_sid).await.unwrap_or_default();
        let snapshot = self
            .get_snapshot(&real_sid)
            .await
            .unwrap_or_else(|| DaemonSessionSnapshot {
                session_id: real_sid.clone(),
                connected: true,
                ..Default::default()
            });

        Ok(AttachSessionResult {
            session_id: real_sid,
            snapshot,
            history,
            model_catalog,
            tools,
        })
    }

    async fn request(
        &self,
        session_id: &str,
        payload: Value,
        expect: ReplyExpectation,
        timeout: Duration,
    ) -> Result<Value, DaemonError> {
        let guard = self.sessions.lock().await;
        let conn = guard.get(session_id).ok_or_else(|| {
            DaemonError::new(
                "session_not_attached",
                format!("Session '{session_id}' is not attached to the daemon."),
            )
        })?;
        if !conn.is_alive() {
            return Err(DaemonError::new(
                "daemon_offline",
                format!("Session '{session_id}' connection is closed."),
            ));
        }
        conn.send(payload, expect, timeout).await
    }

    pub async fn send_message(
        &self,
        session_id: &str,
        content: &str,
        images: Vec<(String, String)>,
        active_skill: Option<String>,
        no_reply: bool,
        system_reminder: Option<String>,
    ) -> Result<Value, DaemonError> {
        let mut req = json!({
            "type": "message",
            "content": content,
            "images": images,
            "no_reply": no_reply,
        });
        if let Some(sk) = active_skill.filter(|s| !s.trim().is_empty()) {
            req["active_skill"] = json!(sk);
        }
        if let Some(sr) = system_reminder.filter(|s| !s.trim().is_empty()) {
            req["system_reminder"] = json!(sr);
        }
        self.request(
            session_id,
            req,
            ReplyExpectation::AckOrDone,
            Duration::from_secs(5),
        )
        .await
    }

    pub async fn soft_interrupt(
        &self,
        session_id: &str,
        content: &str,
        images: Vec<(String, String)>,
        urgent: bool,
        client_id: Option<String>,
    ) -> Result<Value, DaemonError> {
        let mut req = json!({
            "type": "soft_interrupt",
            "content": content,
            "images": images,
            "urgent": urgent,
        });
        if let Some(cid) = client_id.filter(|s| !s.trim().is_empty()) {
            req["client_id"] = json!(cid);
        }
        self.request(
            session_id,
            req,
            ReplyExpectation::AckOrDone,
            Duration::from_secs(5),
        )
        .await
    }

    pub async fn cancel_soft_interrupts(
        &self,
        session_id: &str,
        client_ids: Option<Vec<String>>,
    ) -> Result<Value, DaemonError> {
        let mut req = json!({ "type": "cancel_soft_interrupts" });
        if let Some(ids) = client_ids {
            req["client_ids"] = json!(ids);
        }
        self.request(
            session_id,
            req,
            ReplyExpectation::AckOrDone,
            Duration::from_secs(5),
        )
        .await
    }

    pub async fn cancel(&self, session_id: &str) -> Result<Value, DaemonError> {
        self.request(
            session_id,
            json!({ "type": "cancel" }),
            ReplyExpectation::AckOrDone,
            Duration::from_secs(3),
        )
        .await
    }

    pub async fn background_tool(&self, session_id: &str) -> Result<Value, DaemonError> {
        self.request(
            session_id,
            json!({ "type": "background_tool" }),
            ReplyExpectation::AckOrDone,
            Duration::from_secs(3),
        )
        .await
    }

    pub async fn stdin_response(
        &self,
        session_id: &str,
        request_id: &str,
        input: &str,
    ) -> Result<Value, DaemonError> {
        self.request(
            session_id,
            json!({
                "type": "stdin_response",
                "request_id": request_id,
                "input": input,
            }),
            ReplyExpectation::AckOrDone,
            Duration::from_secs(3),
        )
        .await
    }

    pub async fn input_shell(
        &self,
        session_id: &str,
        command: &str,
    ) -> Result<Value, DaemonError> {
        self.request(
            session_id,
            json!({ "type": "input_shell", "command": command }),
            ReplyExpectation::Typed(&["input_shell_result"]),
            Duration::from_secs(60),
        )
        .await
    }

    pub async fn get_history(&self, session_id: &str) -> Result<Value, DaemonError> {
        self.request(
            session_id,
            json!({ "type": "get_history" }),
            ReplyExpectation::Typed(&["history"]),
            Duration::from_secs(8),
        )
        .await
    }

    pub async fn get_compacted_history(
        &self,
        session_id: &str,
        visible_messages: usize,
        recent_history: bool,
    ) -> Result<Value, DaemonError> {
        self.request(
            session_id,
            json!({
                "type": "get_compacted_history",
                "visible_messages": visible_messages,
                "recent_history": recent_history,
            }),
            ReplyExpectation::Typed(&["compacted_history"]),
            Duration::from_secs(8),
        )
        .await
    }

    pub async fn get_model_catalog(
        &self,
        session_id: &str,
        subscribe_usage_updates: bool,
    ) -> Result<Value, DaemonError> {
        self.request(
            session_id,
            json!({
                "type": "get_model_catalog",
                "subscribe_usage_updates": subscribe_usage_updates,
            }),
            ReplyExpectation::Typed(&["available_models_updated", "history", "model_catalog"]),
            Duration::from_secs(8),
        )
        .await
    }

    pub async fn list_tools(&self, session_id: &str) -> Result<Vec<Value>, DaemonError> {
        let resp = self
            .request(
                session_id,
                json!({ "type": "list_tools" }),
                ReplyExpectation::Typed(&["tools"]),
                Duration::from_secs(5),
            )
            .await?;
        Ok(resp
            .get("tools")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default())
    }

    pub async fn configure_tools(
        &self,
        session_id: &str,
        enabled: Option<Vec<String>>,
        disabled: Vec<String>,
        system_prompt_append: Option<String>,
    ) -> Result<Value, DaemonError> {
        self.request(
            session_id,
            json!({
                "type": "configure_tools",
                "tools": {
                    "enabled": enabled,
                    "disabled": disabled,
                    "custom": [],
                    "system_prompt_append": system_prompt_append,
                }
            }),
            ReplyExpectation::AckOrDone,
            Duration::from_secs(5),
        )
        .await
    }

    pub async fn runtime_command(
        &self,
        session_id: &str,
        command: &str,
        args: Vec<String>,
    ) -> Result<Value, DaemonError> {
        self.request(
            session_id,
            json!({
                "type": "runtime_command",
                "command": command,
                "args": args,
            }),
            ReplyExpectation::Typed(&["runtime_command_result"]),
            Duration::from_secs(20),
        )
        .await
    }

    pub async fn account_usage(&self, session_id: &str) -> Result<Value, DaemonError> {
        self.request(
            session_id,
            json!({ "type": "account_usage" }),
            ReplyExpectation::Typed(&["account_usage"]),
            Duration::from_secs(12),
        )
        .await
    }

    pub async fn simple_action(
        &self,
        session_id: &str,
        payload: Value,
    ) -> Result<Value, DaemonError> {
        self.request(
            session_id,
            payload,
            ReplyExpectation::AnyNonAck,
            DEFAULT_REQUEST_TIMEOUT.max(Duration::from_secs(10)),
        )
        .await
    }

    pub async fn ack_action(
        &self,
        session_id: &str,
        payload: Value,
    ) -> Result<Value, DaemonError> {
        self.request(
            session_id,
            payload,
            ReplyExpectation::AckOrDone,
            Duration::from_secs(5),
        )
        .await
    }

    /// Execute a model/route/account switch RPC (`set_model`, `set_route`, `cycle_model`,
    /// `switch_anthropic_account`, `switch_openai_account`) which replies with
    /// `ServerEvent::ModelChanged` rather than `ack`/`done`.
    pub async fn model_change_action(
        &self,
        session_id: &str,
        payload: Value,
    ) -> Result<Value, DaemonError> {
        let resp = self
            .request(
                session_id,
                payload,
                ReplyExpectation::Typed(&["model_changed"]),
                Duration::from_secs(25),
            )
            .await?;
        if let Some(err) = resp.get("error").and_then(Value::as_str) {
            if !err.trim().is_empty() {
                return Err(DaemonError::new("model_switch_failed", err.to_string()));
            }
        }
        Ok(resp)
    }

    pub async fn notify_auth_changed_all(&self, provider: Option<&str>) {
        let ids = self.attached_ids().await;
        for sid in ids {
            let mut req = json!({ "type": "notify_auth_changed" });
            if let Some(p) = provider {
                req["provider"] = json!(p);
            }
            let _ = self
                .request(&sid, req, ReplyExpectation::AckOrDone, Duration::from_secs(2))
                .await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp_config::write_json_atomic;
    use uuid::Uuid;

    #[test]
    fn unwraps_turn_event_envelope_cleanly() {
        let raw = json!({
            "type": "turn_event",
            "identity": { "runtime_generation": "gen-1", "turn_id": 7 },
            "event": { "type": "text_delta", "text": "hello" }
        });
        let ev = unwrap_server_event("sess-1", raw);
        assert_eq!(ev.session_id, "sess-1");
        assert_eq!(ev.event_type, "text_delta");
        assert_eq!(ev.turn_id, Some(7));
        assert_eq!(ev.runtime_generation.as_deref(), Some("gen-1"));
        assert_eq!(ev.payload["text"], "hello");
    }

    #[cfg(windows)]
    async fn spawn_mock_session_pipe(
        socket_path: PathBuf,
        handler: impl Fn(Value) -> Vec<Value> + Send + Sync + 'static,
    ) -> tokio::task::JoinHandle<()> {
        use crate::daemon_client::path_to_pipe_name;
        use tokio::io::AsyncBufReadExt;
        use tokio::net::windows::named_pipe::ServerOptions;
        let pipe_name = path_to_pipe_name(&socket_path);
        let server = ServerOptions::new()
            .first_pipe_instance(true)
            .create(&pipe_name)
            .expect("create mock session pipe");
        let handler = Arc::new(handler);

        tokio::spawn(async move {
            let mut current = server;
            for _ in 0..4 {
                if current.connect().await.is_err() {
                    break;
                }
                let next = match ServerOptions::new().create(&pipe_name) {
                    Ok(n) => std::mem::replace(&mut current, n),
                    Err(_) => break,
                };
                let (r, mut w) = tokio::io::split(next);
                let h = Arc::clone(&handler);
                tokio::spawn(async move {
                    let mut reader = BufReader::new(r);
                    let mut line = String::new();
                    loop {
                        line.clear();
                        match reader.read_line(&mut line).await {
                            Ok(0) | Err(_) => break,
                            Ok(_) => {
                                let Ok(req) = serde_json::from_str::<Value>(line.trim()) else {
                                    continue;
                                };
                                for resp in h(req) {
                                    let mut out = serde_json::to_string(&resp).unwrap();
                                    out.push('\n');
                                    if w.write_all(out.as_bytes()).await.is_err() {
                                        return;
                                    }
                                }
                                let _ = w.flush().await;
                            }
                        }
                    }
                });
            }
        })
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn session_streaming_tools_runtime_cmd_and_peer_sync() {
        let dir = std::env::temp_dir().join(format!("alpha-sess-parity-{}", Uuid::new_v4()));
        fs::create_dir_all(dir.join("sessions")).unwrap();
        let sock = dir.join("alpha.sock");

        write_json_atomic(
            &dir.join("servers.json"),
            &json!({
                "main": {
                    "id": "srv-1",
                    "name": "main",
                    "version": "1.10.0-test",
                    "pid": std::process::id(),
                    "socket": sock.to_string_lossy().to_string(),
                    "sessions": ["sess-alpha"]
                }
            }),
        )
        .unwrap();
        write_json_atomic(
            &dir.join("sessions/session_alpha.json"),
            &json!({
                "id": "sess-alpha",
                "title": "Shared TUI session",
                "provider_key": "antigravity",
                "model": "gemini-pro-orchestrator-neon",
                "working_dir": "D:/alpha-code-main",
                "saved": true,
                "status": "idle",
                "messages": [{"role": "user", "content": "hi"}]
            }),
        )
        .unwrap();

        let _srv = spawn_mock_session_pipe(sock, |req| {
            let id = req.get("id").and_then(Value::as_u64).unwrap_or(0);
            match req.get("type").and_then(Value::as_str).unwrap_or("") {
                "subscribe" => vec![
                    json!({ "type": "ack", "id": id }),
                    json!({
                        "type": "session",
                        "id": id,
                        "session_id": "sess-alpha",
                        "provider": "antigravity",
                        "model": "gemini-pro-orchestrator-neon",
                        "working_dir": "D:/alpha-code-main"
                    }),
                ],
                "get_history" => vec![
                    json!({ "type": "ack", "id": id }),
                    json!({
                        "type": "history",
                        "id": id,
                        "model": "gemini-pro-orchestrator-neon",
                        "provider": "antigravity",
                        "messages": [{"role": "user", "content": "hi"}]
                    }),
                ],
                "get_model_catalog" => vec![
                    json!({ "type": "ack", "id": id }),
                    json!({
                        "type": "available_models_updated",
                        "id": id,
                        "models": [{"id": "gemini-pro-orchestrator-neon", "provider": "antigravity"}]
                    }),
                ],
                "list_tools" => vec![json!({
                    "type": "tools",
                    "id": id,
                    "tools": [{"name": "bash", "description": "shell", "parameters": {}}]
                })],
                "message" => vec![
                    json!({ "type": "ack", "id": id }),
                    json!({ "type": "peer_user_message", "content": req["content"] }),
                    json!({ "type": "turn_started", "identity": { "runtime_generation": "g1", "turn_id": 1 } }),
                    json!({
                        "type": "turn_event",
                        "identity": { "runtime_generation": "g1", "turn_id": 1 },
                        "event": { "type": "text_delta", "text": "OK" }
                    }),
                    json!({ "type": "done", "id": id }),
                ],
                "runtime_command" => vec![
                    json!({ "type": "ack", "id": id }),
                    json!({
                        "type": "runtime_command_result",
                        "id": id,
                        "command": req["command"],
                        "data": { "enabled": true },
                        "message": "info ok"
                    }),
                ],
                "input_shell" => vec![
                    json!({ "type": "ack", "id": id }),
                    json!({
                        "type": "input_shell_result",
                        "id": id,
                        "result": { "command": req["command"], "output": "hi\n", "exit_code": 0 }
                    }),
                    json!({ "type": "done", "id": id }),
                ],
                "prepare_disconnect" => vec![json!({ "type": "done", "id": id })],
                _ => vec![json!({ "type": "ack", "id": id }), json!({ "type": "done", "id": id })],
            }
        })
        .await;
        tokio::time::sleep(Duration::from_millis(60)).await;

        let shared = list_shared_sessions_from(&dir, &[], false, 50);
        assert_eq!(shared.len(), 1);
        assert!(shared[0].is_live && shared[0].saved);
        assert_eq!(shared[0].model.as_deref(), Some("gemini-pro-orchestrator-neon"));

        let mgr = DaemonSessionManager::default();
        let events: Arc<Mutex<Vec<DaemonSessionEvent>>> = Arc::new(Mutex::new(Vec::new()));
        let ev_clone = Arc::clone(&events);
        mgr.set_event_callback(Arc::new(move |ev| {
            let ev_clone = Arc::clone(&ev_clone);
            tokio::spawn(async move {
                ev_clone.lock().await.push(ev);
            });
        }))
        .await;

        let attached = mgr
            .attach_session(&dir, Some("D:/alpha-code-main".into()), Some("sess-alpha".into()), false)
            .await
            .unwrap();
        assert_eq!(attached.session_id, "sess-alpha");
        assert_eq!(attached.tools.len(), 1);
        assert_eq!(attached.snapshot.model.as_deref(), Some("gemini-pro-orchestrator-neon"));

        mgr.send_message("sess-alpha", "ping", Vec::new(), None, false, None)
            .await
            .unwrap();
        let info = mgr
            .runtime_command("sess-alpha", "info", Vec::new())
            .await
            .unwrap();
        assert_eq!(info["message"], "info ok");

        let sh = mgr.input_shell("sess-alpha", "echo hi").await.unwrap();
        assert_eq!(sh["result"]["exit_code"], 0);

        tokio::time::sleep(Duration::from_millis(80)).await;
        let seen = events.lock().await;
        assert!(seen.iter().any(|e| e.event_type == "peer_user_message"));
        assert!(seen.iter().any(|e| e.event_type == "text_delta" && e.payload["text"] == "OK"));
        drop(seen);

        mgr.detach_session("sess-alpha").await.unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn live_host_daemon_probe_if_running() {
        let home = std::env::var("ALPHA_HOME")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .or_else(|| dirs::home_dir().map(|h| h.join(".alpha")))
            .unwrap_or_else(|| PathBuf::from("."));
        if open_live_endpoint(&home).await.is_err() {
            println!("LIVE_DAEMON_PROBE=SKIPPED (no live alpha serve on host)");
            return;
        }
        let mgr = DaemonSessionManager::default();
        let attached = mgr.attach_session(&home, None, None, false).await;
        match attached {
            Ok(res) => {
                let catalog_keys = res
                    .model_catalog
                    .as_ref()
                    .and_then(Value::as_object)
                    .map(|o| o.keys().cloned().collect::<Vec<_>>())
                    .unwrap_or_default();
                let info = mgr.runtime_command(&res.session_id, "info", Vec::new()).await;
                println!(
                    "LIVE_DAEMON_PROBE=OK session={} provider={:?} model={:?} tools={} catalog_keys={:?} info_ok={}",
                    res.session_id,
                    res.snapshot.provider,
                    res.snapshot.model,
                    res.tools.len(),
                    catalog_keys,
                    info.is_ok()
                );
                let _ = mgr.detach_session(&res.session_id).await;
            }
            Err(e) => {
                panic!("Live daemon detected in servers.json but attach_session failed: {e}");
            }
        }
    }
}
