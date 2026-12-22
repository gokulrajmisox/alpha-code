//! Real NDJSON daemon client compatible with `crates/alpha-transport` and `crates/alpha-protocol`.
//!
//! Uses pure `tokio` async Named Pipes on Windows (zero `unsafe` code, preserving
//! `#![forbid(unsafe_code)]`) and derives the exact pipe path from
//! `crates/alpha-transport/src/windows.rs`:
//!   `\\.\pipe\<sanitized-stem>-<sha256(lowercase forward-slash path)[..16]>`

use crate::logger::log_event;
use crate::mcp_config::strip_utf8_bom;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use sysinfo::{Pid, System};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, oneshot, Mutex};

pub(crate) const MAX_NDJSON_LINE_BYTES: usize = 8 * 1024 * 1024;
const REQUEST_QUEUE_CAPACITY: usize = 64;
pub(crate) const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_millis(1200);
pub(crate) const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_millis(3000);

/// Exact `TaskControlAction` variants supported by `crates/alpha-plan/src/lib.rs`.
/// Notably, `pause` and `cancel` are NOT variants of `TaskControlAction`.
pub const SUPPORTED_TASK_CONTROL_ACTIONS: [&str; 7] = [
    "start", "wake", "resume", "retry", "reassign", "replace", "salvage",
];

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DaemonError {
    pub kind: String,
    pub message: String,
    pub retry_after_secs: Option<u64>,
}

impl DaemonError {
    pub fn new(kind: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            message: message.into(),
            retry_after_secs: None,
        }
    }

    pub fn with_retry(
        kind: impl Into<String>,
        message: impl Into<String>,
        retry_after_secs: Option<u64>,
    ) -> Self {
        Self {
            kind: kind.into(),
            message: message.into(),
            retry_after_secs,
        }
    }
}

impl std::fmt::Display for DaemonError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}", self.kind, self.message)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiscoveredDaemonEndpoint {
    pub id: String,
    pub name: String,
    pub version: String,
    pub pid: u32,
    pub socket_path: String,
    pub endpoint: String,
    pub alive: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DaemonConnectionStatus {
    pub connected: bool,
    pub daemon_alive: bool,
    pub server_name: Option<String>,
    pub server_id: Option<String>,
    pub server_version: Option<String>,
    pub pid: Option<u32>,
    pub endpoint: Option<String>,
    pub socket_path: Option<String>,
    pub swarm_count: usize,
    pub coordinator_session_id: Option<String>,
    pub supported_task_actions: Vec<String>,
    pub unsupported_actions: Vec<String>,
    pub last_error: Option<String>,
    pub reconnect_attempts: u64,
}

impl DaemonConnectionStatus {
    pub fn offline(err: Option<String>, reconnect_attempts: u64) -> Self {
        Self {
            connected: false,
            daemon_alive: false,
            server_name: None,
            server_id: None,
            server_version: None,
            pid: None,
            endpoint: None,
            socket_path: None,
            swarm_count: 0,
            coordinator_session_id: None,
            supported_task_actions: SUPPORTED_TASK_CONTROL_ACTIONS
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            unsupported_actions: vec!["pause".to_string()],
            last_error: err,
            reconnect_attempts,
        }
    }
}

/// Derive the exact Windows named pipe name matching `crates/alpha-transport/src/windows.rs`.
pub fn path_to_pipe_name(path: &Path) -> String {
    let stem: String = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("alpha")
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_'))
        .take(32)
        .collect();
    let stem = if stem.is_empty() { "alpha" } else { &stem };
    let normalized = path
        .to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase();
    let digest = Sha256::digest(normalized.as_bytes());
    let hash = hex::encode(digest);
    format!(r"\\.\pipe\{}-{}", stem, &hash[..16])
}

pub fn endpoint_for_socket(socket_path: &Path) -> String {
    if cfg!(windows) {
        path_to_pipe_name(socket_path)
    } else {
        socket_path.to_string_lossy().to_string()
    }
}

/// Discover daemon endpoints from `<alpha_home>/servers.json` (BOM-safe).
/// Live PID entries come first.
pub fn discover_daemon_endpoints(alpha_home: &Path, sys: &System) -> Vec<DiscoveredDaemonEndpoint> {
    let path = alpha_home.join("servers.json");
    let raw = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let val: Value = match serde_json::from_str(strip_utf8_bom(&raw)) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };
    let Some(map) = val.as_object() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in map.values() {
        let Some(socket_str) = entry
            .get("socket")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let pid = entry.get("pid").and_then(Value::as_u64).unwrap_or(0) as u32;
        let alive = pid > 0 && sys.process(Pid::from_u32(pid)).is_some();
        let socket_path = PathBuf::from(socket_str);
        out.push(DiscoveredDaemonEndpoint {
            id: entry
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            name: entry
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("daemon")
                .to_string(),
            version: entry
                .get("version")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_string(),
            pid,
            socket_path: socket_str.to_string(),
            endpoint: endpoint_for_socket(&socket_path),
            alive,
        });
    }
    out.sort_by_key(|e| (!e.alive, e.pid == 0, e.name.clone()));
    out
}

pub fn validate_task_control_action(action: &str) -> Result<&'static str, DaemonError> {
    let lower = action.trim().to_ascii_lowercase();
    if lower == "pause" {
        return Err(DaemonError::new(
            "unsupported_action",
            "TaskControlAction does not support 'pause'. Supported actions: start, wake, resume, retry, reassign, replace, salvage (use stop/cancel for comm_stop).",
        ));
    }
    SUPPORTED_TASK_CONTROL_ACTIONS
        .iter()
        .copied()
        .find(|allowed| *allowed == lower)
        .ok_or_else(|| {
            DaemonError::new(
                "unsupported_action",
                format!(
                    "Unsupported task control action '{action}'. Supported: start, wake, resume, retry, reassign, replace, salvage."
                ),
            )
        })
}

struct OutboundFrame {
    id: u64,
    line: String,
    reply: oneshot::Sender<Result<Value, DaemonError>>,
}

pub type EventCallback = Arc<dyn Fn(Value) + Send + Sync + 'static>;

struct ActiveConnection {
    endpoint: DiscoveredDaemonEndpoint,
    tx: mpsc::Sender<OutboundFrame>,
    next_id: Arc<AtomicU64>,
    shutdown_tx: Option<oneshot::Sender<()>>,
    alive_flag: Arc<std::sync::atomic::AtomicBool>,
}

impl ActiveConnection {
    fn is_alive(&self) -> bool {
        self.alive_flag.load(Ordering::Acquire) && !self.tx.is_closed()
    }

    async fn request(
        &self,
        mut payload: Value,
        timeout: Duration,
    ) -> Result<Value, DaemonError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let Some(obj) = payload.as_object_mut() else {
            return Err(DaemonError::new(
                "protocol_error",
                "Daemon request payload must be a JSON object.",
            ));
        };
        obj.insert("id".to_string(), json!(id));
        let mut line = serde_json::to_string(&payload)
            .map_err(|e| DaemonError::new("protocol_error", format!("Encode error: {e}")))?;
        line.push('\n');

        let (reply_tx, reply_rx) = oneshot::channel();
        self.tx
            .send(OutboundFrame {
                id,
                line,
                reply: reply_tx,
            })
            .await
            .map_err(|_| {
                DaemonError::new(
                    "daemon_offline",
                    "Daemon connection closed while queuing request.",
                )
            })?;

        match tokio::time::timeout(timeout, reply_rx).await {
            Ok(Ok(res)) => res,
            Ok(Err(_)) => Err(DaemonError::new(
                "daemon_offline",
                "Daemon disconnected before answering request.",
            )),
            Err(_) => Err(DaemonError::new(
                "timeout",
                format!("Daemon request #{id} timed out after {}ms.", timeout.as_millis()),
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

#[cfg(windows)]
pub(crate) async fn open_pipe_stream(
    socket_path: &Path,
    timeout: Duration,
) -> Result<(impl AsyncRead + Unpin + Send + 'static, impl AsyncWrite + Unpin + Send + 'static), DaemonError> {
    use tokio::net::windows::named_pipe::ClientOptions;

    let pipe_name = path_to_pipe_name(socket_path);
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        match ClientOptions::new().open(&pipe_name) {
            Ok(client) => {
                let (read, write) = tokio::io::split(client);
                return Ok((read, write));
            }
            Err(e) if e.raw_os_error() == Some(231) /* ERROR_PIPE_BUSY */ => {
                if tokio::time::Instant::now() >= deadline {
                    return Err(DaemonError::new(
                        "timeout",
                        format!("Named pipe {pipe_name} remained busy past connect timeout."),
                    ));
                }
                tokio::time::sleep(Duration::from_millis(40)).await;
            }
            Err(e) => {
                return Err(DaemonError::new(
                    "pipe_unavailable",
                    format!("Could not open named pipe {pipe_name}: {e}"),
                ));
            }
        }
    }
}

#[cfg(unix)]
pub(crate) async fn open_pipe_stream(
    socket_path: &Path,
    timeout: Duration,
) -> Result<(impl AsyncRead + Unpin + Send + 'static, impl AsyncWrite + Unpin + Send + 'static), DaemonError> {
    let stream = tokio::time::timeout(timeout, tokio::net::UnixStream::connect(socket_path))
        .await
        .map_err(|_| {
            DaemonError::new(
                "timeout",
                format!("Timed out connecting to socket {}", socket_path.display()),
            )
        })?
        .map_err(|e| {
            DaemonError::new(
                "pipe_unavailable",
                format!("Could not connect to socket {}: {e}", socket_path.display()),
            )
        })?;
    Ok(tokio::io::split(stream))
}

pub(crate) async fn read_bounded_line<R: AsyncBufReadExt + Unpin>(
    reader: &mut R,
    buf: &mut Vec<u8>,
    max_bytes: usize,
) -> std::io::Result<usize> {
    buf.clear();
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            return Ok(buf.len());
        }
        if let Some(pos) = available.iter().position(|b| *b == b'\n') {
            let take = pos + 1;
            if buf.len() + take > max_bytes {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "NDJSON line exceeded maximum allowed size",
                ));
            }
            buf.extend_from_slice(&available[..take]);
            reader.consume(take);
            return Ok(buf.len());
        }
        let chunk_len = available.len();
        if buf.len() + chunk_len > max_bytes {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "NDJSON line exceeded maximum allowed size",
            ));
        }
        buf.extend_from_slice(available);
        reader.consume(chunk_len);
    }
}

pub(crate) fn classify_daemon_error(msg: &str, retry_after_secs: Option<u64>) -> DaemonError {
    let lower = msg.to_ascii_lowercase();
    let kind = if lower.contains("only the coordinator")
        || lower.contains("refusing to stop")
        || lower.contains("not spawned by this coordinator")
        || lower.contains("may read full context")
    {
        "unauthorized"
    } else if lower.contains("unknown task control action") {
        "unsupported_action"
    } else {
        "daemon_error"
    };
    DaemonError::with_retry(kind, msg.to_string(), retry_after_secs)
}

async fn spawn_connection(
    endpoint: DiscoveredDaemonEndpoint,
    connect_timeout: Duration,
    event_cb: Option<EventCallback>,
) -> Result<ActiveConnection, DaemonError> {
    let socket_path = PathBuf::from(&endpoint.socket_path);
    let (read_half, mut write_half) = open_pipe_stream(&socket_path, connect_timeout).await?;

    let (tx, mut rx) = mpsc::channel::<OutboundFrame>(REQUEST_QUEUE_CAPACITY);
    let (shutdown_tx, mut shutdown_rx) = oneshot::channel::<()>();
    let pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, DaemonError>>>>> =
        Arc::new(Mutex::new(HashMap::new()));
    let alive_flag = Arc::new(std::sync::atomic::AtomicBool::new(true));

    let pending_reader = Arc::clone(&pending);
    let alive_reader = Arc::clone(&alive_flag);
    let pending_writer = Arc::clone(&pending);
    let alive_writer = Arc::clone(&alive_flag);
    let ep_label = endpoint.endpoint.clone();

    tokio::spawn(async move {
        let mut reader = BufReader::new(read_half);
        let mut buf = Vec::with_capacity(4096);
        let mut close_reason = "Daemon closed connection.".to_string();

        loop {
            match read_bounded_line(&mut reader, &mut buf, MAX_NDJSON_LINE_BYTES).await {
                Ok(0) => {
                    break;
                }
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

                    if let Some(id) = val.get("id").and_then(Value::as_u64) {
                        let event_type = val.get("type").and_then(Value::as_str).unwrap_or("");
                        // Real `alpha serve` lightweight control emits `{"type":"ack","id":N}`
                        // before the actual correlated response frame (`comm_swarms`, `comm_members`,
                        // `done`, `error`, etc.). Skip `ack` so we never resolve early or leak
                        // the real response into the unsolicited event stream.
                        if event_type == "ack" {
                            continue;
                        }
                        let tx_opt = {
                            let mut map = pending_reader.lock().await;
                            map.remove(&id)
                        };
                        if let Some(reply_tx) = tx_opt {
                            if event_type == "error" {
                                let msg = val
                                    .get("message")
                                    .and_then(Value::as_str)
                                    .unwrap_or("Daemon returned error");
                                let retry = val.get("retry_after_secs").and_then(Value::as_u64);
                                let _ = reply_tx.send(Err(classify_daemon_error(msg, retry)));
                            } else {
                                let _ = reply_tx.send(Ok(val));
                            }
                            continue;
                        }
                    }

                    // Forward only genuine unsolicited push events (never correlated leftovers).
                    let event_type = val.get("type").and_then(Value::as_str).unwrap_or("");
                    if matches!(
                        event_type,
                        "swarm_status" | "swarm_plan" | "swarm_plan_proposal" | "notification" | "swarm_event"
                    ) {
                        if let Some(cb) = &event_cb {
                            cb(val);
                        }
                    }
                }
                Err(e) => {
                    close_reason = format!("Daemon pipe read error: {e}");
                    break;
                }
            }
        }

        alive_reader.store(false, Ordering::Release);
        let mut map = pending_reader.lock().await;
        for (_, reply_tx) in map.drain() {
            let _ = reply_tx.send(Err(DaemonError::new("daemon_offline", close_reason.clone())));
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
                        let mut map = pending_writer.lock().await;
                        map.insert(frame.id, frame.reply);
                    }
                    if let Err(e) = write_half.write_all(frame.line.as_bytes()).await {
                        let mut map = pending_writer.lock().await;
                        if let Some(reply_tx) = map.remove(&frame.id) {
                            let _ = reply_tx.send(Err(DaemonError::new(
                                "daemon_offline",
                                format!("Daemon pipe write error: {e}"),
                            )));
                        }
                        break;
                    }
                    if let Err(e) = write_half.flush().await {
                        let mut map = pending_writer.lock().await;
                        if let Some(reply_tx) = map.remove(&frame.id) {
                            let _ = reply_tx.send(Err(DaemonError::new(
                                "daemon_offline",
                                format!("Daemon pipe flush error: {e}"),
                            )));
                        }
                        break;
                    }
                }
            }
        }
        alive_writer.store(false, Ordering::Release);
    });

    Ok(ActiveConnection {
        endpoint,
        tx,
        next_id: Arc::new(AtomicU64::new(1)),
        shutdown_tx: Some(shutdown_tx),
        alive_flag,
    })
}

pub struct DaemonClientManager {
    conn: Mutex<Option<ActiveConnection>>,
    event_cb: Mutex<Option<EventCallback>>,
    last_error: Mutex<Option<String>>,
    reconnect_attempts: AtomicU64,
    last_drop_log_ms: AtomicU64,
    backoff_until_ms: AtomicU64,
}

impl Default for DaemonClientManager {
    fn default() -> Self {
        Self {
            conn: Mutex::new(None),
            event_cb: Mutex::new(None),
            last_error: Mutex::new(None),
            reconnect_attempts: AtomicU64::new(0),
            last_drop_log_ms: AtomicU64::new(0),
            backoff_until_ms: AtomicU64::new(0),
        }
    }
}

impl DaemonClientManager {
    pub async fn set_event_callback(&self, cb: EventCallback) {
        let mut guard = self.event_cb.lock().await;
        *guard = Some(cb);
    }

    pub async fn disconnect(&self) {
        let mut guard = self.conn.lock().await;
        if let Some(mut active) = guard.take() {
            active.shutdown();
        }
    }

    async fn ensure_connected(
        &self,
        alpha_home: &Path,
        force_reconnect: bool,
    ) -> Result<DiscoveredDaemonEndpoint, DaemonError> {
        let now_ms = chrono::Utc::now().timestamp_millis().max(0) as u64;
        if force_reconnect {
            self.backoff_until_ms.store(0, Ordering::Relaxed);
            self.disconnect().await;
        } else {
            let guard = self.conn.lock().await;
            if let Some(active) = guard.as_ref() {
                if active.is_alive() {
                    return Ok(active.endpoint.clone());
                }
            }
            drop(guard);
            let wait_until = self.backoff_until_ms.load(Ordering::Relaxed);
            if wait_until > now_ms {
                let err = DaemonError::new(
                    "daemon_offline",
                    "Waiting before retrying daemon connection.",
                );
                return Err(err);
            }
        }

        let attempt = self.reconnect_attempts.fetch_add(1, Ordering::Relaxed) + 1;
        let mut sys = System::new();
        sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
        let endpoints = discover_daemon_endpoints(alpha_home, &sys);
        if endpoints.is_empty() {
            let err = DaemonError::new(
                "daemon_offline",
                "No daemon registered in servers.json. Start `alpha serve` first.",
            );
            *self.last_error.lock().await = Some(err.message.clone());
            return Err(err);
        }

        let cb = self.event_cb.lock().await.clone();
        let mut last_err = None;
        for ep in endpoints.into_iter().filter(|e| e.alive) {
            match spawn_connection(ep.clone(), DEFAULT_CONNECT_TIMEOUT, cb.clone()).await {
                Ok(active) => {
                    match active
                        .request(json!({ "type": "ping" }), Duration::from_millis(1200))
                        .await
                    {
                        Ok(v) if v.get("type").and_then(Value::as_str) == Some("pong") => {
                            let mut guard = self.conn.lock().await;
                            if let Some(mut old) = guard.replace(active) {
                                old.shutdown();
                            }
                            *self.last_error.lock().await = None;
                            log_event(
                                "INFO",
                                &format!(
                                    "Connected to alpha daemon '{}' (pid {}) via {} (attempt {attempt})",
                                    ep.name, ep.pid, ep.endpoint
                                ),
                            );
                            return Ok(ep);
                        }
                        Ok(other) => {
                            let mut active = active;
                            active.shutdown();
                            last_err = Some(DaemonError::new(
                                "protocol_error",
                                format!("Daemon did not answer ping with pong: {other}"),
                            ));
                        }
                        Err(e) => {
                            let mut active = active;
                            active.shutdown();
                            last_err = Some(e);
                        }
                    }
                }
                Err(e) => {
                    last_err = Some(e);
                }
            }
        }

        let err = last_err.unwrap_or_else(|| {
            DaemonError::new(
                "daemon_offline",
                "No live `alpha serve` daemon responded on its Windows Named Pipe.",
            )
        });
        *self.last_error.lock().await = Some(err.message.clone());
        Err(err)
    }

    pub async fn send_request(
        &self,
        alpha_home: &Path,
        payload: Value,
        timeout: Duration,
    ) -> Result<Value, DaemonError> {
        let mut retried = false;
        loop {
            let need_connect = {
                let guard = self.conn.lock().await;
                guard.as_ref().map(|a| !a.is_alive()).unwrap_or(true)
            };
            if need_connect {
                self.ensure_connected(alpha_home, false).await?;
            }

            let res = {
                let guard = self.conn.lock().await;
                match guard.as_ref() {
                    Some(active) => active.request(payload.clone(), timeout).await,
                    None => Err(DaemonError::new("daemon_offline", "Not connected to daemon.")),
                }
            };

            match res {
                Ok(v) => return Ok(v),
                Err(e) if !retried && matches!(e.kind.as_str(), "daemon_offline" | "pipe_unavailable") => {
                    retried = true;
                    self.disconnect().await;
                    let now_ms = chrono::Utc::now().timestamp_millis().max(0) as u64;
                    let prev_log = self.last_drop_log_ms.load(Ordering::Relaxed);
                    // Exponential backoff so closed control sockets never spin reconnect storms.
                    let attempts = self.reconnect_attempts.load(Ordering::Relaxed);
                    let delay_ms: u64 = match attempts {
                        0..=2 => 3_000,
                        3..=5 => 8_000,
                        6..=10 => 20_000,
                        _ => 45_000,
                    };
                    self.backoff_until_ms.store(now_ms + delay_ms, Ordering::Relaxed);
                    if now_ms.saturating_sub(prev_log) > 30_000 {
                        self.last_drop_log_ms.store(now_ms, Ordering::Relaxed);
                        log_event(
                            "WARN",
                            &format!(
                                "Daemon pipe dropped ({}); backing off {}s before reconnect",
                                e.message,
                                delay_ms / 1000
                            ),
                        );
                    }
                }
                Err(e) => {
                    *self.last_error.lock().await = Some(e.message.clone());
                    return Err(e);
                }
            }
        }
    }

    /// Ping and inspect live daemon status without fabricating swarms or agents.
    pub async fn inspect_status(
        &self,
        alpha_home: &Path,
        force_reconnect: bool,
    ) -> DaemonConnectionStatus {
        let ep = match self.ensure_connected(alpha_home, force_reconnect).await {
            Ok(ep) => ep,
            Err(e) => {
                return DaemonConnectionStatus::offline(
                    Some(e.message),
                    self.reconnect_attempts.load(Ordering::Relaxed),
                );
            }
        };

        let mut swarm_count = 0usize;
        let mut coordinator_session_id = None;
        if let Ok(swarms_resp) = self
            .send_request(
                alpha_home,
                json!({ "type": "comm_list_swarms", "session_id": "" }),
                Duration::from_millis(1200),
            )
            .await
        {
            if let Some(arr) = swarms_resp.get("swarms").and_then(Value::as_array) {
                swarm_count = arr.len();
                coordinator_session_id = arr.iter().find_map(|s| {
                    s.get("coordinator_session_id")
                        .and_then(Value::as_str)
                        .filter(|id| !id.is_empty())
                        .map(str::to_string)
                });
            }
        }

        DaemonConnectionStatus {
            connected: true,
            daemon_alive: true,
            server_name: Some(ep.name),
            server_id: Some(ep.id),
            server_version: Some(ep.version),
            pid: Some(ep.pid),
            endpoint: Some(ep.endpoint),
            socket_path: Some(ep.socket_path),
            swarm_count,
            coordinator_session_id,
            supported_task_actions: SUPPORTED_TASK_CONTROL_ACTIONS
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            unsupported_actions: vec!["pause".to_string()],
            last_error: None,
            reconnect_attempts: self.reconnect_attempts.load(Ordering::Relaxed),
        }
    }

    pub async fn comm_list_swarms(&self, alpha_home: &Path, session_id: &str) -> Result<Vec<Value>, DaemonError> {
        let resp = self
            .send_request(
                alpha_home,
                json!({ "type": "comm_list_swarms", "session_id": session_id }),
                DEFAULT_REQUEST_TIMEOUT,
            )
            .await?;
        Ok(resp
            .get("swarms")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default())
    }

    pub async fn comm_list(&self, alpha_home: &Path, session_id: &str) -> Result<Vec<Value>, DaemonError> {
        let resp = self
            .send_request(
                alpha_home,
                json!({ "type": "comm_list", "session_id": session_id }),
                DEFAULT_REQUEST_TIMEOUT,
            )
            .await?;
        Ok(resp
            .get("members")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default())
    }

    pub async fn comm_status(
        &self,
        alpha_home: &Path,
        session_id: &str,
        target_session: &str,
    ) -> Result<Value, DaemonError> {
        let resp = self
            .send_request(
                alpha_home,
                json!({
                    "type": "comm_status",
                    "session_id": session_id,
                    "target_session": target_session,
                }),
                DEFAULT_REQUEST_TIMEOUT,
            )
            .await?;
        Ok(resp.get("snapshot").cloned().unwrap_or(resp))
    }

    pub async fn comm_summary(
        &self,
        alpha_home: &Path,
        session_id: &str,
        target_session: &str,
        limit: usize,
    ) -> Result<Vec<Value>, DaemonError> {
        let resp = self
            .send_request(
                alpha_home,
                json!({
                    "type": "comm_summary",
                    "session_id": session_id,
                    "target_session": target_session,
                    "limit": limit,
                }),
                DEFAULT_REQUEST_TIMEOUT,
            )
            .await?;
        Ok(resp
            .get("tool_calls")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default())
    }

    pub async fn comm_plan_status(
        &self,
        alpha_home: &Path,
        session_id: &str,
    ) -> Result<Value, DaemonError> {
        let resp = self
            .send_request(
                alpha_home,
                json!({ "type": "comm_plan_status", "session_id": session_id }),
                DEFAULT_REQUEST_TIMEOUT,
            )
            .await?;
        Ok(resp.get("summary").cloned().unwrap_or(resp))
    }

    pub async fn comm_read(
        &self,
        alpha_home: &Path,
        session_id: &str,
        key: Option<&str>,
    ) -> Result<Vec<Value>, DaemonError> {
        let mut req = json!({
            "type": "comm_read",
            "session_id": session_id,
        });
        if let Some(k) = key {
            req["key"] = json!(k);
        }
        let resp = self
            .send_request(alpha_home, req, DEFAULT_REQUEST_TIMEOUT)
            .await?;
        Ok(resp
            .get("entries")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default())
    }

    pub async fn comm_list_models(
        &self,
        alpha_home: &Path,
        session_id: &str,
    ) -> Result<Value, DaemonError> {
        self.send_request(
            alpha_home,
            json!({ "type": "comm_list_models", "session_id": session_id }),
            DEFAULT_REQUEST_TIMEOUT,
        )
        .await
    }

    pub async fn comm_stop(
        &self,
        alpha_home: &Path,
        session_id: &str,
        target_session: &str,
        force: bool,
    ) -> Result<Value, DaemonError> {
        self.send_request(
            alpha_home,
            json!({
                "type": "comm_stop",
                "session_id": session_id,
                "target_session": target_session,
                "force": force,
            }),
            Duration::from_secs(5),
        )
        .await
    }

    pub async fn comm_task_control(
        &self,
        alpha_home: &Path,
        session_id: &str,
        action: &str,
        task_id: &str,
        target_session: Option<&str>,
        message: Option<&str>,
    ) -> Result<Value, DaemonError> {
        let validated = validate_task_control_action(action)?;
        let mut req = json!({
            "type": "comm_task_control",
            "session_id": session_id,
            "action": validated,
            "task_id": task_id,
        });
        if let Some(t) = target_session.filter(|s| !s.trim().is_empty()) {
            req["target_session"] = json!(t);
        }
        if let Some(m) = message.filter(|s| !s.trim().is_empty()) {
            req["message"] = json!(m);
        }
        self.send_request(alpha_home, req, Duration::from_secs(5))
            .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn comm_message(
        &self,
        alpha_home: &Path,
        from_session: &str,
        to_session: &str,
        message: &str,
        delivery: Option<&str>,
        tldr: Option<&str>,
        to_swarm: Option<&str>,
    ) -> Result<Value, DaemonError> {
        if to_session.trim().is_empty() && to_swarm.is_none() {
            return Err(DaemonError::new(
                "invalid_request",
                "Recipient session ID is required (require_target=true).",
            ));
        }
        let mut req = json!({
            "type": "comm_message",
            "from_session": from_session,
            "to_session": to_session,
            "message": message,
            "require_target": true,
        });
        if let Some(d) = delivery.filter(|s| !s.trim().is_empty()) {
            req["delivery"] = json!(d);
        }
        if let Some(t) = tldr.filter(|s| !s.trim().is_empty()) {
            req["tldr"] = json!(t);
        }
        if let Some(s) = to_swarm.filter(|s| !s.trim().is_empty()) {
            req["to_swarm"] = json!(s);
        }
        self.send_request(alpha_home, req, Duration::from_secs(5))
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp_config::write_json_atomic;
    use uuid::Uuid;

    #[test]
    fn pipe_name_matches_alpha_transport_formula() {
        // Matches `crates/alpha-transport/src/windows.rs` byte-for-byte
        // (note: upstream test literals still hold pre-rename `jcode` hashes).
        for (path, expected) in [
            (
                r"C:\Users\jeremy\AppData\Local\jcode\run\jcode-api.sock",
                r"\\.\pipe\jcode-api-5e00c01702e8cfe4",
            ),
            (r"C:\a\b\jcode.sock", r"\\.\pipe\jcode-52dfdb00b2f35a71"),
            (
                r"C:\Users\jeremy\AppData\Local\alpha\run\alpha-api.sock",
                r"\\.\pipe\alpha-api-baed8abd9f09581d",
            ),
            (r"C:\a\b\alpha.sock", r"\\.\pipe\alpha-3cd9983b5741b77c"),
        ] {
            assert_eq!(path_to_pipe_name(Path::new(path)), expected);
        }
    }

    #[test]
    fn rejects_pause_and_accepts_verified_task_control_actions() {
        assert!(validate_task_control_action("pause").is_err());
        assert_eq!(
            validate_task_control_action("pause").unwrap_err().kind,
            "unsupported_action"
        );
        for ok_action in ["start", "wake", "resume", "retry", "reassign", "replace", "salvage"] {
            assert_eq!(validate_task_control_action(ok_action).unwrap(), ok_action);
        }
        assert!(validate_task_control_action("bogus").is_err());
    }

    #[cfg(windows)]
    async fn spawn_mock_daemon_pipe(
        socket_path: PathBuf,
        handler: impl Fn(Value) -> Vec<Value> + Send + Sync + 'static,
    ) -> tokio::task::JoinHandle<()> {
        use tokio::net::windows::named_pipe::ServerOptions;
        let pipe_name = path_to_pipe_name(&socket_path);
        let server = ServerOptions::new()
            .first_pipe_instance(true)
            .create(&pipe_name)
            .expect("create mock named pipe");
        let handler = Arc::new(handler);

        tokio::spawn(async move {
            let mut current = server;
            for _ in 0..4 {
                if current.connect().await.is_err() {
                    break;
                }
                let next = ServerOptions::new().create(&pipe_name);
                let connected = match next {
                    Ok(n) => std::mem::replace(&mut current, n),
                    Err(_) => break,
                };
                let (r, mut w) = tokio::io::split(connected);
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
    async fn named_pipe_round_trip_correlation_errors_and_events() {
        let dir = std::env::temp_dir().join(format!("alpha-pipe-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let sock = dir.join("daemon.sock");
        let events_seen: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
        let events_clone = Arc::clone(&events_seen);

        let _srv = spawn_mock_daemon_pipe(sock.clone(), |req| {
            let id = req.get("id").and_then(Value::as_u64).unwrap_or(0);
            match req.get("type").and_then(Value::as_str).unwrap_or("") {
                "ping" => vec![json!({ "type": "pong", "id": id })],
                "comm_list_swarms" => vec![
                    // Match real `alpha serve` lightweight control: emit `ack` before payload,
                    // plus an unsolicited `swarm_status` push event.
                    json!({ "type": "ack", "id": id }),
                    json!({ "type": "swarm_status", "members": [] }),
                    json!({
                        "type": "comm_swarms",
                        "id": id,
                        "swarms": [{
                            "swarm_id": "sw-1",
                            "label": "main",
                            "coordinator_session_id": "coord-1",
                            "member_count": 2,
                            "is_own": true
                        }]
                    }),
                ],
                "comm_list" => vec![
                    json!({ "type": "ack", "id": id }),
                    json!({
                    "type": "comm_members",
                    "id": id,
                    "members": [{
                        "session_id": "coord-1",
                        "friendly_name": "orchestrator",
                        "role": "coordinator",
                        "status": "running",
                        "files_touched": []
                    }, {
                        "session_id": "worker-1",
                        "friendly_name": "dev-a",
                        "role": "agent",
                        "status": "ready",
                        "files_touched": ["src/main.rs"],
                        "provider_name": "ollama",
                        "provider_model": "qwen2.5-coder"
                    }]
                })],
                "comm_stop" => {
                    let force = req.get("force").and_then(Value::as_bool).unwrap_or(false);
                    if !force {
                        vec![json!({
                            "type": "error",
                            "id": id,
                            "message": "Refusing to stop session 'worker-1' because it was not spawned by this coordinator. Pass force=true"
                        })]
                    } else {
                        vec![json!({ "type": "done", "id": id })]
                    }
                }
                "comm_task_control" => vec![json!({
                    "type": "comm_task_control_response",
                    "id": id,
                    "action": req["action"],
                    "task_id": req["task_id"],
                    "status": "queued",
                    "summary": { "swarm_id": "sw-1", "version": 2, "item_count": 1 }
                })],
                "comm_message" => vec![json!({ "type": "done", "id": id })],
                _ => vec![json!({ "type": "error", "id": id, "message": "unknown" })],
            }
        })
        .await;

        tokio::time::sleep(Duration::from_millis(60)).await;
        write_json_atomic(
            &dir.join("servers.json"),
            &json!({
                "qa": {
                    "id": "srv-1",
                    "name": "qa",
                    "version": "1.10.0-test",
                    "pid": std::process::id(),
                    "socket": sock.to_string_lossy().to_string(),
                    "sessions": []
                }
            }),
        )
        .unwrap();

        let mgr = DaemonClientManager::default();
        mgr.set_event_callback(Arc::new(move |ev| {
            let events_clone = Arc::clone(&events_clone);
            tokio::spawn(async move {
                events_clone.lock().await.push(ev);
            });
        }))
        .await;

        let st = mgr.inspect_status(&dir, false).await;
        assert!(st.connected && st.daemon_alive);
        assert_eq!(st.swarm_count, 1);
        assert_eq!(st.coordinator_session_id.as_deref(), Some("coord-1"));

        let members = mgr.comm_list(&dir, "coord-1").await.unwrap();
        assert_eq!(members.len(), 2);

        // Unauthorized stop without force=true must classify cleanly.
        let denied = mgr.comm_stop(&dir, "coord-1", "worker-1", false).await.unwrap_err();
        assert_eq!(denied.kind, "unauthorized");

        // Forced stop succeeds.
        let stopped = mgr.comm_stop(&dir, "coord-1", "worker-1", true).await.unwrap();
        assert_eq!(stopped.get("type").and_then(Value::as_str), Some("done"));

        // Task control: pause rejected locally; retry succeeds.
        assert_eq!(
            mgr.comm_task_control(&dir, "coord-1", "pause", "t1", None, None)
                .await
                .unwrap_err()
                .kind,
            "unsupported_action"
        );
        let retried = mgr
            .comm_task_control(&dir, "coord-1", "retry", "t1", Some("worker-1"), Some("go"))
            .await
            .unwrap();
        assert_eq!(retried.get("status").and_then(Value::as_str), Some("queued"));

        // Message requires target.
        assert!(mgr.comm_message(&dir, "coord-1", "", "hi", None, None, None).await.is_err());
        let msg = mgr
            .comm_message(&dir, "coord-1", "worker-1", "hello", Some("wake"), Some("greet"), None)
            .await
            .unwrap();
        assert_eq!(msg.get("type").and_then(Value::as_str), Some("done"));

        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(
            events_seen
                .lock()
                .await
                .iter()
                .any(|v| v.get("type").and_then(Value::as_str) == Some("swarm_status"))
        );

        // Reconnect after explicit disconnect.
        let st2 = mgr.inspect_status(&dir, true).await;
        assert!(st2.connected);
        assert!(st2.reconnect_attempts >= 2);

        mgr.disconnect().await;
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn named_pipe_reconnects_after_server_restart() {
        let dir = std::env::temp_dir().join(format!("alpha-pipe-restart-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let sock1 = dir.join("jcode-1.sock");
        let sock2 = dir.join("jcode-2.sock");

        write_json_atomic(
            &dir.join("servers.json"),
            &json!({
                "r1": {
                    "id": "srv-r1",
                    "name": "r1",
                    "version": "1.10.0-test",
                    "pid": std::process::id(),
                    "socket": sock1.to_string_lossy().to_string(),
                    "sessions": []
                }
            }),
        )
        .unwrap();

        let _srv1 = spawn_mock_daemon_pipe(sock1.clone(), |req| {
            let id = req.get("id").and_then(Value::as_u64).unwrap_or(0);
            match req.get("type").and_then(Value::as_str).unwrap_or("") {
                "ping" => vec![json!({ "type": "pong", "id": id })],
                _ => vec![json!({ "type": "comm_swarms", "id": id, "swarms": [] })],
            }
        })
        .await;
        tokio::time::sleep(Duration::from_millis(50)).await;

        let mgr = DaemonClientManager::default();
        assert!(mgr.inspect_status(&dir, false).await.connected);

        // Simulate daemon restart on a new socket path published to servers.json.
        write_json_atomic(
            &dir.join("servers.json"),
            &json!({
                "r2": {
                    "id": "srv-r2",
                    "name": "r2",
                    "version": "1.10.0-test",
                    "pid": std::process::id(),
                    "socket": sock2.to_string_lossy().to_string(),
                    "sessions": []
                }
            }),
        )
        .unwrap();
        let _srv2 = spawn_mock_daemon_pipe(sock2.clone(), |req| {
            let id = req.get("id").and_then(Value::as_u64).unwrap_or(0);
            match req.get("type").and_then(Value::as_str).unwrap_or("") {
                "ping" => vec![json!({ "type": "pong", "id": id })],
                "comm_list_swarms" => vec![json!({
                    "type": "comm_swarms",
                    "id": id,
                    "swarms": [{ "swarm_id": "restarted-sw", "coordinator_session_id": "c2", "member_count": 1, "is_own": true }]
                })],
                _ => vec![json!({ "type": "error", "id": id, "message": "unexpected" })],
            }
        })
        .await;
        tokio::time::sleep(Duration::from_millis(60)).await;

        mgr.disconnect().await;
        let swarms = mgr.comm_list_swarms(&dir, "").await.unwrap();
        assert_eq!(swarms.len(), 1);
        assert_eq!(swarms[0].get("swarm_id").and_then(Value::as_str), Some("restarted-sw"));

        mgr.disconnect().await;
        let _ = fs::remove_dir_all(&dir);
    }
}
